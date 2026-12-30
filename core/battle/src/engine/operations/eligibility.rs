//! 一次只读选人共用施放者与对方阵列。借用结束后才能结算效果、改变阵列或推进时间。
use super::*;
use action::Opening;

/// 起手、独立队员条件和动作内重选各自决定选人规则。只读借用将窗口限制在当前战场。
#[derive(Clone, Copy)]
pub(in crate::engine) enum SelectionRole {
    Enemy,
    Ally,
    Segment,
    Party,
    FirstRead,
}

/// 起手和分段由动作槽选人。普通效果没有动作槽，独立评分忽略嘲讽。
pub(super) enum EnemyChoice {
    Segment,
    Immediate,
    Score,
}

enum Requirement {
    Action(SelectionRole, ActionId),
    Effect { primary: bool },
}

pub(in crate::engine) struct TargetWindow<'s, 'a, F> {
    query: TargetQuery<'s, 'a, F>,
    requirement: Requirement,
    side: bool,
    forced: Option<UnitId>,
}

impl<'s, F: DamageFormula> TargetWindow<'s, '_, F> {
    pub(in crate::engine) fn forced(&self) -> Option<UnitId> {
        self.forced
    }

    /// 既有绑定复查原实例的资格。强制指向只约束本次新选择。
    pub(in crate::engine) fn retains(&self, target: UnitId) -> bool {
        let state = self.query.state;
        let actor = self.query.actor;
        state.units[target].ally == self.side
            && self.query.selectable(target)
            && match self.requirement {
                Requirement::Effect { primary } => !primary || state.allows_enemy_primary(target),
                Requirement::Action(SelectionRole::Party, _) => {
                    state.is_participating_character(target)
                }
                Requirement::Action(SelectionRole::Ally, id) => {
                    state.ally_rule_matches(actor, id, target)
                }
                Requirement::Action(SelectionRole::Segment, id) => {
                    state.can_choose_primary(actor, id, target)
                }
                Requirement::Action(SelectionRole::Enemy | SelectionRole::FirstRead, id) => {
                    state.enemy_rule_matches(actor, id, target)
                }
            }
    }

    pub(in crate::engine) fn contains(&self, target: UnitId) -> bool {
        self.forced.is_none_or(|i| i == target) && self.retains(target)
    }

    pub(in crate::engine) fn candidates(self) -> impl Iterator<Item = UnitId> + 's {
        self.query
            .state
            .field
            .side(self.side)
            .iter()
            .copied()
            .filter(move |&i| self.contains(i))
    }
}

pub(in crate::engine) struct TargetQuery<'s, 'a, F> {
    pub(super) state: &'s State<'a, F>,
    pub(super) actor: UnitId,
    pub(super) action: Option<ActionId>,
    /// 主阵列为 None，副阵列使用所属敌人的规则编号。
    formation: Option<UnitId>,
}

