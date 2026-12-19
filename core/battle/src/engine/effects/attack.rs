//! 动作按需建立隐式攻击。显式攻击和监听器产生的伤害分别保存自己的命中名单。
use super::*;

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Explicit(&'a [Effect]),
    Legacy(&'a [Effect]),
    Listener(&'a Effect),
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        self.attack
            .filter(|_| self.attack_depth == self.event_depth)
    }

    fn attack_event(
        &mut self,
        event: BattleEvent,
        actor: usize,
        action: &str,
        target: Option<usize>,
    ) -> Result<(), String> {
        if !self.by_event[event as usize].active(self.hooks.len()) {
            return Ok(());
        }
        let source = Some(actor.into());
        self.dispatch_event(
            event,
            source,
            Some(action),
            None,
            EventContext {
                source,
                target,
                change: self
                    .attack_snapshot()
                    .map_or(EventResult::None, EventResult::Attack),
            },
        )
    }

    pub(super) fn start_attack(&mut self, actor: usize, action: &str) -> Result<(), String> {
        self.attack_serial += 1;
        self.attack = Some(state::AttackSnapshot {
            id: self.attack_serial,
            ..Default::default()
        });
        self.attack_event(BattleEvent::AttackStart, actor, action, self.bound_target)
    }

    /// 动态段已包住全部目标，弹射段已包住全部子效果，内部命中沿用该段。
    pub(in crate::engine) fn begin_segment(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<bool, String> {
        if self.in_segment {
            return Ok(false);
        }
        if self.attack.is_none() {
            self.start_attack(actor, action)?;
        }
        let attack = self.attack.as_mut().expect("attack started before segment");
        attack.segment_index += 1;
        self.in_segment = true;
        Ok(true)
    }

    pub(in crate::engine) fn end_segment(
        &mut self,
        actor: usize,
        action: &str,
        opened: bool,
    ) -> Result<(), String> {
        self.end_segment_at(actor, action, opened, self.bound_target)
    }

    /// 弹射上报本段落点，动作与攻击边界仍使用原绑定。
    pub(super) fn end_segment_at(
        &mut self,
        actor: usize,
        action: &str,
        opened: bool,
        target: Option<usize>,
    ) -> Result<(), String> {
        if !opened {
            return Ok(());
        }
        self.in_segment = false;
        self.attack_event(BattleEvent::AttackSegmentEnd, actor, action, target)
    }

    pub(in crate::engine) fn finish_attack(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        if self.attack_owner != Some(actor) || self.attack_depth != self.event_depth {
            return self.dispatch_source(BattleEvent::AfterAttack, actor.into(), action);
        }
        self.attack_finished = true;
        let segment = self.attack_segment_targets.as_mut().map(std::mem::take);
        if self.by_event[BattleEvent::AfterAttack as usize].active(self.hooks.len()) {
            let saved_recipients = self
                .finished_attack_targets
                .replace(self.attack_targets.clone());
            let previous_count = self.attack_targets.len();
            let result =
                self.attack_event(BattleEvent::AfterAttack, actor, action, self.bound_target);
            self.finished_attack_targets = saved_recipients;
            self.attack_targets.truncate(previous_count);
            result?;
        }
        for recipient in segment.into_iter().flatten() {
            if self.units[recipient].alive() {
                self.dispatch_received_attack(actor.into(), recipient, action)?;
            }
        }
        Ok(())
    }

    pub(super) fn attack_scope(
        &mut self,
        actor: usize,
        action: &str,
        mode: Scope<'_>,
    ) -> Result<(), String> {
        let explicit = matches!(mode, Scope::Explicit(_));
        let saved_owner = self.attack_owner.replace(actor);
        let saved_attack = self.attack.take();
        let saved_finished = std::mem::take(&mut self.attack_finished);
        let saved_depth = std::mem::replace(&mut self.attack_depth, self.event_depth);
        let saved_open = std::mem::take(&mut self.in_segment);
        let saved_explicit = std::mem::replace(&mut self.explicit_attack, explicit);
        let mut saved_targets = std::mem::take(&mut self.attack_targets);
        let saved_segment = self.attack_segment_targets.as_mut().map(std::mem::take);
        let saved_recipients = self.finished_attack_targets.take();
        let result = match mode {
            Scope::Explicit(effects) => self
                .start_attack(actor, action)
                .and_then(|()| self.apply_effects(actor, action, effects))
                .and_then(|()| self.finish_attack(actor, action)),
            Scope::Legacy(effects) => self.apply_effects(actor, action, effects),
            // 当前效果已经过递归和步数检查。
            Scope::Listener(effect) => self.apply_effect_inner(actor, action, effect),
        };
        // 旧的结束监听允许从本次结束回调追加命中的目标中随机选人。
        if matches!(mode, Scope::Listener(_))
            && saved_recipients.is_some()
            && saved_owner == Some(actor)
        {
            for &target in &self.attack_targets {
                if !saved_targets.contains(&target) {
                    saved_targets.push(target);
                }
            }
        }
        self.attack_owner = saved_owner;
        self.attack = saved_attack;
        self.attack_finished = saved_finished;
        self.attack_depth = saved_depth;
        self.in_segment = saved_open;
        self.explicit_attack = saved_explicit;
        self.attack_targets = saved_targets;
        self.attack_segment_targets = saved_segment;
        self.finished_attack_targets = saved_recipients;
        result
    }
}
