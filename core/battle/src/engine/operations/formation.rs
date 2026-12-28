//! 选择时冻结名单，效果执行前再次检查存活。
use super::*;

const INLINE_CANDIDATES: usize = 8;

/// 扩散评分与实际命中共用格距判定。空格或不可选单位不使两端靠拢。
fn adjacent(pos: BattlePosition, anchor: Option<BattlePosition>) -> bool {
    matches!(
        (pos, anchor),
        (
            BattlePosition::Line { row, slot },
            Some(BattlePosition::Line { row: other, slot: origin })
        ) if row == other && slot.abs_diff(origin) == 1
    )
}

/// 同排从左到右，同格和无格位时按入场顺序。
pub(super) fn formation_key(pos: BattlePosition, entry: usize) -> (u8, usize, usize) {
    match pos {
        BattlePosition::Line { row, slot } => (u8::from(row == BattleRow::Back), slot, entry),
        BattlePosition::Support => (2, 0, entry),
        BattlePosition::Beyond => (3, 0, entry),
    }
}

#[derive(Clone, Copy)]
struct Candidate {
    key: f64,
    secondary: bool,
    formation: (u8, usize, usize),
    id: UnitId,
}

impl Candidate {
    /// 只有已写入的前缀参与排序，空闲槽沿用施放者的有效编号。
    fn buffer(actor: UnitId) -> [Self; INLINE_CANDIDATES] {
        [Self {
            key: 0.,
            secondary: false,
            formation: (0, 0, 0),
            id: actor,
        }; INLINE_CANDIDATES]
    }

    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        self.key
            .total_cmp(&other.key)
            .then_with(|| self.secondary.cmp(&other.secondary))
            .then_with(|| self.formation.cmp(&other.formation))
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 自动同分时先比较所在排，友方按格号降序、敌方按格号升序，同格保留入场顺序。
    pub(in crate::engine) fn auto_target_order(
        &self,
        i: UnitId,
        friendly: bool,
    ) -> (u8, usize, usize) {
        let position = self.units[i.index()]
            .position
            .unwrap_or(BattlePosition::Beyond);
        let (row, slot, entry) = formation_key(position, self.observed_actor_index(i));
        (row, if friendly { usize::MAX - slot } else { slot }, entry)
    }

    /// 复用普通、精英、首领三档强度，供状态重排和自动选敌使用。
    pub(in crate::engine) fn enemy_rank(&self, i: UnitId) -> usize {
        let id = self.units[i.index()].spec.rule_id;
        if self.is_boss(id) {
            2
        } else {
            usize::from(self.elite_or_boss(id))
        }
    }

    /// 持续条件和逐目标效果共用同一个阵容与阵位判断。
    pub(in crate::engine) fn roster_on_row(&self, i: UnitId, row: BattleRow) -> bool {
        self.is_participating_character(i)
            && self.units[i.index()].alive()
            && self.units[i.index()].on_row(row)
    }

