//! 动作按需建立隐式攻击。显式攻击和监听器产生的伤害分别保存自己的命中名单。
use super::*;
use crate::engine::resolution_batch::BatchEntries;
use state::{AttackBoundary, AttackFrame};

mod performers;

/// 单个效果能提前确定的落点。尚未执行的分支只影响后续主目标是否已知。
#[derive(Clone)]
pub(in crate::engine) enum PreviewTarget {
    Skip,
    Reselect,
    Primary,
    Context,
    AllEnemies,
    Group(TargetSelection),
    Segment(Vec<Self>),
}

/// 每次进入一个效果列表只记录该列表的剩余部分。内层先执行，再接回上层的后缀。
#[derive(Clone, Default)]
pub(in crate::engine) struct AttackPreview {
    steps: Vec<PreviewTarget>,
    current: usize,
    include_current: bool,
    pub(in crate::engine) outer: Option<(Option<UnitId>, bool, state::TargetContext)>,
    pub(in crate::engine) selected: Vec<UnitId>,
}

impl AttackPreview {
    pub(in crate::engine) fn remaining(&self) -> &[PreviewTarget] {
        &self.steps[self.current + usize::from(!self.include_current)..]
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Explicit(&'a [Effect]),
    Linked(&'a [Effect]),
    Listener(&'a Effect),
}

impl<F: DamageFormula> State<'_, F> {
    /// 监听器沿用外层攻击帧时仍按自身的执行资格结算。
    #[inline]
    pub(in crate::engine) fn is_linked_actor(&self, actor: UnitId) -> bool {
        self.attack.linked && self.attack.is_current(actor, self.event_depth)
    }

    /// 普通效果直接遍历，连携在每次子操作前核对原实例。
    #[inline]
    pub(super) fn for_each_active<T>(
        &mut self,
        actor: UnitId,
        items: impl IntoIterator<Item = T>,
        mut step: impl FnMut(&mut Self, T) -> Result<(), String>,
    ) -> Result<(), String> {
        let linked = self.is_linked_actor(actor);
        let run = |state: &mut Self| {
            for item in items {
                if linked && !state.can_act(actor) {
                    break;
                }
                step(state, item)?;
            }
            Ok(())
        };
        if self.attack.depth != self.event_depth {
            self.with_listener_aliases(run)
        } else {
            run(self)
        }
    }

    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        self.attack
            .snapshot
            .filter(|_| self.attack.depth == self.event_depth)
    }

    fn observes_selection(&self) -> bool {
        self.listeners.observes(BattleEvent::BeforeAttackHit)
            || self.listeners.observes(BattleEvent::ActionTargetResolved)
    }

    /// 决策窗口已切好本段。仅在首次伤害可能开启攻击时跟踪实际进入的效果列表。
    pub(super) fn for_each_effect<'e>(
        &mut self,
        actor: UnitId,
        effects: &'e [Effect],
        mut step: impl FnMut(&mut Self, (usize, &'e Effect)) -> Result<(), String>,
    ) -> Result<(), String> {
        let items = effects.iter().enumerate();
        if self.attack.snapshot.is_some()
            || self.event_depth != 0
            || self.attack.owner != Some(actor)
            || !self.observes_selection()
            || self
                .caster_action(actor)
                .is_none_or(|active| matches!(active.mode, CastMode::Controlled(_)))
        {
            return self.for_each_active(actor, items, step);
        }
        self.attack.preview.push(AttackPreview {
            steps: PreviewTarget::list(effects, 0),
            ..Default::default()
        });
        let result = self.for_each_active(actor, items, |state, (index, effect)| {
            if state.attack.snapshot.is_none() {
                let frame = state
                    .attack
                    .preview
                    .last_mut()
                    .expect("active preview list");
                let node = effect.semantics();
                frame.current = index;
                // 直接开攻击的节点本身仍待命中。子列表只沿用父节点之后的效果。
                frame.include_current = node.starts_attack();
                frame.outer = node.scopes_targets().then_some((
                    state.bound_target,
                    state.controlled_opening.pending(),
                    state.target_context,
                ));
                frame.selected.clear();
            }
            step(state, (index, effect))
        });
        self.attack.preview.pop();
        result
    }

    fn pending_preview(&mut self, actor: UnitId) -> Option<&mut AttackPreview> {
        if self.attack.snapshot.is_none()
            && self.event_depth == 0
            && self.attack.owner == Some(actor)
        {
            self.attack.preview.last_mut()
        } else {
            None
        }
    }

    /// 当前迭代只看剩余效果。还可能继续时，下一次迭代的重选也会影响循环后的主目标。
    pub(super) fn apply_iteration(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
        may_continue: bool,
    ) -> Result<(), String> {
        if let Some(frame) = self.pending_preview(actor) {
            frame.include_current = may_continue;
        }
        self.apply_effects(actor, action, effects)
    }

    /// 组内的首击可能晚于选人。上下文落点沿用本批名单，局部重选不重新展开选区。
    pub(super) fn keep_selected_targets(&mut self, actor: UnitId, targets: &[UnitId]) {
        if let Some(frame) = self
            .pending_preview(actor)
            .filter(|frame| frame.outer.is_some())
        {
            frame.selected.extend_from_slice(targets);
        }
    }

    /// 同一段先通知所有新目标，再逐人结算。动态段展开后的单体伤害复用本次通知。
    pub(in crate::engine) fn before_attack_hits(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        victims: &[UnitId],
    ) -> Result<(), String> {
        let event = BattleEvent::BeforeAttackHit;
        if !self.observes_selection() || self.event_depth != 0 || self.attack.owner != Some(actor) {
            return Ok(());
        }
        for &victim in victims {
            if self.units[actor].ally != self.units[victim].ally
                && self.can_hit(victim)
                && self.attack.announced_targets.record_once(victim)
            {
                if self.listeners.observes(BattleEvent::ActionTargetResolved)
                    && self.acting_unit() == Some(actor)
                {
                    self.action_targets.record_once(victim);
                }
                self.attack_event(event, actor, action, Some(victim))?;
            }
        }
        Ok(())
    }

    /// 事件回调可能改变其他目标的生存状态，逐个结算时只跳过已退场的目标。
    /// 在原敌人身上读写状态，伤害等选敌效果仍会排除转阶段中的零生命单位。
    pub(in crate::engine) fn resolve_action_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        for pos in 0..self.action_targets.len() {
            let target = self.action_targets[pos];
            if self.units[target].alive() || self.pending_phases.contains(&target) {
                // 一次施放可有多个独立攻击帧；最后一帧的命中统计不代表整次施放。
                self.dispatch_action_event(
                    BattleEvent::ActionTargetResolved,
                    actor.into(),
                    action,
                    Some(target),
                )?;
            }
        }
        self.action_targets.clear();
        Ok(())
    }

    fn attack_event(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        if !self.listeners.observes(event) {
            return Ok(());
        }
        let AttackIdentity { source, subject } = self.attack_identity(actor);
        let front_hit = event == BattleEvent::AttackCompleted
            && !self.units[actor].ally
            && self.attack.targets.iter().any(|&i| {
                let unit = &self.units[i];
                unit.ally && unit.alive() && unit.on_row(BattleRow::Front)
            });
        self.dispatch_event(
            event,
            Some(subject),
            Some(action),
            front_hit.then_some(Reaction::FrontAttacked),
            self.attack_event_context(source, target),
        )
    }

    fn start_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        explicit: Option<&[Effect]>,
    ) -> Result<(), String> {
        self.attack_serial += 1;
        self.attack.original_target = self.bound_target;
        if let Some(id) = action.action().filter(|_| self.event_depth == 0) {
            self.companions.attack_start(actor, id, self.bound_target);
        }
        self.attack.snapshot = Some(state::AttackSnapshot {
            id: self.attack_serial,
            damage_total: 0.,
            toughness_loss: std::mem::take(&mut self.attack.opening_toughness_loss),
            ..Default::default()
        });
        self.attack_event(BattleEvent::AttackStart, actor, action, self.bound_target)?;
        if self.observes_selection()
            && self.event_depth == 0
            && self.attack.boundary != AttackBoundary::Listener
        {
            self.announce_attack_selection(actor, action, explicit)?;
        }
        Ok(())
    }

    /// 隐式攻击的开始回调可能召回连携搭档，须在抽取属性与后续目标前检查。
    pub(in crate::engine) fn ensure_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        if self.attack.snapshot.is_some() {
            return Ok(true);
        }
        self.start_attack(actor, action, None)?;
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
        actor: UnitId,
        action: EffectOrigin<'_>,
        opened: bool,
    ) -> Result<(), String> {
        self.end_segment_at(actor, action, opened, self.bound_target)
    }

