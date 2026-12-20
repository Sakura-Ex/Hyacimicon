//! 动作按需建立隐式攻击。显式攻击和监听器产生的伤害分别保存自己的命中名单。
use super::*;
use state::{AttackBoundary, AttackFrame};

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Explicit(&'a [Effect]),
    Linked(&'a [Effect]),
    Legacy(&'a [Effect]),
    Listener(&'a Effect),
}

impl<F: DamageFormula> State<'_, F> {
    /// 一次性召唤物以自己的轴位报告自爆，避免把攻击记到前台主人身上。
    pub(super) fn attack_source(&self, actor: usize) -> Source {
        if let Some(i) = self.current_summon {
            let summon = &self.summons[i.0];
            if matches!(summon.action.effects.last(), Some(Effect::DismissSummon)) {
                return Source::Axis(summon.axis);
            }
        }
        actor.into()
    }

    /// 监听器沿用外层攻击帧时仍按自身的执行资格结算。
    #[inline]
    pub(in crate::engine) fn is_linked_actor(&self, actor: usize) -> bool {
        self.attack.linked && self.attack.is_current(actor, self.event_depth)
    }

    /// 普通效果直接遍历，连携在每次子操作前核对原实例。
    #[inline]
    pub(super) fn for_each_active<T>(
        &mut self,
        actor: usize,
        items: impl IntoIterator<Item = T>,
        mut step: impl FnMut(&mut Self, T) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.is_linked_actor(actor) {
            return self.for_each_linked(actor, items, step);
        }
        items.into_iter().try_for_each(|item| step(self, item))
    }

    #[cold]
    fn for_each_linked<T>(
        &mut self,
        actor: usize,
        items: impl IntoIterator<Item = T>,
        mut step: impl FnMut(&mut Self, T) -> Result<(), String>,
    ) -> Result<(), String> {
        for item in items {
            if !self.can_act(actor) {
                break;
            }
            step(self, item)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        self.attack
            .snapshot
            .filter(|_| self.attack.depth == self.event_depth)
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
        let source = Some(self.attack_source(actor));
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

    fn start_attack(&mut self, actor: usize, action: &str) -> Result<(), String> {
        self.attack_serial += 1;
        self.character_attack_start(actor, action);
        self.attack.snapshot = Some(state::AttackSnapshot {
            id: self.attack_serial,
            ..Default::default()
        });
        self.attack_event(BattleEvent::AttackStart, actor, action, self.bound_target)
    }

    /// 隐式攻击的开始回调可能召回连携搭档，须在抽取属性与后续目标前检查。
    pub(super) fn ensure_attack(&mut self, actor: usize, action: &str) -> Result<bool, String> {
        if self.attack.snapshot.is_some() {
            return Ok(true);
        }
        self.start_attack(actor, action)?;
        Ok(!self.is_linked_actor(actor) || self.can_act(actor))
    }

    /// 动态段已包住全部目标，弹射段已包住全部子效果，内部命中沿用该段。
    pub(in crate::engine) fn begin_segment(&mut self) -> bool {
        if self.attack.in_segment {
            return false;
        }
        let attack = self
            .attack
            .snapshot
            .as_mut()
            .expect("attack started before segment");
        attack.segment_index += 1;
        self.attack.in_segment = true;
        true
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
        self.attack.in_segment = false;
        self.attack_event(BattleEvent::AttackSegmentEnd, actor, action, target)
    }

    /// 旧回调的外部标记沿用单独通知。所属攻击尚未开始时，保留后续自动收尾。
    pub(super) fn finish_attack_marker(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        if !self.attack.is_current(actor, self.event_depth) {
            return self.dispatch_source(BattleEvent::AfterAttack, actor.into(), action);
        }
        let Some(attack) = self.attack.snapshot else {
            return Ok(());
        };
        // 弹射先开段再执行子效果，隐式攻击在首次命中前仍由动作负责收尾。
        if self.attack.boundary == AttackBoundary::Instance
            || (self.attack.boundary == AttackBoundary::Action && attack.hit_index == 0)
        {
            return Ok(());
        }
        self.attack.boundary = AttackBoundary::Manual;
        self.finish_attack(actor, action)
    }

    pub(in crate::engine) fn finish_attack(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        debug_assert!(self.attack.is_current(actor, self.event_depth));
        debug_assert!(self.attack.snapshot.is_some() && self.attack.finished_len.is_none());
        self.character_attack_end(actor, action)?;
        if self.by_event[BattleEvent::AfterAttack as usize].active(self.hooks.len()) {
            // 嵌套攻击切换整帧。当前帧仅允许追加，故原始名单始终是这段前缀。
            let count = self.attack.targets.len();
            self.attack.finished_len = Some(count);
            let result =
                self.attack_event(BattleEvent::AfterAttack, actor, action, self.bound_target);
            self.attack.targets.truncate(count);
            self.attack.finished_len = None;
            self.attack.hit_modifiers.clear();
            result?;
        }
        if let Some(mut segment) = self.attack.segment_targets.as_mut().map(std::mem::take) {
            if self.by_event[BattleEvent::AfterBeingAttacked as usize].active(self.hooks.len()) {
                for &recipient in &segment {
                    if self.units[recipient].alive() {
                        self.dispatch_received_attack(actor.into(), recipient, action)?;
                    }
                }
            }
            self.dispatch_front_attacks(actor, action, &segment)?;
            segment.clear();
            self.attack.segment_targets = Some(segment);
        }
        Ok(())
    }

    pub(super) fn attack_scope(
        &mut self,
        actor: usize,
        action: &str,
        mode: Scope<'_>,
    ) -> Result<(), String> {
        let frame = AttackFrame {
            owner: Some(actor),
            depth: self.event_depth,
            linked: matches!(mode, Scope::Linked(_)) || self.is_linked_actor(actor),
            boundary: match mode {
                Scope::Explicit(_) | Scope::Linked(_) => AttackBoundary::Instance,
                Scope::Legacy(_) | Scope::Listener(_) => AttackBoundary::Manual,
            },
            segment_targets: self.attack.segment_targets.as_ref().map(|_| Vec::new()),
            ..Default::default()
        };
        let mut parent = std::mem::replace(&mut self.attack, frame);
        let result = match mode {
            Scope::Explicit(effects) | Scope::Linked(effects) => self
                .start_attack(actor, action)
                .and_then(|()| self.apply_effects(actor, action, effects))
                .and_then(|()| self.finish_attack(actor, action)),
            Scope::Legacy(effects) => self.apply_effects(actor, action, effects),
            // 当前效果已经过递归和步数检查。
            Scope::Listener(effect) => self.apply_effect_inner(actor, action, effect),
        };
        // 旧的结束监听允许攻击者从本次回调追加命中的目标中随机选人。
        if matches!(mode, Scope::Listener(_))
            && parent.finished_len.is_some()
            && parent.owner == Some(actor)
        {
            for &target in &self.attack.targets {
                parent.insert_target(target);
            }
        }
        self.attack = parent;
        result
    }
}
