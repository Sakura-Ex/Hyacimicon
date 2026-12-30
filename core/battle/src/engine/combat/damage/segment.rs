//! 分摊段先固定份额，再扣盾扣血，最后统一分派事件和处理退场。
use super::{DamageOrigin, *};
use crate::engine::resolution_batch::{BatchEntries, ResolutionBatch};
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
    primary: bool,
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

/// 有分摊时逐击暂存，首次启用分摊前已经立即结算的命中计入前缀。
#[derive(Default)]
pub(in crate::engine) struct DamageBatch {
    shared: bool,
    hits: ResolutionBatch<PlannedHit>,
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
        if rules.damage_shares.is_empty()
            && rules.team_damage_shares.is_empty()
            && rules.front_lethal_guards.is_empty()
        {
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
        if matches!(
            plan.origin,
            DamageOrigin::Attack(_) | DamageOrigin::Additional { .. }
        ) {
            hit.event_source = Some(self.attack_source(source));
        }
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
            return self.resolve_immediate_hit(
                batch,
                plan.actor.into(),
                victim,
                action,
                plan.origin,
                plan.hit,
            );
        }
        plan.registration = self.registration(batch, &plan.origin, victim);
        batch.hits.record(plan);
        Ok(())
    }

    /// 直接真伤也有命中预览，但沿用自己的来源和逐人结算顺序。
    pub(in crate::engine) fn resolve_immediate_hit(
        &mut self,
        batch: &mut DamageBatch,
        actor: Source,
        victim: UnitId,
        action: EffectOrigin<'_>,
        origin: DamageOrigin,
        hit: DamageResult,
    ) -> Result<(), String> {
        let registration = self.registration(batch, &origin, victim);
        if self
            .resolve_hit(actor, victim, action, origin, hit)?
            .is_none()
        {
            self.cancel_registration(batch, registration, &mut []);
        }
        // 后续回调才开始分摊时，此前已完成的命中属于不可撤销的前缀。
        if batch.prefix.is_some() {
            batch.prefix = self.hit_prefix();
        }
        Ok(())
    }

    fn registration(
        &self,
        batch: &DamageBatch,
        origin: &DamageOrigin,
        victim: UnitId,
    ) -> Option<HitRegistration> {
        let prefix = batch.prefix.as_ref()?;
        let DamageOrigin::Attack(credit) = origin else {
            return None;
        };
        if self.attack_snapshot()?.hit_index <= prefix.hit_index {
            return None;
        }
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
        Some(HitRegistration {
            primary: credit.primary,
            modifiers,
            // 重复命中同一人时，只撤销由本次登记写入的事件。
            #[cfg(feature = "diagnostics")]
            target_event: credit.target_event,
        })
    }

    /// 仅撤销尚未扣血的原命中。分摊和独立伤害没有自己的命中序号。
    fn cancel_registration(
        &mut self,
        batch: &mut DamageBatch,
        registration: Option<HitRegistration>,
        hits: &mut [PlannedHit],
    ) {
        let (Some(prefix), Some(_registration)) = (&batch.prefix, registration) else {
            return;
        };
        #[cfg(feature = "diagnostics")]
        if let Some(index) = _registration.target_event {
            batch.cancelled_events.push(index);
        }
        self.reconcile_batch_hits(prefix, hits);
    }

    /// 后续目标的回调可能使前一击失效。下一次预览和整段扣血前均可复查待结算名单。
    pub(in crate::engine) fn recheck_damage_batch(&mut self, batch: &mut DamageBatch) {
        let survivors = batch.hits.recheck(
            |plan| plan.is_current(self),
            |plan| {
                // 仅原命中登记了预览。单独失效的分摊份额不影响原命中的序号。
                let Some(_registration) = &plan.registration else {
                    return false;
                };
                #[cfg(feature = "diagnostics")]
                if let Some(index) = _registration.target_event {
                    batch.cancelled_events.push(index);
                }
                true
            },
        );
        if let (Some(prefix), Some(hits)) = (&batch.prefix, survivors) {
            self.reconcile_batch_hits(prefix, hits);
        }
    }

    /// 复查后先扣完整段伤害，再通知损血和处理退场。失败时停止本批，保留已扣的伤害。
    pub(in crate::engine) fn finish_damage_batch(
        &mut self,
        action: EffectOrigin<'_>,
        mut batch: DamageBatch,
    ) -> Result<(), String> {
        // 整段扣血前统一复查，避免本段前一份伤害影响同段其他已确定的份额。
        self.recheck_damage_batch(&mut batch);
        let hits = std::mem::take(&mut batch.hits);
        let result = hits.commit(self, |state, mut hits| {
            state.with_hit_boundary(|s| {
                s.apply_planned_hits(action, &mut batch, hits.as_mut_slice())
            })
        });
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
        self.attack.original_hit = prefix.original_hit;
        self.attack.group_primary_hit = prefix.group_primary_hit;
        // 分摊份额在原命中之前入队。两者共用命中序号和原目标，承接者不增加计数。
        snapshot.hit_index = prefix.hit_index;
        snapshot.target_count = prefix.targets;
        self.attack.targets.truncate(prefix.targets);
        for plan in hits {
            // 已扣的分摊保留自己的事件快照，只有生效的原命中能加入收尾名单。
            let target_count = match (&plan.origin, &plan.registration) {
                (DamageOrigin::Shared { original, .. }, _) => {
                    self.attack.targets.len()
                        + usize::from(!self.attack.targets.contains(&original.victim))
                }
                (_, Some(registration)) => {
                    let victim = plan.life.victim;
                    if registration.primary {
                        self.attack.group_primary_hit = Some(victim);
                        self.attack.original_hit |= self.attack.original_target == Some(victim);
                    }
                    self.attack.targets.record_once(victim);
                    self.attack.targets.len()
                }
                _ => continue,
            };
            if let Some(report) = &mut plan.attack {
                report.hit_index = snapshot.hit_index + 1;
                report.target_count = target_count;
            }
            if plan.registration.is_some() {
                snapshot.hit_index += 1;
                snapshot.target_count = target_count;
            }
        }
        self.attack.snapshot = Some(snapshot);
    }

    /// 同段份额在扣血前确定。攻击分摊按规则复查承接者，普通对敌分摊跳过归零者。
    /// 直接命中与己方承伤沿用整段名单，下一段按新的存活名单重新计算比例。
    fn apply_planned_hits(
        &mut self,
        action: EffectOrigin<'_>,
        batch: &mut DamageBatch,
        hits: &mut [PlannedHit],
    ) -> Result<(), String> {
        let mut applied = Vec::with_capacity(hits.len());
        for index in 0..hits.len() {
            let plan = &mut hits[index];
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
            if let Some(hit) = self.apply_hit(
                plan.actor.into(),
                plan.life,
                action,
                &mut plan.hit,
                &plan.origin,
                plan.attack,
            )? {
                applied.push(hit);
            } else {
                let registration = hits[index].registration.take();
                self.cancel_registration(batch, registration, hits);
            }
        }

        self.damage_context = Default::default();
        for hit in &mut applied {
            // 付款回调可能改变先前已承伤者的生命。已扣的费用和命中记录仍然有效。
            if !hit.life.in_segment(self) {
                hit.zero = false;
                continue;
            }
            self.target_context = hit.scope;
            self.notify_loss(hit.pool, hit.context, action, &hit.broken, hit.zero)?;
            // 损血通知保留受击部位，后续救援和退场统一指向生命池主体。
            hit.context.target = Some(hit.pool);
            if hit.zero && (!hit.life.same_life(self) || self.defer_death(hit.pool, hit.context)) {
                hit.zero = false;
            }
        }
        // 同段已扣至零的目标仍可收到后续直接命中的 Hit，但只判一次濒死。
        let lethal = applied
            .iter()
            .filter(|hit| hit.zero)
            .map(|hit| (hit.pool, hit.context, hit.scope));
        self.settle_deaths(action, lethal)
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;
    use crate::{
        expression::Expression,
        modifiers::{ModifierDefinition, StackMode},
    };

    const ACTOR: UnitId = UnitId(0);

    fn scene() -> Scenario {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        for id in [UnitId(2), UnitId(3)] {
            let mut enemy = scene.waves[0][0].clone();
            enemy.id = id;
            scene.waves[0].push(enemy);
        }
        scene.mechanics.modifier_definitions.insert(
            "share".into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 1,
                lifetime: None,
                properties: Vec::new(),
            },
        );
        scene.mechanics.damage_shares.insert("share".into(), 0.5);
        scene
    }

    fn attack(scene: &Scenario) -> State<'_, StandardDamage> {
        let mut state = State::new(State::prepare(scene, StandardDamage).unwrap(), 1, true);
        state.interval_trace = true;
        state.attack.owner = Some(ACTOR);
        state.attack.snapshot = Some(state::AttackSnapshot::default());
        state.attack.segment_targets = Some(Vec::new());
        state
    }

    fn share(state: &mut State<'_, StandardDamage>, guard: UnitId) {
        state
            .add_modifier(
                guard,
                "guard".into(),
                state.modifier_index.required("share").unwrap(),
                &Expression::Constant { value: 1. },
                Target::AllAllies,
            )
            .unwrap();
    }

    fn stage(
        state: &mut State<'_, StandardDamage>,
        batch: &mut DamageBatch,
        victim: UnitId,
        amount: f64,
    ) {
        let credit = state.record_attack_recipient(ACTOR, victim, Target::AbilityTarget);
        let hit = DamageResult {
            amount,
            nonlethal: true,
            ..Default::default()
        };
        let plan = state.plan_hit(ACTOR, victim, hit, DamageOrigin::Attack(credit));
        state
            .split_hit(batch, "basic".into(), plan, |_, _, hit| Ok(hit.amount))
            .unwrap();
    }

    #[test]
    fn repeated_rechecks_preserve_the_prefix_and_reopen_a_cancelled_target() {
        let scene = scene();
        let mut state = attack(&scene);
        let (first, second, third) = (UnitId(1), UnitId(2), UnitId(3));
        state.attack.original_target = Some(first);
        let mut batch = state.damage_batch(&[first, second, third]);
        stage(&mut state, &mut batch, first, 2.);
        // 首击已立即扣血。第二击开始分摊，此后撤销只能影响尚未扣血的部分。
        share(&mut state, first);
        for (target, amount) in [
            (second, 3.),
            (first, 5.),
            (third, 7.),
            (second, 11.),
            (first, 13.),
        ] {
            stage(&mut state, &mut batch, target, amount);
        }
        state.units[second].phase += 1;
        state.recheck_damage_batch(&mut batch);
        assert_eq!(state.attack.targets, [first, third]);
        assert_eq!(state.attack.snapshot.unwrap().hit_index, 4);
        assert_eq!(
            state.attack.segment_targets.as_deref(),
            Some(&[(first, 2.), (third, 0.)][..])
        );
        // 换阶段后可再次命中。最后一次复查还要撤销第三人的命中和事件。
        stage(&mut state, &mut batch, second, 17.);
        state.units[third].phase += 1;
        state.finish_damage_batch("basic".into(), batch).unwrap();
        let snapshot = state.attack.snapshot.unwrap();
        assert_eq!(
            (
                snapshot.hit_index,
                snapshot.target_count,
                snapshot.damage_total
            ),
            (4, 2, 37.)
        );
        assert_eq!(state.attack.targets, [first, second]);
        assert_eq!(
            state.attack.segment_targets.as_deref(),
            Some(&[(first, 28.5), (second, 8.5)][..])
        );
        assert_eq!(state.attack.group_primary_hit, Some(second));
        assert!(state.attack.original_hit);
        let targets: Vec<_> = state
            .events
            .iter()
            .filter(|e| e.kind == "hit_target")
            .map(|e| e.target.clone())
            .collect();
        assert_eq!(
            targets,
            [Some(EventId::Unit(first)), Some(EventId::Unit(second))]
        );
        let damage: Vec<_> = state
            .events
            .iter()
            .filter(|e| e.kind == "damage")
            .map(|e| (e.target.clone(), e.amount))
            .collect();
        assert_eq!(
            damage,
            [
                (Some(EventId::Unit(first)), Some(2.)),
                (Some(EventId::Unit(first)), Some(5.)),
                (Some(EventId::Unit(first)), Some(13.)),
                (Some(EventId::Unit(first)), Some(8.5)),
                (Some(EventId::Unit(second)), Some(8.5)),
            ]
        );
        assert!(state
            .events
            .iter()
            .map(|e| e.index)
            .eq(0..u32::try_from(state.events.len()).unwrap()));
    }

    #[test]
    fn a_new_life_cancels_the_guard_share_or_the_whole_hit() {
        let scene = scene();
        let (guard, victim) = (UnitId(1), UnitId(2));
        for (changed, hits, damage) in [(guard, 1, 9.), (victim, 0, 0.)] {
            let mut state = attack(&scene);
            share(&mut state, guard);
            state.attack.original_target = Some(victim);
            let mut batch = state.damage_batch(&[victim]);
            stage(&mut state, &mut batch, victim, 18.);
            state.units[changed].phase += 1;
            state.finish_damage_batch("basic".into(), batch).unwrap();

            // 护卫失效时原命中仍按已分配的份额扣血。原目标失效时整批为空。
            assert_eq!(state.units[guard].hp, 150.);
            assert_eq!(state.units[victim].hp, 150. - damage);
            let snapshot = state.attack.snapshot.unwrap();
            assert_eq!(snapshot.hit_index, hits);
            assert_eq!(snapshot.damage_total, damage);
            assert_eq!(state.attack.original_hit, changed == guard);
            assert_eq!(
                state
                    .events
                    .iter()
                    .filter(|event| event.kind == "hit_target")
                    .count(),
                usize::from(changed == guard)
            );
        }
    }

    #[test]
    fn a_late_cancellation_keeps_the_last_confirmed_primary_and_its_target_event() {
        let mut scene = scene();
        scene.allies[0].revival = Some(crate::model::Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        scene.mechanics.ally_positions = vec![crate::model::BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        }];
        scene
            .mechanics
            .dynamic_values
            .insert(ACTOR, [("used".into(), 0.), ("meter".into(), 1.)].into());
        scene.mechanics.front_lethal_guards.insert(
            ACTOR,
            crate::model::FrontLethalGuard {
                resource: "meter".into(),
                used: "used".into(),
                cost: 1.,
                after_payment: vec![Effect::ForceDefeatSelf],
            },
        );
        let first = UnitId(1);
        for repeated in [true, false] {
            let mut state = attack(&scene);
            state.attack.original_target = Some(ACTOR);
            share(&mut state, UnitId(2));
            let mut batch = state.damage_batch(&[first, ACTOR]);
            stage(&mut state, &mut batch, first, 2.);
            if repeated {
                stage(&mut state, &mut batch, ACTOR, 1.);
            }
            // 最后一击变更主目标，付款时复活。此前同一批的命中已经结算。
            let credit = state.record_attack_recipient(ACTOR, ACTOR, Target::AbilityTarget);
            let plan = state.plan_hit(ACTOR, ACTOR, 100.0.into(), DamageOrigin::Attack(credit));
            state
                .split_hit(&mut batch, "basic".into(), plan, |_, _, hit| Ok(hit.amount))
                .unwrap();
            state.finish_damage_batch("basic".into(), batch).unwrap();

            assert_eq!(state.units[ACTOR].hp, 50.);
            assert_eq!(state.attack.original_hit, repeated);
            assert_eq!(
                state.attack.group_primary_hit,
                Some(if repeated { ACTOR } else { first })
            );
            let targets: Vec<_> = state
                .events
                .iter()
                .filter(|e| e.kind == "hit_target")
                .map(|e| e.target.clone())
                .collect();
            let expected: Vec<_> = state
                .attack
                .targets
                .iter()
                .map(|&id| Some(EventId::Unit(id)))
                .collect();
            assert_eq!(targets, expected);
        }
    }

    #[test]
    fn failed_application_stops_the_batch_and_restores_the_outer_hit() {
        let scene = scene();
        let mut state = attack(&scene);
        let victim = UnitId(1);
        share(&mut state, victim);
        let mut batch = state.damage_batch(&[victim]);
        // 两个有限的单击数值相加溢出。第三击应留在未执行的队尾。
        state.target_context.target = Some(victim);
        for amount in [f64::MAX, f64::MAX, 1.] {
            stage(&mut state, &mut batch, victim, amount);
        }
        state.target_context.target = Some(ACTOR);
        state.damage_context = state::DamageContext::new(Some(Element::Ice), AttackType::Insert);
        let error = state
            .finish_damage_batch("basic".into(), batch)
            .unwrap_err();
        assert_eq!(error, "nonfinite target attack damage");
        assert_eq!(state.units[victim].hp, 1.);
        assert_eq!(
            state.events.iter().filter(|e| e.kind == "damage").count(),
            2
        );
        assert_eq!(state.target_context.target, Some(ACTOR));
        assert_eq!(state.damage_context.element, Some(Element::Ice));
        assert_eq!(state.damage_context.attack_type, Some(AttackType::Insert));
        assert!(state.hit_tasks.is_empty());
    }
}
