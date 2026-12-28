//! 心控沿用状态寿命、选敌随机流和完整动作入口。补控只在调度边界尝试一次。
use super::*;
use crate::engine::session::ControlledAction;

enum ControlledTurn<'a> {
    Basic,
    Fixed(UnitId, &'a Action),
}
#[derive(Clone, Copy)]
pub(in crate::engine) struct ControlActions<'a> {
    mutual: ModifierId,
    self_harm: ModifierId,
    action: &'a Action,
}
impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn prepare_control(
        input: &'a Scenario,
        modifiers: &modifier_index::ModifierIndex<'_>,
    ) -> Result<Option<(UnitId, ControlActions<'a>)>, String> {
        let rules = &input.mechanics;
        if rules
            .control_by_holder
            .iter()
            .any(|k| !rules.control_actions.contains_key(k))
            || rules.action_replacements.iter().any(|(k, v)| {
                !rules.modifier_definitions.contains_key(k)
                    || v.is_empty()
                    || v.iter().any(String::is_empty)
            })
        {
            return Err("invalid status action binding".into());
        }
        for (id, &hits) in &rules.mind_control_hits {
            if hits == 0 || input.enemy(*id).is_none() {
                return Err(format!("invalid mind control hit count for {id:?}"));
            }
        }
        let valid = |a: &Action| {
            !a.id.is_empty()
                && a.kind == ActionKind::Basic
                && a.sp_cost == 0
                && a.sp_gain == 0
                && a.energy_cost == 0.
                && a.energy_gain == 0.
        };
        for name in rules.control_actions.keys().chain(&rules.control_basics) {
            if name.is_empty()
                || !rules.modifier_definitions.contains_key(name)
                || !rules
                    .status_rules
                    .get(name)
                    .is_some_and(|s| s.kind == StatusKind::Control)
                || rules.control_actions.get(name).is_some_and(|a| {
                    !valid(a)
                        || a.next_target_segment(0).is_some()
                        || rules.control_basics.contains(name)
                })
                || rules
                    .mind_control
                    .as_ref()
                    .is_some_and(|c| name == &c.mutual || name == &c.self_harm)
            {
                return Err(format!("invalid controlled action for {name}"));
            }
        }
        let Some(c) = &rules.mind_control else {
            return Ok(None);
        };
        if c.owner.index() >= input.allies.len() {
            return Err("unknown mind control owner".into());
        }
        if c.mutual == c.self_harm
            || !valid(&c.action)
            || [&c.mutual, &c.self_harm].into_iter().any(|id| {
                id.is_empty()
                    || !rules.modifier_definitions.contains_key(id)
                    || !rules.status_rules.contains_key(id)
            })
        {
            return Err("invalid mind control configuration".into());
        }
        Ok(Some((
            c.owner,
            ControlActions {
                mutual: modifiers.known(&c.mutual),
                self_harm: modifiers.known(&c.self_harm),
                action: &c.action,
            },
        )))
    }

    fn controlled_by(&self, actor: UnitId, owner: UnitId, id: ModifierId) -> bool {
        self.units[actor.index()]
            .modifiers
            .instances
            .iter()
            .any(|m| m.state.source == owner && m.state.id == id)
    }

    fn status_control(&self, actor: UnitId) -> Option<ControlledTurn<'a>> {
        let rules = &self.input.mechanics;
        if rules.control_actions.is_empty() && rules.control_basics.is_empty() {
            return None;
        }
        let holder = &self.units[actor.index()];
        holder.modifiers.instances.iter().find_map(|m| {
            if m.shared() {
                return None;
            }
            let entry = self.modifier_index[m.state.id];
            let basic = rules.control_basics.contains(entry.name);
            if !basic && entry.control_action.is_none() {
                return None;
            }
            let source = &self.units[m.state.source.index()];
            if source.ally == holder.ally || !source.alive() {
                return None;
            }
            if basic {
                return Some(ControlledTurn::Basic);
            }
            let action = entry.control_action?;
            let caster = if rules.control_by_holder.contains(entry.name) {
                actor
            } else {
                m.state.source
            };
            Some(ControlledTurn::Fixed(caster, action))
        })
    }

    pub(in crate::engine) fn mutual_controlled(&self, actor: UnitId) -> bool {
        self.status_control(actor).is_some()
            || self.control.is_some_and(|(owner, c)| {
                !self.units[actor.index()].ally
                    && self.units[owner.index()].alive()
                    && self.controlled_by(actor, owner, c.mutual)
            })
    }

    /// 互妨只攻击其他敌人。生命相同时保留入场顺序。
    fn charm_target(&self, owner: UnitId, actor: UnitId) -> Option<UnitId> {
        self.field
            .side(false)
            .iter()
            .copied()
            .filter(|&i| {
                i != actor
                    && self.is_primary_enemy(owner, i)
                    && !self
                        .input
                        .mechanics
                        .mind_control_excluded
                        .contains(&self.units[i.index()].spec.rule_id)
            })
            .min_by(|&a, &b| {
                self.units[b.index()]
                    .hp
                    .total_cmp(&self.units[a.index()].hp)
            })
    }

    pub(in crate::engine) fn refresh_control(&mut self) -> Result<(), String> {
        let Some((owner, c)) = self.control else {
            return Ok(());
        };
        // 暂离暂停施加者的能力，保留尚未到期的控制状态。
        let active = self.units[owner.index()].hp > 0.;
        let mutual_id = c.mutual;
        let self_harm = c.self_harm;
        let mut expired = Vec::new();
        let mut controlled = false;
        for &i in self.field.side(false) {
            if self.controlled_by(i, owner, mutual_id) || self.controlled_by(i, owner, self_harm) {
                if active && self.units[i.index()].alive() {
                    controlled = true;
                    break;
                }
                expired.push(i);
            }
        }
        for holder in expired {
            for key in [mutual_id, self_harm] {
                self.remove_modifier_from_targets(
                    owner,
                    key,
                    Some(owner),
                    None,
                    Targets::One(Some(holder)),
                )?;
            }
        }
        if controlled {
            return Ok(());
        }
        if !self.can_act(owner) {
            return Ok(());
        }

        let rules = &self.input.mechanics;
        let eligible = |i: UnitId| {
            self.is_primary_enemy(owner, i)
                && !rules
                    .mind_control_excluded
                    .contains(&self.units[i.index()].spec.rule_id)
                && !self.status_immune(i, StatusKind::Debuff)
        };
        let can_attack = |i: UnitId| {
            let u = &self.units[i.index()];
            !self.is_boss(u.spec.rule_id)
                && !rules.mind_control_resistant.contains(&u.spec.rule_id)
                && !self.status_immune(i, StatusKind::Control)
                && !u.modifiers.restricted(Permission::Action)
                && u.spec
                    .actions
                    .iter()
                    .any(|a| matches!(a.kind, ActionKind::Basic | ActionKind::Skill))
        };
        let mut pool: Targets = self
            .field
            .side(false)
            .iter()
            .copied()
            .filter(|&i| eligible(i) && can_attack(i))
            .collect();
        let mutual = !pool.as_mut_slice().is_empty();
        if !mutual {
            // 自妨先在常规候选中抽取。候补仍可承受互妨攻击。
            let candidates = |include_fallback: bool| -> Targets {
                self.field
                    .side(false)
                    .iter()
                    .copied()
                    .filter(|&i| {
                        eligible(i)
                            && (include_fallback
                                || !rules
                                    .mind_control_fallback
                                    .contains(&self.units[i.index()].spec.rule_id))
                    })
                    .collect()
            };
            pool = candidates(false);
            if pool.as_mut_slice().is_empty() {
                pool = candidates(true);
            }
        }
        let key = if mutual { c.mutual } else { c.self_harm };
        let id = self.modifier_index[key].name;
        let target = match pool.as_mut_slice() {
            [] => return Ok(()),
            [i] => *i,
            candidates => {
                self.draw_target(owner, id.into(), candidates, rng::TargetDraw::UniformEnemy)?
            }
        };
        self.with_bound_target(Some(target), |state| {
            state.apply_bound_modifier(owner, key, Target::AbilityTarget)
        })?;
        if mutual
            && self.controlled_by(target, owner, mutual_id)
            && self.allows_advance(owner, Some(target))
        {
            let axis = self.primary(target);
            self.axes[axis].remaining = 0.;
        }
        Ok(())
    }

    /// 自妨保留原行动。互妨失去最后一个可攻击目标时按回合开始的自伤处理。
    pub(in crate::engine) fn control_turn_start(&mut self, actor: UnitId) -> Result<(), String> {
        let Some((owner, c)) = self.control else {
            return Ok(());
        };
        if !self.units[owner.index()].alive()
            || !self.units[actor.index()].alive()
            || self.units[actor.index()].ally
        {
            return Ok(());
        }
        let id = if self.controlled_by(actor, owner, c.self_harm) {
            self.modifier_index[c.self_harm].name
        } else if self.controlled_by(actor, owner, c.mutual)
            && self.charm_target(owner, actor).is_none()
        {
            self.modifier_index[c.mutual].name
        } else {
            return Ok(());
        };
        self.with_bound_target(Some(actor), |state| {
            state.apply_effects(owner, id.into(), &c.action.effects)
        })
    }

    /// 互妨借用控制者面板，命中来源为受控怪。魅惑技能最后一段才引爆。
    pub(super) fn apply_controlled_attack(
        &mut self,
        actor: UnitId,
        owner: UnitId,
        action: &Action,
    ) -> Result<(), String> {
        let Some(victim) = self
            .bound_target
            .filter(|&i| self.is_primary_enemy(owner, i))
        else {
            return Ok(());
        };
        let hits = self
            .input
            .mechanics
            .mind_control_hits
            .get(&self.units[actor.index()].spec.rule_id)
            .copied()
            .unwrap_or(1);
        let lives = self.units[victim.index()].revivals_left;
        for effect in &action.effects {
            match effect {
                Effect::InstantDot {
                    element,
                    ratio,
                    target: Target::AbilityTarget,
                } => {
                    let dot = self.capture_dot(owner, *element, *ratio / f64::from(hits))?;
                    for _ in 0..hits {
                        if !self.is_primary_enemy(owner, victim)
                            || self.units[victim.index()].revivals_left != lives
                        {
                            return Ok(());
                        }
                        self.instant_dot_from(actor, victim, (&action.id).into(), &dot)?;
                    }
                }
                _ => {
                    if !self.is_primary_enemy(owner, victim)
                        || self.units[victim.index()].revivals_left != lives
                    {
                        return Ok(());
                    }
                    self.apply_effect(owner, (&action.id).into(), effect)?;
                }
            }
        }
        Ok(())
    }

    /// 选招与施放共用同一动作槽。登记终结技和会话分叉均保留这次选择。
    pub(in crate::engine) fn select_control_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Option<ControlledAction<'a>> {
        match self.status_control(actor) {
            Some(ControlledTurn::Fixed(owner, action)) => {
                return Some(ControlledAction::Fixed(owner, action));
            }
            None => {
                let (owner, c) = self.control?;
                return Some(ControlledAction::Mutual(owner, c.action));
            }
            Some(ControlledTurn::Basic) => {}
        }
        let mode = if point == DecisionPoint::ExtraTurn {
            CastMode::ExtraTurn(None)
        } else {
            CastMode::Normal
        };
        let basic = self.selectable_actions(actor).find(|(id, a)| {
            a.kind == ActionKind::Basic
                && !self.targets_allies(actor, *id)
                && self.basic_enhancement(actor).is_none_or(|buttons| {
                    !buttons.contains(id) && a.sp_cost == self.turn_tier(point)
                })
                && self.action_available(actor, *id, mode)
        });
        basic.map(|(id, _)| ControlledAction::Basic(id, mode))
    }

    fn force_basic(&mut self, actor: UnitId, id: ActionId, mode: CastMode) -> Result<(), String> {
        let action = self.units[actor.index()].spec.actions.get(id);
        let opening = next_turn_selection(&action.effects).map(|end| &action.effects[..end]);
        if let Some(prefix) = opening.filter(|p| !p.first().is_some_and(targets::uses_primary_now))
        {
            // 首段的条件、次数和概率由效果执行器判定。即使没有首击也须有合法对手。
            if self
                .action_candidates(actor, id, !self.units[actor.index()].ally)
                .next()
                .is_none()
            {
                return Ok(());
            }
            let forced = self.forced_action_primary(actor, id);
            self.controlled_opening_remaining = if forced.is_none() { prefix.len() } else { 0 };
            let result = self.act_turn(actor, id, mode, forced);
            self.controlled_opening_remaining = 0;
            return result;
        }
        let Some(target) = self.forced_or_random_enemy(actor, id)? else {
            return Ok(());
        };
        self.act_turn(actor, id, mode, Some(target))
    }

    /// 分支已经确定，在首个实际使用主目标的效果开始前绑定一次，后续命中共用。
    pub(in crate::engine) fn apply_controlled_opening(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        let Some(id) = self
            .current_action
            .filter(|a| a.actor == actor && action.action() == Some(a.definition.id.as_str()))
            .and_then(|a| a.slot)
        else {
            return self.apply_effect_inner(actor, action, effect);
        };
        if matches!(
            effect,
            Effect::SelectNextEnemy { .. } | Effect::ChoosePartyMember { .. }
        ) {
            self.controlled_opening_remaining = 0;
        } else if targets::uses_primary_now(effect) {
            self.controlled_opening_remaining = 0;
            // 只有当前分支使用主目标时，整招的静态嘲讽标记可能为假。
            self.bound_target = match self
                .active_targets(actor)
                .active_taunt_source()
                .filter(|&i| self.primary_rule_matches(actor, id, i))
            {
                Some(source) => Some(source),
                None => self.draw_action_enemy(actor, id)?,
            };
        }
        self.apply_effect_inner(actor, action, effect)?;
        // 无人可选时执行器会跳过选人点，仍须在最后一个顶层效果返回时结束首段。
        if self.effect_depth == 1 && self.controlled_opening_remaining > 0 {
            self.controlled_opening_remaining -= 1;
        }
        Ok(())
    }

    pub(in crate::engine) fn force_control_action(
        &mut self,
        actor: UnitId,
        choice: ControlledAction<'a>,
    ) -> Result<(), String> {
        let (owner, action) = match choice {
            ControlledAction::Basic(id, mode) => return self.force_basic(actor, id, mode),
            ControlledAction::Fixed(owner, action) | ControlledAction::Mutual(owner, action) => {
                (owner, action)
            }
        };
        let target = if matches!(choice, ControlledAction::Fixed(..)) {
            let attacking_opponent = owner == actor;
            let selection = TargetSelection {
                order: TargetOrder::Random,
                count: Some(1),
                exclude_self: !attacking_opponent,
                ..TargetSelection::new(if attacking_opponent {
                    TargetSide::Opposing
                } else {
                    TargetSide::Friendly
                })
            };
            self.select_group_for(actor, (&action.id).into(), selection, Some(action.kind))?
                .0
                .next()
                .unwrap_or(actor)
        } else {
            // 独处时的伤害已在回合开始结算，仍需完成受控动作的计数和收尾。
            self.charm_target(owner, actor).unwrap_or(actor)
        };
        self.execute_action(
            actor,
            action,
            None,
            None,
            CastMode::Controlled(owner),
            Some(target),
        )
    }
}
