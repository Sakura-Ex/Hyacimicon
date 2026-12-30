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
    shares: Vec<Share>,
}

/// 每份只绑定自己的承接者。原命中失效时，其尚未结算的份额随原命中一起撤销。
struct Share {
    life: DamageLife,
    amount: f64,
    recipient: Option<AttackShareRecipient>,
}

/// 有分摊时，批次独占未结算的原命中。即时命中和付款重入不借用这份预览。
#[derive(Default)]
pub(in crate::engine) struct DamageBatch {
    shared: bool,
    hits: ResolutionBatch<PlannedHit>,
}

impl DamageBatch {
    pub(super) fn pending_hits(&self) -> impl Iterator<Item = &PendingHit> {
        self.hits.iter().filter_map(|plan| plan.origin.pending())
    }
}

impl AppliedHit {
    /// 份额的金额在本次扣血时确定。原命中完成付款后才取得这组份额的通知序号。
    fn share_notification(mut self, original: Option<state::AttackSnapshot>) -> Self {
        if let (
            Some(confirmed),
            EventResult::Damage(DamageReport {
                attack: Some(share),
                ..
            }),
        ) = (original, &mut self.context.change)
        {
            share.hit_index = confirmed.hit_index;
            share.target_count = confirmed.target_count;
        }
        self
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
            life: origin.life(self, victim),
            origin,
            shares: Vec::new(),
            scope: self.target_context(),
            damage: self.damage_context,
        }
    }
    /// 份额与原命中一起入队。承接者沿用本击的类别、暴击结果和选人上下文。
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
                    plan.shares.push(Share {
                        life: self.damage_life(target),
                        amount,
                        recipient,
                    });
                }
            }
        }
        // 回调也可能刚刚安装分摊。进入批次前已经即时结算的命中保留原顺序。
        batch.shared |= !plan.shares.is_empty();
        if batch.shared {
            batch.hits.record(plan);
        } else {
            self.resolve_hit(plan.actor, victim, action, plan.origin, plan.hit)?;
        }
        Ok(())
    }

    /// 撤销只丢弃失效的工作。后续事件从剩余原命中投影，正式计数和已结算金额保持不变。
    pub(in crate::engine) fn recheck_damage_batch(&self, batch: &mut DamageBatch) {
        batch.hits.recheck(
            |plan| {
                plan.shares.retain(|share| {
                    share.life.same_life(self)
                        && self.units[share.life.victim].can_receive_share(share.recipient)
                });
                plan.life.is_current(self)
                    && plan
                        .origin
                        .pending()
                        .is_none_or(|p| p.belongs_to(&self.attack))
            },
            |_| false,
        );
    }

    pub(in crate::engine) fn finish_damage_batch(
        &mut self,
        action: EffectOrigin<'_>,
        mut batch: DamageBatch,
    ) -> Result<(), String> {
        self.recheck_damage_batch(&mut batch);
        batch.hits.commit(self, |state, hits| {
            state.with_hit_boundary(|s| s.apply_planned_hits(action, hits))
        })
    }

    /// 预留覆盖原命中与其全部份额。前一目标或上一份的付款可能已经结束原组。
    /// 每次扣除份额前先让原命中接续当前组。撤销时保留先前已结算的份额及其通知。
    fn apply_plan(
        &mut self,
        action: EffectOrigin<'_>,
        mut plan: PlannedHit,
        settlement: &mut DamageSettlement,
        shares: &mut Vec<AppliedHit>,
    ) -> Result<Option<AppliedHit>, String> {
        self.damage_context = plan.damage;
        for share in plan.shares {
            if !plan.origin.recheck(self, plan.life, action)? {
                return Ok(None);
            }
            let guard = &self.units[share.life.victim];
            // 普通分摊沿用己方整段名单。显式攻击分摊在双方都按登记资格复查。
            let recheck = share.recipient.is_some() || (!guard.ally && self.units[plan.actor].ally);
            if recheck && !guard.can_receive_share(share.recipient) {
                continue;
            }
            let origin = DamageOrigin::Shared {
                original: plan.life,
                from_additional: matches!(plan.origin, DamageOrigin::Additional { .. }),
            };
            let mut hit = DamageResult {
                amount: share.amount,
                ..plan.hit
            };
            if let Some(share) = self.apply_hit(
                plan.actor.into(),
                share.life,
                action,
                &mut hit,
                origin,
                settlement,
            )? {
                shares.push(share);
            }
        }
        self.apply_hit(
            plan.actor.into(),
            plan.life,
            action,
            &mut plan.hit,
            plan.origin,
            settlement,
        )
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
        let mut shares = Vec::new();
        for plan in hits {
            self.with_target_context(plan.scope, |state| {
                let direct = plan.origin.pending().is_some();
                let original = state.apply_plan(action, plan, &mut settlement, &mut shares)?;
                // 付款期间若原命中撤销，已扣的份额仍保留付款结束时的正式计数。
                let counts = if direct {
                    original
                        .as_ref()
                        .and_then(|h| h.context.attack_snapshot())
                        .or_else(|| state.attack_snapshot())
                } else {
                    None
                };
                applied.extend(
                    shares
                        .drain(..)
                        .map(|share| share.share_notification(counts)),
                );
                applied.extend(original);
                Ok(())
            })?;
        }

        self.damage_context = Default::default();
        for hit in &mut applied {
            // 付款回调可能改变先前已承伤者的生命。已扣的费用和命中记录仍然有效。
            if !hit.life.in_segment(self) {
                hit.zero = false;
                continue;
            }
            self.with_target_context(hit.scope, |state| {
                state.notify_loss(hit.pool, hit.context, action, &hit.broken, hit.zero)?;
                // 损血通知保留受击部位，后续救援和退场统一指向生命池主体。
                hit.context.target = Some(hit.pool);
                if hit.zero
                    && (!hit.life.same_life(state) || state.defer_death(hit.pool, hit.context))
                {
                    hit.zero = false;
                }
                Ok(())
            })?;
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

    fn attack(scene: &Scenario, target: Option<UnitId>) -> State<'_, StandardDamage> {
        let mut state = State::new(State::prepare(scene, StandardDamage).unwrap(), 1, true);
        state.interval_trace = true;
        state.attack = Attacks::new(true);
        state.attack.begin_cast(ACTOR);
        state.attack.start(target);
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
        let pending = state
            .reserve_attack_hit(ACTOR, victim, "basic".into(), None, batch)
            .unwrap()
            .unwrap();
        let credit = state.prepare_hit_credit(pending, Target::AbilityTarget);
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
        let mut state = attack(&scene, None);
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
        assert_eq!(state.attack.targets(), [first, guard, last]);
    }

    #[test]
    fn a_guards_group_total_includes_shares_before_and_after_its_own_hit() {
        let scene = scene();
        let mut state = attack(&scene, None);
        let (first, guard, last) = (UnitId(1), UnitId(2), UnitId(3));
        share(&mut state, guard);
        let mut batch = state.damage_batch(&[first, guard, last]);
        stage(&mut state, &mut batch, first, 20.);
        stage(&mut state, &mut batch, guard, 5.);
        stage(&mut state, &mut batch, last, 8.);
        state.finish_damage_batch("basic".into(), batch).unwrap();

        // 护卫依次承受 10、5、4 点。受击名单仍按原命中的顺序排列。
        assert_eq!(state.units[guard].hp, 131.);
        assert_eq!(state.attack.snapshot().unwrap().hit_index, 3);
        assert_eq!(state.attack.targets(), [first, guard, last]);
        assert_eq!(
            state.attack.group_totals(),
            [(first, 10.), (guard, 19.), (last, 4.)]
        );
    }

    #[test]
    fn repeated_rechecks_preserve_the_prefix_and_reopen_a_cancelled_target() {
        let scene = scene();
        let (first, second, third) = (UnitId(1), UnitId(2), UnitId(3));
        let mut state = attack(&scene, Some(first));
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
        let (preview, targets) = state.attack.preview(&batch, None).unwrap();
        assert_eq!(targets, [first, third]);
        assert_eq!(preview.hit_index, 4);
        assert_eq!(state.attack.targets(), [first]);
        assert_eq!(state.attack.snapshot().unwrap().hit_index, 1);
        // 预览仍包含第一人和第三人。第一人已承伤，第三人只等待直接命中。
        assert_eq!(state.attack.group_totals(), [(first, 2.)]);
        let pending = state.attack.pending_totals(&batch);
        assert_eq!(pending.len(), 1);
        assert!(pending[0].0 == state.damage_life(third));
        assert_eq!(pending[0].1, 0.);
        // 换阶段后可再次命中。最后一次复查还要撤销第三人的命中和事件。
        stage(&mut state, &mut batch, second, 17.);
        state.units[third].phase += 1;
        state.finish_damage_batch("basic".into(), batch).unwrap();
        let snapshot = state.attack.snapshot().unwrap();
        assert_eq!(
            (
                snapshot.hit_index,
                snapshot.target_count,
                snapshot.damage_total
            ),
            (4, 2, 37.)
        );
        assert_eq!(state.attack.targets(), [first, second]);
        assert_eq!(state.attack.group_totals(), [(first, 28.5), (second, 8.5)]);
        // 旧批次已消费。下一批的预览与正式统计一致。
        let next = state.damage_batch(&[first, second]);
        assert!(state.attack.pending_totals(&next).is_empty());
        let (preview, targets) = state.attack.preview(&next, None).unwrap();
        assert_eq!(
            (preview.hit_index, targets.as_slice()),
            (4, state.attack.targets())
        );
        assert_eq!(state.attack.hit_primary(), Some(second));
        assert!(state.attack.original_hit());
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
            let mut state = attack(&scene, Some(victim));
            share(&mut state, guard);
            let mut batch = state.damage_batch(&[victim]);
            stage(&mut state, &mut batch, victim, 18.);
            state.units[changed].phase += 1;
            state.finish_damage_batch("basic".into(), batch).unwrap();

            // 护卫失效时原命中仍按已分配的份额扣血。原目标失效时整批为空。
            assert_eq!(state.units[guard].hp, 150.);
            assert_eq!(state.units[victim].hp, 150. - damage);
            let snapshot = state.attack.snapshot().unwrap();
            assert_eq!(snapshot.hit_index, hits);
            assert_eq!(snapshot.damage_total, damage);
            assert_eq!(state.attack.original_hit(), changed == guard);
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
            let mut state = attack(&scene, Some(ACTOR));
            share(&mut state, UnitId(2));
            let mut batch = state.damage_batch(&[first, ACTOR]);
            stage(&mut state, &mut batch, first, 2.);
            if repeated {
                stage(&mut state, &mut batch, ACTOR, 1.);
            }
            // 最后一击变更主目标，付款时复活。此前同一批的命中已经结算。
            let pending = state
                .reserve_attack_hit(ACTOR, ACTOR, "basic".into(), None, &mut batch)
                .unwrap()
                .unwrap();
            let credit = state.prepare_hit_credit(pending, Target::AbilityTarget);
            let plan = state.plan_hit(ACTOR, ACTOR, 100.0.into(), DamageOrigin::Attack(credit));
            state
                .split_hit(&mut batch, "basic".into(), plan, |_, _, hit| Ok(hit.amount))
                .unwrap();
            state.finish_damage_batch("basic".into(), batch).unwrap();

            assert_eq!(state.units[ACTOR].hp, 50.);
            assert_eq!(state.attack.original_hit(), repeated);
            assert_eq!(
                state.attack.hit_primary(),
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
                .targets()
                .iter()
                .map(|&id| Some(EventId::Unit(id)))
                .collect();
            assert_eq!(targets, expected);
        }
    }

    #[test]
    fn failed_application_stops_the_batch_and_restores_the_outer_hit() {
        let scene = scene();
        let mut state = attack(&scene, None);
        let victim = UnitId(1);
        share(&mut state, victim);
        let mut batch = state.damage_batch(&[victim]);
        // 两个有限的单击数值相加溢出。第三击应留在未执行的队尾。
        state.fixture_context(state::TargetContext {
            target: Some(victim),
            ..state.target_context()
        });
        for amount in [f64::MAX, f64::MAX, 1.] {
            stage(&mut state, &mut batch, victim, amount);
        }
        state.fixture_context(state::TargetContext {
            target: Some(ACTOR),
            ..state.target_context()
        });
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
        assert_eq!(state.target_context().target, Some(ACTOR));
        assert_eq!(state.damage_context.element, Some(Element::Ice));
        assert_eq!(state.damage_context.attack_type, Some(AttackType::Insert));
        assert!(state.hit_tasks.is_empty());
    }
}