impl<'s, F: DamageFormula> TargetQuery<'s, '_, F> {
    fn in_formation(&self, i: UnitId) -> bool {
        let state = self.state;
        let u = &state.units[i];
        u.position != Some(BattlePosition::Beyond)
            && (u.ally == state.units[self.actor].ally
                || (u.position != Some(BattlePosition::Support)
                    && state.formation_of(i, None) == self.formation))
    }

    pub(in crate::engine) fn selectable(&self, i: UnitId) -> bool {
        self.state.units[i].alive() && self.allowed(i)
    }

    pub(super) fn allowed(&self, i: UnitId) -> bool {
        self.in_formation(i) && !self.state.units[i].modifiers.restricted(Permission::Target)
    }

    /// 已确定的攻击落点可保留到死亡结算，新的随机或评分选人仍要求存活。
    pub(super) fn attack_target(&self, i: UnitId) -> bool {
        self.state.can_hit(i) && self.allowed(i)
    }

    pub(in crate::engine) fn candidates(self, ally: bool) -> impl Iterator<Item = UnitId> + 's {
        self.state
            .field
            .side(ally)
            .iter()
            .copied()
            .filter(move |&i| self.selectable(i))
    }

    /// 群攻命中当前技能阵列的所有可选敌人。主目标的来源标记和嘲讽不限制群攻范围。
    pub(in crate::engine) fn opponents(self) -> impl Iterator<Item = UnitId> + 's {
        let side = !self.state.units[self.actor].ally;
        self.candidates(side)
    }

    /// 准备输入尚未开始施放，也按主动战技选人。召唤轴和控制者提供的固定动作没有本人动作槽。
    fn selecting_for_action(&self) -> bool {
        let state = self.state;
        state.event_depth == 0
            && !state.in_target_response()
            && (state.preparing == Some(self.actor)
                || state.caster_action(self.actor).is_some_and(|active| {
                    active.source.slot().is_some() && active.kind.is_active()
                }))
    }

    /// 扩散评分只读取有阵位的敌人，按与全体效果相同的顺序裁决同分。
    pub(super) fn opposing_formation(self) -> Targets {
        let state = self.state;
        state.by_formation(
            self.opponents()
                .filter(|&i| state.units[i].position.is_some()),
        )
    }

    fn active_taunt_source(&self) -> Option<UnitId> {
        if !self.selecting_for_action() || self.state.current_summon.is_some() {
            return None;
        }
        self.taunt_sources().next()
    }

    /// 按状态顺序从后向前列出当前阵列可选的嘲讽来源。
    fn taunt_sources(&self) -> impl Iterator<Item = UnitId> + '_ {
        let actor = &self.state.units[self.actor];
        actor.modifiers.instances.iter().rev().filter_map(move |m| {
            let source = m.state.source;
            (m.positive(Property::ForcedTaunt)
                && self.state.units[source].ally != actor.ally
                && self.selectable(source)
                && self.state.allows_enemy_primary(source))
            .then_some(source)
        })
    }

    fn forced_primary(&self) -> Option<UnitId> {
        let id = self.action?;
        let state = self.state;
        let selection = state.selection(self.actor, id);
        if !selection.targets.tauntable()
            || state.targets_allies(self.actor, id)
            || !state.action_table(self.actor).get(id).kind.is_active()
        {
            return None;
        }
        self.eligible_taunt_source(id)
    }

    /// 施放与受控首击都按当前动作的资格逐个检查嘲讽来源。
    fn eligible_taunt_source(&self, id: ActionId) -> Option<UnitId> {
        self.taunt_sources()
            .find(|&source| self.state.enemy_rule_matches(self.actor, id, source))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 按绑定实例查询，保留死亡回调和实际释放阵位之间的区别。
    pub(in crate::engine) fn unit_life_state(&self, id: UnitId) -> Option<UnitLifeState> {
        let unit = &self.units[id];
        unit.entry?;
        if unit.position.is_none() {
            return Some(UnitLifeState::Departed);
        }
        if unit.absent {
            return None;
        }
        Some(if unit.alive() {
            UnitLifeState::Alive
        } else if self.pending_target_on_field(id) {
            UnitLifeState::PendingDeath
        } else {
            UnitLifeState::Down
        })
    }

    /// 共生部位保留自己的阵位和状态，待死亡标记由生命池持有者维护。
    pub(in crate::engine) fn pending_target_on_field(&self, id: UnitId) -> bool {
        let unit = &self.units[id];
        unit.entry.is_some()
            && !unit.absent
            && self.units[self.hp_recipient(id)].pending_zero_on_field()
    }

    /// 施放者与当次联动搭档共用动作槽。监听器和能力回调独立选人。
    pub(super) fn selection_slot(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Option<(UnitId, ActionId)> {
        let active = self.current_action?;
        if self.event_depth != 0
            || self.in_target_response()
            || (active.actor() != actor && !self.is_linked_actor(actor))
            || !action
                .action()
                .is_some_and(|name| self.listeners.names.same(name, &active.definition.id))
        {
            return None;
        }
        Some((active.actor(), active.source.slot()?))
    }

    /// 重新点名按原动作的阵列、权限和嘲讽选敌，命中时仍由实际出手者检查可达性。
    pub(super) fn enemy_window(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        choice: EnemyChoice,
    ) -> TargetWindow<'_, 'a, F> {
        let segment = matches!(choice, EnemyChoice::Segment);
        if segment {
            if let Some((caster, id)) = self.selection_slot(actor, action) {
                return self.target_window(caster, id, SelectionRole::Segment);
            }
        }
        let query = self.active_targets(actor);
        let primary = segment && query.selecting_for_action();
        let forced = match choice {
            EnemyChoice::Score => None,
            EnemyChoice::Immediate | EnemyChoice::Segment => query.active_taunt_source(),
        };
        TargetWindow {
            query,
            requirement: Requirement::Effect { primary },
            side: !self.units[actor].ally,
            forced,
        }
    }

    /// 实际出手者复查选定的攻击落点。普通效果和表达式仍可引用同一对象。
    pub(in crate::engine) fn context_target_valid(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: UnitId,
        validity: TargetValidity,
    ) -> bool {
        if validity == TargetValidity::Impact {
            match self.target_context().frame.map(|f| f.impact) {
                Some(state::ContextImpact::Enemy) => {
                    return self.can_hit_bound_enemy(actor, target)
                }
                Some(state::ContextImpact::Primary) => {
                    return self.can_use_bound_target(actor, action, target)
                }
                Some(state::ContextImpact::Reference) | None => {}
            }
        }
        validity.accepts(self, target)
    }

    /// 已选定的普通敌方落点由出手者检查存活范围、当前阵列和禁选，保留待死亡命中范围。
    pub(in crate::engine) fn can_hit_bound_enemy(&self, actor: UnitId, target: UnitId) -> bool {
        self.units[target].ally != self.units[actor].ally
            && self.active_targets(actor).attack_target(target)
    }

    pub(in crate::engine) fn active_targets(&self, actor: UnitId) -> TargetQuery<'_, 'a, F> {
        self.target_query(actor, None)
    }

    /// 选招时传入候选动作类别，施放中沿用当前动作。
    pub(super) fn target_query(
        &self,
        actor: UnitId,
        pending: Option<ActionKind>,
    ) -> TargetQuery<'_, 'a, F> {
        let kind = pending
            .or_else(|| self.caster_action(actor).map(|a| a.kind))
            .or_else(|| (self.preparing == Some(actor)).then_some(ActionKind::Skill));
        TargetQuery {
            state: self,
            actor,
            action: None,
            formation: self.formation_of(actor, kind),
        }
    }

    pub(in crate::engine) fn action_targets(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> TargetQuery<'_, 'a, F> {
        TargetQuery {
            action: Some(id),
            ..self.target_query(actor, Some(self.action_table(actor).get(id).kind))
        }
    }

    pub(in crate::engine) fn selectable(&self, actor: UnitId, i: UnitId) -> bool {
        self.active_targets(actor).selectable(i)
    }

    pub(in crate::engine) fn target_window(
        &self,
        actor: UnitId,
        id: ActionId,
        role: SelectionRole,
    ) -> TargetWindow<'_, 'a, F> {
        let query = self.action_targets(actor, id);
        let ally = self.units[actor].ally;
        let (side, forced) = match role {
            SelectionRole::Ally => (ally, None),
            SelectionRole::Party => (true, None),
            SelectionRole::Segment => (!ally, query.active_taunt_source()),
            // 条件分支首次使用主目标时，整招可能没有静态嘲讽标记。
            SelectionRole::FirstRead => (!ally, query.eligible_taunt_source(id)),
            SelectionRole::Enemy => (!ally, query.forced_primary()),
        };
        TargetWindow {
            query,
            requirement: Requirement::Action(role, id),
            side,
            forced,
        }
    }

    pub(in crate::engine) fn opening_window(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> TargetWindow<'_, 'a, F> {
        let role = if self.selection(actor, id).opening == Opening::Ally {
            SelectionRole::Ally
        } else {
            SelectionRole::Enemy
        };
        self.target_window(actor, id, role)
    }

    pub(super) fn segment_window(
        &self,
        actor: UnitId,
        id: ActionId,
        effect: &Effect,
    ) -> TargetWindow<'_, 'a, F> {
        let role = if matches!(effect, Effect::ChoosePartyMember { .. }) {
            SelectionRole::Party
        } else {
            SelectionRole::Segment
        };
        self.target_window(actor, id, role)
    }

    /// 没有起手中心的动作仍可独立要求队员在场。选友时由同一位候选满足全部点名条件。
    pub(in crate::engine) fn opening_targets_available(&self, actor: UnitId, id: ActionId) -> bool {
        let selection = self.selection(actor, id);
        if selection.opening.required()
            && self.opening_window(actor, id).candidates().next().is_none()
        {
            return false;
        }
        if selection.required_enemy_mark.is_some()
            && selection.opening != Opening::Enemy
            && self
                .target_window(actor, id, SelectionRole::Enemy)
                .candidates()
                .next()
                .is_none()
        {
            return false;
        }
        selection.opening == Opening::Ally
            || !self.requires_eligible_ally(actor, id)
            || self
                .target_window(actor, id, SelectionRole::Ally)
                .candidates()
                .next()
                .is_some()
    }

    pub(in crate::engine) fn front_only(&self, actor: UnitId, id: ActionId) -> bool {
        let selection = self.selection(actor, id);
        selection.ally.is_some_and(|rule| rule.front_only)
            || (selection.profile.friendly_primary
                && self.units[actor].position == Some(BattlePosition::Beyond)
                && self.memosprite_owner(actor).is_some())
    }

    /// 队友和前排限制可独立用于选招，也适用于已提交的友方主目标。
    pub(super) fn requires_eligible_ally(&self, actor: UnitId, id: ActionId) -> bool {
        self.selection(actor, id).requires_teammate() || self.front_only(actor, id)
    }

    fn enemy_rule_matches(&self, actor: UnitId, id: ActionId, target: UnitId) -> bool {
        let selection = self.selection(actor, id);
        !selection.profile.friendly_primary
            && self.can_choose_primary(actor, id, target)
            && selection
                .required_enemy_mark
                .is_none_or(|mark| self.units[target].modifiers.has_source(mark, actor))
    }

    /// 从本阵营候选中检查队员、前排和忆灵。独立在场要求与友方点名共用这些规则。
    pub(super) fn ally_rule_matches(&self, actor: UnitId, id: ActionId, target: UnitId) -> bool {
        let selection = self.selection(actor, id);
        let front_only = self.front_only(actor, id);
        if front_only && !self.units[target].on_row(BattleRow::Front) {
            return false;
        }
        if selection.requires_teammate() {
            return target != actor && self.is_participating_character(target);
        }
        if selection.ally.is_some_and(|rule| rule.merge_memosprite)
            && self.memosprite_owner(target).is_some_and(|owner| {
                self.selectable(actor, owner)
                    && (!front_only || self.units[owner].on_row(BattleRow::Front))
            })
        {
            return false;
        }
        !front_only
            || self.units[actor].position != Some(BattlePosition::Beyond)
            || self.is_participating_character(target)
    }

    /// 仅主动选取敌方主目标时检查隐身，范围内的邻位和随机命中仍沿用可选阵列。
    pub(in crate::engine) fn can_choose_primary(
        &self,
        actor: UnitId,
        id: ActionId,
        target: UnitId,
    ) -> bool {
        self.units[actor].ally == self.units[target].ally
            || !self.action_table(actor).get(id).kind.is_active()
            || self.allows_enemy_primary(target)
    }

    fn allows_enemy_primary(&self, target: UnitId) -> bool {
        !self.units[target]
            .modifiers
            .restricted(Permission::PrimaryTarget)
    }

    fn formation_of(&self, i: UnitId, redirect: Option<ActionKind>) -> Option<UnitId> {
        let u = &self.units[i];
        if !u.ally {
            return self.reserve_formation(u.spec.rule_id);
        }
        let formations = &self.rules().detached_formations;
        if formations.is_empty() {
            return None;
        }
        if let Some(kind) = redirect {
            for (&owner, rule) in formations {
                if rule.redirect.contains(&kind)
                    && self.living_side(false).any(|enemy| {
                        let u = &self.units[enemy];
                        matches!(u.position, Some(BattlePosition::Line { .. }))
                            && self.reserve_formation(u.spec.rule_id) == Some(owner)
                    })
                {
                    return Some(owner);
                }
            }
        }
        let unit = &self.units[self.memosprite_owner_or_self(i)];
        formations.iter().find_map(|(&owner, rule)| {
            let key = self.modifier_index.resolve(&rule.participant_status)?;
            (unit.modifiers.has_source(key, owner)
                || unit
                    .form_owner
                    .is_some_and(|id| self.units[id].modifiers.has_source(key, owner)))
            .then_some(owner)
        })
    }

    /// 仅允许正在结算的插入能力继续使用已绑定的主目标。
    /// 等待期间的目标限制不影响该次施放时，其他技能、群选、邻位仍要正常选人。
    pub(in crate::engine) fn can_use_bound_target(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        i: UnitId,
    ) -> bool {
        if !self.can_hit(i) || !self.active_targets(actor).in_formation(i) {
            return false;
        }
        if !self.units[i].modifiers.restricted(Permission::Target) {
            return true;
        }
        let (Some((owner, id)), Some(name)) = (self.pending.active_effect(), action.action())
        else {
            return false;
        };
        actor == owner
            && self.bound_target() == Some(i)
            && self.selection(actor, id).ability.is_some_and(|rule| {
                rule.keep_unselectable_target
                    && self.units[actor].spec.actions.named(name).contains(&id)
            })
    }
}

impl action::Selection<'_> {
    fn requires_teammate(&self) -> bool {
        self.designation.is_some() || self.ally.is_some_and(|rule| rule.other_character)
    }
}
