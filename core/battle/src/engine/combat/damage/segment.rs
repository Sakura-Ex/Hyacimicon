//! 分摊段先固定份额，再扣盾扣血，最后统一分派事件和处理退场。
use super::{DamageOrigin, *};
use crate::model::UnitId;

struct PlannedHit {
    actor: Source,
    victim: UnitId,
    hit: DamageResult,
    origin: DamageOrigin,
    life: DamageLife,
    original: Option<DamageLife>,
    registration: Option<HitRegistration>,
    scope: state::TargetContext,
    damage: state::DamageContext,
    attack: Option<state::AttackSnapshot>,
}

/// 三种直伤公式在计算分摊资格前登记受击者。保留登记时可见的标记与区间事件。
struct HitRegistration {
    marks: Vec<(UnitId, ModifierId)>,
    #[cfg(feature = "diagnostics")]
    target_event: Option<u32>,
}

impl PlannedHit {
    /// 分摊同时依赖原命中和承接者。护卫是否可在零血窗口承伤由分摊规则决定。
    fn is_current<F: DamageFormula>(&self, state: &State<'_, F>) -> bool {
        if let DamageOrigin::Shared { recipient, .. } = self.origin {
            self.original.is_some_and(|life| life.is_current(state))
                && self.life == state.damage_life(self.victim)
                && state.units[self.victim.index()].can_receive_share(recipient)
        } else {
            self.life.is_current(state)
        }
    }
}

struct AppliedHit {
    victim: UnitId,
    context: EventContext,
    broken: Vec<shield::Layer>,
    zero: bool,
    scope: state::TargetContext,
}

#[derive(Default)]
pub(in crate::engine) struct DamageBatch {
    shared: bool,
    hits: Vec<PlannedHit>,
    prefix: Option<HitPrefix>,
    #[cfg(feature = "diagnostics")]
    cancelled_events: Vec<u32>,
}

/// 攻击跨段去重，受击通知按组去重。回调取消本段命中时要分别保留两个前缀。
struct HitPrefix {
    hit_index: u32,
    targets: usize,
    group_targets: usize,
    insert_hit: bool,
    original_hit: bool,
    group_primary_hit: Option<UnitId>,
    hit_modifiers: usize,
    group_marks: usize,
}

/// 前段已经结算。本段追加的记录仅保留仍有对应命中的部分。
fn retain_appended<T>(items: &mut Vec<T>, prefix: usize, keep: impl Fn(&T) -> bool) {
    let mut index = 0;
    items.retain(|item| {
        index += 1;
        index <= prefix || keep(item)
    });
}

