//! 行动距离与同时就绪的顺序。先选人再拉条和直接群拉使用同一批次。
use super::*;
use crate::engine::resolution_batch::ResolutionBatch;
use crate::engine::timeline::{AdvanceOrder, ShiftTiming};

/// 行动轴按批次开始时的排期去重。状态按命中次数保留每次选人的上下文。
pub(super) struct AdvanceBatch<'e> {
    effect: &'e Effect,
    order: AdvanceOrder,
    after: Option<ModifierId>,
    marks: ResolutionBatch<(UnitId, state::TargetFrame)>,
}

/// 复合效果按原顺序逐个施放。一次选人仅执行一项拉条时，合并整份名单。
pub(super) fn selected_advance(effects: &[Effect]) -> Option<&Effect> {
    let [effect] = effects else { return None };
    (effect.semantics().batch_advance_target() == Some(Target::ContextTarget)).then_some(effect)
}

impl<F: DamageFormula> State<'_, F> {
    /// 在拉条的开始回调前保存排期。直接群拉在回调后选人，召唤物也可能独立参与排序。
    pub(super) fn advance_order(&self, effect: &Effect) -> AdvanceOrder {
        if effect.semantics().batch_advance_target().is_some() {
            self.capture_advance_order()
        } else {
            AdvanceOrder::default()
        }
    }

    pub(super) fn advance_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        target: Target,
        order: AdvanceOrder,
    ) -> Result<(), String> {
        let recipients = self.targets(actor, action, target)?;
        let mut batch = self.advance_batch(effect, order)?;
        for (index, recipient) in recipients.enumerate() {
            self.advance_recipient(actor, action, recipient, index + 1, &mut batch)?;
        }
        self.finish_advance_batch(actor, action, batch)
    }

    pub(super) fn advance_batch<'e>(
        &self,
        effect: &'e Effect,
        order: AdvanceOrder,
    ) -> Result<AdvanceBatch<'e>, String> {
        let after = match effect {
            Effect::AdvanceWithSummons {
                after: Some(name), ..
            } => Some(self.modifier_index.required(name)?),
            _ => None,
        };
        Ok(AdvanceBatch {
            effect,
            order,
            after,
            marks: ResolutionBatch::default(),
        })
    }

    /// 先登记整批顺序，再逐次施加状态。回调发起的拉条独立排在前面。
    /// 状态施加失败时停止后续命中，已排好的行动轴和已施加的状态保留。
    pub(super) fn finish_advance_batch(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        batch: AdvanceBatch<'_>,
    ) -> Result<(), String> {
        self.commit_advances(batch.order);
        let Some(id) = batch.after else { return Ok(()) };
        batch.marks.commit(self, |state, marks| {
            state.for_each_active(actor, marks, |state, (recipient, frame)| {
                // 前一次施加的回调可能使后续接收者退场。
                if !state.units[recipient].alive() {
                    return Ok(());
                }
                state.with_target_scope(recipient, frame, |state| {
                    state.add_modifier(actor, action, id, ONE_STACK, Target::ContextTarget)
                })
            })
        })?;
        Ok(())
    }

    /// 普通拉条和先选人再拉条共用一次目标结算，整批登记顺序交给调用方。
    pub(super) fn advance_recipient(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        target_index: usize,
        batch: &mut AdvanceBatch<'_>,
    ) -> Result<(), String> {
        let effect = batch.effect;
        match *effect {
            Effect::MakeTargetReady { .. } => {
                if self.allows_advance(actor, Some(recipient)) {
                    batch.order.record(self.make_unit_ready(recipient)?);
                }
            }
            Effect::SetNextTurnDistance { ref ratio, target } => {
                let Some(axis) = self.effect_axis(recipient, target) else {
                    if self.summon_source(target).is_some() {
                        return Ok(());
                    }
                    return Err("next turn distance requires an action axis".into());
                };
                let distance = nonnegative(
                    self.effect_value(actor, action, ratio)? * DISTANCE,
                    "next turn distance",
                )?;
                if self.plan_next_distance(actor, axis, distance) {
                    #[cfg(feature = "diagnostics")]
                    self.emit(
                        "set_next_turn_distance",
                        self.execution_source(actor, self.self_summon(target)),
                        Some(TraceAxis(axis)),
                        Some(action.label()),
                        TraceData::Value(Some(distance)),
                    );
                }
            }
            Effect::SetActionDistance { ref fraction, .. } => {
                let distance = nonnegative(
                    self.effect_value(actor, action, fraction)? * DISTANCE,
                    "action distance",
                )?;
                if let Some(axis) = self.units[recipient].axis {
                    if !self.set_action_distance(actor, axis, distance, &mut batch.order)? {
                        return Ok(());
                    }
                    trace!(
                        self,
                        "set_action_distance",
                        actor,
                        recipient,
                        Some(action.label()),
                        distance
                    );
                }
            }
            Effect::Advance { fraction, target }
            | Effect::AdvanceNext { fraction, target }
            | Effect::AdvanceByTurn { fraction, target } => {
                if let Some(axis) = self.effect_axis(recipient, target) {
                    let timing = match effect {
                        Effect::AdvanceNext { .. } => ShiftTiming::Next,
                        Effect::AdvanceByTurn { .. } => ShiftTiming::ByTurn,
                        _ => ShiftTiming::Current,
                    };
                    let position = self.shift_axis(
                        actor,
                        action,
                        axis,
                        fraction,
                        timing,
                        self.self_summon(target),
                    )?;
                    batch.order.record(position);
                }
            }
            Effect::AdvanceAxes {
                fraction, scope, ..
            } => {
                if scope != AxisScope::Summons {
                    if let Some(axis) = self.units[recipient].axis {
                        let position = self.shift_axis(
                            actor,
                            action,
                            axis,
                            fraction,
                            ShiftTiming::Current,
                            None,
                        )?;
                        batch.order.record(position);
                    }
                }
                if scope != AxisScope::Primary {
                    for i in 0..self.summons.len() {
                        let axis = self.summons[i].axis;
                        if self.axes[axis].unit() == recipient && !self.axes[axis].dormant() {
                            let position = self.shift_axis(
                                actor,
                                action,
                                axis,
                                fraction,
                                ShiftTiming::Current,
                                None,
                            )?;
                            batch.order.record(position);
                        }
                    }
                }
            }
            Effect::AdvanceWithSummons {
                ref excluded,
                target,
                ..
            } => {
                let advanced = self.advance_with_summons(actor, recipient, excluded, batch)?;
                if advanced && batch.after.is_some() {
                    let frame = self.selected_frame(target, self.bound_target(), target_index);
                    batch.marks.record((recipient, frame));
                }
            }
            _ => unreachable!("expected an action advance"),
        }
        Ok(())
    }

    /// 主人领队，传统召唤物和忆灵紧随其后。主人正在行动时由首个有效召唤物领队。
    fn advance_with_summons(
        &mut self,
        actor: UnitId,
        owner: UnitId,
        excluded: &[UnitId],
        batch: &mut AdvanceBatch<'_>,
    ) -> Result<bool, String> {
        // 直接选中的忆灵也受主人排除项约束。权限则由每个直接目标独立判断。
        let id = self.rule_id(owner);
        let sprites = &self.rules().memosprites;
        if excluded.contains(&id)
            || (!excluded.is_empty()
                && sprites
                    .iter()
                    .any(|s| s.unit.id == id && excluded.contains(&s.owner)))
            || !self.allows_advance(actor, Some(owner))
        {
            return Ok(false);
        }
        self.advance_linked(actor, owner, excluded, &mut batch.order)
    }

    pub(in crate::engine) fn notify_axis_delay(
        &mut self,
        actor: UnitId,
        unit: UnitId,
    ) -> Result<(), String> {
        self.remove_instances(actor, status::Removal::OnDelay, None, Targets::one(unit))?;
        Ok(())
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;
    use crate::{
        expression::{Expression, TargetContextField},
        modifiers::{ModifierDefinition, PropertyChange, StackMode},
    };

    fn scene() -> Scenario {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let mut ally = scene.allies[0].clone();
        ally.id = UnitId(1);
        scene.allies.push(ally);
        scene.waves[0][0].id = UnitId(2);
        scene
    }

    fn marked(name: &str) -> Effect {
        Effect::AdvanceWithSummons {
            target: Target::AllAllies,
            excluded: Vec::new(),
            after: Some(name.into()),
        }
    }

    #[test]
    fn repeated_axes_keep_the_first_wait_and_marks_keep_each_live_draw() {
        let mut scene = scene();
        scene.mechanics.modifier_definitions.insert(
            "mark".into(),
            ModifierDefinition {
                stack_mode: StackMode::Independent,
                max_stacks: 1,
                lifetime: None,
                properties: vec![PropertyChange {
                    property: Property::MaxHpFlat,
                    value: Expression::TargetContext {
                        field: TargetContextField::TargetIndex,
                    },
                }],
            },
        );
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let (actor, other) = (UnitId(0), UnitId(1));
        let (later, earlier) = (state.primary(actor), state.primary(other));
        for (index, distance) in [(later, DISTANCE), (earlier, DISTANCE / 2.)] {
            state
                .set_action_distance(actor, index, distance, &mut AdvanceOrder::default())
                .unwrap();
        }
        let effect = marked("mark");
        let mut batch = state
            .advance_batch(&effect, state.advance_order(&effect))
            .unwrap();
        for (index, recipient) in [(1, actor), (2, other), (3, actor)] {
            if index == 3 {
                assert_eq!(state.axes[later].remaining(), 0.);
            }
            state
                .advance_recipient(actor, "basic".into(), recipient, index, &mut batch)
                .unwrap();
        }
        // 两人都在场时按批前排期入队。若有人在提交前退场，就绪组和状态都跳过他。
        let mut live = state.clone();
        live.commit_advances(batch.order.clone());
        assert_eq!(live.ready_slots().collect::<Vec<_>>(), [earlier, later]);
        state.units[other].fixture_hp(0.);
        state.fixture_context(state::TargetContext {
            target: Some(other),
            ..state.target_context()
        });
        state
            .finish_advance_batch(actor, "basic".into(), batch)
            .unwrap();
        assert_eq!(state.ready_slots().collect::<Vec<_>>(), [later]);
        assert_eq!(state.units[actor].health.max_hp, 104.);
        let marks = &state.units[actor].modifiers.instances;
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].values.as_slice(), &[(Property::MaxHpFlat, 1.)]);
        assert_eq!(marks[1].values.as_slice(), &[(Property::MaxHpFlat, 3.)]);
        assert!(state.units[other].modifiers.instances.is_empty());
        assert_eq!(state.target_context().target, Some(other));
    }

    #[test]
    fn failed_mark_keeps_the_ready_group_and_restores_the_outer_selection() {
        let scene = scene();
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let (actor, other) = (UnitId(0), UnitId(1));
        let mut frame = state.target_scope(Some(actor), 9);
        frame.selection_count = std::num::NonZeroUsize::new(10);
        state.fixture_context(state::TargetContext {
            target: Some(other),
            frame: Some(frame),
        });
        // 内置击破名称能绑定编号，但没有可用作普通状态的定义。
        let effect = marked("break/burn");
        let error = state
            .advance_targets(
                actor,
                "basic".into(),
                &effect,
                Target::AllAllies,
                state.advance_order(&effect),
            )
            .unwrap_err();
        assert_eq!(error, "unknown modifier definition break/burn");
        assert_eq!(
            state.ready_slots().collect::<Vec<_>>(),
            [state.primary(actor), state.primary(other)]
        );
        assert_eq!(state.target_context().target, Some(other));
        let restored = state.target_context().frame.unwrap();
        assert_eq!(restored.primary, Some(actor));
        assert_eq!(
            (restored.target_index, restored.selection_count),
            (9, std::num::NonZeroUsize::new(10))
        );
    }
}
