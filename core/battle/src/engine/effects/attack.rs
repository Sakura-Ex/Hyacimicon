//! 动作按需建立隐式攻击。显式攻击和监听器产生的伤害分别保存自己的命中名单。
use super::*;
use crate::engine::resolution_batch::BatchEntries;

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

pub(super) enum Scope<'a> {
    Explicit(&'a [Effect]),
    Linked(&'a [Effect]),
    Listener(Entered<'a>),
}

/// 动作或顺序子列表的返回位置。首次检查后缓存最后一个依赖攻击帧的节点边界。
pub(super) struct ActionTail<'a> {
    effects: &'a [Effect],
    following: &'a [Effect],
    independent_from: Option<usize>,
}

impl<'a> ActionTail<'a> {
    pub(super) fn new(effects: &'a [Effect], following: &'a [Effect]) -> Self {
        Self {
            effects,
            following,
            independent_from: None,
        }
    }

    /// 游标只向前移动。外层还有命中时，任何子列表都不能先交付攻击完成事件。
    pub(super) fn independent_after(&mut self, rules: &Mechanics, from: usize) -> bool {
        let first = self.independent_from.get_or_insert_with(|| {
            let needs_frame = |effect: &Effect| !effect.can_follow_attack(rules);
            if self.following.iter().any(needs_frame) {
                return self.effects.len() + 1;
            }
            self.effects[from..]
                .iter()
                .rposition(needs_frame)
                .map_or(from, |last| from + last + 1)
        });
        from >= *first
    }

    /// 在收组后或插入结算点检查余下任务。仍有命中时沿用当前帧到后续节点。
    /// 跨决策的任务只参与尾段判定，选人和随机抽取仍由提交后的执行器负责。
    pub(super) fn arrive<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        action: EffectOrigin<'_>,
        index: usize,
        root: bool,
    ) -> Result<(), String> {
        let checkpoint = matches!(self.effects.get(index), Some(Effect::ResolveAttackInserts))
            && state.attack.snapshot().is_some()
            && state.checkpoint_cast(actor).is_some();
        if (checkpoint || (root && state.attack.between_groups()))
            && self.independent_after(state.rules(), index)
        {
            state.finish_action_attack(actor, action)?;
        }
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 监听器沿用外层攻击帧时仍按自身的执行资格结算。
    #[inline]
    pub(in crate::engine) fn is_linked_actor(&self, actor: UnitId) -> bool {
        self.attack.linked() && self.attack.is_current(actor, self.event_depth)
    }

    /// 每次子操作前按当前执行者、响应和联动资格复查。
    #[inline]
    pub(in crate::engine) fn for_each_active<T>(
        &mut self,
        actor: UnitId,
        items: impl IntoIterator<Item = T>,
        mut step: impl FnMut(&mut Self, T) -> Result<(), String>,
    ) -> Result<(), String> {
        let run = |state: &mut Self| {
            for item in items {
                if !state.can_resume_effects(actor) {
                    break;
                }
                step(state, item)?;
            }
            Ok(())
        };
        if self.attack.depth() != self.event_depth {
            self.with_listener_aliases(run)
        } else {
            run(self)
        }
    }

    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        self.attack
            .snapshot()
            .filter(|_| self.attack.depth() == self.event_depth)
    }

    pub(in crate::engine) fn observes_selection(&self) -> bool {
        self.listeners.observes(BattleEvent::BeforeAttackHit)
            || self.listeners.observes(BattleEvent::ActionTargetResolved)
    }

    /// 同一段先通知所有新目标，再逐人结算。动态段展开后的单体伤害复用本次通知。
    pub(in crate::engine) fn before_attack_hits(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        victims: &[UnitId],
    ) -> Result<(), String> {
        let event = BattleEvent::BeforeAttackHit;
        if !self.observes_selection() || self.event_depth != 0 || self.attack.owner() != Some(actor)
        {
            return Ok(());
        }
        for &victim in victims {
            // 上一个目标的监听可能让出手者换命。先复查，再写入攻击和施放的去重名单。
            if !self.attack_source_current() {
                break;
            }
            if self.units[actor].ally != self.units[victim].ally
                && self.can_hit(victim)
                && self.attack.claim_announcement(victim)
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

    /// 预告成立后归整次施放所有。原攻击中断仍按登记顺序通知，逐人跳过已退场的目标。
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
        let AttackIdentity { source, subject } =
            self.attack.identity().ok_or("missing attack identity")?;
        let front_hit = event == BattleEvent::AttackCompleted
            && !self.units[actor].ally
            && self.attack.targets().iter().any(|&i| {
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

    fn start_attack(&mut self, actor: UnitId, action: EffectOrigin<'_>) -> Result<(), String> {
        if let Some(id) = action.action().filter(|_| self.event_depth == 0) {
            self.companions.attack_start(actor, id, self.bound_target());
        }
        self.start_unit_attack(self.bound_target())?;
        self.attack_event(BattleEvent::AttackStart, actor, action, self.bound_target())?;
        if self.attack_source_current()
            && self.observes_selection()
            && self.event_depth == 0
            && !self.attack.listener()
        {
            self.announce_attack_selection(actor, action)?;
        }
        Ok(())
    }

    /// 开帧触发监听和选人预告后，先核对原执行者，再进行后续求值和抽样。弹射首段仍先选人。
    pub(super) fn begin_effect_attack(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        let executor = self.execution_actor(actor);
        if self.attack.snapshot().is_none() {
            self.start_attack(actor, action)?;
        }
        Ok(self.attack_source_current() && executor.can_continue(self))
    }

    pub(in crate::engine) fn notify_segment_end(
        &mut self,
        end: combat::AttackEnd<'_>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let (actor, action) = end.into_parts();
        self.attack_event(BattleEvent::AttackSegmentEnd, actor, action, target)
    }

    /// 执行完整动作列表。分段动作由同一入口保留下一次决策后的任务。
    pub(in crate::engine) fn apply_attack_effects(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
    ) -> Result<(), String> {
        self.apply_attack_chunk(actor, action, effects, &[], None)
    }

    /// 一次执行保留同一份脚本游标，续选输入只交给首项。
    pub(in crate::engine) fn apply_attack_chunk(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effects: &[Effect],
        following: &[Effect],
        input: Option<SegmentInput>,
    ) -> Result<(), String> {
        self.run_script(actor, action, effects, Script::Action { input, following })
    }

    /// 完整攻击先结算附伤，再让完成事件看到各组命中过的状态。
    pub(in crate::engine) fn notify_attack_completed(
        &mut self,
        end: combat::AttackEnd<'_>,
    ) -> Result<(), String> {
        let (actor, action) = end.into_parts();
        self.performer_attack_completed(actor, action)?;
        if !self.listeners.observes(BattleEvent::AttackCompleted) {
            return Ok(());
        }
        self.dispatch_attack_finish(BattleEvent::AttackCompleted, actor, action)
    }

    fn dispatch_attack_finish(
        &mut self,
        event: BattleEvent,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let target = if event == BattleEvent::AttackCompleted {
            self.attack.original_target()
        } else {
            self.bound_target()
        };
        self.with_finish_targets(|state| state.attack_event(event, actor, action, target))
    }

    /// 转化和联动结算后发放组末奖励并通知 AfterAttack。返回后由所属帧通知受击者。
    pub(in crate::engine) fn notify_group_end(
        &mut self,
        end: combat::AttackEnd<'_>,
        insert_hit: bool,
    ) -> Result<(), String> {
        let (actor, action) = end.into_parts();
        debug_assert!(self.attack.is_current(actor, self.event_depth));
        debug_assert!(self.attack.snapshot().is_some() && !self.attack.finishing());
        if self.current_summon.is_none() {
            self.performer_event(
                actor,
                action,
                crate::engine::performers::AttackEnd(insert_hit),
            )?;
        }
        if self.listeners.observes(BattleEvent::AfterAttack) {
            self.dispatch_attack_finish(BattleEvent::AfterAttack, actor, action)?;
        }
        Ok(())
    }

    pub(super) fn attack_scope(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        mode: Scope<'_>,
    ) -> Result<(), String> {
        let linked = matches!(mode, Scope::Linked(_)) || self.is_linked_actor(actor);
        match mode {
            Scope::Explicit(effects) | Scope::Linked(effects) => {
                self.with_instance_attack(actor, action, linked, |state| {
                    state.run_script(actor, action, effects, Script::Instance)
                })
            }
            // 当前效果已经过递归和步数检查。
            Scope::Listener(entered) => self.with_listener_attack(actor, linked, |state| {
                state.resolve_effect(actor, action, entered)
            }),
        }
    }
}
