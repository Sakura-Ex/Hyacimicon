//! 心控沿用状态寿命、选敌随机流和完整动作入口。补控只在调度边界尝试一次。
use super::*;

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
        let previous = self.bound_target.replace(target);
        let result = self.apply_control_status(owner, key);
        self.bound_target = previous;
        result?;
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
        let previous = self.bound_target.replace(actor);
        let result = self.apply_effects(owner, id.into(), &c.action.effects);
        self.bound_target = previous;
        result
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

    fn force_basic(&mut self, actor: UnitId, point: DecisionPoint) -> Result<(), String> {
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
        let Some((id, action)) = basic else {
            return Ok(());
        };
        // 强制普攻尚未进入施放上下文，显式使用普攻的阵列重定向规则。
        let mut candidates: Targets = self
            .field
            .side(!self.units[actor.index()].ally)
            .iter()
            .copied()
            .filter(|&i| self.selectable_for(actor, i, Some(action.kind)))
            .filter(|&i| self.accepts_primary(actor, id, i))
            .collect();
        if candidates.as_mut_slice().is_empty() {
            return Ok(());
        }
        let primary = if reselects_enemy(action) {
            None
        } else {
            Some(self.draw_target(
                actor,
                (&action.id).into(),
                candidates.as_mut_slice(),
                rng::TargetDraw::UniformEnemy,
            )?)
        };
        self.act_turn(actor, id, mode, primary)
    }

    pub(in crate::engine) fn force_control_action(
        &mut self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<(), String> {
        if let Some(turn) = self.status_control(actor) {
            let ControlledTurn::Fixed(owner, action) = turn else {
                return self.force_basic(actor, point);
            };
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
            let target = self
                .select_group(actor, (&action.id).into(), selection)?
                .0
                .next()
                .unwrap_or(actor);
            return self.execute_action(
                actor,
                action,
                None,
                None,
                CastMode::Controlled(owner),
                Some(target),
            );
        }
        let (owner, c) = self.control.ok_or("missing mind control")?;
        // 独处时的伤害已在回合开始结算，仍需完成受控动作的计数和收尾。
        let target = self.charm_target(owner, actor).unwrap_or(actor);
        self.execute_action(
            actor,
            c.action,
            None,
            None,
            CastMode::Controlled(owner),
            Some(target),
        )
    }
}