    /// 弹射上报本段落点，动作与攻击边界仍使用原绑定。
    pub(super) fn end_segment_at(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        opened: bool,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        if !opened {
            return Ok(());
        }
        self.attack.in_segment = false;
        self.attack_event(BattleEvent::AttackSegmentEnd, actor, action, target)
    }

    /// 外层攻击以外的标记单独通知。所属攻击尚未开始时，保留后续自动收尾。
    pub(super) fn finish_attack_marker(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if !self.attack.is_current(actor, self.event_depth) {
            return self.dispatch_attack_marker(actor.into(), action);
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
        self.finish_attack_group(actor, action)
    }

    /// 顶层手动标记后若只剩资源、状态等效果，在执行它们之前通知完整攻击。
    /// 子效果内的标记需要等外层循环与选人结束，才能确定全部命中。
    pub(in crate::engine) fn apply_attack_effects(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.apply_attack_chunk(actor, action, effects, &[])
    }

    /// 后面还有攻击效果时，各组选敌沿用同一攻击帧。剩余效果只改资源或状态时，
    /// 在最后一次攻击标记处收尾，允许调用方在下一个决策中看到监听结果。
    pub(in crate::engine) fn apply_attack_chunk(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
        following: &[Effect],
    ) -> Result<(), String> {
        if self.attack.completed
            || (self.listeners.performers.attacks.is_empty()
                && !self.listeners.observes(BattleEvent::AttackCompleted))
        {
            return self.apply_effects(actor, action, effects);
        }
        let end = effects
            .iter()
            .rposition(Effect::can_extend_attack)
            .map_or(0, |i| i + 1);
        if !following.is_empty() && (end == 0 || following.iter().any(Effect::can_extend_attack)) {
            return self.apply_effects(actor, action, effects);
        }
        let (body, tail) = effects.split_at(end);
        self.apply_effects(actor, action, body)?;
        if self.attack.boundary == AttackBoundary::Manual {
            self.complete_attack(actor, action)?;
        }
        self.apply_effects(actor, action, tail)
    }

    pub(in crate::engine) fn finish_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.attack.boundary != AttackBoundary::Manual {
            self.finish_attack_group(actor, action)?;
        }
        self.complete_attack(actor, action)
    }

