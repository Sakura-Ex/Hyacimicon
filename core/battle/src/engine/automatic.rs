//! 内置自动战斗。选招只读战况，执行时按需从目标随机流抽选加分者。
//! 角色用场景配置提供偏好。外部策略可以独立选择任何合法操作。
use super::*;
use crate::model::ChargeAdvance;

mod bonus;

impl action::Selection<'_> {
    /// 同分裁决只影响自动取出的结果，手动候选和随机抽取始终沿用原顺序。
    fn formation_ties(&self) -> bool {
        self.automatic.is_some_and(|r| r.formation_ties)
    }

    /// 只认显式登记的单攻动作，普通治疗阈值不参与招式比较。
    fn compared_attack(&self) -> Option<&str> {
        if let Some((rule, ..)) = self.blast {
            Some(&rule.attack)
        } else if let Some((rule, ..)) = self.marked {
            Some(&rule.attack)
        } else if let Some(AutoHeal::CompareAttack { attack, .. }) = self.heal {
            Some(attack)
        } else {
            self.automatic?
                .compare_enemy_scores
                .as_ref()
                .map(|r| r.attack.as_str())
        }
    }
}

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
        if let Some(i) = actor {
            if let Some(choice) = self.automatic_turn(i, point) {
                return Ok(Some(choice));
            }
        }
        // 回合候选已处理完，整场自动模式继续检查当前窗口的终结技。
        if !whole_battle {
            return Ok(None);
        }
        Ok(self
            .legal_operations(point, None)
            .find(|op| self.automatic_choice(actor, op)))
    }

    /// 保留动作表顺序。先遇到普攻时，允许明确与它比较的战技凭更高分取代它。
    fn automatic_turn(&self, actor: UnitId, point: DecisionPoint) -> Option<BoundOperation> {
        let table = &self.units[actor.index()].spec.actions;
        let mut candidates = self.turn_candidates(actor, point);
        if !table
            .choices
            .selections
            .iter()
            .any(|s| s.compared_attack().is_some())
        {
            return candidates.find(|op| self.automatic_choice(Some(actor), op));
        }
        // 交权动作排在本人的招式之前。本人招式按当前窗口过滤一次，保留当档可用的普攻。
        let mut available = vec![false; table.choices.selections.len()];
        for op in candidates.filter(|op| self.automatic_candidate(Some(actor), op)) {
            if op.actor != actor || table.choices.assist == Some(op.action) {
                if self.passes_precheck(&op, &[]) {
                    return Some(op);
                }
                continue;
            }
            available[op.action.0] = true;
        }

        let mut basic = None;
        for (action, definition) in table.entries().filter(|(id, _)| available[id.0]) {
            let op = BoundOperation { actor, action };
            let selection = self.selection(actor, action);
            if let Some((_, name)) = basic {
                if definition.kind != ActionKind::Skill || selection.compared_attack() != Some(name)
                {
                    continue;
                }
            }
            if !self.passes_precheck(&op, &available) {
                continue;
            }
            if definition.kind != ActionKind::Basic {
                return Some(op);
            }
            basic = Some((op, definition.id.as_str()));
        }
        basic.map(|(op, _)| op)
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

    /// 单独检查插入和强化候选时，当前窗口没有与它竞争的普攻。
    pub(super) fn automatic_choice(&self, user: Option<UnitId>, op: &BoundOperation) -> bool {
        self.automatic_candidate(user, op) && self.passes_precheck(op, &[])
    }

    fn automatic_candidate(&self, user: Option<UnitId>, op: &BoundOperation) -> bool {
        let actor = op.actor;
        let unit = &self.units[actor.index()];
        let action = unit.spec.actions.get(op.action);
        let selection = &unit.spec.actions.choices.selections[op.action.0];
        let rules = &self.input.mechanics;
        if selection
            .automatic
            .and_then(|r| r.minimum_skill_points)
            .is_some_and(|minimum| self.sp[self.side(actor)] < minimum)
        {
            return false;
        }
        if let Some(minimum) = selection.automatic.and_then(|r| r.minimum_score) {
            if !self.automatic_allies(actor, op.action).any(|i| {
                let base = self.ally_weight(selection, i);
                self.adjust_ally_score(actor, i, selection, base) >= f64::from(minimum)
            }) {
                return false;
            }
        }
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

        if let Some(AutoHeal::AtMost(limit)) = selection.heal {
            if !self
                .lowest_ally_hp(actor, None)
                .is_some_and(|hp| hp <= *limit)
            {
                return false;
            }
        }
        if let Some(AutoHeal::AtMostOnRow { row, limit }) = selection.heal {
            if !self.candidates(actor, unit.ally).any(|i| {
                let ally = &self.units[i.index()];
                ally.on_row(*row) && ally.hp / ally.health.max_hp <= *limit
            }) {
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

    /// 独立预检跳过正式选敌偏好。嘲讽先限定合法中心，邻位仍看完整阵列。
    fn action_blast_score(
        &self,
        actor: UnitId,
        id: ActionId,
        scoring: BlastScoring,
        independent: bool,
    ) -> Result<Option<f64>, String> {
        let kind = self.units[actor.index()].spec.actions.get(id).kind;
        let forced = self.forced_action_primary(actor, id);
        let preferred = if forced.is_none() && !independent {
            self.preferred_enemy(actor, id)?
        } else {
            None
        };
        Ok(self
            .best_blast(actor, scoring, Some(kind), forced, preferred, None)?
            .map(|(_, score)| score))
    }

    /// 层数评分按动作分别寻找最高分，普攻也可沿用扩散评分。
    fn comparison_score(&self, actor: UnitId, id: ActionId) -> Result<Option<f64>, String> {
        let selection = self.selection(actor, id);
        if let Some(rule) = selection.enemy {
            let forced = self.forced_action_primary(actor, id);
            return Ok(self
                .scored_primary(actor, id, rule, forced)?
                .map(|(_, score)| score));
        }
        match selection.scoring {
            Some(scoring) => self.action_blast_score(actor, id, scoring, false),
            None => Ok(None),
        }
    }

    /// 仅与本窗口可用的普攻比较。战技仍需满足自身的目标和分数要求。
    fn passes_precheck(&self, op: &BoundOperation, available: &[bool]) -> bool {
        let actor = op.actor;
        let selection = self.selection(actor, op.action);
        let available_basic = |attack: &str| {
            let actions = &self.units[actor.index()].spec.actions;
            actions
                .named(attack)
                .find(|(id, action)| {
                    action.kind == ActionKind::Basic && available.get(id.0) == Some(&true)
                })
                .map(|(id, _)| id)
        };
        if let Some(rule) = selection
            .automatic
            .and_then(|r| r.compare_enemy_scores.as_ref())
        {
            let Ok(Some(skill)) = self.comparison_score(actor, op.action) else {
                return false;
            };
            if let Some(basic) = available_basic(&rule.attack) {
                let points = usize::from(self.sp[self.side(actor)]);
                let score = skill + rule.by_sp[points.min(rule.by_sp.len() - 1)];
                return score.is_finite()
                    && self
                        .comparison_score(actor, basic)
                        .is_ok_and(|basic| basic.is_none_or(|value| score > value));
            }
            return true;
        }
        let prefers_skill = |score: f64, attack: &str, scoring: BlastScoring, independent: bool| {
            let Some(basic) = available_basic(attack) else {
                return true;
            };
            self.action_blast_score(actor, basic, scoring, independent)
                .is_ok_and(|basic| basic.is_none_or(|value| score > value))
        };
        if let Some((rule, basic_score, skill_score)) = selection.blast {
            let precheck = selection.automatic.and_then(|r| r.blast_precheck);
            let (basic_score, skill_score) =
                precheck.map_or((basic_score, skill_score), |p| (p.basic, p.skill));
            let points = usize::from(self.sp[self.side(actor)]);
            let bonus = rule.by_sp[points.min(rule.by_sp.len() - 1)];
            let Ok(Some(skill)) =
                self.action_blast_score(actor, op.action, skill_score, precheck.is_some())
            else {
                return false;
            };
            if !prefers_skill(skill + bonus, &rule.attack, basic_score, precheck.is_some()) {
                return false;
            }
        }
        if let Some((rule, scoring, key)) = selection.marked {
            let coverage = selection.automatic.and_then(|r| r.marked_coverage);
            let Some(score) = self.marked_attack_score(op, rule, key, coverage) else {
                return false;
            };
            if let Some(check) = coverage {
                if available_basic(&rule.attack).is_some() && score <= f64::from(check.basic) {
                    return false;
                }
            } else if !prefers_skill(score, &rule.attack, scoring, false) {
                return false;
            }
        }
        if let Some(AutoHeal::CompareAttack { curve, attack }) = selection.heal {
            let Some(hp) = self.lowest_ally_hp(actor, Some(op.action)) else {
                return false;
            };
            let Some(score) = curve.windows(2).find_map(|pair| {
                let (x, y) = pair[0];
                let (end, value) = pair[1];
                (x <= hp && hp <= end && x < end).then(|| y + (value - y) * (hp - x) / (end - x))
            }) else {
                return false;
            };
            return score > 0.
                && selection
                    .heal_attack
                    .is_some_and(|scoring| prefers_skill(score, attack, scoring, false));
        }
        true
    }

    /// 群攻统计本次可命中的所有标记敌人，嘲讽仅限制单攻的主目标。
    fn marked_attack_score(
        &self,
        op: &BoundOperation,
        rule: &AutoMarkedAttack,
        key: ModifierId,
        coverage: Option<MarkedCoverage>,
    ) -> Option<f64> {
        let actor = op.actor;
        let mut marked = 0;
        let mut total = 0;
        for i in self.action_opponents(actor, op.action) {
            total += 1;
            marked += usize::from(self.units[i.index()].modifiers.contains(key));
        }
        if total == 0 {
            return None;
        }
        let points = usize::from(self.sp[self.side(actor)]);
        let base = rule.by_sp.get(points).or_else(|| rule.by_sp.last())?;
        if let Some(check) = coverage {
            let extra = if marked < total && points >= usize::from(check.minimum_points) {
                f64::from(check.missing_bonus)
            } else {
                0.
            };
            return Some(base + extra);
        }
        let bonus = rule.by_count.get(marked).or_else(|| rule.by_count.last())?;
        Some(base + bonus)
    }

    /// 指定队友的治疗曲线沿用自动选友资格。全队生命阈值仍读取己方可选单位。
    fn lowest_ally_hp(&self, actor: UnitId, action: Option<ActionId>) -> Option<f64> {
        let i = match action {
            Some(id) if self.targets_allies(actor, id) => {
                self.lowest_hp_among(self.automatic_allies(actor, id))
            }
            _ => self.lowest_hp_target(actor, self.units[actor.index()].ally),
        }?;
        let patient = &self.units[i.index()];
        Some(patient.hp / patient.health.max_hp)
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
            return Ok(self
                .preferred_ally(actor, id)?
                .or_else(|| self.lowest_hp_among(self.action_candidates(actor, id, true))));
        }
        let ally = self.units[actor.index()].ally;
        if ally {
            let preferred = self.preferred_enemy(actor, id)?;
            if preferred.is_some() || selection.enemy.is_some() {
                return Ok(preferred);
            }
            if let Some(rule) = selection.scoring {
                return Ok(self
                    .best_blast(actor, rule, Some(action.kind), None, None, Some(selection))?
                    .map(|(target, _)| target));
            }
        }
        Ok(self.companion_target(actor, action).or_else(|| {
            self.lowest_hp_by_formation(
                self.candidates(actor, !ally),
                ally && selection.formation_ties(),
            )
        }))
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
        self.action_candidates(actor, id, true).filter(move |&i| {
            (!needs_energy || self.can_restore_ally_energy(actor, i))
                && !lock.is_some_and(|key| self.units[i.index()].modifiers.has_source(key, actor))
        })
    }

    fn advance_delay(&self, target: UnitId) -> f64 {
        self.units[target.index()]
            .axis
            .and_then(|index| self.axis_wait(index))
            .unwrap_or(0.)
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

    fn ally_weight(&self, selection: &action::Selection<'_>, i: UnitId) -> f64 {
        selection
            .weights
            .or_else(|| selection.preference.map(|p| &p.weights))
            .and_then(|weights| weights.get(&self.units[i.index()].spec.rule_id))
            .copied()
            .unwrap_or_default()
    }

    fn adjust_ally_score(
        &self,
        actor: UnitId,
        i: UnitId,
        selection: &action::Selection<'_>,
        mut weight: f64,
    ) -> f64 {
        for &(key, add, multiply) in &selection.bonuses {
            if self.units[i.index()].modifiers.has_source(key, actor) {
                weight = (weight + add) * multiply;
            }
        }
        weight
    }

    /// 施放时重读目标的速度或货币战争面板，包含当前状态修正。
    pub(super) fn ally_score_factor(
        &self,
        i: UnitId,
        source: Option<AllyScoreAttribute>,
    ) -> Result<f64, String> {
        match source {
            None => Ok(1.),
            Some(AllyScoreAttribute::Speed) => Ok(self.total(i, Attribute::Speed)?.max(0.)),
            Some(AllyScoreAttribute::FrontPower) => {
                let mut panel = self
                    .formula
                    .strength_panel(i, &self.units)?
                    .ok_or("front power score requires a currency wars panel")?;
                panel.row = BattleRow::Front;
                Ok(finite(panel.strength(), "front power score")?.max(0.))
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
        if selection.weights.is_none() && preference.is_none() && rule.is_none() {
            return Ok(None);
        }
        let mode = rule.and_then(|r| r.charge_advance);
        let attribute = selection.automatic.and_then(|r| r.score_attribute);
        let weight_for = |i| self.ally_weight(selection, i);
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
            let weight = weight_for(i) * self.ally_score_factor(i, attribute)?;
            let promotion = promoted
                .filter(|(owner, _)| *owner == self.units[i.index()].spec.rule_id)
                .map_or(0., |(_, bonus)| *bonus);
            let draw = random
                .filter(|(target, _)| *target == i)
                .map_or(0., |(_, bonus)| bonus);
            let (preferred, weight) = match mode {
                Some(mode) => {
                    self.charge_advance_score(i, mode, weight, team_power, promotion + draw)
                }
                None => (true, weight + promotion + draw),
            };
            let weight = self.adjust_ally_score(actor, i, selection, weight);
            let by_slot = selection.formation_ties();
            let score = (
                preferred,
                finite(weight, "ally score")?,
                if by_slot {
                    0.
                } else {
                    self.total(i, Attribute::Attack)?
                },
                by_slot.then(|| std::cmp::Reverse(self.auto_target_order(i, true))),
            );
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    /// 选招和施放都按候选动作的阵列查找优先目标。
    fn preferred_enemy(&self, actor: UnitId, action: ActionId) -> Result<Option<UnitId>, String> {
        let selection = self.selection(actor, action);
        if let Some(rule) = selection.enemy {
            return Ok(self
                .scored_primary(actor, action, rule, None)?
                .map(|(target, _)| target));
        }
        // 登记加分时，标记是逐候选条件，不能在评分前锁定目标。
        if selection
            .automatic
            .is_some_and(|r| !r.enemy_bonuses.is_empty())
        {
            return Ok(None);
        }
        if selection.scoring.is_some_and(|rule| {
            !matches!(
                rule.single,
                SingleAttackScoring::Health
                    | SingleAttackScoring::HealthWithDotBonus
                    | SingleAttackScoring::HealthWithNeighborFactor { .. }
            )
        }) {
            return Ok(None);
        }
        let mut candidates = self.action_candidates(actor, action, false);
        let order = |i| {
            selection
                .formation_ties()
                .then(|| self.auto_target_order(i, false))
        };
        if selection.strong {
            return Ok(candidates.min_by_key(|&i| {
                let enemy = self.units[i.index()].spec.rule_id;
                (
                    !self.is_boss(enemy),
                    !self.elite_or_boss(enemy),
                    !selection
                        .mark
                        .is_some_and(|key| self.units[i.index()].modifiers.contains(key)),
                    order(i),
                )
            }));
        }
        Ok(selection.mark.and_then(|id| {
            let marked = |&i: &UnitId| self.units[i.index()].modifiers.contains(id);
            if selection.formation_ties() {
                candidates
                    .filter(marked)
                    .min_by_key(|&i| self.auto_target_order(i, false))
            } else {
                candidates.find(marked)
            }
        }))
    }
}
