//! 内置自动战斗。选招只读战况，执行时按需从目标随机流抽选加分者。
//! 角色用场景配置提供偏好。外部策略可以独立选择任何合法操作。
use super::*;
use crate::model::ChargeAdvance;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn automatic_operation(
        &self,
        point: DecisionPoint,
        actor: Option<UnitId>,
        whole_battle: bool,
    ) -> Result<Option<BoundOperation>, String> {
        if let Some(i) = actor.filter(|&i| self.transformed(i)) {
            if self.turn_candidates(i, point).next().is_none() {
                return Ok(None);
            }
            return self.automatic_form_action(i, point).map(Some);
        }
        let choice = if whole_battle {
            self.legal_operations(point, actor).find(|op| {
                self.accepts_enhancement(actor, point, op) && self.automatic_choice(actor, op)
            })
        } else {
            actor.and_then(|i| {
                self.turn_candidates(i, point)
                    .find(|op| self.automatic_choice(actor, op))
            })
        };
        Ok(choice)
    }

    /// 变身优先表自行判断使用时机。切换强化档位时仍需确保下一档有愿意使用的普攻。
    fn turn_candidates(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        self.turn_actions(actor, point)
            .filter(move |op| self.accepts_enhancement(Some(actor), point, op))
    }

    fn accepts_enhancement(
        &self,
        actor: Option<UnitId>,
        point: DecisionPoint,
        op: &BoundOperation,
    ) -> bool {
        let Some(i) = actor else {
            return true;
        };
        let Some([enhance, _]) = self.basic_enhancement(i) else {
            return true;
        };
        if op.actor != i || op.action != enhance {
            return true;
        }
        self.enhanced_basics(i, point)
            .any(|next| self.automatic_choice(Some(i), &next))
    }

    pub(super) fn automatic_choice(&self, user: Option<UnitId>, op: &BoundOperation) -> bool {
        let actor = op.actor;
        let unit = &self.units[actor.index()];
        let action = unit.spec.actions.get(op.action);
        let selection = &unit.spec.actions.choices.selections[op.action.0];
        let rules = &self.input.mechanics;
        if let Some(rule) = selection.ally {
            if let Some((id, minimum)) = selection.ally_status {
                if self.sp[self.side(actor)] < minimum || !unit.modifiers.contains(id) {
                    return false;
                }
            }
            if (rule.needs_energy || selection.auto_target_lock.is_some())
                && self.automatic_allies(actor, op.action).next().is_none()
            {
                return false;
            }
        }
        if action.kind == ActionKind::Ultimate
            && rules.auto_wait_for_team_action.contains(&unit.spec.rule_id)
            && self.condition(actor, &Condition::CurrentActorInTeam) == Ok(true)
        {
            return false;
        }

        if let Some((rule, basic_score, skill_score)) = selection.blast {
            let points = usize::from(self.sp[self.side(actor)]);
            let bonus = rule.by_sp[points.min(rule.by_sp.len() - 1)];
            let basic = self
                .candidates(actor, !unit.ally)
                .map(|i| self.common_attack_score(i, basic_score).0)
                .fold(f64::NEG_INFINITY, f64::max);
            let Ok(Some((_, skill))) = self.best_blast(actor, skill_score) else {
                return false;
            };
            if skill + bonus < basic {
                return false;
            }
        }
        if let Some((rule, scoring, key)) = selection.marked {
            if !self.prefer_marked_attack(actor, rule, scoring, key) {
                return false;
            }
        }
        if let Some(rule) = selection.heal {
            if !self.should_heal(actor, rule, selection.heal_attack) {
                return false;
            }
        }
        if self
            .basic_enhancement(actor)
            .is_some_and(|[_, cancel]| op.action == cancel)
            || !self.auto_assist(user, actor, op.action)
        {
            return false;
        }
        if let Some((id, threshold)) = selection.skip {
            if threshold.is_none_or(|limit| self.sp[self.side(actor)] < limit)
                && unit.modifiers.contains(id)
            {
                return false;
            }
        }
        if !self.companions.is_empty() && !self.companion_auto(actor, action) {
            return false;
        }
        selection.designation.is_none_or(|rule| {
            self.sp[self.side(actor)] >= rule.refresh_sp || self.designated_ally().is_none()
        })
    }

    /// 只统计可选敌人，在一次遍历中同时求出单攻最高分。平分沿用动作登记顺序。
    fn prefer_marked_attack(
        &self,
        actor: UnitId,
        rule: &AutoMarkedAttack,
        scoring: BlastScoring,
        key: ModifierId,
    ) -> bool {
        let unit = &self.units[actor.index()];
        let mut marked = 0;
        let mut best = f64::NEG_INFINITY;
        for target in self.candidates(actor, !unit.ally) {
            if self.units[target.index()].modifiers.contains(key) {
                marked += 1;
            }
            best = best.max(self.common_attack_score(target, scoring).0);
        }
        let points = usize::from(self.sp[self.side(actor)]);
        let base = rule.by_sp.get(points).or_else(|| rule.by_sp.last());
        let bonus = rule.by_count.get(marked).or_else(|| rule.by_count.last());
        matches!((base, bonus), (Some(a), Some(b)) if best.is_finite() && a + b >= best)
    }

    /// 与实际选人使用同一批候选，按当前生命比较治疗与普攻。平分沿用动作注册顺序。
    fn should_heal(&self, actor: UnitId, rule: &AutoHeal, scoring: Option<BlastScoring>) -> bool {
        let unit = &self.units[actor.index()];
        let Some(i) = self.lowest_hp_target(actor, unit.ally) else {
            return false;
        };
        let patient = &self.units[i.index()];
        let hp = patient.hp / patient.health.max_hp;
        match rule {
            AutoHeal::AtMost(limit) => hp <= *limit,
            AutoHeal::CompareAttack { curve, .. } => {
                let Some(score) = curve.windows(2).find_map(|pair| {
                    let (x, y) = pair[0];
                    let (end, value) = pair[1];
                    (x <= hp && hp <= end && x < end)
                        .then(|| y + (value - y) * (hp - x) / (end - x))
                }) else {
                    return false;
                };
                let Some(scoring) = scoring else {
                    return false;
                };
                score > 0.
                    && self
                        .candidates(actor, !unit.ally)
                        .all(|target| self.common_attack_score(target, scoring).0 <= score)
            }
        }
    }

    /// 登记者优先续上增益。有资格取得额外回合的队员优先交权。
    fn auto_assist(&self, user: Option<UnitId>, owner: UnitId, action: ActionId) -> bool {
        let Some(rule) = self.assist_rule(owner, action) else {
            return true;
        };
        let caster = &self.units[owner.index()];
        if user != Some(owner) {
            return rule.all_extra
                || user.is_some_and(|i| {
                    rule.partners
                        .iter()
                        .any(|&p| p == self.units[i.index()].spec.rule_id)
                });
        }
        caster
            .dynamic_values
            .get(&rule.flag_turns)
            .copied()
            .unwrap_or(0.)
            > 0.
            || !caster
                .spec
                .actions
                .choices
                .refresh
                .iter()
                .any(|&id| self.affordable(owner, id, CastMode::Normal))
    }

    fn automatic_form_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<BoundOperation, String> {
        for &(action, checks) in &self.units[actor.index()].spec.actions.choices.priority {
            let Some(op) = self
                .turn_candidates(actor, point)
                .find(|op| op.actor == actor && op.action == action)
            else {
                continue;
            };
            let mut allowed = true;
            for check in checks {
                if !self.condition(actor, check)? {
                    allowed = false;
                    break;
                }
            }
            if allowed {
                return Ok(op);
            }
        }
        Err("transformation policy declined all legal actions".into())
    }

    pub(super) fn designated_primary(
        &self,
        actor: UnitId,
        rule: &DesignationRules,
    ) -> Result<Option<UnitId>, String> {
        rule.choose_ally(self.teammates(actor))
            .map(Some)
            .ok_or_else(|| "missing selectable teammate".into())
    }

    /// 调用方省略主目标时沿用内置选人。显式指定时由执行入口校验。
    pub(super) fn default_primary(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<Option<UnitId>, String> {
        let action = self.units[actor.index()].spec.actions.get(id);
        let selection = self.selection(actor, id);
        if let Some(rule) = selection.designation {
            return self.designated_primary(actor, rule);
        }
        let friendly = self.targets_allies(actor, id);
        if friendly {
            return Ok(self.preferred_ally(actor, id)?.or_else(|| {
                self.lowest_hp_among(
                    self.candidates(actor, true)
                        .filter(|&i| self.accepts_primary(actor, id, i)),
                )
            }));
        }
        let preferred = if self.units[actor.index()].ally {
            if let Some(rule) = selection.enemy {
                return self.scored_primary(actor, rule);
            }
            if let Some(rule) = selection.scoring {
                if matches!(
                    rule.single,
                    SingleAttackScoring::Health
                        | SingleAttackScoring::HealthWithNeighborFactor { .. }
                ) {
                    if let Some(marked) = self.preferred_enemy(actor, id) {
                        return Ok(Some(marked));
                    }
                }
                return self.break_blast_target(actor, rule);
            }
            self.preferred_enemy(actor, id)
        } else {
            None
        };
        let preferred = preferred.or_else(|| self.companion_target(actor, action));
        Ok(preferred.or_else(|| self.lowest_hp_target(actor, !self.units[actor.index()].ally)))
    }

    /// 能量槽上限为零的队友使用独立资源，自动回能优先留给有缺口的队友。
    fn can_restore_ally_energy(&self, actor: UnitId, target: UnitId) -> bool {
        let unit = &self.units[target.index()];
        actor != target && unit.energy < unit.spec.max_energy
    }

    fn automatic_allies(&self, actor: UnitId, id: ActionId) -> impl Iterator<Item = UnitId> + '_ {
        let selection = self.selection(actor, id);
        let needs_energy = selection.ally.is_some_and(|rule| rule.needs_energy);
        let lock = selection.auto_target_lock;
        self.candidates(actor, true).filter(move |&i| {
            self.accepts_primary(actor, id, i)
                && (!needs_energy || self.can_restore_ally_energy(actor, i))
                && !lock.is_some_and(|key| self.units[i.index()].modifiers.has_source(key, actor))
        })
    }

    fn advance_delay(&self, target: UnitId) -> f64 {
        self.units[target.index()]
            .axis
            .map(|index| &self.axes[index])
            .filter(|axis| axis.active(&self.units) && axis.speed > 0.)
            .map_or(0., |axis| axis.remaining / axis.speed)
    }

    fn charge_advance_score(
        &self,
        target: UnitId,
        mode: ChargeAdvance,
        weight: f64,
        team_power: f64,
        bonus: f64,
    ) -> (bool, f64) {
        let unit = &self.units[target.index()];
        let normal = unit.spec.max_energy > 0.;
        let charge = if !normal {
            // 独立资源没有普通能量进度，按未满档乘特殊资源系数。
            100. * 0.1
        } else if unit.energy < unit.spec.max_energy {
            100.
        } else {
            1.
        };
        let delay = self.advance_delay(target);
        let score = delay + charge + bonus;
        match mode {
            // 普通能量目标存在时优先这一组。全员使用独立资源时仍能选人。
            ChargeAdvance::DamageCarry => (normal, 10. * weight.clamp(0., 100.) + score),
            ChargeAdvance::TeamPower => {
                let share = if team_power > 0. {
                    weight.max(0.) / team_power
                } else {
                    0.
                };
                let score = 10. * (60. + 40. * share) + score;
                (
                    true,
                    if delay <= 0. {
                        score * 0.00010000006
                    } else {
                        score
                    },
                )
            }
        }
    }

    fn preferred_ally(&mut self, actor: UnitId, id: ActionId) -> Result<Option<UnitId>, String> {
        let action = self.units[actor.index()].spec.actions.get(id);
        let selection = self.selection(actor, id);
        let rule = selection.ally;
        let preference = selection.preference;
        let promoted = preference
            .and_then(|p| p.promoted.as_ref())
            .filter(|_| self.elation_promoted(actor));
        let random = if let Some(bonus) = preference.and_then(|p| p.random_bonus) {
            let mut ids: Vec<_> = self.automatic_allies(actor, id).collect();
            if ids.is_empty() {
                return Ok(None);
            }
            Some((
                self.draw_by_score(actor, (&action.id).into(), &mut ids)?,
                bonus,
            ))
        } else {
            None
        };
        let selection = self.selection(actor, id);
        let weights = selection.weights.or_else(|| preference.map(|p| &p.weights));
        if weights.is_none() && rule.is_none() {
            return Ok(None);
        }
        let mode = rule.and_then(|r| r.charge_advance);
        let weight_for = |i: UnitId| {
            weights
                .and_then(|w| w.get(&self.units[i.index()].spec.rule_id))
                .copied()
                .unwrap_or_default()
        };
        let team_power = if matches!(mode, Some(ChargeAdvance::TeamPower)) {
            finite(
                self.living_participants()
                    .map(|i| weight_for(i).max(0.))
                    .sum(),
                "team power",
            )?
        } else {
            0.
        };
        let mut best = None;
        for i in self.automatic_allies(actor, id) {
            let weight = weight_for(i);
            let promotion = promoted
                .filter(|(owner, _)| *owner == self.units[i.index()].spec.rule_id)
                .map_or(0., |(_, bonus)| *bonus);
            let draw = random
                .filter(|(target, _)| *target == i)
                .map_or(0., |(_, bonus)| bonus);
            let (preferred, mut weight) = match mode {
                Some(mode) => {
                    self.charge_advance_score(i, mode, weight, team_power, promotion + draw)
                }
                None => (true, weight + promotion + draw),
            };
            for &(key, add, multiply) in &selection.bonuses {
                if self.units[i.index()].modifiers.has_source(key, actor) {
                    weight = (weight + add) * multiply;
                }
            }
            let score = (
                preferred,
                finite(weight, "ally score")?,
                self.total(i, Attribute::Attack)?,
            );
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    fn preferred_enemy(&self, actor: UnitId, action: ActionId) -> Option<UnitId> {
        let selection = self.selection(actor, action);
        if selection.strong {
            return self.candidates(actor, false).min_by_key(|&i| {
                let enemy = self.units[i.index()].spec.rule_id;
                (
                    !self.is_boss(enemy),
                    !self.elite_or_boss(enemy),
                    !selection
                        .mark
                        .is_some_and(|key| self.units[i.index()].modifiers.contains(key)),
                )
            });
        }
        let id = selection.mark?;
        self.candidates(actor, false)
            .find(|&i| self.units[i.index()].modifiers.contains(id))
    }
}
