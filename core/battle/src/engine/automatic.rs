//! 内置自动战斗。选招只读战况，执行时按需从目标随机流抽选加分者。
//! 角色用场景配置提供偏好。外部策略可以独立选择任何合法操作。
use super::operations::{SelectionRole, TurnChoice};
use super::*;
use crate::entries::Entries;
use crate::model::ChargeAdvance;
use std::cmp::Reverse;

mod bonus;

impl action::Selection<'_> {
    /// 同分裁决只影响自动取出的结果，手动候选和随机抽取始终沿用原顺序。
    fn formation_ties(&self) -> bool {
        self.automatic.is_some_and(|r| r.formation_ties)
    }

    /// 只认显式登记的单攻动作，普通治疗阈值不参与招式比较。
    fn compared_attack(&self) -> Option<&str> {
        Some(match (self.blast, self.marked, self.heal) {
            (Some((rule, ..)), _, _) => &rule.attack,
            (_, Some((rule, ..)), _) => &rule.attack,
            (_, _, Some(AutoHeal::CompareAttack { attack, .. })) => attack,
            _ => &self.automatic?.compare_enemy_scores.as_ref()?.attack,
        })
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn automatic_operation(
        &self,
        point: DecisionPoint,
        actor: Option<UnitId>,
        whole_battle: bool,
    ) -> Result<Option<BoundOperation>, String> {
        if let Some(i) = actor {
            if self.transformed(i) {
                return self.automatic_form_action(i, point);
            }
            if let Some(choice) = self.automatic_turn(i, point)? {
                return Ok(Some(choice));
            }
        }
        // 回合候选已处理完，整场自动模式继续检查当前窗口的终结技。
        if !whole_battle {
            return Ok(None);
        }
        BoundOperation::first_matching(self.legal_operations(point, None), |op| {
            self.automatic_choice(actor, op)
        })
    }

    /// 保留动作表顺序。先遇到普攻时，允许明确与它比较的战技凭更高分取代它。
    fn automatic_turn(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<Option<BoundOperation>, String> {
        let table = self.action_table(actor);
        let selections = &table.choices.selections;
        let candidates = self.turn_candidates(actor, point, true);
        if selections.iter().all(|s| s.compared_attack().is_none()) {
            return BoundOperation::first_matching(candidates, |op| {
                self.automatic_choice(Some(actor), op)
            });
        }
        // 交权动作排在本人的招式之前。本人招式按当前窗口过滤一次，保留当档可用的普攻。
        let mut available = Vec::with_capacity(selections.len());
        for op in candidates {
            let op = op?;
            if !self.automatic_candidate(Some(actor), &op)? {
                continue;
            }
            if self.turn_choice(Some(actor), op) != TurnChoice::Assist {
                available.push(op);
            } else if self.passes_precheck(&op, &[])? {
                return Ok(Some(op));
            }
        }
        let mut basic = None;
        for &op in &available {
            let action = op.action();
            let definition = table.get(action);
            if basic.is_some_and(|(_, name)| {
                definition.kind != ActionKind::Skill
                    || selections[action.0].compared_attack() != Some(name)
            }) {
                continue;
            }

            if !self.passes_precheck(&op, &available)? {
                continue;
            }
            if definition.kind != ActionKind::Basic {
                return Ok(Some(op));
            }
            basic = Some((op, definition.id.as_str()));
        }
        Ok(basic.map(|(op, _)| op))
    }

    /// 单独检查插入和强化候选时，当前窗口没有与它竞争的普攻。
    pub(super) fn automatic_choice(
        &self,
        user: Option<UnitId>,
        op: &BoundOperation,
    ) -> Result<bool, String> {
        Ok(self.automatic_candidate(user, op)? && self.passes_precheck(op, &[])?)
    }

    fn automatic_candidate(
        &self,
        user: Option<UnitId>,
        op: &BoundOperation,
    ) -> Result<bool, String> {
        let (actor, id) = (op.actor(), op.action());
        let unit = &self.units[actor];
        let action = unit.spec.actions.get(id);
        let selection = self.selection(actor, id);
        let sp = self.skill_points()[self.side(actor)];
        let auto = selection.automatic;
        let rules = self.rules();
        if auto
            .and_then(|r| r.minimum_skill_points)
            .is_some_and(|min| sp < min)
            || selection
                .ally_status
                .is_some_and(|(key, cost)| sp < cost || !unit.modifiers.contains(key))
        {
            return Ok(false);
        }
        let minimum = auto.and_then(|r| r.minimum_score);
        let needs_ally =
            selection.ally.is_some_and(|r| r.needs_energy) || selection.auto_target_lock.is_some();
        if (needs_ally || minimum.is_some())
            && !self.automatic_allies(actor, id).any(|i| {
                minimum.is_none_or(|min| {
                    let base = self.ally_weight(selection, i);
                    self.adjust_ally_score(actor, i, selection, base) >= f64::from(min)
                })
            })
        {
            return Ok(false);
        }
        if action.kind == ActionKind::Ultimate
            && rules.auto_wait_for_team_action.contains(&unit.spec.rule_id)
            && self.condition(actor, &Condition::CurrentActorInTeam)?
        {
            return Ok(false);
        }

        let needs_healing = match selection.heal {
            Some(AutoHeal::AtMost(limit)) => self
                .active_targets(actor)
                .candidates(unit.ally)
                .any(|i| self.hp_ratio(i) <= *limit),
            Some(AutoHeal::AtMostOnRow { row, limit }) => self
                .active_targets(actor)
                .candidates(unit.ally)
                .any(|i| self.units[i].on_row(*row) && self.hp_ratio(i) <= *limit),
            _ => true,
        };
        Ok(needs_healing
            && selection.skip.is_none_or(|(key, threshold)| {
                threshold.is_some_and(|limit| sp >= limit) || !unit.modifiers.contains(key)
            })
            && (self.companions.is_empty() || self.companion_auto(actor, action))
            && selection
                .designation
                .is_none_or(|rule| sp >= rule.refresh_sp || self.designated_ally().is_none())
            && match self.turn_choice(user, *op) {
                TurnChoice::Cancel => false,
                TurnChoice::Assist => self.auto_assist(user, actor, id)?,
                TurnChoice::Enhance | TurnChoice::Cast => true,
            })
    }

    /// 层数评分按动作分别寻找最高分，普攻也可沿用扩散评分。
    /// 独立预检跳过正式选敌偏好。嘲讽先限定合法中心，邻位仍看完整阵列。
    fn comparison_score(
        &self,
        actor: UnitId,
        id: ActionId,
        blast: Option<BlastScoring>,
        independent: bool,
    ) -> Result<Option<f64>, String> {
        let selection = self.selection(actor, id);
        let query = self.action_targets(actor, id);
        let role = SelectionRole::Enemy;
        let best = if let (None, Some(rule)) = (blast, selection.enemy) {
            query.scored_primary(rule, role)?
        } else if let Some(scoring) = blast.or(selection.scoring) {
            let preferred = if !independent {
                self.preferred_enemy(actor, id, role)?
            } else {
                None
            };
            query.best_blast(scoring, role, preferred, false)?
        } else {
            None
        };
        Ok(best.map(|(_, score)| score))
    }

    /// 仅与本窗口可用的普攻比较。战技仍需满足自身的目标和分数要求。
    fn passes_precheck(
        &self,
        op: &BoundOperation,
        available: &[BoundOperation],
    ) -> Result<bool, String> {
        let (actor, action) = (op.actor(), op.action());
        let selection = self.selection(actor, action);
        let automatic = selection.automatic;
        let points = usize::from(self.skill_points()[self.side(actor)]);
        let sp_bonus = |scores: &[f64]| scores[points.min(scores.len() - 1)];
        let available_basic = |attack: &str| {
            let table = self.action_table(actor);
            available
                .iter()
                .copied()
                .map(BoundOperation::action)
                .find(|&id| {
                    let a = table.get(id);
                    a.kind == ActionKind::Basic && a.id == attack
                })
        };
        let prefers_skill =
            |score: f64, attack: &str, scoring, independent| -> Result<bool, String> {
                let Some(id) = available_basic(attack) else {
                    return Ok(true);
                };
                let score = finite(score, "automatic skill score")?;
                let basic = self.comparison_score(actor, id, scoring, independent)?;
                Ok(basic.is_none_or(|value| score > value))
            };
        if let Some(rule) = automatic.and_then(|r| r.compare_enemy_scores.as_ref()) {
            let Some(skill) = self.comparison_score(actor, action, None, false)? else {
                return Ok(false);
            };
            let score = skill + sp_bonus(&rule.by_sp);
            return prefers_skill(score, &rule.attack, None, false);
        }
        if let Some((rule, basic, skill)) = selection.blast {
            let precheck = automatic.and_then(|r| r.blast_precheck);
            let independent = precheck.is_some();
            let (basic, skill) = precheck.map_or((basic, skill), |p| (p.basic, p.skill));
            let Some(score) = self.comparison_score(actor, action, Some(skill), independent)?
            else {
                return Ok(false);
            };
            let score = score + sp_bonus(&rule.by_sp);
            if !prefers_skill(score, &rule.attack, Some(basic), independent)? {
                return Ok(false);
            }
        }
        if let Some((rule, scoring, key)) = selection.marked {
            let coverage = automatic.and_then(|r| r.marked_coverage);
            let Some(score) = self.marked_attack_score(op, rule, key, coverage, points) else {
                return Ok(false);
            };
            if let Some(check) = coverage {
                if available_basic(&rule.attack).is_some() && score <= f64::from(check.basic) {
                    return Ok(false);
                }
            } else if !prefers_skill(score, &rule.attack, Some(scoring), false)? {
                return Ok(false);
            }
        }
        if let Some(AutoHeal::CompareAttack { curve, attack }) = selection.heal {
            // 指定队友的治疗曲线沿用自动选友资格。全队生命阈值仍读取己方可选单位。
            let patient = if self.targets_allies(actor, action) {
                self.lowest_hp_among(self.automatic_allies(actor, action))
            } else {
                self.lowest_hp_target(actor, self.units[actor].ally)
            };
            let Some(i) = patient else { return Ok(false) };
            let hp = self.hp_ratio(i);
            let Some(score) = curve.windows(2).find_map(|pair| {
                let (x, y) = pair[0];
                let (end, value) = pair[1];
                (x <= hp && hp <= end && x < end).then(|| y + (value - y) * (hp - x) / (end - x))
            }) else {
                return Ok(false);
            };
            let Some(scoring) = selection.heal_attack else {
                return Ok(false);
            };
            return Ok(score > 0. && prefers_skill(score, attack, Some(scoring), false)?);
        }
        Ok(true)
    }

    /// 群攻统计本次可命中的所有标记敌人，嘲讽仅限制单攻的主目标。
    fn marked_attack_score(
        &self,
        op: &BoundOperation,
        rule: &AutoMarkedAttack,
        key: ModifierId,
        coverage: Option<MarkedCoverage>,
        points: usize,
    ) -> Option<f64> {
        let actor = op.actor();
        let mut marked = 0;
        let mut total = 0;
        for i in self.action_targets(actor, op.action()).opponents() {
            total += 1;
            marked += usize::from(self.units[i].modifiers.contains(key));
        }
        if total == 0 {
            return None;
        }
        let base = rule.by_sp.get(points).or_else(|| rule.by_sp.last())?;
        let bonus = match coverage {
            Some(check) if marked < total && points >= usize::from(check.minimum_points) => {
                f64::from(check.missing_bonus)
            }
            Some(_) => 0.,
            None => *rule.by_count.get(marked).or_else(|| rule.by_count.last())?,
        };
        Some(base + bonus)
    }

    /// 登记者优先续上增益。有资格取得额外回合的队员优先交权。
    fn auto_assist(
        &self,
        user: Option<UnitId>,
        owner: UnitId,
        action: ActionId,
    ) -> Result<bool, String> {
        let Some(rule) = self.assist_rule(owner, action) else {
            return Ok(true);
        };
        let caster = &self.units[owner];
        if user != Some(owner) {
            return Ok(
                rule.all_extra || user.is_some_and(|i| rule.partners.contains(&self.rule_id(i)))
            );
        }
        if caster
            .dynamic_values
            .get(&rule.flag_turns)
            .is_some_and(|&turns| turns > 0.)
        {
            return Ok(true);
        }
        for &id in &caster.spec.actions.choices.refresh {
            if self.affordable(owner, id, CastMode::Normal)? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 变身优先表自行判断使用时机。切换强化档位时仍需确保下一档有愿意使用的普攻。
    fn automatic_form_action(
        &self,
        actor: UnitId,
        point: DecisionPoint,
    ) -> Result<Option<BoundOperation>, String> {
        let candidates = self
            .turn_candidates(actor, point, true)
            .collect::<Result<Entries<_>, _>>()?;
        if candidates.as_slice().is_empty() {
            return Ok(None);
        }
        for &(action, checks) in &self.action_table(actor).choices.priority {
            let Some(&op) = candidates
                .iter()
                .find(|op| op.actor() == actor && op.action() == action)
            else {
                continue;
            };
            if self.form_conditions_met(actor, action, "actions", checks)? {
                return Ok(Some(op));
            }
        }
        Err("transformation policy declined all legal actions".into())
    }

    /// 省略点名时，策略只对当前窗口的候选排序。仅限自动的条件不缩小手动候选。
    pub(super) fn default_primary(
        &mut self,
        actor: UnitId,
        id: ActionId,
        role: SelectionRole,
    ) -> Result<Option<UnitId>, String> {
        let selection = self.selection(actor, id);
        if matches!(role, SelectionRole::Ally) {
            if let Some(rule) = selection.designation {
                let candidates = self.target_window(actor, id, role).candidates();
                return Ok(rule.choose_ally(candidates.map(|i| (i, self.rule_id(i)))));
            }
            return Ok(self.preferred_ally(actor, id)?.or_else(|| {
                self.lowest_hp_among(self.target_window(actor, id, role).candidates())
            }));
        }
        let window = self.target_window(actor, id, role);
        let action = self.action_table(actor).get(id);
        let ally = self.units[actor].ally;
        if ally {
            if let Some(target) = self.preferred_enemy(actor, id, role)? {
                return Ok(Some(target));
            }
            if let Some(rule) = selection.scoring {
                if let Some((target, _)) = self
                    .action_targets(actor, id)
                    .best_blast(rule, role, None, true)?
                {
                    return Ok(Some(target));
                }
            }
        }
        Ok(self
            .companion_target(actor, action)
            .filter(|&i| window.contains(i))
            .or_else(|| {
                self.lowest_hp_by_formation(window.candidates(), ally && selection.formation_ties())
            }))
    }

    fn automatic_allies(&self, actor: UnitId, id: ActionId) -> impl Iterator<Item = UnitId> + '_ {
        let selection = self.selection(actor, id);
        let needs_energy = selection.ally.is_some_and(|rule| rule.needs_energy);
        let lock = selection.auto_target_lock;
        self.target_window(actor, id, SelectionRole::Ally)
            .candidates()
            .filter(move |&i| {
                // 能量槽上限为零的队友使用独立资源，自动回能优先留给有缺口的队友。
                let ally = &self.units[i];
                (!needs_energy || (i != actor && ally.energy < ally.spec.max_energy))
                    && !lock.is_some_and(|key| ally.modifiers.has_source(key, actor))
            })
    }

    fn charge_advance_score(
        &self,
        target: UnitId,
        mode: ChargeAdvance,
        weight: f64,
        team_power: f64,
        bonus: f64,
    ) -> (bool, f64) {
        let unit = &self.units[target];
        let normal = unit.spec.max_energy > 0.;
        let charge = if !normal {
            // 独立资源没有普通能量进度，按未满档乘特殊资源系数。
            100. * 0.1
        } else if unit.energy < unit.spec.max_energy {
            100.
        } else {
            1.
        };
        let delay = unit.axis.and_then(|a| self.axis_wait(a)).unwrap_or(0.);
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
                let mut score = 10. * (60. + 40. * share) + score;
                if delay <= 0. {
                    score *= 0.00010000006;
                }
                (true, score)
            }
        }
    }

    fn ally_weight(&self, selection: &action::Selection<'_>, i: UnitId) -> f64 {
        selection
            .weights
            .or_else(|| selection.preference.map(|p| &p.weights))
            .and_then(|weights| weights.get(&self.rule_id(i)))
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
            if self.units[i].modifiers.has_source(key, actor) {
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
        let action = self.action_table(actor).get(id);
        let selection = self.selection(actor, id);
        let mode = selection.ally.and_then(|r| r.charge_advance);
        let preference = selection.preference;
        // 仅限制队员资格时，仍在合格候选中按生命比例选友。
        if selection.weights.is_none()
            && preference.is_none()
            && mode.is_none()
            && selection.bonuses.is_empty()
        {
            return Ok(self.lowest_hp_among(self.automatic_allies(actor, id)));
        }
        let promoted = preference
            .and_then(|p| p.promoted.as_ref())
            .filter(|_| self.elation_promoted(actor));
        let random = if let Some(bonus) = preference.and_then(|p| p.random_bonus) {
            let mut candidates: operations::Targets = self.automatic_allies(actor, id).collect();
            let ids = candidates.as_mut_slice();
            if ids.is_empty() {
                return Ok(None);
            }
            let scores = self.score_pool(actor, ids)?;
            Some((
                self.draw_by_score(actor, (&action.id).into(), scores)?,
                bonus,
            ))
        } else {
            None
        };
        let selection = self.selection(actor, id);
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
        let by_slot = selection.formation_ties();
        let mut best = None;
        for i in self.automatic_allies(actor, id) {
            let weight = weight_for(i) * self.ally_score_factor(i, attribute)?;
            let promotion = promoted
                .filter(|(owner, _)| *owner == self.rule_id(i))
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
            let score = (
                preferred,
                finite(weight, "ally score")?,
                if by_slot {
                    0.
                } else {
                    self.total(i, Attribute::Attack)?
                },
                by_slot.then(|| Reverse(self.auto_target_order(i, true))),
            );
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    /// 选招和施放都按候选动作的阵列查找优先目标。
    fn preferred_enemy(
        &self,
        actor: UnitId,
        action: ActionId,
        role: SelectionRole,
    ) -> Result<Option<UnitId>, String> {
        let selection = self.selection(actor, action);
        if let Some(rule) = selection.enemy {
            return Ok(self
                .action_targets(actor, action)
                .scored_primary(rule, role)?
                .map(|(i, _)| i));
        }
        // 登记加分时，标记是逐候选条件，不能在评分前锁定目标。
        use SingleAttackScoring::{Health, HealthWithDotBonus, HealthWithNeighborFactor};
        if !selection.strong && selection.mark.is_none()
            || selection
                .automatic
                .is_some_and(|r| !r.enemy_bonuses.is_empty())
            || selection.scoring.is_some_and(|s| {
                !matches!(
                    s.single,
                    Health | HealthWithDotBonus | HealthWithNeighborFactor { .. }
                )
            })
        {
            return Ok(None);
        }
        let candidates = self.target_window(actor, action, role).candidates();
        let by_slot = selection.formation_ties();
        let order = |i| by_slot.then(|| self.auto_target_order(i, false));
        let marked = |i: UnitId| {
            selection
                .mark
                .is_some_and(|key| self.units[i].modifiers.contains(key))
        };
        Ok(if selection.strong {
            candidates.min_by_key(|&i| (Reverse(self.enemy_rank(i)), !marked(i), order(i)))
        } else {
            candidates.filter(|&i| marked(i)).min_by_key(|&i| order(i))
        })
    }
}
