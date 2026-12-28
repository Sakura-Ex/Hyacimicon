//! 动作按需建立隐式攻击。显式攻击和监听器产生的伤害分别保存自己的命中名单。
use super::*;
use state::{AttackBoundary, AttackFrame};

mod performers;

pub(super) fn starts_attack(effect: &Effect) -> bool {
    matches!(
        effect,
        Effect::Damage { .. }
            | Effect::AttackSegment { .. }
            | Effect::FixedDamage { .. }
            | Effect::MaxHpTrueDamage { .. }
            | Effect::ElationDamage { .. }
            | Effect::SplitElationDamage { .. }
            | Effect::PerformerSequence
            | Effect::PerformerArea { .. }
            | Effect::DynamicDamage { .. }
            | Effect::ElementalDamage { .. }
            | Effect::FormulaDamage { .. }
            | Effect::TraitDamage { .. }
            | Effect::DotAttack { .. }
            | Effect::DynamicElementalDamage { .. }
            | Effect::DynamicBounce { .. }
            | Effect::PreselectedVolley { .. }
    )
}

// 独立攻击使用自己的帧。附伤、击破和削韧仍可能增加当前帧累计伤害。
fn can_extend_attack(effect: &Effect) -> bool {
    extends_frame(effect, 0)
}

fn extends_frame(effect: &Effect, depth: usize) -> bool {
    // 超出执行深度时交由效果执行器报错，避免在无效子树前提前派发完成事件。
    if depth >= 64 || starts_attack(effect) {
        return true;
    }
    let nested = |effects: &[Effect]| effects.iter().any(|e| extends_frame(e, depth + 1));
    match effect {
        Effect::AttackFinish
        | Effect::AdditionalDamage { .. }
        | Effect::DerivedDamage { .. }
        | Effect::CriticalAdditionalDamage { .. }
        | Effect::ElationAdditionalDamage { .. }
        | Effect::AdditionalBreakDamage { .. }
        | Effect::Toughness { .. }
        | Effect::DynamicToughness { .. }
        | Effect::DynamicElementalToughness { .. }
        | Effect::FixedElementalToughness { .. }
        | Effect::ElementalToughness { .. }
        | Effect::ImaginaryToughness { .. }
        // 评分选敌会读取当前敌人的状态，先沿用本次攻击的目标和计分。
        | Effect::WithScoredEnemy { .. } => true,
        Effect::ChoosePartyMember { effects } | Effect::Chance { effects, .. }
        | Effect::DynamicChance { effects, .. }
        | Effect::Limited { effects, .. }
        | Effect::WithDynamicScope { effects, .. }
        | Effect::WithAttackTypeAlias { effects, .. }
        | Effect::ForEachAttackTarget { effects }
        | Effect::WithTargets { effects, .. }
        | Effect::WithEnemyTargets { effects, .. }
        | Effect::Repeat { effects, .. } => nested(effects),
        Effect::RetargetAttackRandom {
            effects,
            empty_effects,
        } => nested(effects) || nested(empty_effects),
        Effect::Conditional {
            then_effects,
            else_effects,
            ..
        } => nested(then_effects) || nested(else_effects),
        Effect::RequestCounterOnAllyAttacked { on_queued, .. }
        | Effect::RequestFrontCounterOnAllyAttacked { on_queued, .. } => nested(on_queued),
        _ => false,
    }
}

