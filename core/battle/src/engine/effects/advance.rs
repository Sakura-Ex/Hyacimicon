//! 行动距离与同时就绪的顺序。先选人再拉条和直接群拉使用同一批次。
use super::*;
use crate::engine::resolution_batch::{BatchEntries, Duplicate, ResolutionBatch};
use crate::engine::state::instance::InstanceVersion;
use crate::engine::timeline::axis::{AxisRef, AxisTieOrder};

/// 同一次拉条中，按归零前的预计等待时间和原有同刻顺序排列。
#[derive(Clone, Copy)]
pub(super) struct ReadyAxis {
    axis: AxisRef,
    wait: f64,
    rank: AxisTieOrder,
}

/// 行动轴按批次开始时的排期去重。状态按命中次数保留每次选人的上下文。
pub(super) struct AdvanceBatch<'e> {
    effect: &'e Effect,
    axes: Vec<ReadyAxis>,
    order: Vec<ReadyAxis>,
    after: Option<ModifierId>,
    marks: ResolutionBatch<(UnitId, state::TargetFrame)>,
}

impl AdvanceBatch<'_> {
    // 同一实例再次命中时沿用批前排期，提交资格取本次命中时的版本。
    fn original_position(&mut self, current: ReadyAxis) -> ReadyAxis {
        if let Some(&original) = self
            .order
            .iter()
            .find(|entry| entry.axis.same_deployment(current.axis))
        {
            return ReadyAxis {
                axis: current.axis,
                ..original
            };
        }
        // 新轴没有批前就绪名次。同刻按登记顺序排在原就绪组之后。
        let added = ReadyAxis {
            rank: AxisTieOrder::Registered(current.axis.id()),
            ..current
        };
        self.order.push(added);
        added
    }

    // 每次命中用实际写入的距离决定是否入队。仅在其他批次归零的轴保留那一批的顺序。
    fn record(&mut self, position: Option<ReadyAxis>, remaining: f64) {
        let Some(current) = position else { return };
        let original = self.original_position(current);
        if remaining != 0. {
            self.axes
                .retain(|entry| entry.axis.id() != current.axis.id());
            return;
        }
        self.record_ready(original, None);
    }

    fn record_ready(&mut self, position: ReadyAxis, leader: Option<ReadyAxis>) {
        // 先被单独选中的忆灵移到联动组内。跟随者只借用领队的排序键。
        let (entry, duplicate) = match leader {
            Some(first) => (
                ReadyAxis {
                    axis: position.axis,
                    ..first
                },
                Duplicate::ReplaceAtEnd,
            ),
            None => (position, Duplicate::KeepFirst),
        };
        self.axes.record_by(entry, duplicate, |entry| entry.axis);
    }
}

/// 复合效果按原顺序逐个施放。一次选人仅执行一项拉条时，合并整份名单。
pub(super) fn selected_advance(effects: &[Effect]) -> Option<&Effect> {
    let [effect] = effects else { return None };
    (effect.semantics().batch_advance_target() == Some(Target::ContextTarget)).then_some(effect)
}