impl<F: DamageFormula> State<'_, F> {
    fn hit_prefix(&self) -> Option<HitPrefix> {
        self.attack_snapshot().map(|snapshot| HitPrefix {
            hit_index: snapshot.hit_index,
            targets: self.attack.targets.len(),
            group_targets: self.attack.segment_targets.as_ref().map_or(0, Vec::len),
            insert_hit: self.attack.insert_hit,
            original_hit: self.attack.original_hit,
            group_primary_hit: self.attack.group_primary_hit,
            hit_modifiers: self.attack.hit_modifiers.len(),
            group_marks: self.attack.group_marks.len(),
        })
    }

    /// 连分摊者本人也可能排在首位，选定整段名单时就检查所有目标。
    pub(in crate::engine) fn damage_batch(&self, victims: &[UnitId]) -> DamageBatch {
        let rules = &self.input.mechanics;
        if rules.damage_shares.is_empty() && rules.team_damage_shares.is_empty() {
            return DamageBatch::default();
        }
        let shared = victims.iter().any(|&i| {
            self.units[i.index()].modifiers.instances.iter().any(|m| {
                self.units[m.state.source.index()].alive()
                    && (self.modifier_index[m.state.id].share.is_some()
                        || self.modifier_index[m.state.id].team_share.is_some())
            })
        });
        DamageBatch {
            shared,
            prefix: self.hit_prefix(),
            ..Default::default()
        }
    }

    pub(in crate::engine) fn direct_hit(
        &mut self,
        batch: &mut DamageBatch,
        actor: Source,
        victim: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        hit: DamageResult,
        credit: Option<HitCredit>,
    ) -> Result<(), String> {
        self.stage_hit(
            batch,
            actor,
            victim,
            action,
            hit,
            DamageOrigin::Direct(credit),
        )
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
            self.resolve_damage(actor, victim, action, hit, origin)?;
            // 后续回调才开始分摊时，此前立即结算的命中也属于已完成的前缀。
            if batch.prefix.is_some() {
                batch.prefix = self.hit_prefix();
            }
            return Ok(());
        }
        let original = match origin {
            DamageOrigin::Shared { original, .. } => Some(self.damage_life(original)),
            _ => None,
        };
        let attack = self.attack_snapshot();
        let registration = batch
            .prefix
            .as_ref()
            .filter(|prefix| {
                matches!(origin, DamageOrigin::Direct(Some(_)))
                    && attack.is_some_and(|a| a.hit_index > prefix.hit_index)
            })
            .map(|prefix| self.hit_registration(prefix, victim));
        batch.hits.push(PlannedHit {
            life: self.damage_life(victim),
            original,
            registration,
            actor,
            victim,
            hit,
            origin,
            scope: self.target_context,
            damage: self.damage_context,
            attack,
        });
        Ok(())
    }

    fn hit_registration(&self, prefix: &HitPrefix, victim: UnitId) -> HitRegistration {
        // 同名标记可能由多个目标共同贡献。后续回调可以移除它，也可以重新施加。
        let marks = if self.attack.hit_modifiers.len() > prefix.hit_modifiers
            || self.attack.group_marks.len() > prefix.group_marks
        {
            self.units[victim.index()]
                .modifiers
                .instances
                .iter()
                .map(|m| (m.state.source, m.state.id))
                .collect()
        } else {
            Vec::new()
        };
        HitRegistration {
            marks,
            // 登记到入队之间只计算本击和各份额。按事件序号撤销，保留嵌套攻击命中同一目标的记录。
            #[cfg(feature = "diagnostics")]
            target_event: if self.interval_trace
                && !self.trace_truncated
                && self.attack.targets.len() > prefix.targets
                && self.attack.targets.last() == Some(&victim)
            {
                self.events
                    .iter()
                    .rfind(|e| e.kind == "hit_target")
                    .filter(|e| e.target == Some(self.public_ids.source(victim)))
                    .map(|e| e.index)
            } else {
                None
            },
        }
    }

    /// 后续目标的回调可能使前一击失效。下一次预览和整段扣血前均可复查待结算名单。
    pub(in crate::engine) fn recheck_damage_batch(&mut self, batch: &mut DamageBatch) {
        let mut cancelled = false;
        batch.hits.retain(|plan| {
            let current = plan.is_current(self);
            if !current && plan.registration.is_some() {
                cancelled = true;
                #[cfg(feature = "diagnostics")]
                if let Some(index) = plan.registration.as_ref().and_then(|r| r.target_event) {
                    batch.cancelled_events.push(index);
                }
            }
            current
        });
        if let Some(prefix) = batch.prefix.as_ref().filter(|_| cancelled) {
            self.reconcile_batch_hits(prefix, &mut batch.hits);
        }
    }

    pub(in crate::engine) fn finish_damage_batch(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        mut batch: DamageBatch,
    ) -> Result<(), String> {
        // 整段扣血前统一复查，避免本段前一份伤害影响同段其他已确定的份额。
        self.recheck_damage_batch(&mut batch);
        #[cfg(feature = "diagnostics")]
        if !batch.cancelled_events.is_empty() {
            // 区间事件在下一决策点才对外可见。整批复查结束后一次性移除并重排序号。
            let mut next = 0;
            self.events.retain_mut(|event| {
                if batch.cancelled_events.contains(&event.index) {
                    return false;
                }
                event.index = next;
                next += 1;
                true
            });
        }
        if batch.hits.is_empty() {
            return Ok(());
        }
        let scope = self.target_context;
        let damage = self.damage_context;
        let result = self.apply_planned_hits(action, batch.hits);
        self.target_context = scope;
        self.damage_context = damage;
        result
    }

    /// 撤销已取消的直接命中，保留前段和嵌套结算的累计伤害。每组分摊沿用原命中的序号。
    fn reconcile_batch_hits(&mut self, prefix: &HitPrefix, hits: &mut [PlannedHit]) {
        let Some(mut snapshot) = self.attack.snapshot else {
            return;
        };
        let received = |id| {
            hits.iter()
                .any(|hit| hit.registration.is_some() && hit.victim == id)
        };
        if let Some(group) = &mut self.attack.segment_targets {
            retain_appended(group, prefix.group_targets, |&(id, _)| received(id));
        }
        let marks = || {
            hits.iter()
                .filter_map(|hit| hit.registration.as_ref())
                .flat_map(|r| &r.marks)
        };
        retain_appended(&mut self.attack.hit_modifiers, prefix.hit_modifiers, |id| {
            marks().any(|(_, key)| key == id)
        });
        retain_appended(
            &mut self.attack.group_marks,
            prefix.group_marks,
            |&(source, id, _)| marks().any(|&mark| mark == (source, id)),
        );
        if !self.attack.original_target.is_some_and(received) {
            self.attack.original_hit = prefix.original_hit;
        }
        if !self.attack.group_primary_hit.is_some_and(received) {
            self.attack.group_primary_hit = prefix.group_primary_hit;
        }
        if hits.is_empty() {
            self.attack.insert_hit = prefix.insert_hit;
        }
        // 分摊份额在原命中之前入队。两者共用命中序号和原目标，承接者不增加计数。
        snapshot.hit_index = prefix.hit_index;
        snapshot.target_count = prefix.targets;
        self.attack.targets.truncate(prefix.targets);
        for plan in hits {
            let original = match plan.origin {
                DamageOrigin::Shared { original, .. } => original,
                _ => plan.victim,
            };
            self.attack.insert_target(original);
            snapshot.target_count = self.attack.targets.len();
            if let Some(report) = &mut plan.attack {
                report.hit_index = snapshot.hit_index + 1;
                report.target_count = snapshot.target_count;
            }
            if plan.registration.is_some() {
                snapshot.hit_index += 1;
            }
        }
        self.attack.snapshot = Some(snapshot);
    }

    /// 同段份额在扣血前确定。攻击分摊按规则复查承接者，普通对敌分摊跳过归零者。
    /// 直接命中与己方承伤沿用整段名单，下一段按新的存活名单重新计算比例。
    fn apply_planned_hits(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        hits: Vec<PlannedHit>,
    ) -> Result<(), String> {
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
            self.target_context = plan.scope;
            self.damage_context = plan.damage;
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

        self.damage_context = Default::default();
        for hit in &applied {
            self.target_context = hit.scope;
            self.notify_loss(hit.victim, hit.context, action, &hit.broken, hit.zero)?;
        }
        // 同段已扣至零的目标仍可收到后续直接命中的 Hit，但只判一次濒死。
        let lethal = || applied.iter().filter(|hit| hit.zero);
        for hit in lethal() {
            self.target_context = hit.scope;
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
            self.target_context = hit.scope;
            self.guard_loss(hit.victim, action)?;
        }
        self.finish_guard_window();
        for hit in lethal() {
            self.target_context = hit.scope;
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
