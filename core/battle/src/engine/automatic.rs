//! 内置自动战斗。选招只读战况，执行时按需从目标随机流抽选加分者。
//! 角色用场景配置提供偏好。外部策略可以独立选择任何合法操作。
use super::*;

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
        let Some(rule) = self.basic_enhancement(i) else {
            return true;
        };
        if op.actor != i || self.units[i.index()].spec.actions.get(op.action).id != rule.enhance {
            return true;
        }
        self.enhanced_basics(i, point)
            .any(|next| self.automatic_choice(Some(i), &next))
    }

    pub(super) fn automatic_choice(&self, user: Option<UnitId>, op: &BoundOperation) -> bool {
        let actor = op.actor;
        let unit = &self.units[actor.index()];
        let action = unit.spec.actions.get(op.action);
        let rules = &self.input.mechanics;
        if let Some(rule) = self.ally_action_rule(actor, action) {
            if let Some((id, minimum)) = &rule.required_status {
                if self.sp[self.side(actor)] < *minimum
                    || !self.modifier_index.has(&unit.modifiers, id)
                {
                    return false;
                }
            }
            if rule.needs_energy
                && !self.candidates(actor, true).any(|i| {
                    self.accepts_primary(actor, action, i) && self.can_restore_ally_energy(actor, i)
                })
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
        if let Some(rule) = rules
            .auto_blast_attacks
            .get(&unit.spec.rule_id)
            .and_then(|actions| actions.get(&action.id))
        {
            let scores = &rules.break_blast_targets[&unit.spec.rule_id];
            let points = usize::from(self.sp[self.side(actor)]);
            let bonus = rule.by_sp[points.min(rule.by_sp.len() - 1)];
            let basic = self
                .candidates(actor, !unit.ally)
                .map(|i| self.common_attack_score(i, scores[&rule.attack]).0)
                .fold(f64::NEG_INFINITY, f64::max);
            let Ok(Some((_, skill))) = self.best_blast(actor, scores[&action.id]) else {
                return false;
            };
            if skill + bonus < basic {
                return false;
            }
        }
        if let Some(rule) = rules
            .auto_marked_attacks
            .get(&unit.spec.rule_id)
            .and_then(|actions| actions.get(&action.id))
        {
            if !self.prefer_marked_attack(actor, rule) {
                return false;
            }
        }
        if let Some(rule) = self
            .input
            .mechanics
            .auto_healing
            .get(&unit.spec.rule_id)
            .and_then(|actions| actions.get(&action.id))
        {
            if !self.should_heal(actor, rule) {
                return false;
            }
        }
        if self
            .basic_enhancement(actor)
            .is_some_and(|rule| action.id == rule.cancel)
            || !self.auto_assist(user, actor, action)
        {
            return false;
        }
        if let Some(id) = self
            .input
            .mechanics
            .auto_skip_with_modifier
            .get(&unit.spec.rule_id)
            .and_then(|actions| actions.get(&action.id))
        {
            let threshold = self
                .input
                .mechanics
                .auto_skip_below_sp
                .get(&unit.spec.rule_id)
                .and_then(|actions| actions.get(&action.id));
            if threshold.is_none_or(|&limit| self.sp[self.side(actor)] < limit)
                && self.modifier_index.has(&unit.modifiers, id)
            {
                return false;
            }
        }
        if !self.companions.is_empty() && !self.companion_auto(actor, action) {
            return false;
        }
        self.ally_choice(actor, action).is_none_or(|rule| {
            self.sp[self.side(actor)] >= rule.refresh_sp || self.designated_ally(rule).is_none()
        })
    }

    /// 只统计可选敌人，在一次遍历中同时求出单攻最高分。平分沿用动作登记顺序。
    fn prefer_marked_attack(&self, actor: UnitId, rule: &AutoMarkedAttack) -> bool {
        let unit = &self.units[actor.index()];
        let Some(&scoring) = self
            .input
            .mechanics
            .break_blast_targets
            .get(&unit.spec.rule_id)
            .and_then(|actions| actions.get(&rule.attack))
        else {
            return false;
        };
        let mut marked = 0;
        let mut best = f64::NEG_INFINITY;
        for target in self.candidates(actor, !unit.ally) {
            if self
                .modifier_index
                .has(&self.units[target.index()].modifiers, &rule.modifier)
            {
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
    fn should_heal(&self, actor: UnitId, rule: &AutoHeal) -> bool {
        let unit = &self.units[actor.index()];
        let Some(i) = self.lowest_hp_target(actor, unit.ally) else {
            return false;
        };
        let patient = &self.units[i.index()];
        let hp = patient.hp / patient.health.max_hp;
        match rule {
            AutoHeal::AtMost(limit) => hp <= *limit,
            AutoHeal::CompareAttack { curve, attack } => {
                let Some(score) = curve.windows(2).find_map(|pair| {
                    let (x, y) = pair[0];
                    let (end, value) = pair[1];
                    (x <= hp && hp <= end && x < end)
                        .then(|| y + (value - y) * (hp - x) / (end - x))
                }) else {
                    return false;
                };
                let Some(&scoring) = self
                    .input
                    .mechanics
                    .break_blast_targets
                    .get(&unit.spec.rule_id)
                    .and_then(|actions| actions.get(attack))
                else {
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
    fn auto_assist(&self, user: Option<UnitId>, owner: UnitId, action: &Action) -> bool {
        let Some(rule) = self.assist_rule(owner, &action.id) else {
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
                .named(&rule.refresh_action)
                .any(|(_, a)| self.affordable(owner, a, CastMode::Normal))
    }

    fn automatic_form_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<BoundOperation, String> {
        let form = self.form.as_ref().ok_or("missing active transformation")?;
        for (id, checks) in &form.rule.actions {
            let action = self.units[actor.index()].spec.actions.find(id, |_| true);
            let Some(op) = self
                .turn_candidates(actor, point)
                .find(|op| op.actor == actor && Some(op.action) == action)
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

    /// 调用方省略主目标时沿用内置选人。显式指定时由执行入口校验。
    pub(super) fn default_primary(
        &mut self,
        actor: UnitId,
        action: &Action,
        summon: bool,
    ) -> Result<Option<UnitId>, String> {
        if let Some(rule) = self.ally_choice(actor, action) {
            return rule
                .choose_ally(self.teammates(actor))
                .map(Some)
                .ok_or_else(|| "missing selectable teammate".into());
        }
        let friendly = !summon && self.targets_allies(actor, action);
        if friendly {
            return self.preferred_ally(actor, action);
        }
        let preferred = if !summon && self.units[actor.index()].ally {
            if let Some(rule) = self
                .input
                .mechanics
                .enemy_scores
                .get(&self.units[actor.index()].spec.rule_id)
                .and_then(|actions| actions.get(&action.id))
            {
                return self.scored_primary(actor, rule);
            }
            if let Some(&rule) = self
                .input
                .mechanics
                .break_blast_targets
                .get(&self.units[actor.index()].spec.rule_id)
                .and_then(|actions| actions.get(&action.id))
            {
                if matches!(
                    rule.single,
                    SingleAttackScoring::Health
                        | SingleAttackScoring::HealthWithNeighborFactor { .. }
                ) {
                    if let Some(marked) = self.preferred_enemy(actor, action) {
                        return Ok(Some(marked));
                    }
                }
                return self.break_blast_target(actor, rule);
            }
            self.preferred_enemy(actor, action)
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

    fn preferred_ally(&mut self, actor: UnitId, action: &Action) -> Result<Option<UnitId>, String> {
        let rule = self.ally_action_rule(actor, action);
        let needs_energy = rule.is_some_and(|r| r.needs_energy);
        let preference = self
            .input
            .mechanics
            .ally_preferences
            .get(&self.units[actor.index()].spec.rule_id)
            .and_then(|a| a.get(&action.id));
        let promoted = preference
            .and_then(|p| p.promoted.as_ref())
            .filter(|_| self.elation_promoted(actor));
        let random = if let Some(bonus) = preference.and_then(|p| p.random_bonus) {
            let mut ids: Vec<_> = self
                .candidates(actor, true)
                .filter(|&i| self.accepts_primary(actor, action, i))
                .filter(|&i| !needs_energy || self.can_restore_ally_energy(actor, i))
                .collect();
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
        let weights = self
            .front_weights(actor, action)
            .or_else(|| preference.map(|p| &p.weights));
        if weights.is_none() && rule.is_none() {
            return Ok(self.lowest_hp_target(actor, true));
        }
        let mut best = None;
        for i in self.candidates(actor, true) {
            if !self.accepts_primary(actor, action, i)
                || (needs_energy && !self.can_restore_ally_energy(actor, i))
            {
                continue;
            }
            let weight = weights
                .and_then(|w| w.get(&self.units[i.index()].spec.rule_id))
                .copied()
                .unwrap_or_default();
            let weight = weight
                + promoted
                    .filter(|(owner, _)| *owner == self.units[i.index()].spec.rule_id)
                    .map_or(0., |(_, bonus)| *bonus);
            let mut weight = weight
                + random
                    .filter(|(target, _)| *target == i)
                    .map_or(0., |(_, bonus)| bonus);
            if let Some(rule) = rule {
                for (id, add, multiply) in &rule.score_modifiers {
                    if self
                        .modifier_index
                        .resolve(id)
                        .is_some_and(|key| self.units[i.index()].modifiers.has_source(key, actor))
                    {
                        weight = (weight + add) * multiply;
                    }
                }
            }
            let score = (
                finite(weight, "ally score")?,
                self.total(i, Attribute::Attack)?,
            );
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    fn preferred_enemy(&self, actor: UnitId, action: &Action) -> Option<UnitId> {
        let mechanics = &self.input.mechanics;
        let owner = self.units[actor.index()].spec.rule_id;
        let marked = |i: UnitId, id: Option<ModifierId>| {
            id.is_some_and(|key| self.units[i.index()].modifiers.contains(key))
        };
        if let Some(id) = mechanics
            .strong_enemy_targets
            .get(&owner)
            .and_then(|a| a.get(&action.id))
        {
            let id = self.modifier_index.resolve(id);
            return self.candidates(actor, false).min_by_key(|&i| {
                let enemy = self.units[i.index()].spec.rule_id;
                (
                    !self.is_boss(enemy),
                    !self.elite_or_boss(enemy),
                    !marked(i, id),
                )
            });
        }
        let id = mechanics
            .enemy_target_modifiers
            .get(&owner)?
            .get(&action.id)?;
        let id = self.modifier_index.resolve(id)?;
        self.candidates(actor, false)
            .find(|&i| self.units[i.index()].modifiers.contains(id))
    }
}

/// 连击每一段重新观察锁定目标的韧性。
pub(super) fn combo_action(rule: &ComboSequence, broken: bool) -> &str {
    if broken {
        &rule.broken
    } else {
        &rule.intact
    }
}

/// 仍有充能次数时，按阈值决定继续充能或提前释放。
pub(super) fn charge_action(rule: &ChargeSequence, energy: f64) -> &str {
    if energy > 0. && energy >= f64::from(rule.release_at) {
        &rule.release
    } else {
        &rule.charge
    }
}