    /// 一次完整攻击共用命中名单。先结算附伤，再让完成事件看到各组命中过的状态。
    fn complete_attack(&mut self, actor: UnitId, action: EffectOrigin<'_>) -> Result<(), String> {
        if self.attack.completed {
            return Ok(());
        }
        self.attack.completed = true;
        self.performer_attack_completed(actor, action)?;
        if !self.listeners.observes(BattleEvent::AttackCompleted) {
            return Ok(());
        }
        self.attack
            .hit_modifiers
            .append(&mut self.attack.prior_hit_modifiers);
        self.dispatch_attack_finish(BattleEvent::AttackCompleted, actor, action)
    }

    fn dispatch_attack_finish(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 嵌套攻击切换整帧。当前帧仅允许追加，故原始名单始终是这段前缀。
        let count = self.attack.targets.len();
        self.attack.finished_len = Some(count);
        let target = if event == BattleEvent::AttackCompleted {
            self.attack.original_target
        } else {
            self.bound_target
        };
        let result = self.attack_event(event, actor, action, target);
        self.attack.targets.truncate(count);
        self.attack.finished_len = None;
        result
    }

    /// 每组先结算超击破和角色奖励，再通知 AfterAttack 和本组受击者。
    fn finish_attack_group(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        debug_assert!(self.attack.is_current(actor, self.event_depth));
        debug_assert!(self.attack.snapshot.is_some() && self.attack.finished_len.is_none());
        self.finish_group_super_breaks(actor, action)?;
        if let Some(id) = action.action().filter(|_| self.event_depth == 0) {
            Links::dispatch(self, LinkEvent::GroupEnd(actor, id))?;
        }
        let insert_hit = std::mem::take(&mut self.attack.insert_hit);
        self.attack.any_insert_hit |= insert_hit;
        if self.current_summon.is_none() {
            self.performer_event(
                actor,
                action,
                crate::engine::performers::AttackEnd(insert_hit),
            )?;
        }
        if self.listeners.observes(BattleEvent::AfterAttack) {
            self.dispatch_attack_finish(BattleEvent::AfterAttack, actor, action)?;
            if self.attack.boundary == AttackBoundary::Manual {
                self.finish_group_modifiers();
            }
        }
        self.attack.group_primary_hit = None;
        if let Some(mut segment) = self.attack.segment_targets.as_mut().map(std::mem::take) {
            if self.observes_received_attack() {
                let source = self.attack_source(actor);
                for &(recipient, damage) in &segment {
                    if self.units[recipient].alive() {
                        self.dispatch_received_attack(source, recipient, action, damage)?;
                    }
                }
            }
            self.dispatch_front_attacks(actor, action, &segment)?;
            segment.clear();
            self.attack.hit_shields.clear();
            self.attack.segment_targets = Some(segment);
        }
        // 组末监听可以追加计作命中的伤害。把它归入整次攻击，并在下一组开始前取走。
        self.attack.any_insert_hit |= std::mem::take(&mut self.attack.insert_hit);
        self.attack.blocked_targets.clear();
        Ok(())
    }

