//! 分摊段先固定份额，再扣盾扣血，最后统一分派事件和处理退场。
use super::{DamageOrigin, *};
use crate::model::UnitId;

pub(super) struct PlannedHit {
    actor: UnitId,
    hit: DamageResult,
    origin: DamageOrigin,
    life: DamageLife,
    registration: Option<HitRegistration>,
    scope: state::TargetContext,
    damage: state::DamageContext,
    attack: Option<state::AttackSnapshot>,
}

/// 分摊前登记受击者和命中过的状态。分组标记随原命中的 HitCredit 确认。
struct HitRegistration {
    modifiers: Vec<ModifierId>,
    #[cfg(feature = "diagnostics")]
    target_event: Option<u32>,
}

impl PlannedHit {
    /// 分摊同时依赖原命中和承接者。护卫是否可在零血窗口承伤由分摊规则决定。
    fn is_current<F: DamageFormula>(&self, state: &State<'_, F>) -> bool {
        if let DamageOrigin::Shared {
            original,
            recipient,
            ..
        } = self.origin
        {
            original.is_current(state)
                && self.life == state.damage_life(self.life.victim)
                && state.units[self.life.victim].can_receive_share(recipient)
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
    original_hit: bool,
    group_primary_hit: Option<UnitId>,
    hit_modifiers: usize,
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
            original_hit: self.attack.original_hit,
            group_primary_hit: self.attack.group_primary_hit,
            hit_modifiers: self.attack.hit_modifiers.len(),
        })
    }

    /// 连分摊者本人也可能排在首位，选定整段名单时就检查所有目标。
    pub(in crate::engine) fn damage_batch(&self, victims: &[UnitId]) -> DamageBatch {
        let rules = self.rules();
        if rules.damage_shares.is_empty() && rules.team_damage_shares.is_empty() {
            return DamageBatch::default();
        }
        let shared = victims.iter().any(|&i| {
            self.units[i].modifiers.instances.iter().any(|m| {
                self.units[m.state.source].alive()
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

    /// 同一命中的分摊份额和原伤害沿用相同的攻击与目标上下文。
    pub(super) fn plan_hit(
        &self,
        actor: UnitId,
        victim: UnitId,
        hit: DamageResult,
        origin: DamageOrigin,
    ) -> PlannedHit {
        PlannedHit {
            actor,
            hit,
            origin,
            life: self.damage_life(victim),
            registration: None,
            scope: self.target_context,
            damage: self.damage_context,
            attack: self.attack_snapshot(),
        }
    }
    /// 分摊先登记，原命中最后登记。所有承接者共用原命中的类别和暴击结果。
    pub(super) fn split_hit(
        &mut self,
        batch: &mut DamageBatch,
        action: EffectOrigin<'_>,
        mut plan: PlannedHit,
        mut recalculate: impl FnMut(&mut Self, UnitId, &DamageResult) -> Result<f64, String>,
    ) -> Result<(), String> {
        let source = plan.actor;
        let victim = plan.life.victim;
        let additional = matches!(plan.origin, DamageOrigin::Additional { .. });
        let hit = &mut plan.hit;
        // 后续目标的回调可能改变攻击者的别名。分配第一份伤害前固定整次命中的分类。
        let kind = self.hit_attack_type(source);
        hit.attack_type = Some(self.classify_hit(source.into(), kind));
        if !self.attack_guards(source.into(), victim, additional)
            && !self.barrier_blocks(victim, HitKind::Attack(kind))?
        {
            let mut shares = self.damage_distribution(source, victim, additional);
            let mut remaining = 1.0_f64;
            for (target, ratio, _) in &mut shares {
                remaining -= *ratio;
                *ratio *= recalculate(self, *target, hit)?;
            }
            hit.amount *= remaining.max(0.);
            for (target, amount, recipient) in shares {
                if amount > 0. && self.units[target].can_receive_share(recipient) {
                    let share = PlannedHit {
                        life: self.damage_life(target),
                        hit: DamageResult { amount, ..*hit },
                        origin: DamageOrigin::Shared {
                            original: plan.life,
                            recipient,
                            from_additional: additional,
                        },
                        registration: None,
                        ..plan
                    };
                    self.stage_hit(batch, action, share)?;
                }
            }
        }
        self.stage_hit(batch, action, plan)
    }

    fn stage_hit(
        &mut self,
        batch: &mut DamageBatch,
        action: EffectOrigin<'_>,
        mut plan: PlannedHit,
    ) -> Result<(), String> {
        let victim = plan.life.victim;
        // 受击前回调也可能刚刚安装分摊。
        batch.shared |= matches!(plan.origin, DamageOrigin::Shared { .. });
        if !batch.shared {
            self.resolve_damage(plan.actor.into(), victim, action, plan.hit, plan.origin)?;
            // 后续回调才开始分摊时，此前立即结算的命中也属于已完成的前缀。
            if batch.prefix.is_some() {
                batch.prefix = self.hit_prefix();
            }
            return Ok(());
        }
        if matches!(plan.origin, DamageOrigin::Attack(_)) {
            plan.registration = batch
                .prefix
                .as_ref()
                .filter(|prefix| plan.attack.is_some_and(|a| a.hit_index > prefix.hit_index))
                .map(|prefix| self.hit_registration(prefix, victim));
        }
        batch.hits.push(plan);
        Ok(())
    }

    fn hit_registration(&self, prefix: &HitPrefix, victim: UnitId) -> HitRegistration {
        // 同名标记可能由多个目标共同贡献。后续回调可以移除它，也可以重新施加。
        let modifiers = if self.attack.hit_modifiers.len() > prefix.hit_modifiers {
            self.units[victim]
                .modifiers
                .instances
                .iter()
                .map(|m| m.state.id)
                .collect()
        } else {
            Vec::new()
        };
        HitRegistration {
            modifiers,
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
        action: EffectOrigin<'_>,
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
                .any(|hit| hit.registration.is_some() && hit.life.victim == id)
        };
        if let Some(group) = &mut self.attack.segment_targets {
            retain_appended(group, prefix.group_targets, |&(id, _)| received(id));
        }
        retain_appended(&mut self.attack.hit_modifiers, prefix.hit_modifiers, |id| {
            hits.iter()
                .filter_map(|hit| hit.registration.as_ref())
                .any(|r| r.modifiers.contains(id))
        });
        if !self.attack.original_target.is_some_and(received) {
            self.attack.original_hit = prefix.original_hit;
        }
        if !self.attack.group_primary_hit.is_some_and(received) {
            self.attack.group_primary_hit = prefix.group_primary_hit;
        }
        // 分摊份额在原命中之前入队。两者共用命中序号和原目标，承接者不增加计数。
        snapshot.hit_index = prefix.hit_index;
        snapshot.target_count = prefix.targets;
        self.attack.targets.truncate(prefix.targets);
        for plan in hits {
            let original = match plan.origin {
                DamageOrigin::Shared { original, .. } => original.victim,
                _ => plan.life.victim,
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
        action: EffectOrigin<'_>,
        hits: Vec<PlannedHit>,
    ) -> Result<(), String> {
        let mut applied = Vec::with_capacity(hits.len());
        for plan in hits {
            let victim = plan.life.victim;
            // 前一份伤害可能已将敌人扣至零，退场和转阶段都要等到整段扣血之后。
            if let DamageOrigin::Shared { recipient, .. } = plan.origin {
                let guard = &self.units[victim];
                // 普通分摊沿用原有的己方整段名单；显式攻击分摊在双方都按登记资格复查。
                let recheck = recipient.is_some() || (!guard.ally && self.units[plan.actor].ally);
                if recheck && !guard.can_receive_share(recipient) {
                    continue;
                }
            }
            self.target_context = plan.scope;
            self.damage_context = plan.damage;
            let (mut context, broken) =
                self.apply_hit(plan.actor.into(), victim, action, plan.hit, plan.origin)?;
            // 总伤害取实际扣血时的累计值，命中序号取选中该目标时的值。
            if let (Some(snapshot), EventResult::Damage(report)) =
                (plan.attack, &mut context.change)
            {
                if let Some(current) = &mut report.attack {
                    current.hit_index = snapshot.hit_index;
                    current.target_count = snapshot.target_count;
                }
            }
            let pool = self.hp_recipient(victim);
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
        for hit in &mut applied {
            self.target_context = hit.scope;
            self.notify_loss(hit.victim, hit.context, action, &hit.broken, hit.zero)?;
            // 损血通知保留受击部位，后续救援和退场统一指向生命池主体。
            hit.context.target = Some(hit.victim);
        }
        // 同段已扣至零的目标仍可收到后续直接命中的 Hit，但只判一次濒死。
        let lethal = || applied.iter().filter(|hit| hit.zero);
        for hit in lethal() {
            self.target_context = hit.scope;
            self.intercept_loss(hit.victim, hit.context, action)?;
        }
        for hit in lethal() {
            self.target_context = hit.scope;
            self.guard_loss(hit.victim, action)?;
        }
        self.finish_guard_window();
        for hit in lethal() {
            self.target_context = hit.scope;
            self.finish_loss(hit.victim, hit.context, action)?;
        }
        Ok(())
    }
}
