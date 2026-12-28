//! 一次只读选人共用施放者与对方阵列。借用结束后才能结算效果、改变阵列或推进时间。
use super::*;

enum Opposition {
    Any,
    /// 主阵列为 None，副阵列使用所属敌人的规则编号。
    Formation(Option<UnitId>),
}

pub(super) struct TargetQuery<'s, 'a, F> {
    state: &'s State<'a, F>,
    actor: UnitId,
    opposition: Opposition,
}

impl<'s, F: DamageFormula> TargetQuery<'s, '_, F> {
    fn in_play(&self, i: UnitId) -> bool {
        let state = self.state;
        let u = &state.units[i.index()];
        if !u.alive() || u.position == Some(BattlePosition::Beyond) {
            return false;
        }
        if u.ally == state.units[self.actor.index()].ally {
            return true;
        }
        if u.position == Some(BattlePosition::Support) {
            return false;
        }
        match self.opposition {
            Opposition::Any => true,
            Opposition::Formation(owner) => state.formation_of(i) == owner,
        }
    }

    pub(super) fn selectable(&self, i: UnitId) -> bool {
        self.in_play(i)
            && !self.state.units[i.index()]
                .modifiers
                .restricted(Permission::Target)
    }

    pub(super) fn candidates(self, ally: bool) -> impl Iterator<Item = UnitId> + 's {
        self.state
            .field
            .side(ally)
            .iter()
            .copied()
            .filter(move |&i| self.selectable(i))
    }

    pub(super) fn active_taunt_source(&self) -> Option<UnitId> {
        let active = self.state.current_action?;
        if self.state.event_depth != 0
            || self.state.current_summon.is_some()
            || active.actor != self.actor
            || matches!(active.mode, CastMode::Controlled(_))
            || !matches!(
                active.kind,
                ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
            )
        {
            return None;
        }
        self.taunt_sources().next()
    }

    /// 按状态顺序从后向前列出当前阵列可选的嘲讽来源。
    fn taunt_sources(&self) -> impl Iterator<Item = UnitId> + '_ {
        let actor = &self.state.units[self.actor.index()];
        actor.modifiers.instances.iter().rev().filter_map(move |m| {
            let source = m.state.source;
            (m.values
                .iter()
                .any(|&(p, v)| p == Property::ForcedTaunt && v > 0.)
                && self.state.units[source.index()].ally != actor.ally
                && self.selectable(source))
            .then_some(source)
        })
    }

    pub(super) fn forced_primary(&self, id: ActionId) -> Option<UnitId> {
        let state = self.state;
        let actor = self.actor;
        let action = state.units[actor.index()].spec.actions.get(id);
        if !matches!(
            action.kind,
            ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
        ) || state.targets_allies(actor, id)
            || !state.selection(actor, id).targets.taunt
        {
            return None;
        }
        self.eligible_taunt_source(id)
    }

    /// 施放与受控首击都按当前动作的资格逐个检查嘲讽来源。
    pub(super) fn eligible_taunt_source(&self, id: ActionId) -> Option<UnitId> {
        self.taunt_sources()
            .find(|&source| self.state.primary_rule_matches(self.actor, id, source))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn active_targets(&self, actor: UnitId) -> TargetQuery<'_, 'a, F> {
        let kind = self
            .current_action
            .filter(|a| a.actor == actor)
            .map(|a| a.kind)
            .or_else(|| (self.preparing == Some(actor)).then_some(ActionKind::Skill));
        self.target_query(actor, kind)
    }

    pub(super) fn target_query(
        &self,
        actor: UnitId,
        kind: Option<ActionKind>,
    ) -> TargetQuery<'_, 'a, F> {
        let opposition = if self.input.mechanics.detached_formations.is_empty() {
            Opposition::Any
        } else {
            Opposition::Formation(
                self.redirected_formation(actor, kind)
                    .or_else(|| self.formation_of(actor)),
            )
        };
        TargetQuery {
            state: self,
            actor,
            opposition,
        }
    }

    pub(in crate::engine) fn selectable(&self, actor: UnitId, i: UnitId) -> bool {
        self.active_targets(actor).selectable(i)
    }

    pub(in crate::engine) fn selectable_for_action(
        &self,
        actor: UnitId,
        id: ActionId,
        i: UnitId,
    ) -> bool {
        let kind = self.units[actor.index()].spec.actions.get(id).kind;
        self.target_query(actor, Some(kind)).selectable(i)
    }

    /// 受控普攻、标记选敌与排队请求在完整动作开始前就需要知道目的阵列。
    pub(in crate::engine) fn action_candidates(
        &self,
        actor: UnitId,
        id: ActionId,
        ally: bool,
    ) -> impl Iterator<Item = UnitId> + '_ {
        let kind = self.units[actor.index()].spec.actions.get(id).kind;
        self.target_query(actor, Some(kind))
            .candidates(ally)
            .filter(move |&i| self.primary_rule_matches(actor, id, i))
    }

    pub(in crate::engine) fn front_only(&self, actor: UnitId, id: ActionId) -> bool {
        let selection = self.selection(actor, id);
        selection.ally.is_some_and(|rule| rule.front_only)
            || (selection.friendly
                && self.units[actor.index()].position == Some(BattlePosition::Beyond)
                && self.memosprite_owner(actor).is_some())
    }

    /// 先验证显式绑定的标记目标。其余已绑定目标沿用动作入口的复查时机。
    pub(in crate::engine) fn accepts_primary(
        &self,
        actor: UnitId,
        id: ActionId,
        target: UnitId,
    ) -> bool {
        (self.selection(actor, id).required_enemy_mark.is_none()
            || self.selectable_for_action(actor, id, target))
            && self.primary_rule_matches(actor, id, target)
    }

    /// 已通过选择范围检查的目标仍需符合动作自身的标记或队员要求。
    pub(in crate::engine) fn primary_rule_matches(
        &self,
        actor: UnitId,
        id: ActionId,
        target: UnitId,
    ) -> bool {
        let selection = self.selection(actor, id);
        if let Some(mark) = selection.required_enemy_mark {
            let caster = &self.units[actor.index()];
            return caster.ally != self.units[target.index()].ally
                && self.units[target.index()].modifiers.has_source(mark, actor);
        }
        let front_only = self.front_only(actor, id);
        if front_only && !self.units[target.index()].on_row(BattleRow::Front) {
            return false;
        }
        if selection.designation.is_some()
            || selection.ally.is_some_and(|rule| rule.other_character)
        {
            return self.other_ally(actor, target);
        }
        if selection.ally.is_some_and(|rule| rule.merge_memosprite)
            && self.memosprite_owner(target).is_some_and(|owner| {
                self.selectable(actor, owner)
                    && (!front_only || self.units[owner.index()].on_row(BattleRow::Front))
            })
        {
            return false;
        }
        if front_only {
            return self.units[target.index()].ally
                && (self.units[actor.index()].position != Some(BattlePosition::Beyond)
                    || self.is_participating_character(target))
                && self.selectable(actor, target);
        }
        true
    }

    fn other_ally(&self, actor: UnitId, target: UnitId) -> bool {
        target != actor && self.is_participating_character(target) && self.selectable(actor, target)
    }

    /// 返回当前动作可选的首个已标记敌人，手动和自动选人共用资格判断。
    pub(in crate::engine) fn marked_enemy(&self, actor: UnitId, id: ActionId) -> Option<UnitId> {
        self.action_candidates(actor, id, !self.units[actor.index()].ally)
            .next()
    }

    /// 排队时已确定的绑定保留原目标。带有强制标记的动作还要复查标记来源。
    pub(in crate::engine) fn queued_target_valid(
        &self,
        actor: UnitId,
        id: ActionId,
        target: UnitId,
    ) -> bool {
        self.selectable_for_action(actor, id, target)
            && (self.selection(actor, id).required_enemy_mark.is_none()
                || self.primary_rule_matches(actor, id, target))
    }

    fn formation_of(&self, i: UnitId) -> Option<UnitId> {
        let u = &self.units[i.index()];
        if !u.ally {
            return self.reserve_formation(u.spec.rule_id);
        }
        let participant = self.memosprite_owner(i).unwrap_or(i);
        let unit = &self.units[participant.index()];
        self.input
            .mechanics
            .detached_formations
            .iter()
            .find_map(|(&owner, rule)| {
                let key = self.modifier_index.resolve(&rule.participant_status)?;
                (unit.modifiers.has_source(key, owner)
                    || unit
                        .form_owner
                        .is_some_and(|id| self.units[id.index()].modifiers.has_source(key, owner)))
                .then_some(owner)
            })
    }

    fn redirected_formation(&self, actor: UnitId, kind: Option<ActionKind>) -> Option<UnitId> {
        let kind = kind?;
        if !self.units[actor.index()].ally {
            return None;
        }
        self.input
            .mechanics
            .detached_formations
            .iter()
            .find_map(|(&owner, rule)| {
                (rule.redirect.contains(&kind)
                    && self.field.side(false).iter().any(|&i| {
                        let u = &self.units[i.index()];
                        u.alive()
                            && matches!(u.position, Some(BattlePosition::Line { .. }))
                            && self.formation_of(i) == Some(owner)
                    }))
                .then_some(owner)
            })
    }

    /// 仅允许正在结算的插入能力继续使用已绑定的主目标。
    /// 等待期间的目标限制不影响该次施放时，其他技能、群选、邻位仍要正常选人。
    pub(in crate::engine) fn can_use_bound_target(
        &self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        i: UnitId,
    ) -> bool {
        if !self.active_targets(actor).in_play(i) {
            return false;
        }
        if !self.units[i.index()]
            .modifiers
            .restricted(Permission::Target)
        {
            return true;
        }
        let Some((owner, id)) = self.pending.active_effect else {
            return false;
        };
        if actor != owner || self.bound_target != Some(i) {
            return false;
        }
        let caster = &self.units[actor.index()].spec;
        let Some(action) = action.action() else {
            return false;
        };
        self.selection(actor, id).ability.is_some_and(|rule| {
            rule.keep_unselectable_target && caster.actions.get(id).id == action
        })
    }
}