impl<F: DamageFormula> State<'_, F> {
    /// 在拉条的开始回调前保存排期。直接群拉在回调后选人，召唤物也可能独立参与排序。
    pub(super) fn advance_order(&self, effect: &Effect) -> Vec<ReadyAxis> {
        if effect.semantics().batch_advance_target().is_none() {
            return Vec::new();
        }
        self.field
            .axes()
            .iter()
            .copied()
            .filter(|&axis| self.axes[axis].combatant().is_some())
            .filter_map(|axis| self.ready_position(axis))
            .collect()
    }

    pub(super) fn advance_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        target: Target,
        order: Vec<ReadyAxis>,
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
        order: Vec<ReadyAxis>,
    ) -> Result<AdvanceBatch<'e>, String> {
        let after = match effect {
            Effect::AdvanceWithSummons {
                after: Some(name), ..
            } => Some(self.modifier_index.required(name)?),
            _ => None,
        };
        Ok(AdvanceBatch {
            effect,
            axes: Vec::new(),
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
        self.prioritize_advanced(batch.axes);
        let Some(id) = batch.after else { return Ok(()) };
        batch.marks.commit(self, |state, marks| {
            state.for_each_active(actor, marks, |state, (recipient, frame)| {
                // 前一次施加的回调可能使后续接收者退场。
                if !state.units[recipient].alive() {
                    return Ok(());
                }
                state.target_context = state::TargetContext {
                    target: Some(recipient),
                    frame: Some(frame),
                };
                state.add_modifier(actor, action, id, ONE_STACK, Target::ContextTarget)
            })
        })?;
        // after 直接写入状态。没有状态监听器时也要在下一次选人前更新排期。
        self.sync_speeds()
    }

    /// 记下拉条前的排期。同一时刻沿用原来的就绪组和登记顺序。
    pub(super) fn ready_position(&self, axis: usize) -> Option<ReadyAxis> {
        if self.is_turn_axis(axis) {
            return None;
        }
        Some(ReadyAxis {
            axis: self.axes[axis].version.bind(axis),
            wait: self.axis_wait(axis)?,
            rank: self.axis_tie_order(axis),
        })
    }

    /// 后一次拉条整批插到队首。同一主人及其召唤物使用相同排序键。
    pub(super) fn prioritize_advanced(&mut self, mut batch: Vec<ReadyAxis>) {
        batch.retain(|entry| {
            let index = entry.axis.id();
            entry.axis.is_current(self)
                && self.axes[index].remaining == 0.
                && self.axes[index].active(&self.units)
                && !self.is_turn_axis(index)
        });
        if batch.is_empty() {
            return;
        }
        batch.sort_by(|a, b| a.wait.total_cmp(&b.wait).then(a.rank.cmp(&b.rank)));
        self.ready_group
            .retain(|i| !batch.iter().any(|entry| entry.axis.id() == *i));
        self.ready_group
            .splice(..0, batch.into_iter().map(|entry| entry.axis.id()));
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
                    batch.record(self.make_unit_ready(recipient)?, 0.);
                }
            }
            Effect::SetNextTurnDistance { ref ratio, target } => {
                let Some(axis) = self.effect_axis(recipient, target) else {
                    return Err("next turn distance requires an action axis".into());
                };
                let distance = nonnegative(
                    self.effect_value(actor, action, ratio)? * DISTANCE,
                    "next turn distance",
                )?;
                let shift = DISTANCE - distance;
                if self.can_shift_axis(actor, axis, shift - self.axes[axis].next_shift) {
                    self.axes[axis].next_shift = shift;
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
                    let bar = &self.axes[axis];
                    // 即使原先已就绪，归零仍参与本批拉条的排序，按提前检查权限。
                    let change = if distance == 0. {
                        1.
                    } else {
                        bar.remaining - distance
                    };
                    if self.is_turn_axis(axis) || !self.can_shift_axis(actor, axis, change) {
                        return Ok(());
                    }
                    batch.record(self.ready_position(axis), distance);
                    self.set_remaining_distance(actor, axis, distance)?;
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
                    let next = matches!(effect, Effect::AdvanceNext { .. })
                        || (matches!(effect, Effect::AdvanceByTurn { .. })
                            && self.is_turn_axis(axis));
                    let position = self.shift_axis(
                        actor,
                        action,
                        axis,
                        fraction,
                        next,
                        self.self_summon(target),
                    )?;
                    batch.record(position, self.axes[axis].remaining);
                }
            }
            Effect::AdvanceAxes {
                fraction, scope, ..
            } => {
                if scope != AxisScope::Summons {
                    if let Some(axis) = self.units[recipient].axis {
                        let position =
                            self.shift_axis(actor, action, axis, fraction, false, None)?;
                        batch.record(position, self.axes[axis].remaining);
                    }
                }
                if scope != AxisScope::Primary {
                    for i in 0..self.summons.len() {
                        let axis = self.summons[i].axis;
                        if self.axes[axis].unit() == recipient && !self.axes[axis].dormant {
                            let position =
                                self.shift_axis(actor, action, axis, fraction, false, None)?;
                            batch.record(position, self.axes[axis].remaining);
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
                    let frame = self.selected_frame(target, self.bound_target, target_index);
                    batch.marks.record((recipient, frame));
                }
            }
            _ => unreachable!("expected an action advance"),
        }
        Ok(())
    }

    /// 直接归零可抵消超过一条标准路程的延后，保留下回合的提前量。
    pub(super) fn make_unit_ready(&mut self, unit: UnitId) -> Result<Option<ReadyAxis>, String> {
        if !self.accepts_advance(unit) {
            return Ok(None);
        }
        let Some(axis) = self.units[unit].axis else {
            return Ok(None);
        };
        self.check_enemy_spawn_axis(unit, 0., self.axes[axis].speed)?;
        let order = self.ready_position(axis);
        self.axes[axis].remaining = 0.;
        Ok(order)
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
        let primary = self.units[owner].axis;
        let summons = self
            .summons
            .iter()
            .filter_map(|s| (self.axes[s.axis].unit() == owner).then_some(s.axis));
        let sprites = self
            .owned_memosprites(owner)
            .filter(|i| !excluded.contains(&self.rule_id(*i)))
            .filter_map(|i| self.units[i].axis);
        let members: Vec<_> = primary.into_iter().chain(summons).chain(sprites).collect();
        let mut leader = None;
        let mut includes_owner = false;
        for axis in members {
            let Some(position) = self.ready_position(axis) else {
                continue;
            };
            let unit = self.axes[axis].unit();
            if unit != owner && !self.allows_advance(actor, Some(unit)) {
                continue;
            }
            self.check_enemy_spawn_axis(unit, 0., self.axes[axis].speed)?;
            // 下一位目标的开始回调应看到本次归零，也可以再次延后这条轴。
            self.axes[axis].remaining = 0.;
            includes_owner |= Some(axis) == primary;
            let original = batch.original_position(position);
            batch.record_ready(original, leader);
            leader.get_or_insert(original);
        }
        Ok(includes_owner)
    }

    /// 只按距离变化的方向检查权限。正值提前，负值延后。
    fn can_shift_axis(&self, actor: UnitId, axis: usize, change: f64) -> bool {
        let bar = &self.axes[axis];
        let unit = bar.unit();
        if bar.dormant && bar.speed == 0. {
            return false;
        }
        if change < 0. {
            return !self.units[unit]
                .modifiers
                .restricted(Permission::ReceiveDelay);
        }
        change == 0. || self.allows_advance(actor, Some(unit))
    }

    /// 直接设置和相对移动都按本次写入前后的真实距离判定延后。
    fn set_remaining_distance(
        &mut self,
        actor: UnitId,
        axis: usize,
        distance: f64,
    ) -> Result<(), String> {
        let bar = &self.axes[axis];
        self.check_enemy_spawn_axis(bar.unit(), distance, bar.speed)?;
        let delayed = distance > bar.remaining;
        if delayed && bar.remaining == 0. {
            self.axes[axis].invalidate_ready_position()?;
        }
        self.axes[axis].remaining = distance;
        // 被延后的单位离开就绪组，下次拉条时按新的排期排序。
        if delayed {
            self.ready_group.retain(|&i| i != axis);
            if let AxisKind::Normal(unit) = self.axes[axis].kind {
                self.remove_instances(actor, status::Removal::OnDelay, None, Targets::one(unit))?;
            }
        }
        Ok(())
    }

    /// 每次命中都调整距离。正向提前时返回本次写入前的排期，供批中新增的行动轴使用。
    pub(super) fn shift_axis(
        &mut self,
        _actor: UnitId,
        _action: EffectOrigin<'_>,
        axis: usize,
        fraction: f64,
        next: bool,
        _summon: Option<SummonId>,
    ) -> Result<Option<ReadyAxis>, String> {
        if !self.can_shift_axis(_actor, axis, fraction) {
            return Ok(None);
        }
        let bar = &self.axes[axis];
        let mut position = None;
        if next {
            self.axes[axis].next_shift += DISTANCE * fraction;
        } else if !self.is_turn_axis(axis) {
            let distance = (bar.remaining - DISTANCE * fraction).max(0.0);
            if fraction > 0. {
                position = self.ready_position(axis);
            }
            self.set_remaining_distance(_actor, axis, distance)?;
        }
        #[cfg(feature = "diagnostics")]
        self.emit(
            "advance",
            self.execution_source(_actor, _summon),
            Some(TraceAxis(axis)),
            Some(_action.label()),
            TraceData::Value(Some(self.axes[axis].remaining)),
        );
        Ok(position)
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
        state.axes[later].remaining = DISTANCE;
        state.axes[earlier].remaining = DISTANCE / 2.;
        let effect = marked("mark");
        let mut batch = state
            .advance_batch(&effect, state.advance_order(&effect))
            .unwrap();
        for (index, recipient) in [(1, actor), (2, other), (3, actor)] {
            if index == 3 {
                assert_eq!(state.axes[later].remaining, 0.);
            }
            state
                .advance_recipient(actor, "basic".into(), recipient, index, &mut batch)
                .unwrap();
        }
        // 两人都在场时按批前排期入队。若有人在提交前退场，就绪组和状态都跳过他。
        state.prioritize_advanced(batch.axes.clone());
        assert_eq!(state.ready_group, [earlier, later]);
        state.ready_group.clear();
        state.units[other].hp = 0.;
        state.target_context.target = Some(other);
        state
            .finish_advance_batch(actor, "basic".into(), batch)
            .unwrap();
        assert_eq!(state.ready_group, [later]);
        assert_eq!(state.units[actor].health.max_hp, 104.);
        let marks = &state.units[actor].modifiers.instances;
        assert_eq!(marks.len(), 2);
        assert_eq!(marks[0].values.as_slice(), &[(Property::MaxHpFlat, 1.)]);
        assert_eq!(marks[1].values.as_slice(), &[(Property::MaxHpFlat, 3.)]);
        assert!(state.units[other].modifiers.instances.is_empty());
        assert_eq!(state.target_context.target, Some(other));
    }

    #[test]
    fn failed_mark_keeps_the_ready_group_and_restores_the_outer_selection() {
        let scene = scene();
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let (actor, other) = (UnitId(0), UnitId(1));
        let mut frame = state.target_scope(Some(actor), 9);
        frame.selection_count = std::num::NonZeroUsize::new(10);
        state.target_context = state::TargetContext {
            target: Some(other),
            frame: Some(frame),
        };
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
            state.ready_group,
            [state.primary(actor), state.primary(other)]
        );
        assert_eq!(state.target_context.target, Some(other));
        let restored = state.target_context.frame.unwrap();
        assert_eq!(restored.primary, Some(actor));
        assert_eq!(
            (restored.target_index, restored.selection_count),
            (9, std::num::NonZeroUsize::new(10))
        );
    }
}
