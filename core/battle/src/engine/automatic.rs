//! 内置自动战斗。选招只读战况，执行时按需从目标随机流抽选加分者。
//! 角色用场景配置提供偏好。外部策略可以独立选择任何合法操作。
use super::*;
use crate::model::ChargeAdvance;

pub(super) mod adjacent;
pub(super) mod enemy_buffs;
mod coefficients {
    pub(super) mod generated_ai_cleanse;
    pub(super) mod generated_ai_count;
    pub(super) mod generated_ai_shield;
    pub(super) mod generated_ai_stance;
    pub(super) mod generated_ai_summon;
}
use coefficients::{
    generated_ai_cleanse as cleanse, generated_ai_count as count, generated_ai_shield as shield,
    generated_ai_stance as stance, generated_ai_summon as summon,
};
mod inputs;
mod precheck;
pub(crate) mod primitives;
mod score;
use primitives::point_bonus;
use score::prefers_skill;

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
        self.enhanced_basics(i, point).any(|next| {
            self.automatic_choice(Some(i), &next)
                && (!self.selection(i, enhance).check_points
                    || self.prefer_enhancement(i, next.action))
        })
    }

    pub(super) fn automatic_choice(&self, user: Option<UnitId>, op: &BoundOperation) -> bool {
        let actor = op.actor;
        let unit = &self.units[actor.index()];
        let action = unit.spec.actions.get(op.action);
        let selection = &unit.spec.actions.choices.selections[op.action.0];
        let rules = &self.input.mechanics;
        if let Some(rule) = unit.spec.actions.choices.breath {
            if op.action != rule.claw && self.auto_end_breath(actor, rule) {
                return false;
            }
        }
        if selection.check_points && self.auto_tag(actor, crate::model::AutoTag::PreferBasic) {
            return false;
        }
        if let Some(rule) = selection.designation {
            // Skill02_ForceUseWhenNoLingShi 结束预检，已有持有者时才需检查刷新费用。
            if self.designated_ally().is_some()
                && (self.sp[self.side(actor)] < rule.refresh_sp
                    || (selection.check_points && !self.allows_spending(actor, action)))
            {
                return false;
            }
        } else if selection.check_points && !self.allows_spending(actor, action) {
            return false;
        }
        if action.kind == ActionKind::Ultimate
            && unit
                .spec
                .actions
                .choices
                .auto_profile
                .is_some_and(|p| p.wait_for_opening_buff)
            && self.wait_for_buff(actor)
        {
            return false;
        }
        if selection.check_points {
            if let Some(minimum) = unit
                .spec
                .actions
                .choices
                .auto_profile
                .and_then(|p| p.skill_point_gate)
            {
                if !score::gated_skill(self.sp[self.side(actor)], minimum)
                    .is_some_and(|s| prefers_skill(s, 100.))
                {
                    return false;
                }
            }
            if let Some((basic, scores)) = unit
                .spec
                .actions
                .choices
                .auto_profile
                .and_then(|p| p.team_skill)
            {
                let skill = f64::from(scores[usize::from(self.sp[self.side(actor)].min(4))]);
                if self
                    .candidates(actor, !unit.ally)
                    .any(|i| !prefers_skill(skill, self.common_attack_score(i, basic).0))
                {
                    return false;
                }
            }
        }
        if let Some(rule) = selection.ally {
            if let Some(minimum) = rule.minimum_score {
                if !self.automatic_allies(actor, op.action).any(|i| {
                    let base = selection
                        .weights
                        .and_then(|w| w.get(&self.units[i.index()].spec.rule_id))
                        .copied()
                        .unwrap_or_default();
                    self.adjust_ally_score(actor, i, selection, base) >= f64::from(minimum)
                }) {
                    return false;
                }
            }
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

        // 已登记角色的常规普攻分都低于 BPSkillPriority 的 99999。
        if selection.check_points && self.auto_tag(actor, crate::model::AutoTag::PreferSkill) {
            return true;
        }
        if selection.check_points {
            if let Some(basic) = unit
                .spec
                .actions
                .choices
                .auto_profile
                .and_then(|p| p.count_attack)
            {
                let mut count = 0;
                let mut rank = 0;
                let mut best = f64::NEG_INFINITY;
                for i in self.candidates(actor, !unit.ally) {
                    count += 1;
                    rank = rank.max(self.enemy_rank(i));
                    best = best.max(self.common_attack_score(i, basic).0);
                }
                let enemies = count::ALIVE[count.min(count::ALIVE.len() - 1)];
                let points = usize::from(self.sp[self.side(actor)].min(4));
                let skill = count::BASE
                    + count::SCALE * enemies * count::RANK[rank]
                    + count::POINTS[points];
                if !prefers_skill(skill, best) {
                    return false;
                }
            }
        }
        if let Some((rule, basic)) = selection
            .enemy
            .and_then(|r| r.compare_basic.map(|basic| (r, basic)))
        {
            let Ok(Some((_, skill))) = self.scored_primary(actor, rule, false) else {
                return false;
            };
            let bonus = point_bonus(self.sp[self.side(actor)]);
            if self
                .candidates(actor, !unit.ally)
                .any(|i| !prefers_skill(skill + bonus, self.common_attack_score(i, basic).0))
            {
                return false;
            }
        }
        // 两招均登记了层数评分时，按各自最优目标比较，避免将普攻固定成单攻生命曲线。
        if selection.check_points {
            if let Some(skill) = selection.enemy.filter(|r| r.compare_basic.is_none()) {
                let basic = unit.spec.actions.entries().find_map(|(id, a)| {
                    if a.kind == ActionKind::Basic {
                        self.selection(actor, id).enemy
                    } else {
                        None
                    }
                });
                if let Some(basic) = basic {
                    let (Ok(Some((_, a))), Ok(Some((_, b)))) = (
                        self.scored_primary(actor, skill, false),
                        self.scored_primary(actor, basic, false),
                    ) else {
                        return false;
                    };
                    if !prefers_skill(a, b) {
                        return false;
                    }
                }
            }
        }
        if let Some(basic) = selection.stance_skill {
            // AddPp_Ren_BpSkillHPPercent 在两成至八成生命之间线性增长。
            let hp = unit.hp / unit.health.max_hp;
            let score = stance::LIMIT * ((hp - stance::LOW) / stance::SPAN).clamp(0., 1.)
                + stance::POINTS[usize::from(self.sp[self.side(actor)].min(4))];
            if self
                .candidates(actor, !unit.ally)
                .any(|i| !prefers_skill(score, self.common_attack_score(i, basic).0))
            {
                return false;
            }
        }
        if let Some((rule, basic_score, skill_score)) = selection.blast {
            let points = usize::from(self.sp[self.side(actor)]);
            let bonus = rule.by_sp[points.min(rule.by_sp.len() - 1)];
            let basic = self
                .candidates(actor, !unit.ally)
                .map(|i| self.common_attack_score(i, basic_score).0)
                .fold(f64::NEG_INFINITY, f64::max);
            let Ok(Some((_, skill))) = self.best_blast(actor, skill_score, None) else {
                return false;
            };
            if !prefers_skill(skill + bonus, basic) {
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
        // 已登记的忆灵治疗曲线取代早期场景随联动保存的固定阈值。
        matches!(
            selection.heal,
            Some(AutoHeal::SummonOrRestore { .. } | AutoHeal::SummonOrCleanse { .. })
        ) || self.companions.is_empty()
            || self.companion_auto(actor, action)
    }

    /// 只统计可选敌人，在一次遍历中同时求出单攻最高分。平分时保留普攻。
    fn prefer_marked_attack(
        &self,
        actor: UnitId,
        rule: &AutoMarkedAttack,
        scoring: BlastScoring,
        key: ModifierId,
    ) -> bool {
        let unit = &self.units[actor.index()];
        let mut marked = 0;
        let mut total = 0;
        let mut best = f64::NEG_INFINITY;
        for target in self.candidates(actor, !unit.ally) {
            total += 1;
            if self.units[target.index()].modifiers.contains(key) {
                marked += 1;
            }
            best = best.max(self.common_attack_score(target, scoring).0);
        }
        let points = usize::from(self.sp[self.side(actor)]);
        let base = rule.by_sp.get(points).or_else(|| rule.by_sp.last());
        if let Some((basic, minimum, bonus)) = rule.coverage {
            let extra = if marked < total && points >= usize::from(minimum) {
                f64::from(bonus)
            } else {
                0.
            };
            return total > 0 && base.is_some_and(|s| prefers_skill(s + extra, f64::from(basic)));
        }
        let bonus = rule.by_count.get(marked).or_else(|| rule.by_count.last());
        matches!((base, bonus), (Some(a), Some(b)) if best.is_finite() && prefers_skill(a+b,best))
    }

    /// 与实际选人使用同一批候选，按当前生命比较治疗与普攻。平分沿用动作注册顺序。
    fn should_heal(&self, actor: UnitId, rule: &AutoHeal, scoring: Option<BlastScoring>) -> bool {
        let unit = &self.units[actor.index()];
        let i = if matches!(rule, AutoHeal::SummonOrRestore { .. }) {
            let Some(i) = self.owned_memosprite(actor) else {
                return true;
            };
            i
        } else {
            let target = match rule {
                AutoHeal::AtMostOnRow { row, .. } => self.lowest_hp_among(
                    self.candidates(actor, unit.ally)
                        .filter(|&i| self.units[i.index()].on_row(*row)),
                    false,
                ),
                _ => self.lowest_hp_target(actor, unit.ally),
            };
            let Some(i) = target else {
                return false;
            };
            i
        };
        let patient = &self.units[i.index()];
        let hp = patient.hp / patient.health.max_hp;
        match rule {
            AutoHeal::AtMost(limit) | AutoHeal::AtMostOnRow { limit, .. } => hp <= *limit,
            AutoHeal::ReinforceShield { key, mute, row } => {
                let missing = self.candidates(actor, true).any(|i| {
                    let recipient = &self.units[i.index()];
                    row.is_none_or(|r| recipient.on_row(r)) && !recipient.shields.has(actor, *key)
                });
                let points = self.sp[self.side(actor)];
                missing
                    || (!mute
                        && points >= shield::MIN_SP
                        && (points >= shield::RELEASE
                            || !self
                                .living_participants()
                                .any(|i| self.auto_tag(i, crate::model::AutoTag::AdvancedReserve))))
            }
            AutoHeal::RefreshSummon { remaining } => {
                self.sp[self.side(actor)] >= summon::MIN_SP
                    || matches!(unit.dynamic_values.get_local(*remaining),Ok(Some(n)) if n<=summon::LEFT)
                    || self.living_participants().any(|id| {
                        let ally = &self.units[id.index()];
                        ally.hp <= summon::HP * ally.health.max_hp
                    })
            }
            AutoHeal::Adjacent { turns } => {
                let remaining = match unit.dynamic_values.get_local(*turns) {
                    Ok(Some(value)) => value,
                    Ok(None) => 0., // 尚未挂上禳命。
                    Err(_) => return false,
                };
                let hp = self
                    .living_allies()
                    .map(|i| {
                        let ally = &self.units[i.index()];
                        ally.hp / ally.health.max_hp
                    })
                    .fold(1., f64::min);
                let (basic, skill) = adjacent::scores(remaining, hp, self.sp[self.side(actor)]);
                prefers_skill(skill, basic)
            }
            AutoHeal::SummonOrCleanse { .. } => {
                let points = self.sp[self.side(actor)];
                let absent = self.owned_memosprite(actor).is_none();
                let controlled = self.living_allies().any(|i| self.has_control_status(i));
                let injured = self.living_participants().any(|id| {
                    let ally = &self.units[id.index()];
                    ally.hp < cleanse::HP * ally.health.max_hp
                });
                if !absent
                    && !controlled
                    && !injured
                    && points < cleanse::RELEASE
                    && self
                        .living_participants()
                        .any(|id| self.auto_tag(id, crate::model::AutoTag::AdvancedReserve))
                {
                    return false;
                }
                let score = cleanse::POINTS[usize::from(points.min(4))]
                    + if absent { cleanse::ABSENT } else { 0. }
                    + if controlled { cleanse::CONTROL } else { 0. }
                    + if injured { cleanse::INJURY } else { 0. };
                scoring.is_some_and(|basic| {
                    self.candidates(actor, !unit.ally)
                        .all(|id| prefers_skill(score, self.common_attack_score(id, basic).0))
                })
            }
            AutoHeal::CompareAttack { curve, .. } | AutoHeal::SummonOrRestore { curve, .. } => {
                let Some(score) = score::mapped(
                    hp,
                    curve
                        .windows(2)
                        .map(|pair| (pair[0].0, pair[1].0, pair[0].1, pair[1].1)),
                ) else {
                    return false;
                };
                let Some(scoring) = scoring else {
                    return false;
                };
                score > 0.
                    && self.candidates(actor, !unit.ally).all(|target| {
                        prefers_skill(score, self.common_attack_score(target, scoring).0)
                    })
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
            let actions = &self.units[actor.index()].spec.actions;
            if actions
                .choices
                .auto_profile
                .and_then(|p| p.advance_enemies.as_ref())
                == Some(&actions.get(action).id)
                && self.auto_input(
                    &inputs::Frame::precheck(actor, action),
                    AutoQuery::KeepDelay,
                )? > 0.
            {
                continue;
            }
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

    /// 4.8 Base_Common_CompareDPTWithDamageCarry 只给一次抽中的队员高分。
    /// 预检和手动指定都不抽样；候选与合法操作共用当前参战名单。
    pub(super) fn designated_primary(
        &mut self,
        actor: UnitId,
        rule: &DesignationRules,
    ) -> Result<Option<UnitId>, String> {
        let mut ids: Vec<_> = self.teammates(actor).collect();
        self.draw_weighted_target(actor, (&rule.action).into(), &mut ids, Some(&rule.weights))
            .map(Some)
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
                    false,
                )
            }));
        }
        let preferred = if self.units[actor.index()].ally {
            if let Some(rule) = selection.enemy {
                return Ok(self
                    .scored_primary(actor, rule, selection.priority_attack)?
                    .map(|(i, _)| i));
            }
            let current = selection
                .stance_basic
                .filter(|(key, _)| self.units[actor.index()].modifiers.contains(*key))
                .map(|(_, score)| score);
            if let Some(rule) = current.or(selection.scoring) {
                if matches!(
                    rule.single,
                    SingleAttackScoring::Health
                        | SingleAttackScoring::HealthWithNeighborFactor { .. }
                ) {
                    if let Some(marked) = self.preferred_enemy(actor, id) {
                        return Ok(Some(marked));
                    }
                }
                return Ok(self
                    .best_blast(actor, rule, Some(id))?
                    .map(|(target, _)| target));
            }
            self.preferred_enemy(actor, id)
        } else {
            None
        };
        let preferred = preferred.or_else(|| self.companion_target(actor, action));
        let ally = self.units[actor.index()].ally;
        Ok(preferred.or_else(|| self.lowest_hp_among(self.candidates(actor, !ally), ally)))
    }

    /// DefaultNormalSkill / DefaultBPSkill 选敌时读取当前目标的行为标记。
    /// 降权提前结束评分，常规优先标记加分后仍比较联动的目标组。
    pub(super) fn auto_target_priority(
        &self,
        target: UnitId,
    ) -> Option<crate::model::AutoTargetPriority> {
        use crate::model::AutoTargetPriority;
        let mut higher = false;
        for &(key, priority) in self.modifier_index.auto_priorities.iter() {
            if self.units[target.index()].modifiers.contains(key) {
                match priority {
                    AutoTargetPriority::Higher => higher = true,
                    AutoTargetPriority::KeepActionDelay => {}
                    AutoTargetPriority::Lower => return Some(AutoTargetPriority::Lower),
                }
            }
        }
        higher.then_some(AutoTargetPriority::Higher)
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
        let carry = self.units[actor.index()]
            .spec
            .actions
            .choices
            .auto_profile
            .map(|p| &p.energy_carry)
            .filter(|w| needs_energy && !w.is_empty());
        let maximum = carry.map_or(0., |w| {
            self.living_participants()
                .filter(|&i| i != actor && self.accepts_primary(actor, id, i))
                .filter_map(|i| w.get(&self.units[i.index()].spec.rule_id).copied())
                .fold(0., f64::max)
        });
        self.candidates(actor, true).filter(move |&i| {
            self.accepts_primary(actor, id, i)
                && (!needs_energy || self.can_restore_ally_energy(actor, i))
                && carry.is_none_or(|w| {
                    maximum <= 0.
                        || w.get(&self.units[i.index()].spec.rule_id)
                            .is_some_and(|v| *v >= maximum * 0.99999)
                })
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
        let charge = if self.auto_tag(target, crate::model::AutoTag::NoNeedCharge) {
            charge * 0.5
        } else {
            charge
        };
        let score = delay + charge + bonus + 0.2;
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

    /// 在实际选人时计入临时强度变化。
    pub(in crate::engine) fn front_power_score(&self, i: UnitId) -> Result<f64, String> {
        let panel = self
            .roster_position(i)
            .and_then(|index| self.input.mechanics.currency_wars.get(index))
            .ok_or("front power score requires a currency wars panel")?;
        let front =
            CurrencyWarsDamage::effective_panel(panel, &self.units[i.index()].modifiers)?.front;
        Ok((front.base * (1. + front.bonus)).clamp(0., 1000000.))
    }

    fn preferred_ally(&mut self, actor: UnitId, id: ActionId) -> Result<Option<UnitId>, String> {
        let action = self.units[actor.index()].spec.actions.get(id);
        let selection = self.selection(actor, id);
        let rule = selection.ally;
        if matches!(selection.heal, Some(AutoHeal::Adjacent { .. })) {
            let ids: Vec<_> = self.automatic_allies(actor, id).collect();
            if ids.is_empty() {
                return Ok(None);
            }
            // 加权抽选会压缩正权重候选，治疗范围仍需包含零权重队友。
            let bonus = self.draw_by_score(actor, (&action.id).into(), &mut ids.clone())?;
            return Ok(self.adjacent_heal_target(&ids, bonus));
        }
        if let (Some(scores), Some(bonus)) = (
            selection.weights,
            self.units[actor.index()]
                .spec
                .actions
                .choices
                .auto_profile
                .and_then(|p| p.ally_score_bonus),
        ) {
            let mut ids: Vec<_> = self.automatic_allies(actor, id).collect();
            return self.draw_bonus_target(actor, (&action.id).into(), &mut ids, scores, bonus);
        }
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
            let weight = weight_for(i)
                * match rule.and_then(|r| r.score_attribute) {
                    None => 1.,
                    Some(crate::model::AllyScoreAttribute::Speed) => {
                        self.total(i, Attribute::Speed)?.clamp(0., 100000.)
                    }
                    Some(crate::model::AllyScoreAttribute::FrontPower) => {
                        self.front_power_score(i)?
                    }
                };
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
            let score = (
                preferred,
                finite(weight, "ally score")?,
                std::cmp::Reverse(self.auto_target_order(i, true)),
            );
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    /// 返回调整后的分数和是否撤销指定优先级。
    pub(super) fn with_target_priority(&self, i: UnitId, score: f64) -> (f64, bool) {
        match self.auto_target_priority(i) {
            Some(crate::model::AutoTargetPriority::Higher) => (score + 16_406_250., false),
            Some(crate::model::AutoTargetPriority::Lower) => (0.01, true),
            _ => (score, false),
        }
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
                    self.auto_target_order(i, false),
                )
            });
        }
        let id = selection.mark?;
        self.candidates(actor, false)
            .filter(|&i| self.units[i.index()].modifiers.contains(id))
            .min_by_key(|&i| self.auto_target_order(i, false))
    }
}
