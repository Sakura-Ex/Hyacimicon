//! 分摊段先固定份额，再扣盾扣血，最后统一分派事件和处理退场。
use super::{DamageOrigin, *};
use crate::engine::resolution_batch::ResolutionBatch;
use crate::model::UnitId;

pub(super) struct PlannedHit {
    actor: UnitId,
    hit: DamageResult,
    origin: DamageOrigin,
    life: DamageLife,
    scope: state::TargetContext,
    damage: state::DamageContext,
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

/// 分摊沿用原命中的计数。每份伤害累计仍取各自扣血时的值。
fn confirm_share_counts(shares: &mut [AppliedHit], confirmed: state::AttackSnapshot) {
    for share in shares {
        if let EventResult::Damage(DamageReport {
            attack: Some(counts),
            ..
        }) = &mut share.context.change
        {
            counts.hit_index = confirmed.hit_index;
            counts.target_count = confirmed.target_count;
        }
    }
}

/// 有分摊时先预览本段原命中。首个分摊前即时完成的命中属于已提交部分。
#[derive(Default)]
pub(in crate::engine) struct DamageBatch {
    shared: bool,
    hits: ResolutionBatch<PlannedHit>,
    prefix: Option<HitPrefix>,
}

/// 预览只追加序号和名单。已结算伤害、主目标、状态标记与回放均在确认命中时写入。
struct HitPrefix {
    hit_index: Option<u32>,
    targets: usize,
    pending_start: usize,
}

impl HitPrefix {
    fn capture(attack: &state::AttackFrame) -> Self {
        Self {
            hit_index: attack.snapshot.map(|snapshot| snapshot.hit_index),
            targets: attack.targets.len(),
            pending_start: attack.pending_hits.len(),
        }
    }