    /// 施放前只读取已经绑定或可确定的目标，避免预先抽取随机目标。
    pub(in crate::engine) fn skill_targets_ally(&self, recipient: UnitId) -> Result<bool, String> {
        let Some(active) = self.current_action else {
            return Ok(false);
        };
        let caster = active.actor;
        if self.event.source.and_then(Source::unit) != Some(caster)
            || self.units[caster.index()].ally != self.units[recipient.index()].ally
        {
            return Ok(false);
        }
        // 全队光环按施加状态时的名单判定，包含暂时不可选的队员。
        if active.definition.effects.iter().any(|effect| {
            matches!(
                effect,
                Effect::AddModifier {
                    target: Target::TeamAuraRecipients,
                    ..
                }
            )
        }) && self.team_aura_recipients().any(|i| i == recipient)
        {
            return Ok(true);
        }
        if !self.selectable(caster, recipient) {
            return Ok(false);
        }
        if self.bound_target == Some(recipient) {
            return Ok(true);
        }
        // 清除旧契约等全队清理操作不参与本次技能选人。
        use super::profiles::support_target;
        for effect in &active.definition.effects {
            if support_target(effect) == Some(Target::AllAllies) {
                return Ok(true);
            }
            let Effect::WithTargets {
                selection: q,
                effects,
            } = effect
            else {
                continue;
            };
            if q.side != TargetSide::Friendly
                || matches!(
                    q.order,
                    TargetOrder::Random
                        | TargetOrder::HighestScore
                        | TargetOrder::HighestFrontPowerScore
                        | TargetOrder::WeightedScore
                        | TargetOrder::LowestShield
                )
                || !effects
                    .iter()
                    .any(|e| support_target(e) == Some(Target::ContextTarget))
            {
                continue;
            }
            q.validate()?;
            let center = match q.area {
                TargetArea::Ally(i) | TargetArea::AllyIncludingUnselectable(i) => {
                    if i == recipient {
                        return Ok(true);
                    }
                    continue;
                }
                TargetArea::AllyBlast(i) => {
                    if i.index() >= self.input.allies.len() {
                        return Err("selected ally index outside roster".into());
                    }
                    Some(i)
                }
                // 施放前不能预判内层选人。实际展开时由外层 ContextTarget 定位。
                TargetArea::ContextAllyBlast => continue,
                TargetArea::Neighbors => Some(caster),
                _ => self.bound_target,
            };
            let frame = self.target_scope(center, 1);
            let side = self.field.side(self.units[caster.index()].ally);
            if self
                .ordered_group(caster, *q, side, &frame, None)?
                .any(|i| i == recipient)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 主目标与扩散常拆成两个效果。攻击开始时先通知能确定的目标，
    /// 随机、条件和弹射落点留到实际选中时再通知。
    pub(in crate::engine) fn announce_attack_selection(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        explicit: Option<&[Effect]>,
    ) -> Result<(), String> {
        let Some(effects) = explicit.or_else(|| {
            self.current_action
                .filter(|active| {
                    active.actor == actor && !matches!(active.mode, CastMode::Controlled(_))
                })
                .map(|active| active.definition.effects.as_slice())
        }) else {
            return Ok(());
        };
        for effect in effects {
            // 之后的主目标尚未提交，后续段实际命中时再通知。
            if matches!(
                effect,
                Effect::SelectNextEnemy { .. } | Effect::ChoosePartyMember { .. }
            ) {
                break;
            }
            let mut victims = if let Effect::WithTargets { selection, effects } = effect {
                if selection.side != TargetSide::Opposing
                    || !matches!(
                        selection.area,
                        TargetArea::Blast
                            | TargetArea::Splash
                            | TargetArea::All
                            | TargetArea::Row(_)
                            | TargetArea::Slot { .. }
                    )
                    || selection.order != TargetOrder::Formation
                    || !effects
                        .iter()
                        .any(|e| targets::direct_attack_target(e) == Some(Target::ContextTarget))
                {
                    continue;
                }
                self.select_group(actor, action, *selection)?.0
            } else if matches!(
                effect,
                Effect::DynamicBounce { .. } | Effect::PreselectedVolley { .. }
            ) {
                // 弹射和齐射按可选范围预告，段数求值和落点抽取留给实际执行。
                self.targets(actor, action, Target::AllEnemies)?
            } else if let Some(target @ (Target::AbilityTarget | Target::AllEnemies)) =
                targets::direct_attack_target(effect)
            {
                self.targets(actor, action, target)?
            } else {
                continue;
            };
            self.before_attack_hits(actor, action, victims.as_mut_slice())?;
        }
        Ok(())
    }

    pub(in crate::engine) fn select_group(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        q: TargetSelection,
    ) -> Result<(Targets, state::TargetFrame), String> {
        self.select_group_for(actor, action, q, None)
    }

    /// 施放前按候选动作类别判断对方阵列，效果结算时沿用当前动作。
    pub(super) fn select_group_for(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        q: TargetSelection,
        pending: Option<ActionKind>,
    ) -> Result<(Targets, state::TargetFrame), String> {
        use TargetArea as A;
        use TargetOrder as O;
        q.validate()?;
        if let A::Ally(i) | A::AllyIncludingUnselectable(i) | A::AllyBlast(i) = q.area {
            if !self.units[actor.index()].ally || i.index() >= self.input.allies.len() {
                return Err("selected ally index outside roster".into());
            }
        }
        // 选人和子效果的 IsPrimary、Distance 共用一次定位。中心退场时仍按落点原格扩散。
        let opposing = |&i: &UnitId| self.units[i.index()].ally != self.units[actor.index()].ally;
        let frame = match q.area {
            A::EventSplash => self.target_scope(self.event.target.filter(opposing), 1),
            A::ContextBlast | A::ContextSplash => {
                let center = self
                    .target_context
                    .target
                    .filter(opposing)
                    .ok_or("context blast or splash requires an opposing context target")?;
                let mut frame = self.target_scope(Some(center), 1);
                if let Some(outer) = self.target_context.frame {
                    if let Some(bounce) = outer.bounce.filter(|b| b.landing == center) {
                        frame.anchor = bounce.anchor;
                    } else if outer.primary == Some(center) {
                        frame.anchor = outer.anchor;
                    }
                    frame.bounce = outer.bounce;
                    frame.from_primary = outer.from_primary && outer.primary == Some(center);
                }
                frame
            }
            A::Blast | A::Splash => {
                let mut frame = self.target_scope(self.bound_target.filter(opposing), 1);
                frame.from_primary = true;
                frame
            }
            A::ContextAllyBlast => {
                let center = self
                    .target_context
                    .target
                    .filter(|i| !opposing(i))
                    .ok_or("context ally blast requires a friendly context target")?;
                self.target_scope(Some(center), 1)
            }
            A::AllyBlast(id) => self.target_scope(Some(id), 1),
            A::Neighbors => self.target_scope(Some(actor), 1),
            A::AbilitySplash => self.target_scope(self.bound_target.filter(|i| !opposing(i)), 1),
            _ => self.target_scope(self.bound_target, 1),
        };
        let ally = self.units[actor.index()].ally == (q.side == TargetSide::Friendly);
        let finished;
        let indices: &[UnitId] = match &q.area {
            A::Ally(i) | A::AllyIncludingUnselectable(i) => std::slice::from_ref(i),
            A::AttackTargets => {
                finished = self
                    .finished_attack_recipients(actor)
                    .ok_or("attack_targets requires a direct after_attack from self or an ally")?
                    .to_vec();
                &finished
            }
            _ => self.field.side(ally),
        };
        let targets = if let O::BreakBlast {
            element,
            prefer_lowest_hp,
        } = q.order
        {
            Targets::One(self.break_blast_target(
                actor,
                BlastScoring {
                    element,
                    single: SingleAttackScoring::Toughness,
                    weights: BlastScoring::BREAK,
                    prefer_lowest_hp,
                },
                pending,
            )?)
        } else if matches!(
            q.order,
            O::HighestScore | O::HighestFrontPowerScore | O::LowestShield | O::StrongestRandom
        ) {
            // 先按阵位固定当前候选，单人或无人有分数时不消耗随机数。
            let all = TargetSelection {
                count: None,
                order: O::Formation,
                ..q
            };
            let mut pool = self.ordered_group(actor, all, indices, &frame, pending)?;
            let ids = pool.as_mut_slice();
            let scores = self
                .input
                .mechanics
                .target_scores
                .get(&self.units[actor.index()].spec.rule_id);
            let mut best = (f64::NEG_INFINITY, f64::NEG_INFINITY);
            let mut tied = 0;
            for pos in 0..ids.len() {
                let i = ids[pos];
                let unit = &self.units[i.index()];
                let score = if q.order == O::StrongestRandom {
                    (self.enemy_rank(i) as f64, unit.hp)
                } else if q.order == O::LowestShield {
                    let shield = self.shield_total(unit);
                    (-shield, if shield == 0. { -unit.hp } else { 0. })
                } else {
                    let Some(&score) = scores.and_then(|scores| scores.get(&unit.spec.rule_id))
                    else {
                        continue;
                    };
                    let score = if q.order == O::HighestFrontPowerScore {
                        finite(
                            score
                                * self
                                    .ally_score_factor(i, Some(AllyScoreAttribute::FrontPower))?,
                            "front power target score",
                        )?
                    } else {
                        score
                    };
                    (score, 0.)
                };
                if score > best {
                    best = score;
                    tied = 0;
                }
                if score == best {
                    ids[tied] = i;
                    tied += 1;
                }
            }
            if tied == 0 {
                Targets::One(ids.first().copied())
            } else {
                self.draw_group(actor, action, q, &mut ids[..tied])?
            }
        } else if !matches!(q.order, O::Random | O::WeightedScore)
            && (q.count == Some(1)
                || matches!(
                    q.area,
                    A::Ally(_) | A::AllyIncludingUnselectable(_) | A::Slot { .. }
                ))
        {
            let mut best = None;
            self.visit_candidates(actor, q, indices, &frame, pending, |candidate| {
                if best
                    .as_ref()
                    .is_none_or(|current| candidate.compare(current).is_lt())
                {
                    best = Some(candidate);
                }
            })?;
            Targets::One(best.map(|c| c.id))
        } else if matches!(q.order, O::Random | O::WeightedScore) {
            let mut targets = self.ordered_group(actor, q, indices, &frame, pending)?;
            self.draw_group(actor, action, q, targets.as_mut_slice())?
        } else if let Some(limit) = q
            .count
            .map(usize::from)
            .filter(|&n| indices.len() > INLINE_CANDIDATES && n <= INLINE_CANDIDATES)
        {
            self.ranked_prefix(actor, q, indices, &frame, limit, pending)?
        } else {
            self.ordered_group(actor, q, indices, &frame, pending)?
        };
        Ok((targets, frame))
    }

    /// 后台默认攻击按当前生命值选一名加分对象，同血量沿用候选顺序。
    fn lowest_current_hp(&self, ids: &[UnitId], enabled: bool) -> Option<UnitId> {
        if !enabled {
            return None;
        }
        ids.iter().copied().min_by(|&a, &b| {
            self.units[a.index()]
                .hp
                .total_cmp(&self.units[b.index()].hp)
        })
    }

    /// 按可选邻位、强度、本人施加的层数和最低生命加分，平分时沿用阵位顺序。
    pub(in crate::engine) fn scored_primary(
        &self,
        actor: UnitId,
        action: ActionId,
        rule: &crate::model::EnemyScore,
        forced: Option<UnitId>,
    ) -> Result<Option<(UnitId, f64)>, String> {
        let pool = self.ordered_group(
            actor,
            TargetSelection::new(TargetSide::Opposing),
            self.field.side(!self.units[actor.index()].ally),
            &self.target_scope(None, 1),
            Some(self.units[actor.index()].spec.actions.get(action).kind),
        )?;
        let ids: Vec<_> = pool.collect();
        // 嘲讽只限制可选中心，邻位仍来自完整技能阵列。
        let centers = if forced.is_some() {
            forced.as_slice()
        } else {
            &ids
        };
        let lowest = self.lowest_current_hp(centers, rule.prefer_lowest_hp);
        let unmarked = self
            .selection(actor, action)
            .automatic
            .and_then(|r| r.unmarked_percent);
        let key = self
            .modifier_index
            .resolve(&rule.modifier)
            .ok_or_else(|| format!("unknown score modifier {}", rule.modifier))?;
        let mut best = None;
        let mut highest = f64::NEG_INFINITY;
        for &i in centers {
            let unit = &self.units[i.index()];
            let neighbors = ids
                .iter()
                .filter(|&&j| {
                    self.units[j.index()]
                        .position
                        .is_some_and(|p| adjacent(p, unit.position))
                })
                .count();
            let stacks = unit
                .modifiers
                .instances
                .iter()
                .find(|m| m.state.id == key && m.state.source == actor && !m.shared())
                .map_or(0., |m| f64::from(m.state.stacks));
            let mut strength = rule.strength[self.enemy_rank(i)];
            if stacks == 0. {
                strength *= f64::from(unmarked.unwrap_or(100)) / 100.;
            }
            let mut score = strength + rule.neighbors[neighbors.min(2)];
            if lowest == Some(i) {
                score += 1.;
            }
            if let Some(&[lo, hi, start, end]) =
                rule.ranges.iter().find(|r| stacks >= r[0] && stacks < r[1])
            {
                score += start + (end - start) * (stacks - lo) / (hi - lo);
            }
            if score > highest {
                highest = score;
                best = Some(i);
            }
        }
        Ok(best.map(|target| (target, highest)))
    }

    /// 计算生命、强度和弱点击破的基础分，完整分值由 best_blast 汇总。
    fn base_attack_score(&self, i: UnitId, rule: BlastScoring) -> (f64, bool) {
        let unit = &self.units[i.index()];
        let [single, weak, _] = rule.weights.map(|weight| f64::from(weight) / 100.);
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(&unit.spec.rule_id);
        let matches = self.matches_weakness(i, rule.element, natural.map_or(&[], Vec::as_slice));
        let breaks = u8::from(matches) + u8::from(unit.toughness_broken);
        let fixed = match rule.single {
            SingleAttackScoring::HealthWithBase { fixed } => f64::from(fixed),
            _ => 100. - rule.weights.into_iter().map(f64::from).sum::<f64>(),
        };
        let mut score = fixed.max(0.) + weak * 50. * f64::from(breaks);
        if (single > 0.
            || matches!(
                rule.single,
                SingleAttackScoring::HealthWithNeighborFactor { .. }
            ))
            && !matches!(
                rule.single,
                SingleAttackScoring::Toughness | SingleAttackScoring::ImplantBlast
            )
        {
            score += self.weighted_health_score(i, rule.single, single);
        }
        (score, matches)
    }

    /// 按单攻项的生命曲线和强度倍率评分。强敌优先项独立加权，强度每档计一百分。
    fn weighted_health_score(&self, i: UnitId, source: SingleAttackScoring, weight: f64) -> f64 {
        use SingleAttackScoring::*;
        let unit = &self.units[i.index()];
        let hp = (unit.hp / unit.health.max_hp).clamp(0., 1.);
        let (level, multiplier) = if self.is_boss(unit.spec.rule_id) {
            (4., 3. + 2. / 3.)
        } else if self.elite_or_boss(unit.spec.rule_id) {
            (3., 2.)
        } else {
            (1., 1.)
        };
        let middle = if hp < 0.2 {
            250. * hp
        } else if hp <= 0.7 {
            50. + 100. * (hp - 0.2)
        } else {
            100. - 25. * (hp - 0.7) / 0.3
        };
        match source {
            HighHealth => {
                let health = if hp < 0.1 {
                    100. * hp
                } else {
                    50. + 50. * (hp - 0.1) / 0.9
                };
                weight * health * multiplier
            }
            HealthWithStrength => weight * self.single_health_score(i) + 10. * level,
            HealthWithNeighborFactor { strength } => {
                weight * self.single_health_score(i) + f64::from(strength) * level
            }
            MidHealth => weight * middle,
            MidHealthScaled => weight * middle * multiplier,
            MidHealthWithStrength => weight * middle * multiplier + 20. * level,
            Health | HealthWithBase { .. } | HealthWithDotBonus => {
                weight * self.single_health_score(i)
            }
            HealthWithWeaknessBonus { minimum, bonus } => {
                let qualified = self.weakness_count(i) >= u32::from(minimum);
                weight * self.single_health_score(i) + if qualified { f64::from(bonus) } else { 0. }
            }
            Toughness | ImplantBlast => 0.,
        }
    }

    /// BasePp_Common_SingleAttack 在两成生命以内取满分，之后线性下降到满血的 1 分。
    fn single_health_score(&self, i: UnitId) -> f64 {
        let unit = &self.units[i.index()];
        let ratio = (unit.hp / unit.health.max_hp).clamp(0.2, 1.);
        let health = 1. + 99. * (1. - ratio) / 0.8;
        // 普通、精英、首领分别按 1、3、4 档。
        let strength = if self.is_boss(unit.spec.rule_id) {
            0.7
        } else if self.elite_or_boss(unit.spec.rule_id) {
            0.9
        } else {
            1.25
        };
        health * strength
    }

    /// 4.8 Skill21Groups 先合计强度、邻位和未击破分，再乘 LockWeakness 的两项系数。
    /// 锁韧优先于弱点匹配，天然弱点和已植入的弱点使用同一档。
    fn implant_blast_score(
        &self,
        i: UnitId,
        matches: bool,
        neighbors: usize,
    ) -> Result<f64, String> {
        let unit = &self.units[i.index()];
        let (strength, priority) = if self.is_boss(unit.spec.rule_id) {
            (900., 1.)
        } else if self.elite_or_boss(unit.spec.rule_id) {
            (800., 1.)
        } else {
            (20., 0.1)
        };
        let (weakness, lock) = if unit.toughness_locked()? {
            (1., 1.)
        } else if matches {
            (4., 10.)
        } else {
            (7., 20.)
        };
        let area = match neighbors {
            0 => 1.,
            1 => 500.,
            _ => 2000.,
        };
        let intact = if unit.toughness_broken { 0. } else { 50. };
        Ok((strength * weakness + area + intact) * priority * lock)
    }

    /// 按 4.8 的单攻、弱点击破及邻位权重选择主目标。
    ///
    /// 先按阵位收集存活可选的敌人。后台将最低当前生命的第一名加 1 分，最终同分按阵位取首名。
    /// 两侧都有可选邻位时邻位分为 100，否则为 10。单攻分可按生命比例或削韧条件计算。
    /// 场景的普通、精英和首领分别采用对应类别的首档强度。
    pub(in crate::engine) fn break_blast_target(
        &self,
        actor: UnitId,
        scoring: BlastScoring,
        pending: Option<ActionKind>,
    ) -> Result<Option<UnitId>, String> {
        Ok(self
            .best_blast(actor, scoring, pending, None, None, None)?
            .map(|(target, _)| target))
    }

    /// 自动选招与实际选敌共用候选、邻位判定和分值，平分时保留首个阵位。
    /// 选招时传入候选动作类别，施放中沿用当前动作。
    pub(in crate::engine) fn best_blast(
        &self,
        actor: UnitId,
        scoring: BlastScoring,
        pending: Option<ActionKind>,
        forced: Option<UnitId>,
        preferred: Option<UnitId>,
        selection: Option<&action::Selection<'_>>,
    ) -> Result<Option<(UnitId, f64)>, String> {
        let BlastScoring {
            single: source,
            weights,
            prefer_lowest_hp,
            ..
        } = scoring;
        let [single, _, neighbor] = weights.map(|w| f64::from(w) / 100.);
        let neighbor = if matches!(source, SingleAttackScoring::HealthWithNeighborFactor { .. }) {
            f64::from(weights[2])
        } else {
            neighbor
        };
        let mut pool = self.ordered_group(
            actor,
            TargetSelection::new(TargetSide::Opposing),
            self.field.side(!self.units[actor.index()].ally),
            &self.target_scope(None, 1),
            pending,
        )?;
        let ids = pool.as_mut_slice();
        // 嘲讽限定合法中心，选敌偏好保留原有的最低生命人选。邻位始终按完整阵列计算。
        let legal: &[UnitId] = if forced.is_some() {
            forced.as_slice()
        } else {
            ids
        };
        let lowest = self.lowest_current_hp(legal, prefer_lowest_hp);
        let centers = if preferred.is_some() {
            preferred.as_slice()
        } else {
            legal
        };
        let bonuses = selection
            .and_then(|s| s.automatic)
            .map_or(&[][..], |r| r.enemy_bonuses.as_slice());
        let count_neighbors = neighbor > 0.
            || source == SingleAttackScoring::ImplantBlast
            || bonuses
                .iter()
                .flat_map(|b| &b.conditions)
                .any(|c| matches!(c, AutoTargetCheck::Neighbors(_)));
        // 权重全零时仍要逐个中心计算独立加分。
        let mut best = None;
        let mut best_score = f64::NEG_INFINITY;
        for &i in centers {
            let unit = &self.units[i.index()];
            let neighbors = if count_neighbors {
                ids.iter()
                    .filter(|&&j| {
                        self.units[j.index()]
                            .position
                            .is_some_and(|p| adjacent(p, unit.position))
                    })
                    .count()
            } else {
                0
            };
            let (mut base_score, matches) = self.base_attack_score(i, scoring);
            base_score += neighbor * if neighbors == 2 { 100. } else { 10. };
            if single > 0. && source == SingleAttackScoring::ImplantBlast {
                base_score += single * self.implant_blast_score(i, matches, neighbors)?;
            }
            if single > 0. && source == SingleAttackScoring::Toughness {
                let (base, extra) = if unit.toughness > 0. {
                    (1000., 300.)
                } else {
                    (800., 399.)
                };
                let locked = unit.toughness_locked()?;
                let weakness = if locked {
                    0.
                } else if matches {
                    1.
                } else {
                    0.1
                };
                let strength = if self.is_boss(unit.spec.rule_id) {
                    30.
                } else if self.elite_or_boss(unit.spec.rule_id) {
                    20.
                } else {
                    1.4
                };
                base_score += single * (base * weakness + extra + strength);
            }
            // STAT_DOT 只判断有无，多个来源和层数共用一次加分。
            if source == SingleAttackScoring::HealthWithDotBonus
                && unit
                    .modifiers
                    .instances
                    .iter()
                    .any(|m| m.dot_element().is_some())
            {
                base_score += 50.;
            }
            if !bonuses.is_empty() {
                base_score += self.enemy_target_bonus(
                    actor,
                    i,
                    bonuses,
                    selection.and_then(|s| s.mark),
                    matches,
                    neighbors,
                )?;
            }
            let bonus = if lowest == Some(i) { 1. } else { 0. };
            let score = base_score + bonus;
            if score > best_score {
                best = Some(i);
                best_score = score;
            }
        }
        Ok(best.map(|i| (i, best_score)))
    }

    /// 候选数量可能溢出局部数组时，按名额保留排序最靠前的候选。
    fn ranked_prefix(
        &self,
        actor: UnitId,
        q: TargetSelection,
        indices: &[UnitId],
        frame: &state::TargetFrame,
        limit: usize,
        pending: Option<ActionKind>,
    ) -> Result<Targets, String> {
        let mut small = Candidate::buffer(actor);
        let mut used = 0;
        self.visit_candidates(actor, q, indices, frame, pending, |candidate| {
            let mut at = used;
            if used == limit {
                at -= 1;
                if !candidate.compare(&small[at]).is_lt() {
                    return;
                }
            } else {
                used += 1;
            }
            while at > 0 && candidate.compare(&small[at - 1]).is_lt() {
                small[at] = small[at - 1];
                at -= 1;
            }
            small[at] = candidate;
        })?;
        Ok(small[..used].iter().map(|c| c.id).collect())
    }

    fn ordered_group(
        &self,
        actor: UnitId,
        q: TargetSelection,
        indices: &[UnitId],
        frame: &state::TargetFrame,
        pending: Option<ActionKind>,
    ) -> Result<Targets, String> {
        // 选人时的排序键用局部数组，返回后只保留入选的单位下标。
        let mut small = Candidate::buffer(actor);
        let mut used = 0;
        let mut large = Vec::new();
        self.visit_candidates(actor, q, indices, frame, pending, |candidate| {
            if used < small.len() {
                small[used] = candidate;
                used += 1;
            } else {
                if large.is_empty() {
                    if q.area == TargetArea::All {
                        large.reserve_exact(indices.len());
                    } else {
                        large.reserve(small.len() * 2);
                    }
                    large.extend(small);
                }
                large.push(candidate);
            }
        })?;
        if large.is_empty() && used <= 1 {
            return Ok(Targets::One((used == 1).then_some(small[0].id)));
        }
        let pool = if large.is_empty() {
            &mut small[..used]
        } else {
            large.as_mut_slice()
        };
        // 随机抽取要保留完整候选顺序。按属性取少数目标时只排序入选的前缀。
        let n = if matches!(q.order, TargetOrder::Random | TargetOrder::WeightedScore) {
            pool.len()
        } else {
            q.count.map_or(pool.len(), usize::from).min(pool.len())
        };
        if n >= pool.len() / 2 {
            pool.sort_unstable_by(Candidate::compare);
        } else if !pool.is_sorted_by(|a, b| a.compare(b).is_le()) {
            pool.select_nth_unstable_by(n, Candidate::compare);
            pool[..n].sort_unstable_by(Candidate::compare);
        }
        Ok(pool[..n].iter().map(|c| c.id).collect())
    }

    // 遍历顺序和可选条件共用，按所需名额选择收集方式。
    #[inline(always)]
    fn visit_candidates(
        &self,
        actor: UnitId,
        q: TargetSelection,
        indices: &[UnitId],
        frame: &state::TargetFrame,
        pending: Option<ActionKind>,
        mut visit: impl FnMut(Candidate),
    ) -> Result<(), String> {
        use BattlePosition as P;
        use TargetArea as A;
        let query = match pending {
            Some(kind) => self.target_query(actor, Some(kind)),
            None => self.active_targets(actor),
        };
        // NextAction 还需检查普通行动轴，统一走下方的资格筛选。
        if q.area == A::All && !q.exclude_self && q.order != TargetOrder::NextAction {
            for &i in indices {
                if query.selectable(i) {
                    if let Some(pos) = self.units[i.index()].position {
                        visit(self.rank_candidate(q.order, i, pos, false)?);
                    }
                }
            }
            return Ok(());
        }
        let center = frame.primary;
        let ally_blast = matches!(q.area, A::AllyBlast(_) | A::ContextAllyBlast);
        if ally_blast && !center.is_some_and(|i| query.selectable(i)) {
            return Ok(());
        }
        let anchor = frame.anchor;
        let direct = matches!(
            q.area,
            A::Slot { .. } | A::Ally(_) | A::AllyIncludingUnselectable(_)
        );
        let centered = ally_blast || matches!(q.area, A::Blast | A::ContextBlast);
        for &i in indices {
            let u = &self.units[i.index()];
            if (q.exclude_self && i == actor) || !u.alive() {
                continue;
            }
            let Some(pos) = u.position else {
                continue;
            };
            let selected = match q.area {
                A::All => true,
                A::Participants => self.is_participating_character(i),
                // 间接全体可越过暂时的选中限制，后援仍只接受友方全体效果。
                A::AllIncludingUnselectable => {
                    pos != P::Beyond
                        && (pos != P::Support || u.ally == self.units[actor.index()].ally)
                }
                A::AttackTargets => u.ally != self.units[actor.index()].ally,
                A::Ally(index) => u.ally && i == index,
                A::AllyIncludingUnselectable(index) => u.ally && i == index && pos != P::Beyond,
                A::Support => pos == P::Support,
                A::Beyond => pos == P::Beyond,
                A::Row(row) | A::RowIncludingUnselectable(row) => {
                    matches!(pos, P::Line { row: r, .. } if r == row)
                }
                A::RosterRow(row) | A::RosterRowIncludingUnselectable(row) => {
                    self.roster_on_row(i, row)
                }
                A::Slot { row, slot } => pos == P::Line { row, slot },
                A::Blast | A::ContextBlast | A::AllyBlast(_) | A::ContextAllyBlast
                    if center == Some(i) =>
                {
                    true
                }
                A::Blast
                | A::Splash
                | A::ContextBlast
                | A::ContextSplash
                | A::EventSplash
                | A::Neighbors
                | A::AbilitySplash
                | A::ContextAllyBlast
                | A::AllyBlast(_) => adjacent(pos, anchor),
            };
            let indirect = matches!(
                q.area,
                A::Beyond
                    | A::AllIncludingUnselectable
                    | A::AllyIncludingUnselectable(_)
                    | A::RowIncludingUnselectable(_)
                    | A::RosterRowIncludingUnselectable(_)
            );
            if !selected || (!indirect && !query.selectable(i)) {
                continue;
            }
            if q.order == TargetOrder::NextAction
                && u.axis.and_then(|a| self.axis_wait(a)).is_none()
            {
                continue;
            }
            let candidate = self.rank_candidate(q.order, i, pos, centered && center != Some(i))?;
            visit(candidate);
            if direct {
                break;
            }
        }
        Ok(())
    }

    #[inline]
    fn rank_candidate(
        &self,
        order: TargetOrder,
        i: UnitId,
        pos: BattlePosition,
        secondary: bool,
    ) -> Result<Candidate, String> {
        use TargetOrder as O;
        let u = &self.units[i.index()];
        let key = match order {
            O::LowestHp => u.hp,
            O::LowestHpRatio => u.hp / u.health.max_hp,
            O::HighestHp => -u.hp,
            O::HighestHpRatio => -u.hp / u.health.max_hp,
            O::HighestMaxHp => -u.health.max_hp,
            O::OpenerOrHighestBreak => {
                if self.profile(i).is_some_and(|p| p.opener) {
                    -f64::MAX
                } else {
                    -self.total(i, Attribute::BreakEffect)?
                }
            }
            O::HighestAttack => -self.total(i, Attribute::Attack)?,
            O::NextAction => u
                .axis
                .and_then(|a| self.axis_wait(a))
                .ok_or("missing next action axis")?,
            O::Fastest => -u
                .axis
                .map_or(u.spec.stats.speed, |axis| self.axes[axis].speed),
            O::Formation
            | O::Random
            | O::HighestScore
            | O::HighestFrontPowerScore
            | O::StrongestRandom
            | O::WeightedScore
            | O::LowestShield
            | O::BreakBlast { .. } => 0.0,
        };
        Ok(Candidate {
            key,
            // 按行动顺序选人时，扩散中心只限定范围，同刻由行动轴裁决。
            secondary: secondary && order != O::NextAction,
            formation: if order == O::NextAction {
                (0, 0, self.axis_tie_rank(self.primary(i)))
            } else {
                formation_key(pos, self.observed_actor_index(i))
            },
            id: i,
        })
    }

    fn draw_group(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        q: TargetSelection,
        ids: &mut [UnitId],
    ) -> Result<Targets, String> {
        let mut len = ids.len();
        if len == 0 {
            return Ok(Targets::One(None));
        }
        if q.order == TargetOrder::WeightedScore {
            return Ok(Targets::One(Some(self.draw_by_score(actor, action, ids)?)));
        }
        let count = q.count.map_or(len, usize::from);
        let draws = if q.repeat { count } else { count.min(len) };
        (0..draws)
            .map(|draw| {
                if len == 1 {
                    return Ok(ids[0]);
                }
                let i = self.draw_target(actor, action, &ids[..len], rng::TargetDraw::Formation)?;
                if !q.repeat && draw + 1 < draws {
                    // 稳定删除，使后续随机数仍映射到相同的目标。
                    let at = ids[..len]
                        .iter()
                        .position(|&v| v == i)
                        .ok_or("chosen target missing from pool")?;
                    ids.copy_within(at + 1..len, at);
                    len -= 1;
                }
                Ok(i)
            })
            .collect()
    }
}