#[derive(Clone, Copy)]
pub(super) enum Scope<'a> {
    Explicit(&'a [Effect]),
    Linked(&'a [Effect]),
    Listener(&'a Effect),
}

impl<F: DamageFormula> State<'_, F> {
    /// 可控召唤物沿用当前主人的单位身份，一次性召唤物独立提供伤害来源。
    pub(super) fn attack_source(&self, actor: UnitId) -> Source {
        if let Some(i) = self.current_summon {
            let summon = &self.summons[i.0];
            if !summon.controlled
                && matches!(summon.action.effects.last(), Some(Effect::DismissSummon))
            {
                return Source::Axis(summon.axis);
            }
        }
        actor.into()
    }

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
        if self.is_linked_actor(actor) {
            return self.for_each_linked(actor, items, step);
        }
        let run = |state: &mut Self| items.into_iter().try_for_each(|item| step(state, item));
        if self.attack.depth != self.event_depth {
            return self.with_listener_aliases(run);
        }
        run(self)
    }

    #[cold]
    fn for_each_linked<T>(
        &mut self,
        actor: UnitId,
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

    pub(in crate::engine) fn has_attack_listener(&self, event: BattleEvent) -> bool {
        self.listeners.observes(event)
    }

    fn observes_selection(&self) -> bool {
        self.has_attack_listener(BattleEvent::BeforeAttackHit)
            || self.has_attack_listener(BattleEvent::ActionTargetResolved)
    }

    /// 同一段先通知所有新目标，再逐人结算。动态段展开后的单体伤害复用本次通知。
    pub(in crate::engine) fn before_attack_hits(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        victims: &[UnitId],
    ) -> Result<(), String> {
        let event = BattleEvent::BeforeAttackHit;
        if !self.observes_selection() || self.event_depth != 0 || self.attack.owner != Some(actor) {
            return Ok(());
        }
        for &victim in victims {
            if self.units[actor.index()].ally != self.units[victim.index()].ally
                && self.units[victim.index()].alive()
                && !self.attack.announced_targets.contains(&victim)
            {
                self.attack.announced_targets.push(victim);
                if self.has_attack_listener(BattleEvent::ActionTargetResolved)
                    && self.acting_unit() == Some(actor)
                    && !self.action_targets.contains(&victim)
                {
                    self.action_targets.push(victim);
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        for pos in 0..self.action_targets.len() {
            let target = self.action_targets[pos];
            if self.units[target.index()].alive() || self.pending_phases.contains(&target) {
                // 一次施放可有多个独立攻击帧；最后一帧的命中统计不代表整次施放。
                let source = Some(actor.into());
                self.dispatch_event(
                    BattleEvent::ActionTargetResolved,
                    source,
                    Some(action),
                    None,
                    EventContext {
                        source,
                        target: Some(target),
                        change: EventResult::None,
                    },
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
        action: crate::engine::EffectOrigin<'_>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        if !self.has_attack_listener(event) {
            return Ok(());
        }
        let source = self.attack_source(actor);
        // 监听和计时按召唤轴匹配一次。阵营判断和 EventSource 选人使用出手单位。
        let subject = self
            .current_summon
            .map(|id| &self.summons[id.0])
            .filter(|summon| summon.controlled)
            .map_or(source, |summon| Source::Axis(summon.axis));
        let front_hit = event == BattleEvent::AttackCompleted
            && !self.units[actor.index()].ally
            && self.attack.targets.iter().any(|&i| {
                let unit = &self.units[i.index()];
                unit.ally && unit.alive() && unit.on_row(BattleRow::Front)
            });
        self.dispatch_event(
            event,
            Some(subject),
            Some(action),
            front_hit.then_some(Reaction::FrontAttacked),
            EventContext {
                source: Some(source),
                target,
                change: self
                    .attack_snapshot()
                    .map_or(EventResult::None, EventResult::Attack),
            },
        )
    }

    fn start_attack(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        explicit: Option<&[Effect]>,
    ) -> Result<(), String> {
        self.attack_serial += 1;
        self.attack.original_target = self.bound_target;
        if let Some(id) = action.action() {
            self.character_attack_start(actor, id);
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
        action: crate::engine::EffectOrigin<'_>,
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
        action: crate::engine::EffectOrigin<'_>,
        opened: bool,
    ) -> Result<(), String> {
        self.end_segment_at(actor, action, opened, self.bound_target)
    }

    /// 弹射上报本段落点，动作与攻击边界仍使用原绑定。
    pub(super) fn end_segment_at(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
        action: crate::engine::EffectOrigin<'_>,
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
        self.finish_attack_group(actor, action)
    }

    /// 顶层手动标记后若只剩资源、状态等效果，在执行它们之前通知完整攻击。
    /// 子效果内的标记需要等外层循环与选人结束，才能确定全部命中。
    pub(in crate::engine) fn apply_attack_effects(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.apply_attack_chunk(actor, action, effects, &[])
    }

    /// 后面还有攻击效果时，各组选敌沿用同一攻击帧。剩余效果只改资源或状态时，
    /// 在最后一次攻击标记处收尾，允许调用方在下一个决策中看到监听结果。
    pub(in crate::engine) fn apply_attack_chunk(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        effects: &[Effect],
        following: &[Effect],
    ) -> Result<(), String> {
        if self.attack.completed
            || (self.listeners.performers.attacks.is_empty()
                && !self.has_attack_listener(BattleEvent::AttackCompleted))
        {
            return self.apply_effects(actor, action, effects);
        }
        let end = effects
            .iter()
            .rposition(can_extend_attack)
            .map_or(0, |i| i + 1);
        if !following.is_empty() && (end == 0 || following.iter().any(can_extend_attack)) {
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.attack.boundary != AttackBoundary::Manual {
            self.finish_attack_group(actor, action)?;
        }
        self.complete_attack(actor, action)
    }

    /// 一次完整攻击共用命中名单。先结算附伤，再让完成事件看到各组命中过的状态。
    fn complete_attack(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.attack.completed {
            return Ok(());
        }
        self.attack.completed = true;
        self.performer_attack_completed(actor, action)?;
        if !self.has_attack_listener(BattleEvent::AttackCompleted) {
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
        action: crate::engine::EffectOrigin<'_>,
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
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        debug_assert!(self.attack.is_current(actor, self.event_depth));
        debug_assert!(self.attack.snapshot.is_some() && self.attack.finished_len.is_none());
        self.finish_group_super_breaks(actor, action)?;
        if let Some(id) = action.action() {
            self.character_attack_group_end(actor, id)?;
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
        if self.has_attack_listener(BattleEvent::AfterAttack) {
            self.dispatch_attack_finish(BattleEvent::AfterAttack, actor, action)?;
            if self.attack.boundary == AttackBoundary::Manual {
                self.finish_group_modifiers();
            }
        }
        self.attack.group_primary_hit = None;
        if let Some(mut segment) = self.attack.segment_targets.as_mut().map(std::mem::take) {
            if self.observes_received_attack() {
                for &(recipient, damage) in &segment {
                    if self.units[recipient.index()].alive() {
                        self.dispatch_received_attack(actor.into(), recipient, action, damage)?;
                    }
                }
            }
            self.dispatch_front_attacks(actor, action, &segment)?;
            segment.clear();
            self.attack.hit_shields.clear();
            self.attack.segment_targets = Some(segment);
        }
        self.attack.blocked_targets.clear();
        Ok(())
    }

    /// 下一组只看新命中的状态，完整攻击还要看到各组曾命中过的状态。
    fn finish_group_modifiers(&mut self) {
        self.attack.group_marks.clear();
        if !self.has_attack_listener(BattleEvent::AttackCompleted) {
            self.attack.hit_modifiers.clear();
            return;
        }
        for id in self.attack.hit_modifiers.drain(..) {
            if !self.attack.prior_hit_modifiers.contains(&id) {
                self.attack.prior_hit_modifiers.push(id);
            }
        }
    }

    pub(super) fn attack_scope(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
                parent.insert_target(target);
            }
        }
        self.attack = parent;
        result
    }
}