    fn restore(&self, attack: &mut state::AttackFrame) {
        attack.targets.truncate(self.targets);
        if let (Some(snapshot), Some(index)) = (&mut attack.snapshot, self.hit_index) {
            snapshot.hit_index = index;
            snapshot.target_count = self.targets;
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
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
            scope: self.target_context,
            damage: self.damage_context,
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
        plan: PlannedHit,
    ) -> Result<(), String> {
        let victim = plan.life.victim;
        // 受击前回调也可能刚刚安装分摊。
        batch.shared |= matches!(plan.origin, DamageOrigin::Shared { .. });
        if !batch.shared {
            self.resolve_hit(plan.actor, victim, action, plan.origin, plan.hit)?;
            return Ok(());
        }
        if let Some(actor) = plan.origin.attack_actor() {
            batch
                .prefix
                .get_or_insert_with(|| HitPrefix::capture(&self.attack));
            self.reserve_hit(actor, plan.life);
            self.attack.record_hit_counts(victim);
        }
        batch.hits.record(plan);
        Ok(())
    }

    /// 后续目标的回调可能使先前命中失效。只有原命中贡献预览，分摊者独自失效时保留原序号。
    pub(in crate::engine) fn recheck_damage_batch(&mut self, batch: &mut DamageBatch) {
        let survivors = batch.hits.recheck(
            |plan| plan.is_current(self),
            |plan| plan.origin.attack_actor().is_some(),
        );
        if let (Some(prefix), Some(hits)) = (&batch.prefix, survivors) {
            // 只撤销失效生命自己的预留。幸存者在其他目标的回调中可能已承受附伤。
            let mut index = 0;
            self.attack.pending_hits.retain(|&(life, _)| {
                index += 1;
                index <= prefix.pending_start
                    || hits
                        .iter()
                        .any(|plan| plan.life == life && plan.origin.attack_actor().is_some())
            });
            prefix.restore(&mut self.attack);
            for plan in hits {
                if plan.origin.attack_actor().is_some() {
                    self.attack.record_hit_counts(plan.life.victim);
                }
            }
        }
    }

    /// 同段扣血前统一复查并撤掉预览。付款和代偿回调可继续向当前攻击提交命中。
    pub(in crate::engine) fn finish_damage_batch(
        &mut self,
        action: EffectOrigin<'_>,
        mut batch: DamageBatch,
    ) -> Result<(), String> {
        self.recheck_damage_batch(&mut batch);
        let pending_start = if let Some(prefix) = batch.prefix {
            prefix.restore(&mut self.attack);
            prefix.pending_start
        } else {
            self.attack.pending_hits.len()
        };
        batch.hits.commit(self, |state, hits| {
            state.with_hit_boundary(pending_start, |s| s.apply_planned_hits(action, hits))
        })
    }

    /// 同段份额在扣血前确定。攻击分摊按规则复查承接者，普通对敌分摊跳过归零者。
    /// 直接命中与己方承伤沿用整段名单，下一段按新的存活名单重新计算比例。
    fn apply_planned_hits(
        &mut self,
        action: EffectOrigin<'_>,
        hits: std::vec::IntoIter<PlannedHit>,
    ) -> Result<(), String> {
        let mut settlement = DamageSettlement::default();
        let mut applied: Vec<AppliedHit> = Vec::with_capacity(hits.len());
        let mut first_share = 0;
        for mut plan in hits {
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
            let hit = self.apply_hit(
                plan.actor.into(),
                plan.life,
                action,
                &mut plan.hit,
                &plan.origin,
                &mut settlement,
            )?;
            // 付款中还可能另有命中。原命中取消时，已扣的份额保留付款结束时的计数。
            if plan.origin.attack_actor().is_some() && first_share < applied.len() {
                let snapshot = hit
                    .as_ref()
                    .and_then(|h| h.context.attack_snapshot())
                    .or_else(|| self.attack_snapshot());
                if let Some(confirmed) = snapshot {
                    confirm_share_counts(&mut applied[first_share..], confirmed);
                }
            }
            if let Some(hit) = hit {
                applied.push(hit);
            }
            if !matches!(plan.origin, DamageOrigin::Shared { .. }) {
                first_share = applied.len();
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
        let credit = state.prepare_hit_credit(ACTOR, victim, Target::AbilityTarget);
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
    fn confirmed_targets_keep_the_reserved_prefix_when_shares_fill_the_trace() {
        let scene = scene();
        let mut state = attack(&scene);
        let (first, guard, last) = (UnitId(1), UnitId(2), UnitId(3));
        share(&mut state, guard);
        // 只剩两个位置。护卫先扣血，第一份分摊就能写满区间。
        let start = TRACE_LIMIT - 2;
        for _ in state.events.len()..start {
            trace!(state, "turn", ACTOR, None);
        }
        let mut batch = state.damage_batch(&[first, guard, last]);
        for target in [first, guard, last] {
            stage(&mut state, &mut batch, target, 10.);
        }
        assert_eq!(state.events.len(), start);
        assert!(!state.trace_truncated);
        state.finish_damage_batch("basic".into(), batch).unwrap();

        assert!(state.trace_truncated);
        assert_eq!(state.events.len(), TRACE_LIMIT);
        let tail: Vec<_> = state.events[start..]
            .iter()
            .map(|e| (e.kind.as_str(), e.target.clone(), e.index as usize))
            .collect();
        assert_eq!(
            tail,
            [
                ("hit_target", Some(first.into()), start),
                ("hit_target", Some(guard.into()), start + 1),
            ]
        );
        assert_eq!(state.attack.targets, [first, guard, last]);
    }

    #[test]
    fn a_guards_group_total_includes_shares_before_and_after_its_own_hit() {
        let scene = scene();
        let mut state = attack(&scene);
        let (first, guard, last) = (UnitId(1), UnitId(2), UnitId(3));
        share(&mut state, guard);
        let mut batch = state.damage_batch(&[first, guard, last]);
        stage(&mut state, &mut batch, first, 20.);
        stage(&mut state, &mut batch, guard, 5.);
        stage(&mut state, &mut batch, last, 8.);
        state.finish_damage_batch("basic".into(), batch).unwrap();

        // 护卫依次承受 10、5、4 点。受击名单仍按原命中的顺序排列。
        assert_eq!(state.units[guard].hp, 131.);
        assert_eq!(state.attack.snapshot.unwrap().hit_index, 3);
        assert_eq!(state.attack.targets, [first, guard, last]);
        assert_eq!(
            state.attack.segment_targets.as_deref(),
            Some(&[(first, 10.), (guard, 19.), (last, 4.)][..])
        );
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
        // 预览仍包含第一人和第三人。第一人已承伤，第三人只等待直接命中。
        assert_eq!(
            state.attack.segment_targets.as_deref(),
            Some(&[(first, 2.)][..])
        );
        assert_eq!(state.attack.pending_hits.len(), 1);
        assert!(state.attack.pending_hits[0].0 == state.damage_life(third));
        assert_eq!(state.attack.pending_hits[0].1, 0.);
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
        assert!(state.attack.pending_hits.is_empty());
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
            let credit = state.prepare_hit_credit(ACTOR, ACTOR, Target::AbilityTarget);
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
