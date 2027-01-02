//! 心控沿用状态寿命、选敌随机流和完整动作入口。补控只在调度边界尝试一次。
use super::*;
/// 登记期间仅保存受控动作和原定义。受控普攻在首个实际读取点才抽取目标。
#[derive(Clone, Copy)]
pub(in crate::engine) struct ControlledAction<'a>(ControlChoice<'a>);

#[derive(Clone, Copy)]
enum ControlChoice<'a> {
    Basic(ActionId, &'a Action, CastMode),
    Fixed(UnitId, &'a Action),
    Mutual(UnitId, &'a Action),
}

/// 控制者执行声明，伤害按受控者的段数和来源入账。整条列表只认定起手那次生命。
#[derive(Clone, Copy)]
pub(in crate::engine) struct ControlledHits {
    source: UnitId,
    life: state::UnitLife,
    hits: u8,
}

impl ControlledHits {
    pub(in crate::engine) fn valid<F: DamageFormula>(
        self,
        state: &State<'_, F>,
        owner: UnitId,
    ) -> bool {
        self.life.same_life(state) && state.is_primary_enemy(owner, self.life.id())
    }

    pub(in crate::engine) fn detonate<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        owner: UnitId,
        origin: EffectOrigin<'_>,
        element: Element,
        ratio: f64,
    ) -> Result<(), String> {
        if !self.valid(state, owner) {
            return Ok(());
        }
        // 开始响应完成后才固定面板。一次声明包住所有分段命中。
        let source = state.unit_participants(self.source);
        let dot = state.capture_dot(owner, element, ratio / f64::from(self.hits))?;
        for _ in 0..self.hits {
            let victim = self.life.id();
            let mut batch = state.damage_batch(&[victim]);
            state.stage_dot(
                &mut batch,
                victim,
                origin,
                &dot,
                combat::DotTick::Instant {
                    source,
                    nonlethal: false,
                },
            )?;
            state.finish_damage_batch(origin, batch)?;
            if !self.valid(state, owner) {
                break;
            }
        }
        Ok(())
    }
}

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
            self.grant_natural_action(target, timeline::ShiftTiming::Current);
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
            .bound_target()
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
        let control = ControlledHits {
            source: actor,
            life: self.unit_life(victim),
            hits,
        };
        self.run_script(
            owner,
            (&action.id).into(),
            &action.effects,
            effects::Script::Controlled(control),
        )
    }

    /// 选招与施放共用同一动作槽。登记终结技和会话分叉均保留这次选择。
    pub(in crate::engine) fn select_control_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<Option<ControlledAction<'a>>, String> {
        match self.status_control(actor) {
            Some(ControlledTurn::Fixed(owner, action)) => {
                return Ok(Some(ControlledAction(ControlChoice::Fixed(owner, action))));
            }
            None => {
                return Ok(self
                    .control
                    .map(|(owner, c)| ControlledAction(ControlChoice::Mutual(owner, c.action))));
            }
            Some(ControlledTurn::Basic) => {}
        }
        let mode = CastMode::for_turn(point);
        for (id, action) in self.selectable_actions(actor) {
            if action.kind == ActionKind::Basic
                && !self.targets_allies(actor, id)
                && self.basic_enhancement(actor).is_none_or(|buttons| {
                    !buttons.contains(&id) && action.sp_cost == self.turn_tier(point)
                })
                && self.action_available(actor, id, mode)?
            {
                return Ok(Some(ControlledAction(ControlChoice::Basic(
                    id, action, mode,
                ))));
            }
        }
        Ok(None)
    }

    pub(in crate::engine) fn control_permission(
        &self,
        actor: UnitId,
        choice: &ControlledAction<'_>,
    ) -> InputPermission {
        match choice.0 {
            ControlChoice::Basic(id, ..) => self.selection(actor, id).input_permission,
            ControlChoice::Fixed(_, action) | ControlChoice::Mutual(_, action) => {
                self.action_permission(actor, action)
            }
        }
    }

    /// 嵌套分支里实际执行的重选结束首段。攻击开始前先绑定已经确定的落点。
    pub(in crate::engine) fn bind_controlled_opening(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        let node = effect.semantics();
        if matches!(node, EffectSemantics::TurnSelection(None))
            && self.selection_slot(actor, action).is_some()
        {
            self.close_opening();
        } else if node.uses_primary_now() {
            self.bind_controlled_primary(actor, action)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn force_control_action(
        &mut self,
        actor: UnitId,
        choice: ControlledAction<'a>,
    ) -> Result<(), String> {
        let (owner, action, target) = match choice.0 {
            ControlChoice::Basic(id, definition, mode) => {
                return self.force_basic(actor, id, definition, mode)
            }
            ControlChoice::Fixed(owner, action) => {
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
            ControlChoice::Mutual(owner, action) => {
                (owner, action, self.charm_target(owner, actor))
            }
        };
        self.execute_controlled(actor, owner, action, target.unwrap_or(actor))
    }
}