    /// 下一组只看新命中的状态，完整攻击还要看到各组曾命中过的状态。
    fn finish_group_modifiers(&mut self) {
        self.attack.group_marks.clear();
        if !self.listeners.observes(BattleEvent::AttackCompleted) {
            self.attack.hit_modifiers.clear();
            return;
        }
        for id in self.attack.hit_modifiers.drain(..) {
            self.attack.prior_hit_modifiers.record_once(id);
        }
    }

    pub(super) fn attack_scope(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        mode: Scope<'_>,
    ) -> Result<(), String> {
        let frame = AttackFrame {
            owner: Some(actor),
            depth: self.event_depth,
            linked: matches!(mode, Scope::Linked(_)) || self.is_linked_actor(actor),
            boundary: match mode {
                Scope::Explicit(_) | Scope::Linked(_) => AttackBoundary::Instance,
                Scope::Listener(_) => AttackBoundary::Listener,
            },
            segment_targets: self.attack.segment_targets.as_ref().map(|_| Vec::new()),
            ..Default::default()
        };
        let mut parent = std::mem::replace(&mut self.attack, frame);
        let result = self.with_damage_context(Default::default(), |state| {
            state.damage_context.begin_attack();
            match mode {
                Scope::Explicit(effects) | Scope::Linked(effects) => state
                    .start_attack(actor, action, Some(effects))
                    .and_then(|()| state.apply_effects(actor, action, effects))
                    .and_then(|()| state.finish_attack(actor, action)),
                // 当前效果已经过递归和步数检查。
                Scope::Listener(effect) => state.apply_effect_inner(actor, action, effect),
            }
        });
        // 攻击者可从收尾回调追加命中的目标中随机选人。
        if matches!(mode, Scope::Listener(_))
            && parent.finished_len.is_some()
            && parent.owner == Some(actor)
        {
            for &target in &self.attack.targets {
                parent.targets.record_once(target);
            }
        }
        self.attack = parent;
        result
    }
}
