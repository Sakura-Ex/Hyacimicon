//! 攻击段由开段者交还，攻击组由标记或所属帧交还，完整攻击仅在所属帧退出时结算。
//! 组末的同步回调和受击响应返回后才能通知攻击完成，延后任务只借用原帧的累计。
use super::*;

#[derive(Clone, Copy, PartialEq, Eq)]
enum AttackExit {
    Marker,
    Action,
    Instance,
}

/// 帧认领收尾后交出的单次通知。执行器只能消费，无法自行创建或复制。
#[must_use]
pub(in crate::engine) struct AttackEnd<'a>(UnitId, EffectOrigin<'a>);

impl<'a> AttackEnd<'a> {
    pub(in crate::engine) fn into_parts(self) -> (UnitId, EffectOrigin<'a>) {
        (self.0, self.1)
    }
}

/// 只有实际开段的一层持有结束权。段号和攻击编号一起校验，嵌套攻击各自交还。
#[must_use]
pub(in crate::engine) struct SegmentEnd<'a> {
    attack: u64,
    index: u32,
    end: AttackEnd<'a>,
}

impl Attacks {
    /// 只消费已经结束的组。先固定完成状态，再派发附伤和完成事件。
    fn complete(&mut self) -> bool {
        let frame = self.active_mut();
        let Some(unit) = &mut frame.unit else {
            return false;
        };
        if unit.phase != AttackPhase::BetweenGroups {
            return false;
        }
        unit.phase = AttackPhase::Completed;
        frame.finish_follow_up();
        true
    }

    /// 首击前的标记保留自动收组。已有命中后允许连续标记空组，独立实例统一在退出时收组。
    fn begin_group_end(&mut self, exit: AttackExit) -> bool {
        let frame = self.active_mut();
        let Some(unit) = &mut frame.unit else {
            return false;
        };
        let eligible = match exit {
            AttackExit::Marker => match frame.boundary {
                AttackBoundary::Action => unit.snapshot.hit_index > 0,
                AttackBoundary::Instance => false,
                AttackBoundary::Listener => true,
            },
            AttackExit::Action | AttackExit::Instance => unit.phase == AttackPhase::Group,
        };
        if !eligible
            || matches!(
                unit.phase,
                AttackPhase::ClosingGroup | AttackPhase::Completed
            )
        {
            return false;
        }
        unit.phase = AttackPhase::ClosingGroup;
        true
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同一动态段或弹射段中的子命中沿用已有段号。
    pub(in crate::engine) fn begin_segment<'e>(
        &mut self,
        action: EffectOrigin<'e>,
    ) -> Option<SegmentEnd<'e>> {
        let frame = self.attack.active_mut();
        if frame.in_segment {
            return None;
        }
        let actor = frame.owner.expect("unit segment requires an actor");
        let snapshot = &mut frame
            .unit
            .as_mut()
            .expect("attack started before segment")
            .snapshot;
        snapshot.segment_index += 1;
        frame.in_segment = true;
        Some(SegmentEnd {
            attack: snapshot.id,
            index: snapshot.segment_index,
            end: AttackEnd(actor, action),
        })
    }

    /// 只有开段者能交还当前段。弹射按实际落点通知，其余段沿用当前主目标。
    pub(in crate::engine) fn end_segment(
        &mut self,
        segment: Option<SegmentEnd<'_>>,
        landing: Option<UnitId>,
    ) -> Result<(), String> {
        let Some(segment) = segment else {
            return Ok(());
        };
        let frame = self.attack.active_mut();
        if !frame.in_segment
            || !frame
                .snapshot()
                .is_some_and(|s| s.id == segment.attack && s.segment_index == segment.index)
        {
            return Err("segment does not belong to the current attack".into());
        }
        frame.in_segment = false;
        self.notify_segment_end(segment.end, landing.or(self.bound_target()))
    }

    /// 帧外标记只派发当前效果的组末事件。帧内标记由所属攻击判断能否收组。
    pub(in crate::engine) fn finish_attack_marker(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.attack.is_current(actor, self.event_depth) {
            return self.dispatch_attack_marker(actor.into(), action);
        }
        self.exit_attack(actor, action, AttackExit::Marker)
    }

    /// 施放结束或交给独立尾段时交还动作帧。此前已完成的帧保留快照至动作结束。
    pub(in crate::engine) fn finish_action_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        self.exit_attack(actor, action, AttackExit::Action)
    }

    /// 组末附伤和受击响应全部返回后才结算整次攻击。付款重入的标记只能交还当前组。
    fn exit_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        exit: AttackExit,
    ) -> Result<(), String> {
        let owns_frame = match exit {
            AttackExit::Marker => true,
            AttackExit::Action => self.attack.boundary == AttackBoundary::Action,
            AttackExit::Instance => self.attack.boundary == AttackBoundary::Instance,
        };
        if !owns_frame || !self.attack.is_current(actor, self.event_depth) {
            return Err("attack exit does not belong to the current frame".into());
        }
        if self.attack.begin_group_end(exit) {
            let pending = std::mem::take(&mut self.attack.active_mut().group_super_breaks);
            self.finish_group_super_breaks(actor, action, pending)?;
            if let Some(id) = action.action().filter(|_| self.event_depth == 0) {
                Links::dispatch(self, LinkEvent::GroupEnd(actor, id))?;
            }
            // 角色奖励使用此刻的分类，监听器追加的追击在切换分组时并入整次攻击。
            let insert_hit = self.attack.active_mut().finish_follow_up();
            self.notify_group_end(AttackEnd(actor, action), insert_hit)?;
            self.finish_received_attacks(action)?;
        }
        if exit != AttackExit::Marker && self.attack.complete() {
            self.notify_attack_completed(AttackEnd(actor, action))?;
        }
        Ok(())
    }

    /// 独立实例与连携搭档都在自己的效果体正常返回后收尾，再恢复外层帧。
    pub(in crate::engine) fn with_instance_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        linked: bool,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.with_unit_attack(actor, linked, AttackBoundary::Instance, |state| {
            run(state)?;
            state.exit_attack(actor, action, AttackExit::Instance)
        })
    }

    /// 监听器只借用独立的命中名单，退出时将同一出手者的新增目标交给收尾重选。
    pub(in crate::engine) fn with_listener_attack(
        &mut self,
        actor: UnitId,
        linked: bool,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        self.with_unit_attack(actor, linked, AttackBoundary::Listener, run)
    }

    fn with_unit_attack(
        &mut self,
        actor: UnitId,
        linked: bool,
        boundary: AttackBoundary,
        run: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<(), String> {
        let frame = AttackFrame {
            owner: Some(actor),
            depth: self.event_depth,
            linked,
            boundary,
            ..AttackFrame::new(self.attack.track_groups)
        };
        self.with_attack_frame(frame, |state| {
            state.with_damage_context(Default::default(), |state| {
                state.damage_context.begin_attack();
                run(state)
            })
        })
    }
}
