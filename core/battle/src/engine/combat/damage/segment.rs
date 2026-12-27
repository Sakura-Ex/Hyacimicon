//! 分摊段先固定份额，再扣盾扣血，最后统一分派事件和处理退场。
use super::{DamageOrigin, *};
use crate::model::UnitId;

#[derive(Clone, Copy)]
struct HitScope {
    target: Option<UnitId>,
    frame: Option<state::TargetFrame>,
}

struct PlannedHit {
    actor: Source,
    victim: UnitId,
    hit: DamageResult,
    origin: DamageOrigin,
    dot_lives: Option<(UnitId, u8, u8)>,
    scope: HitScope,
    element: Option<Element>,
    attack_type: Option<AttackType>,
    attack: Option<state::AttackSnapshot>,
}

struct AppliedHit {
    victim: UnitId,
    context: EventContext,
    broken: Vec<shield::Layer>,
    zero: bool,
    scope: HitScope,
}

#[derive(Default)]
pub(in crate::engine) struct DamageBatch {
    shared: bool,
    hits: Vec<PlannedHit>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 连分摊者本人也可能排在首位，选定整段名单时就检查所有目标。
    pub(in crate::engine) fn damage_batch(&self, victims: &[UnitId]) -> DamageBatch {
        let rules = &self.input.mechanics;
        let shared = (!rules.damage_shares.is_empty() || !rules.team_damage_shares.is_empty())
            && victims.iter().any(|&i| {
                self.units[i.index()].modifiers.instances.iter().any(|m| {
                    self.units[m.state.source.index()].alive()
                        && (self.modifier_index[m.state.id].share.is_some()
                            || self.modifier_index[m.state.id].team_share.is_some())
                })
            });
        DamageBatch {
            shared,
            hits: Vec::new(),
        }
    }

    fn hit_scope(&self) -> HitScope {
        HitScope {
            target: self.context_target,
            frame: self.target_frame,
        }
    }

    fn restore_hit_scope(&mut self, scope: HitScope) {
        self.context_target = scope.target;
        self.target_frame = scope.frame;
    }

    pub(in crate::engine) fn direct_hit(
        &mut self,
        batch: &mut DamageBatch,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
    ) -> Result<(), String> {
        self.stage_hit(batch, actor, victim, action, hit, DamageOrigin::Direct)
    }

    pub(in crate::engine) fn derived_hit(
        &mut self,
        batch: &mut DamageBatch,
        actor: UnitId,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
    ) -> Result<(), String> {
        self.stage_hit(
            batch,
            actor.into(),
            victim,
            action,
            hit,
            DamageOrigin::Additional {
                counts_as_hit: false,
            },
        )
    }

    pub(super) fn stage_hit(
        &mut self,
        batch: &mut DamageBatch,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
        origin: DamageOrigin,
    ) -> Result<(), String> {
        // 受击前回调也可能刚刚安装分摊。
        if matches!(origin, DamageOrigin::Shared { .. }) {
            batch.shared = true;
        }
        if !batch.shared {
            return self
                .resolve_damage(actor, victim, action, hit, origin)
                .map(|_| ());
        }
        let dot_lives = (self.damage_attack_type == Some(AttackType::Dot)).then(|| {
            let original = match origin {
                DamageOrigin::Shared { original, .. } => original,
                _ => victim,
            };
            (
                original,
                self.units[original.index()].revivals_left,
                self.units[victim.index()].revivals_left,
            )
        });
        batch.hits.push(PlannedHit {
            dot_lives,
            actor,
            victim,
            hit,
            origin,
            scope: self.hit_scope(),
            element: self.damage_element,
            attack_type: self.damage_attack_type,
            attack: self.attack_snapshot(),
        });
        Ok(())
    }

    pub(in crate::engine) fn finish_damage_batch(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        batch: DamageBatch,
    ) -> Result<(), String> {
        if batch.hits.is_empty() {
            return Ok(());
        }
        let scope = self.hit_scope();
        let element = self.damage_element;
        let attack_type = self.damage_attack_type;
        let result = self.apply_planned_hits(action, batch.hits);
        self.restore_hit_scope(scope);
        self.damage_element = element;
        self.damage_attack_type = attack_type;
        result
    }

    /// 同段份额在扣血前确定。攻击分摊按规则复查承接者，普通对敌分摊跳过归零者。
    /// 直接命中与己方承伤沿用整段名单，下一段按新的存活名单重新计算比例。
    fn apply_planned_hits(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        mut hits: Vec<PlannedHit>,
    ) -> Result<(), String> {
        // 后续目标的 BeforeDotHit 可能改变先前目标或分摊者的生命。
        // 整段扣血前统一复查，避免本段前一份伤害影响同段其他已确定的份额。
        hits.retain(|plan| {
            let current = |id: UnitId, lives| {
                let unit = &self.units[id.index()];
                unit.alive() && unit.revivals_left == lives
            };
            plan.dot_lives
                .is_none_or(|(original, lives, recipient_lives)| {
                    current(original, lives) && current(plan.victim, recipient_lives)
                })
        });
        let mut applied = Vec::with_capacity(hits.len());
        for plan in hits {
            // 前一份伤害可能已将敌人扣至零，退场和转阶段都要等到整段扣血之后。
            if let DamageOrigin::Shared { recipient, .. } = plan.origin {
                let guard = &self.units[plan.victim.index()];
                // 普通分摊沿用原有的己方整段名单；显式攻击分摊在双方都按登记资格复查。
                let recheck = recipient.is_some()
                    || (!guard.ally
                        && plan
                            .actor
                            .unit()
                            .is_some_and(|i| self.units[i.index()].ally));
                if recheck && !guard.can_receive_share(recipient) {
                    continue;
                }
            }
            self.restore_hit_scope(plan.scope);
            self.damage_element = plan.element;
            self.damage_attack_type = plan.attack_type;
            let (mut context, broken) =
                self.apply_hit(plan.actor, plan.victim, action, plan.hit, plan.origin)?;
            // 总伤害取实际扣血时的累计值，命中序号取选中该目标时的值。
            if let (Some(snapshot), EventResult::Damage(report)) =
                (plan.attack, &mut context.change)
            {
                if let Some(current) = &mut report.attack {
                    current.hit_index = snapshot.hit_index;
                    current.target_count = snapshot.target_count;
                }
            }
            let pool = self.hp_recipient(plan.victim);
            let zero = self.prepare_loss(pool, context)?;
            applied.push(AppliedHit {
                victim: pool,
                context,
                broken,
                zero,
                scope: plan.scope,
            });
        }

        self.damage_element = None;
        self.damage_attack_type = None;
        for hit in &applied {
            self.restore_hit_scope(hit.scope);
            self.notify_loss(hit.victim, hit.context, action, &hit.broken, hit.zero)?;
        }
        // 同段已扣至零的目标仍可收到后续直接命中的 Hit，但只判一次濒死。
        let lethal = || applied.iter().filter(|hit| hit.zero);
        for hit in lethal() {
            self.restore_hit_scope(hit.scope);
            self.intercept_loss(
                hit.victim,
                EventContext {
                    target: Some(hit.victim),
                    ..hit.context
                },
                action,
            )?;
        }
        for hit in lethal() {
            self.restore_hit_scope(hit.scope);
            self.guard_loss(hit.victim, action)?;
        }
        self.finish_guard_window();
        for hit in lethal() {
            self.restore_hit_scope(hit.scope);
            self.finish_loss(
                hit.victim,
                EventContext {
                    target: Some(hit.victim),
                    ..hit.context
                },
                action,
            )?;
        }
        Ok(())
    }
}
