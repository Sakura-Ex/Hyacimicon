//! 行动距离与同时就绪的顺序。先选人再拉条和直接群拉使用同一批次。
use super::*;

/// 同一次拉条中，按归零前的预计等待时间和原有同刻顺序排列。
#[derive(Clone, Copy)]
pub(super) struct ReadyAxis {
    axis: usize,
    wait: f64,
    rank: usize,
}

/// 复合效果按原顺序逐个施放。一次选人仅执行一项拉条时，合并整份名单。
pub(super) fn selected_advance(effects: &[Effect]) -> Option<&Effect> {
    let [effect] = effects else { return None };
    let target = match effect {
        Effect::MakeTargetReady { target }
        | Effect::Advance { target, .. }
        | Effect::AdvanceByTurn { target, .. }
        | Effect::AdvanceAxes { target, .. }
        | Effect::AdvanceWithSummons {
            target,
            after: None,
            ..
        } => *target,
        _ => return None,
    };
    (target == Target::ContextTarget).then_some(effect)
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn advance_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        target: Target,
    ) -> Result<(), String> {
        let after = match effect {
            Effect::AdvanceWithSummons {
                after: Some(name), ..
            } => Some(self.modifier_index.required(name)?),
            _ => None,
        };
        let mut batch = Vec::new();
        let mut marks = Vec::new();
        for (index, recipient) in self.targets(actor, action, target)?.enumerate() {
            if self.advance_recipient(actor, action, effect, recipient, &mut batch)? {
                if let Some(id) = after {
                    marks.push((index, recipient, id));
                }
            }
        }
        self.prioritize_advanced(batch);
        // 先登记整批顺序，再按选人顺序施加状态。回调发起的下一次拉条可以排到前面。
        for (index, recipient, id) in marks {
            if !self.units[recipient.index()].alive() {
                continue;
            }
            let frame = self.selected_frame(target, self.bound_target, index + 1);
            self.with_target_scope(recipient, frame, |state| {
                state.add_modifier(
                    actor,
                    action,
                    id,
                    &crate::expression::Expression::Constant { value: 1. },
                    Target::ContextTarget,
                )
            })?;
        }
        Ok(())
    }

    /// 记下拉条前的排期。同一时刻沿用原来的就绪组和登记顺序。
    fn ready_position(&self, axis: usize) -> Option<ReadyAxis> {
        if self.is_turn_axis(axis) {
            return None;
        }
        Some(ReadyAxis {
            axis,
            wait: self.axis_wait(axis)?,
            rank: self.axis_tie_rank(axis),
        })
    }

    /// 后一次拉条整批插到队首。同一主人及其召唤物使用相同排序键。
    pub(super) fn prioritize_advanced(&mut self, mut batch: Vec<ReadyAxis>) {
        if batch.is_empty() {
            return;
        }
        for entry in &batch {
            self.axes[entry.axis].remaining = 0.;
        }
        batch.sort_by(|a, b| a.wait.total_cmp(&b.wait).then(a.rank.cmp(&b.rank)));
        self.ready_group
            .retain(|i| !batch.iter().any(|entry| entry.axis == *i));
        self.ready_group
            .splice(..0, batch.into_iter().map(|entry| entry.axis));
    }

    /// 普通拉条和先选人再拉条共用一次目标结算，整批登记顺序交给调用方。
    pub(super) fn advance_recipient(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
        recipient: UnitId,
        batch: &mut Vec<ReadyAxis>,
    ) -> Result<bool, String> {
        match *effect {
            Effect::MakeTargetReady { .. } => {
                if self.allows_advance(actor, Some(recipient)) {
                    batch.extend(self.make_unit_ready(recipient)?);
                }
            }
            Effect::Advance { fraction, target }
            | Effect::AdvanceNext { fraction, target }
            | Effect::AdvanceByTurn { fraction, target } => {
                if let Some(axis) = self.effect_axis(recipient, target) {
                    let next = matches!(effect, Effect::AdvanceNext { .. })
                        || (matches!(effect, Effect::AdvanceByTurn { .. })
                            && self.is_turn_axis(axis));
                    batch.extend(self.shift_axis(
                        actor,
                        action,
                        axis,
                        fraction,
                        next,
                        self.self_summon(target),
                    )?);
                }
            }
            Effect::AdvanceAxes {
                fraction, scope, ..
            } => {
                if scope != AxisScope::Summons {
                    if let Some(axis) = self.units[recipient.index()].axis {
                        batch.extend(self.shift_axis(actor, action, axis, fraction, false, None)?);
                    }
                }
                if scope != AxisScope::Primary {
                    for i in 0..self.summons.len() {
                        let axis = self.summons[i].axis;
                        if self.axes[axis].unit() == recipient && !self.axes[axis].dormant {
                            batch.extend(
                                self.shift_axis(actor, action, axis, fraction, false, None)?,
                            );
                        }
                    }
                }
            }
            Effect::AdvanceWithSummons { ref excluded, .. } => {
                if !excluded.contains(&self.units[recipient.index()].spec.rule_id)
                    && self.allows_advance(actor, Some(recipient))
                {
                    return self.advance_with_summons(actor, recipient, batch);
                }
            }
            _ => unreachable!("expected an action advance"),
        }
        Ok(false)
    }

    /// 直接归零可抵消超过一条标准路程的延后，保留下回合的提前量。
    pub(super) fn make_unit_ready(&mut self, unit: UnitId) -> Result<Option<ReadyAxis>, String> {
        if !self.accepts_advance(unit) {
            return Ok(None);
        }
        let Some(axis) = self.units[unit.index()].axis else {
            return Ok(None);
        };
        self.check_enemy_spawn_axis(unit, 0., self.axes[axis].speed)?;
        let order = self.ready_position(axis);
        self.axes[axis].remaining = 0.;
        Ok(order)
    }

    /// 主人领队，传统召唤物和忆灵紧随其后。主人正在行动时由首个有效召唤物领队。
    fn advance_with_summons(
        &self,
        actor: UnitId,
        owner: UnitId,
        batch: &mut Vec<ReadyAxis>,
    ) -> Result<bool, String> {
        let primary = self.units[owner.index()].axis;
        let summons = self
            .summons
            .iter()
            .filter_map(|s| (self.axes[s.axis].unit() == owner).then_some(s.axis));
        let sprite = self
            .owned_memosprite(owner)
            .and_then(|i| self.units[i.index()].axis);
        let mut leader = None;
        let mut includes_owner = false;
        for axis in primary.into_iter().chain(summons).chain(sprite) {
            let Some(position) = self.ready_position(axis) else {
                continue;
            };
            let unit = self.axes[axis].unit();
            if !self.allows_advance(actor, Some(unit))
                || batch.iter().any(|entry| entry.axis == axis)
            {
                continue;
            }
            self.check_enemy_spawn_axis(unit, 0., self.axes[axis].speed)?;
            includes_owner |= Some(axis) == primary;
            batch.push(ReadyAxis {
                axis,
                ..*leader.get_or_insert(position)
            });
        }
        Ok(includes_owner)
    }

    pub(super) fn shift_axis(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        axis: usize,
        fraction: f64,
        next: bool,
        _summon: Option<SummonId>,
    ) -> Result<Option<ReadyAxis>, String> {
        let mut ready = None;
        if fraction < 0.
            && self.units[self.axes[axis].unit().index()]
                .modifiers
                .restricted(Permission::ReceiveDelay)
        {
            return Ok(None);
        }
        if fraction > 0. && !self.allows_advance(_actor, Some(self.axes[axis].unit())) {
            return Ok(None);
        }
        if self.axes[axis].dormant && self.axes[axis].speed == 0. {
            return Ok(None);
        }
        if next {
            self.axes[axis].next_shift += DISTANCE * fraction;
        } else if !self.is_turn_axis(axis) {
            let bar = &self.axes[axis];
            let distance = (bar.remaining - DISTANCE * fraction).max(0.0);
            self.check_enemy_spawn_axis(bar.unit(), distance, bar.speed)?;
            if distance == 0. && fraction > 0. {
                ready = self.ready_position(axis);
            }
            self.axes[axis].remaining = distance;
            // 被延后的单位离开就绪组，下次拉条时按新的排期排序。
            if distance > 0. {
                self.ready_group.retain(|&i| i != axis);
                if let AxisKind::Normal(unit) = self.axes[axis].kind {
                    let remove: Vec<_> = self.units[unit.index()]
                        .modifiers
                        .instances
                        .iter()
                        .filter(|m| {
                            m.values
                                .iter()
                                .any(|&(p, v)| p == Property::RemoveOnDelay && v > 0.)
                        })
                        .map(|m| (m.state.id, m.state.source))
                        .collect();
                    for (key, source) in remove {
                        self.remove_modifier_from_targets(
                            _actor,
                            key,
                            Some(source),
                            None,
                            Targets::One(Some(unit)),
                        )?;
                    }
                }
            }
        }
        #[cfg(feature = "diagnostics")]
        self.emit(
            "advance",
            self.trace_actor(_actor, _summon),
            Some(TraceAxis(axis)),
            Some(_action.label()),
            Some(self.axes[axis].remaining),
            None,
        );
        Ok(ready)
    }
}
