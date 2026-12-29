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
        let valid = |a: &Action| !a.id.is_empty() && a.resource_free_as(ActionKind::Basic);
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
        self.units[actor]
            .modifiers
            .instances
            .iter()
            .any(|m| m.state.source == owner && m.state.id == id)
    }

    fn status_control(&self, actor: UnitId) -> Option<ControlledTurn<'a>> {
        let rules = self.rules();
        if rules.control_actions.is_empty() && rules.control_basics.is_empty() {
            return None;
        }
        let holder = &self.units[actor];
        holder.modifiers.instances.iter().find_map(|m| {
            if m.shared() {
                return None;
            }
            let entry = self.modifier_index[m.state.id];
            let basic = rules.control_basics.contains(entry.name);
            if !basic && entry.control_action.is_none() {
                return None;
            }
            let source = &self.units[m.state.source];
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
                !self.units[actor].ally
                    && self.units[owner].alive()
                    && self.controlled_by(actor, owner, c.mutual)
            })
    }

    fn control_targets(&self, owner: UnitId) -> impl Iterator<Item = UnitId> + '_ {
        let excluded = &self.rules().mind_control_excluded;
        self.field.side(false).iter().copied().filter(move |&i| {
            self.is_primary_enemy(owner, i) && !excluded.contains(&self.rule_id(i))
        })
    }

    /// 互妨只攻击其他敌人。生命相同时保留入场顺序。
    fn charm_target(&self, owner: UnitId, actor: UnitId) -> Option<UnitId> {
        self.control_targets(owner)
            .filter(|&i| i != actor)
            .min_by(|&a, &b| self.units[b].hp.total_cmp(&self.units[a].hp))
    }

    pub(in crate::engine) fn refresh_control(&mut self) -> Result<(), String> {
        let Some((owner, c)) = self.control else {
            return Ok(());
        };
        // 暂离暂停施加者的能力，保留尚未到期的控制状态。
        let active = self.units[owner].hp > 0.;
        let statuses = [c.mutual, c.self_harm];
        let mut expired = Vec::new();
        let mut controlled = false;
        for &i in self.field.side(false) {
            if statuses.iter().any(|&id| self.controlled_by(i, owner, id)) {
                if active && self.units[i].alive() {
                    controlled = true;
                    break;
                }
                expired.push(i);
            }
        }
        for holder in expired {
            for key in statuses {
                self.remove_modifier_from_targets(
                    owner,
                    key,
                    Some(owner),
                    None,
                    Targets::one(holder),
                )?;
            }
        }
        if controlled || !self.can_act(owner) {
            return Ok(());
        }

        let rules = self.rules();
        let eligible = || {
            self.control_targets(owner)
                .filter(|&i| !self.status_immune(i, StatusKind::Debuff))
        };
        let can_attack = |&i: &UnitId| {
            let u = &self.units[i];
            !self.is_boss(u.spec.rule_id)
                && !rules.mind_control_resistant.contains(&u.spec.rule_id)
                && !self.status_immune(i, StatusKind::Control)
                && !u.modifiers.restricted(Permission::Action)
                && u.spec.actions.iter().any(|a| a.kind.is_turn_action())
        };
        let mut pool: Targets = eligible().filter(can_attack).collect();
        let mutual = !pool.as_mut_slice().is_empty();
        if !mutual {
            // 自妨先在常规候选中抽取。候补仍可承受互妨攻击。
            pool = eligible()
                .filter(|&i| !rules.mind_control_fallback.contains(&self.rule_id(i)))
                .collect();
            if pool.as_mut_slice().is_empty() {
                pool = eligible().collect();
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
            && self.controlled_by(target, owner, c.mutual)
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
        if !self.units[owner].alive() || !self.units[actor].alive() || self.units[actor].ally {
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
            .rules()
            .mind_control_hits
            .get(&self.rule_id(actor))
            .copied()
            .unwrap_or(1);
        let lives = self.units[victim].revivals_left;
        let valid_victim = |state: &Self| {
            state.is_primary_enemy(owner, victim) && state.units[victim].revivals_left == lives
        };
        for effect in &action.effects {
            match effect {
                Effect::InstantDot {
                    element,
                    ratio,
                    target: Target::AbilityTarget,
                } => {
                    let dot = self.capture_dot(owner, *element, *ratio / f64::from(hits))?;
                    for _ in 0..hits {
                        if !valid_victim(self) {
                            return Ok(());
                        }
                        let mut batch = self.damage_batch(&[victim]);
                        let origin = (&action.id).into();
                        self.stage_dot(
                            &mut batch,
                            victim,
                            origin,
                            &dot,
                            combat::DotTick::Instant {
                                source: actor,
                                nonlethal: false,
                            },
                        )?;
                        self.finish_damage_batch(origin, batch)?;
                    }
                }
                _ => {
                    if !valid_victim(self) {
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
        // 施放时检查对手是否存在。回调和首段效果仍可能改变嘲讽与可选资格。
        if self.marked_enemy(actor, id).is_none() {
            return Ok(());
        }
        self.controlled_opening_pending = true;
        let result = self.act_turn(actor, id, mode, None);
        self.controlled_opening_pending = false;
        result
    }

    /// 嵌套分支里的选人点结束首段。攻击开始前先绑定已经确定的落点。
    pub(in crate::engine) fn bind_controlled_opening(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        if effect.is_turn_selection() && self.action_caster() == Some(actor) {
            self.controlled_opening_pending = false;
        } else if targets::uses_primary_now(effect) {
            self.bind_controlled_primary(actor, action)?;
        }
        Ok(())
    }

    /// 攻击预告与效果取目标共用一次绑定。监听器已经选敌时沿用它的选择。
    pub(super) fn bind_controlled_primary(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        // 联动分支首次读取主目标时，选敌仍使用原施放者的动作槽与嘲讽。
        let Some((caster, id)) = self
            .current_action
            .filter(|a| {
                (a.actor == actor || self.is_linked_actor(actor))
                    && action.action() == Some(a.definition.id.as_str())
            })
            .and_then(|a| a.source.slot().map(|id| (a.actor, id)))
        else {
            return Ok(());
        };
        self.controlled_opening_pending = false;
        if self.bound_target.is_none() {
            // 只有当前分支使用主目标时，整招的静态嘲讽标记可能为假。
            self.bound_target = match self.active_targets(caster).eligible_taunt_source(id) {
                Some(source) => Some(source),
                None => self.draw_action_enemy(caster, id)?,
            };
            // 同一条件或表达式的后续项可以立即读取主目标。显式扩散中心沿用原格。
            if let (Some(primary), Some(frame)) =
                (self.bound_target, &mut self.target_context.frame)
            {
                if frame.primary.is_none() {
                    frame.primary = Some(primary);
                    frame.anchor = self.units[primary].position;
                }
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn force_control_action(
        &mut self,
        actor: UnitId,
        choice: ControlledAction<'a>,
    ) -> Result<(), String> {
        let (owner, action, target) = match choice {
            ControlledAction::Basic(id, mode) => return self.force_basic(actor, id, mode),
            ControlledAction::Fixed(owner, action) => {
                let side = if owner == actor {
                    TargetSide::Opposing
                } else {
                    TargetSide::Friendly
                };
                let selection = TargetSelection {
                    order: TargetOrder::Random,
                    count: Some(1),
                    exclude_self: owner != actor,
                    ..TargetSelection::new(side)
                };
                let (mut targets, _) = self.select_group_for(
                    actor,
                    (&action.id).into(),
                    selection,
                    Some(action.kind),
                    None,
                )?;
                (owner, action, targets.next())
            }
            // 独处时的伤害已在回合开始结算，仍需完成受控动作的计数和收尾。
            ControlledAction::Mutual(owner, action) => {
                (owner, action, self.charm_target(owner, actor))
            }
        };
        self.execute_action(
            actor,
            action,
            CastSource::Controlled,
            CastMode::Controlled(owner),
            Some(target.unwrap_or(actor)),
        )
    }
}
