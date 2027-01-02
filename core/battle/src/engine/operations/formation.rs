//! 把选区解析成实例和格位，再按条件、顺序与数量生成名单。排序和抽取共用候选，
//! 预判只读已知中心。实际子效果通过 [targets::TargetOccurrence] 读取固定的序号和分母。
mod area;
mod snapshot;
use super::*;
use crate::engine::effects::PreviewTarget;
use crate::entries::Entries;
use area::Area;
pub(super) use area::GroupPlan;
use targets::TargetOccurrence;
const INLINE_CANDIDATES: usize = 8;

impl PreviewTarget {
    /// 预告只保留落点声明，不执行选择器、条件和随机抽取。
    pub(in crate::engine) fn list(effects: &[Effect], depth: u32) -> Vec<Self> {
        if depth >= Effect::MAX_DEPTH {
            return vec![Self::Reselect];
        }
        effects
            .iter()
            .map(|effect| {
                let node = effect.semantics();
                match node {
                    // 同一节点先预告直接命中，完成分支重选后才能确定后续主目标。
                    EffectSemantics::WithResult(direct, _, complete)
                        if node.direct_attack_target().is_some()
                            && ActionTargets::analyze(complete).may_reselect() =>
                    {
                        let mut steps = Self::list(std::slice::from_ref(direct), depth);
                        steps.push(Self::Reselect);
                        Self::Segment(steps)
                    }
                    EffectSemantics::Segment(effects) => {
                        Self::Segment(Self::list(effects, depth + 1))
                    }
                    EffectSemantics::Selection {
                        selection,
                        effects,
                        filter: None,
                    } if selection.side == TargetSide::Opposing
                        && matches!(
                            selection.area,
                            TargetArea::Primary
                                | TargetArea::Blast
                                | TargetArea::Splash
                                | TargetArea::All
                                | TargetArea::AllIncludingPendingDeath {
                                    include_unselectable: false
                                }
                                | TargetArea::Row(_)
                                | TargetArea::Slot { .. }
                        )
                        && selection.order == TargetOrder::Formation
                        && effects.iter().any(|e| {
                            e.semantics().direct_attack_target() == Some(Target::ContextTarget)
                        }) =>
                    {
                        Self::Group(*selection)
                    }
                    EffectSemantics::Bounce(..) | EffectSemantics::Volley { .. } => {
                        Self::Group(TargetPattern::All.selection(TargetSide::Opposing))
                    }
                    _ => match node.direct_attack_target() {
                        Some(Target::AbilityTarget) => Self::Primary,
                        Some(Target::ContextTarget) => Self::Context,
                        Some(Target::AllEnemies) => Self::AllEnemies,
                        _ if ActionTargets::analyze(std::slice::from_ref(effect))
                            .may_reselect() =>
                        {
                            Self::Reselect
                        }
                        _ => Self::Skip,
                    },
                }
            })
            .collect()
    }
}

/// 排序与筛选已经完成。施放前只查看候选，实际结算才抽取落点。
enum GroupPool<'p> {
    Fixed(&'p [UnitId]),
    Uniform(&'p mut [UnitId]),
    Weighted(rng::ScorePool<'p>),
}

impl GroupPool<'_> {
    fn contains(&self, id: UnitId) -> bool {
        match self {
            Self::Fixed(ids) => ids.contains(&id),
            Self::Uniform(ids) => ids.contains(&id),
            Self::Weighted(pool) => pool.candidates.contains(&id),
        }
    }
}

/// 扩散评分与实际命中共用格距判定。空格或不可选单位不使两端靠拢。
pub(super) fn adjacent(pos: BattlePosition, anchor: Option<BattlePosition>) -> bool {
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
    fn compare(&self, other: &Self) -> std::cmp::Ordering {
        self.key
            .total_cmp(&other.key)
            .then_with(|| self.secondary.cmp(&other.secondary))
            .then_with(|| self.formation.cmp(&other.formation))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 以已绑定的存活实例为中心。阵位与选中权限独立，副阵列按预留声明分组。
    pub(in crate::engine) fn at_team_position(
        &self,
        i: UnitId,
        ally: bool,
        row: BattleRow,
        position: TeamPosition,
    ) -> bool {
        let unit = &self.units[i];
        let Some(center @ BattlePosition::Line { row: actual, slot }) = unit.position else {
            return false;
        };
        if unit.ally != ally || actual != row || self.is_opening_event(i) {
            return false;
        }

        // 统计目标前后的人数，同格按既有阵位排序裁决。实际槽查询无需遍历队伍。
        let counts = || {
            let group = self.reserve_formation(unit.spec.rule_id);
            let key = formation_key(center, self.observed_actor_index(i));
            let (mut low, mut high) = (0usize, 0usize);
            for other in self.living_side(ally).filter(|&id| id != i) {
                let u = &self.units[other];
                let Some(pos @ BattlePosition::Line { row: other_row, .. }) = u.position else {
                    continue;
                };
                if other_row != row || (!ally && self.reserve_formation(u.spec.rule_id) != group) {
                    continue;
                }
                // 两侧夹击按格距检查，隔着空格的单位仍计入名次。
                if position == TeamPosition::Flanked && !adjacent(pos, Some(center)) {
                    continue;
                }
                if formation_key(pos, self.observed_actor_index(other)) < key {
                    low += 1;
                } else {
                    high += 1;
                }
            }
            (low, high)
        };
        use FormationEnd::{HighSlot, LowSlot};
        match position {
            TeamPosition::Slot(expected) => slot == expected,
            TeamPosition::FromEnd { end, offset } => match end {
                LowSlot => counts().0 == offset,
                HighSlot => counts().1 == offset,
            },
            TeamPosition::Half(end) => {
                let (low, high) = counts();
                match end {
                    LowSlot => low < high,
                    HighSlot => high < low,
                }
            }
            TeamPosition::Middle { even } => {
                let (low, high) = counts();
                match low.abs_diff(high) {
                    0 => true,
                    1 => match even {
                        EvenMiddle::Neither => false,
                        EvenMiddle::Both => true,
                        EvenMiddle::Near(LowSlot) => low < high,
                        EvenMiddle::Near(HighSlot) => high < low,
                    },
                    _ => false,
                }
            }
            TeamPosition::Flanked => {
                let (low, high) = counts();
                low > 0 && high > 0
            }
        }
    }

    /// 自动同分时先比较所在排，友方按格号降序、敌方按格号升序，同格保留入场顺序。
    pub(in crate::engine) fn auto_target_order(
        &self,
        i: UnitId,
        friendly: bool,
    ) -> (u8, usize, usize) {
        let position = self.units[i].position.unwrap_or(BattlePosition::Beyond);
        let (row, slot, entry) = formation_key(position, self.observed_actor_index(i));
        (row, if friendly { usize::MAX - slot } else { slot }, entry)
    }

    /// 复用普通、精英、首领三档强度，供状态重排和自动选敌使用。
    pub(in crate::engine) fn enemy_rank(&self, i: UnitId) -> usize {
        let id = self.rule_id(i);
        if self.is_boss(id) {
            2
        } else {
            usize::from(self.rules().elite_enemies.contains(&id))
        }
    }

    /// 持续条件和逐目标效果共用同一个阵容与阵位判断。
    pub(in crate::engine) fn roster_on_row(&self, i: UnitId, row: BattleRow) -> bool {
        self.is_participating_character(i) && self.units[i].alive() && self.units[i].on_row(row)
    }

    /// 施放前按当前阵列和分数排除无法入选的单位。并列或随机候选都保留到实际抽取。
    pub(in crate::engine) fn skill_targets_ally(&self, recipient: UnitId) -> Result<bool, String> {
        let Some(active) = self.current_action else {
            return Ok(false);
        };
        let caster = active.actor();
        if self.event.source.and_then(Source::unit) != Some(caster)
            || self.units[caster].ally != self.units[recipient].ally
        {
            return Ok(false);
        }
        // 全队光环按施加状态时的名单判定，包含暂时不可选的队员。
        if active.definition.effects.iter().any(|effect| {
            effect.semantics().added_modifier_target() == Some(Target::TeamAuraRecipients)
        }) && self.team_aura_recipients().any(|i| i == recipient)
        {
            return Ok(true);
        }
        let selectable = self.selectable(caster, recipient);
        if selectable && self.bound_target() == Some(recipient) {
            return Ok(true);
        }
        // 清除旧契约等全队清理操作不参与本次技能选人。
        for node in active.definition.effects.iter().map(Effect::semantics) {
            if selectable && node.support_target() == Some(Target::AllAllies) {
                return Ok(true);
            }
            let EffectSemantics::Selection {
                selection: q,
                effects,
                filter: None,
            } = node
            else {
                continue;
            };
            if q.side != TargetSide::Friendly
                || q.area == TargetArea::ContextAllyBlast
                || !effects
                    .iter()
                    .any(|e| e.semantics().support_target() == Some(Target::ContextTarget))
            {
                continue;
            }
            q.validate()?;
            let plan = GroupPlan::new(*q, None, None);
            let mut pool = self.preview_group(caster, (&active.definition.id).into(), plan)?;
            if self
                .group_pool(caster, q.order, pool.as_mut_slice())?
                .contains(recipient)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// 只读现有绑定和固定阵位。后续分支尚有重选时，依赖中心的落点交给实际命中。
    pub(in crate::engine) fn announce_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        steps: &[PreviewTarget],
        known: &mut bool,
        selected: &[UnitId],
    ) -> Result<(), String> {
        use PreviewTarget as P;
        for step in steps {
            if !self.attack_source_current() {
                break;
            }
            let plan = match step {
                P::Skip => continue,
                P::Reselect => {
                    *known = false;
                    continue;
                }
                P::Segment(effects) => {
                    self.announce_targets(actor, action, effects, known, selected)?;
                    continue;
                }
                P::Primary => {
                    if *known {
                        if let Some(id) = self.effect_primary(actor, action, TargetValidity::Impact)
                        {
                            self.before_attack_hits(actor, action, &[id])?;
                        }
                    }
                    continue;
                }
                P::Context => {
                    let target = self.target_context().target;
                    let roster = if selected.is_empty() {
                        target.as_slice()
                    } else {
                        selected
                    };
                    for &id in roster {
                        if !self.attack_source_current() {
                            break;
                        }
                        if self.context_target_valid(actor, action, id, TargetValidity::Impact) {
                            self.before_attack_hits(actor, action, &[id])?;
                        }
                    }
                    continue;
                }
                P::AllEnemies => GroupPlan::all(TargetSide::Opposing, TargetValidity::Impact),
                P::Group(selection) => {
                    if !*known
                        && matches!(
                            selection.area,
                            TargetArea::Primary | TargetArea::Blast | TargetArea::Splash
                        )
                    {
                        continue;
                    }
                    selection.validate()?;
                    GroupPlan::new(*selection, None, None)
                }
            };
            let victims = self.preview_group(actor, action, plan)?;
            self.before_attack_hits(actor, action, victims.as_slice())?;
        }
        Ok(())
    }

    fn preview_group(
        &self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        plan: GroupPlan<'_>,
    ) -> Result<Targets, String> {
        let area = self.resolve_area(actor, action, &plan)?;
        let candidates = self.area_candidates(actor, &plan, &area)?;
        self.ordered_group(plan.selection, &area, candidates)
    }

    pub(in crate::engine) fn select_group(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        q: TargetSelection,
    ) -> Result<(Targets, state::TargetFrame), String> {
        self.select_group_for(actor, action, q, None, None)
    }

    /// 施放前按候选动作类别判断对方阵列，效果结算时沿用当前动作。
    pub(in crate::engine) fn select_group_for(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        q: TargetSelection,
        pending: Option<ActionKind>,
        condition: Option<&Condition>,
    ) -> Result<(Targets, state::TargetFrame), String> {
        TargetPlan::Group(GroupPlan::new(q, pending, condition)).select(self, actor, action)
    }

    /// 中心和格位只定位一次，筛选条件可以在候选上下文中首次读取动作主目标。
    pub(super) fn select_area(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        plan: GroupPlan<'_>,
    ) -> Result<(Targets, state::TargetFrame), String> {
        use TargetOrder as O;
        let GroupPlan {
            selection: q,
            pending,
            condition,
            ..
        } = plan;
        q.validate()?;
        if q.area == TargetArea::Primary && q.side == TargetSide::Opposing {
            self.bind_controlled_primary(actor, action)?;
        }
        let mut area = self.resolve_area(actor, action, &plan)?;
        if let O::BreakBlast {
            element,
            prefer_lowest_hp,
        } = q.order
        {
            if condition.is_some() {
                return Err("filtered selection does not support BreakBlast".into());
            }
            let scoring = BlastScoring {
                element,
                single: SingleAttackScoring::Toughness,
                weights: BlastScoring::BREAK,
                prefer_lowest_hp,
            };
            let best = self.target_query(actor, pending).best_blast(
                scoring,
                SelectionRole::Enemy,
                None,
                false,
            )?;
            return Ok((Targets::from_iter(best.map(|(i, _)| i)), area.frame));
        }
        let mut pool = if let Some(condition) = condition {
            // 条件可能首次绑定受控普攻的主目标。先结束对阵列的借用，再逐个进入候选上下文。
            let candidates: Entries<_, INLINE_CANDIDATES> =
                self.area_candidates(actor, &plan, &area)?.collect();
            let mut kept = Entries::<_, INLINE_CANDIDATES>::Empty;
            for (index, &(id, pos)) in candidates.iter().enumerate() {
                let candidate = TargetOccurrence::at(id, area.frame, index + 1);
                if candidate.apply(self, |s| {
                    s.effect_values(actor, action).condition(actor, condition)
                })? {
                    kept.push((id, pos));
                }
            }
            self.controlled_opening().resolve(&mut area.frame);
            self.ordered_group(q, &area, kept.iter().copied())?
        } else {
            let candidates = self.area_candidates(actor, &plan, &area)?;
            self.ordered_group(q, &area, candidates)?
        };
        let selected = match self.group_pool(actor, q.order, pool.as_mut_slice())? {
            GroupPool::Fixed(_) => pool,
            GroupPool::Uniform(ids) => self.draw_group(actor, action, q, ids)?,
            GroupPool::Weighted(scores) => Targets::one(self.draw_by_score(actor, action, scores)?),
        };
        Ok((selected, area.frame))
    }

    /// 在固定的候选顺序上保留所有可能被选中的实例。没有登记分数时沿用首人。
    fn group_pool<'p>(
        &self,
        actor: UnitId,
        order: TargetOrder,
        ids: &'p mut [UnitId],
    ) -> Result<GroupPool<'p>, String> {
        use TargetOrder as O;
        if ids.is_empty() || !order.may_draw() {
            return Ok(GroupPool::Fixed(ids));
        }
        match order {
            O::Random => return Ok(GroupPool::Uniform(ids)),
            O::WeightedScore => return self.score_pool(actor, ids).map(GroupPool::Weighted),
            _ => {}
        }
        let scores = self.rules().target_scores.get(&self.rule_id(actor));
        let mut best = (f64::NEG_INFINITY, f64::NEG_INFINITY);
        let mut tied = 0;
        for pos in 0..ids.len() {
            let i = ids[pos];
            let unit = &self.units[i];
            let score = match order {
                O::StrongestRandom => (self.enemy_rank(i) as f64, unit.hp),
                O::HighestBuffCountRandom => (self.buff_count(i, usize::MAX) as f64, 0.),
                O::LowestShield => {
                    let shield = self.shield_total(unit);
                    (-shield, if shield == 0. { -unit.hp } else { 0. })
                }
                _ => {
                    let Some(&score) = scores.and_then(|s| s.get(&unit.spec.rule_id)) else {
                        continue;
                    };
                    if order == O::HighestFrontPowerScore {
                        let factor =
                            self.ally_score_factor(i, Some(AllyScoreAttribute::FrontPower))?;
                        (finite(score * factor, "front power target score")?, 0.)
                    } else {
                        (score, 0.)
                    }
                }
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
        Ok(GroupPool::Uniform(&mut ids[..tied.max(1)]))
    }

    pub(in crate::engine) fn buff_count(&self, i: UnitId, limit: usize) -> usize {
        let unit = &self.units[i];
        unit.modifiers
            .instances
            .iter()
            .filter(|m| {
                self.modifier_index[m.state.id]
                    .status
                    .is_some_and(|s| s.kind == StatusKind::Buff)
            })
            .take(limit)
            .count()
    }

    fn neighbor_count(&self, ids: &[UnitId], i: UnitId) -> usize {
        let center = self.units[i].position;
        ids.iter()
            .filter(|&&j| self.units[j].position.is_some_and(|p| adjacent(p, center)))
            .count()
    }

    /// 按单攻项的生命曲线和强度倍率评分。强敌优先项独立加权，强度每档计一百分。
    fn weighted_health_score(
        &self,
        i: UnitId,
        rank: usize,
        source: SingleAttackScoring,
        weight: f64,
    ) -> f64 {
        use SingleAttackScoring::*;
        let hp = self.hp_ratio(i).clamp(0., 1.);
        // 普通、精英、首领分别按 1、3、4 档。
        let level = [1., 3., 4.][rank];
        let multiplier = [1., 2., 3. + 2. / 3.][rank];
        // BasePp_Common_SingleAttack 在两成生命以内取满分，之后线性下降到满血的 1 分。
        let single = || {
            let health = 1. + 99. * (1. - hp.clamp(0.2, 1.)) / 0.8;
            weight * (health * [1.25, 0.9, 0.7][rank])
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
            HealthWithStrength => single() + 10. * level,
            HealthWithNeighborFactor { strength } => single() + f64::from(strength) * level,
            MidHealth => weight * middle,
            MidHealthScaled => weight * middle * multiplier,
            MidHealthWithStrength => weight * middle * multiplier + 20. * level,
            Health | HealthWithBase { .. } | HealthWithDotBonus => single(),
            HealthWithWeaknessBonus { minimum, bonus } => {
                let qualified = self.weakness_count(i) >= u32::from(minimum);
                single() + if qualified { f64::from(bonus) } else { 0. }
            }
            Toughness | ImplantBlast => 0.,
        }
    }

    /// 4.8 Skill21Groups 先合计强度、邻位和未击破分，再乘 LockWeakness 的两项系数。
    /// 锁韧优先于弱点匹配，天然弱点和已植入的弱点使用同一档。
    fn implant_blast_score(
        &self,
        i: UnitId,
        rank: usize,
        matches: bool,
        neighbors: usize,
    ) -> Result<f64, String> {
        let unit = &self.units[i];
        let (strength, priority) = [(20., 0.1), (800., 1.), (900., 1.)][rank];
        let (weakness, lock) = if unit.toughness_locked()? {
            (1., 1.)
        } else if matches {
            (4., 10.)
        } else {
            (7., 20.)
        };
        let area = [1., 500., 2000.][neighbors.min(2)];
        let intact = if unit.toughness_broken { 0. } else { 50. };
        Ok((strength * weakness + area + intact) * priority * lock)
    }

    /// 排序和截断只查看已通过选区与条件筛选的候选。
    fn ordered_group(
        &self,
        q: TargetSelection,
        area: &Area,
        candidates: impl Iterator<Item = (UnitId, BattlePosition)>,
    ) -> Result<Targets, String> {
        if let TargetOrder::Stable(order) = q.order {
            use crate::model::TargetSortKey::*;
            let keys = self
                .rules()
                .target_orders
                .get(&order)
                .filter(|keys| !keys.is_empty())
                .ok_or_else(|| format!("missing or empty target order {order}"))?;
            let mut ids: Vec<_> = candidates.collect();
            ids.sort_by_key(|&(id, pos)| formation_key(pos, self.observed_actor_index(id)));
            // 从末键开始稳定排序，同分者保留上一轮次序。全部键比较完才能截断。
            for key in keys.iter().rev() {
                match key {
                    MostStacks(name) => {
                        let modifier = self
                            .modifier_index
                            .resolve(name)
                            .ok_or_else(|| format!("unknown target order modifier {name}"))?;
                        ids.sort_by_cached_key(|&(id, _)| {
                            std::cmp::Reverse(
                                self.units[id]
                                    .modifiers
                                    .instances
                                    .iter()
                                    .filter(|m| m.state.id == modifier)
                                    .map(|m| u64::from(m.state.stacks))
                                    .sum::<u64>(),
                            )
                        });
                    }
                    HighestHp => {
                        ids.sort_by(|a, b| self.units[b.0].hp.total_cmp(&self.units[a.0].hp))
                    }
                    LowestHp => {
                        ids.sort_by(|a, b| self.units[a.0].hp.total_cmp(&self.units[b.0].hp))
                    }
                    HighestLevel => ids
                        .sort_by_key(|&(id, _)| std::cmp::Reverse(self.units[id].spec.stats.level)),
                    HighestRank => {
                        ids.sort_by_key(|&(id, _)| std::cmp::Reverse(self.enemy_rank(id)))
                    }
                }
            }
            return Ok(ids
                .into_iter()
                .take(q.count.map_or(usize::MAX, usize::from))
                .map(|(id, _)| id)
                .collect());
        }
        // 随机抽取要保留完整候选顺序。按属性取少数目标时只排序入选的前缀。
        let limit = if q.order.may_draw() {
            usize::MAX
        } else {
            q.count.map_or(usize::MAX, usize::from)
        };
        // 选人时的排序键用局部数组，返回后只保留入选的单位下标。
        let mut pool = Entries::<Candidate, INLINE_CANDIDATES>::Empty;
        let bounded = limit == 1
            || (limit <= INLINE_CANDIDATES
                && candidates
                    .size_hint()
                    .1
                    .is_some_and(|n| n > INLINE_CANDIDATES));
        for (ordinal, (i, pos)) in candidates.enumerate() {
            // NextAction 只读取一次普通行动轴的预计等待，无排期者跳过。
            let candidate = if q.order == TargetOrder::NextAction {
                let Some(axis) = self.units[i].axis else {
                    continue;
                };
                let Some(key) = self.axis_wait(axis) else {
                    continue;
                };
                Candidate {
                    id: i,
                    key,
                    // 按行动顺序选人时，扩散中心只限定范围，同刻由行动轴裁决。
                    secondary: false,
                    formation: (0, 0, self.axis_tie_rank(axis)),
                }
            } else {
                Candidate {
                    id: i,
                    key: self.target_sort_key(q.order, i)?,
                    secondary: area.is_secondary(i),
                    formation: if matches!(
                        q.area,
                        TargetArea::SkillTargets | TargetArea::InsertTargets
                    ) {
                        (0, ordinal, 0)
                    } else {
                        formation_key(pos, self.observed_actor_index(i))
                    },
                }
            };
            if bounded {
                // 保留前 limit 个候选，同分时已有候选优先。
                let entries = pool.as_slice();
                let at = entries.partition_point(|old| old.compare(&candidate).is_le());
                if at < limit {
                    if entries.len() < limit {
                        pool.push(candidate);
                    }
                    let entries = pool.as_mut_slice();
                    let last = entries.len() - 1;
                    entries.copy_within(at..last, at + 1);
                    entries[at] = candidate;
                }
            } else {
                pool.push(candidate);
            }
            if area.is_slot() {
                break;
            }
        }
        let pool = pool.as_mut_slice();
        if pool.len() <= 1 {
            return Ok(Targets::from_iter(pool.first().map(|c| c.id)));
        }
        let n = limit.min(pool.len());
        if !bounded {
            if n >= pool.len() / 2 {
                pool.sort_unstable_by(Candidate::compare);
            } else if !pool.is_sorted_by(|a, b| a.compare(b).is_le()) {
                pool.select_nth_unstable_by(n, Candidate::compare);
                pool[..n].sort_unstable_by(Candidate::compare);
            }
        }
        Ok(pool[..n].iter().map(|c| c.id).collect())
    }

    #[inline]
    fn target_sort_key(&self, order: TargetOrder, i: UnitId) -> Result<f64, String> {
        use TargetOrder as O;
        let u = &self.units[i];
        Ok(match order {
            O::LowestHp => u.hp,
            O::LowestHpRatio => self.hp_ratio(i),
            O::HighestHp => -u.hp,
            O::HighestHpRatio => -self.hp_ratio(i),
            O::HighestMaxHp => -u.health.max_hp,
            O::OpenerOrHighestBreak if self.profile(i).is_some_and(|p| p.opener) => -f64::MAX,
            O::OpenerOrHighestBreak => -self.total(i, Attribute::BreakEffect)?,
            O::HighestAttack => -self.total(i, Attribute::Attack)?,
            O::Fastest => -u
                .axis
                .map_or(u.spec.stats.speed, |axis| self.axes[axis].speed),
            // 行动顺序的键需要行动轴与同刻登记次序，收集候选时一并取得。
            O::NextAction => return Err("missing next action axis".into()),
            // 阵位排序和按分数抽选都先按中心、格位和入场次序固定候选。
            _ => 0.,
        })
    }

    fn draw_group(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        q: TargetSelection,
        ids: &mut [UnitId],
    ) -> Result<Targets, String> {
        let mut len = ids.len();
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

impl<F: DamageFormula> eligibility::TargetQuery<'_, '_, F> {
    /// 嘲讽限定合法中心，选敌偏好保留原有的最低生命人选。邻位始终按完整阵列计算。
    fn best_center(
        self,
        role: SelectionRole,
        preferred: Option<UnitId>,
        prefer_lowest_hp: bool,
        mut score: impl FnMut(&[UnitId], UnitId, bool) -> Result<f64, String>,
    ) -> Result<Option<(UnitId, f64)>, String> {
        let state = self.state;
        let actor = self.actor;
        let window = self.action.map(|id| state.target_window(actor, id, role));
        let mut pool = self.opposing_formation();
        let ids: &[UnitId] = pool.as_mut_slice();
        let available = |&&i: &&UnitId| window.as_ref().is_none_or(|w| w.contains(i));
        // 后台默认攻击按当前生命值选一名加分对象，同血量沿用候选顺序。
        let lowest = if prefer_lowest_hp {
            ids.iter()
                .filter(available)
                .copied()
                .min_by(|&a, &b| state.units[a].hp.total_cmp(&state.units[b].hp))
        } else {
            None
        };
        let centers = preferred.as_ref().map_or(ids, std::slice::from_ref);
        let mut best = None;
        for &i in centers.iter().filter(available) {
            let value = score(ids, i, lowest == Some(i))?;
            if value > best.map_or(f64::NEG_INFINITY, |(_, score)| score) {
                best = Some((i, value));
            }
        }
        Ok(best)
    }

    /// 按可选邻位、强度、本人施加的层数和最低生命加分，平分时沿用阵位顺序。
    pub(in crate::engine) fn scored_primary(
        self,
        rule: &EnemyScore,
        role: SelectionRole,
    ) -> Result<Option<(UnitId, f64)>, String> {
        let state = self.state;
        let actor = self.actor;
        // 嘲讽只限制可选中心，邻位仍来自完整技能阵列。
        let unmarked = self
            .action
            .and_then(|id| state.selection(actor, id).automatic)
            .and_then(|r| r.unmarked_percent);
        let key = state
            .modifier_index
            .resolve(&rule.modifier)
            .ok_or_else(|| format!("unknown score modifier {}", rule.modifier))?;
        self.best_center(role, None, rule.prefer_lowest_hp, |ids, i, lowest| {
            let unit = &state.units[i];
            let neighbors = state.neighbor_count(ids, i);
            let stacks = unit.modifiers.stacks_from(key, actor).map_or(0., f64::from);
            let mut strength = rule.strength[state.enemy_rank(i)];
            if stacks == 0. {
                strength *= f64::from(unmarked.unwrap_or(100)) / 100.;
            }
            let mut score = strength + rule.neighbors[neighbors.min(2)];
            if lowest {
                score += 1.;
            }
            if let Some(&[lo, hi, start, end]) =
                rule.ranges.iter().find(|r| stacks >= r[0] && stacks < r[1])
            {
                score += start + (end - start) * (stacks - lo) / (hi - lo);
            }
            Ok(score)
        })
    }

    /// 按 4.8 的单攻、弱点击破及邻位权重选择主目标。
    ///
    /// 先按阵位收集存活可选的敌人。后台将最低当前生命的第一名加 1 分，最终同分按阵位取首名。
    /// 两侧都有可选邻位时邻位分为 100，否则为 10。单攻分可按生命比例或削韧条件计算。
    /// 场景的普通、精英和首领分别采用对应类别的首档强度。
    /// 自动选招与实际选敌共用候选、邻位判定和分值，平分时保留首个阵位。
    /// 嘲讽限定合法中心，偏好只影响预检。正式选敌按槽位读取逐目标加分。
    pub(in crate::engine) fn best_blast(
        self,
        scoring: BlastScoring,
        role: SelectionRole,
        preferred: Option<UnitId>,
        apply_bonuses: bool,
    ) -> Result<Option<(UnitId, f64)>, String> {
        let state = self.state;
        let actor = self.actor;
        use SingleAttackScoring::*;
        let BlastScoring {
            single: source,
            weights,
            prefer_lowest_hp,
            element,
        } = scoring;
        let [single, weak, mut neighbor] = weights.map(|w| f64::from(w) / 100.);
        if matches!(source, HealthWithNeighborFactor { .. }) {
            neighbor = f64::from(weights[2]);
        }
        let fixed = match source {
            HealthWithBase { fixed } => f64::from(fixed),
            _ => (100. - weights.into_iter().map(f64::from).sum::<f64>()).max(0.),
        };
        let operation = self.action.map(|action| BoundOperation { actor, action });
        let bonuses = operation
            .filter(|_| apply_bonuses)
            .and_then(|op| state.selection(op.actor, op.action).automatic)
            .map_or(&[][..], |r| r.enemy_bonuses.as_slice());
        let automatic = operation.filter(|_| !bonuses.is_empty());
        let count_neighbors = neighbor > 0.
            || source == ImplantBlast
            || bonuses
                .iter()
                .flat_map(|b| &b.conditions)
                .any(|c| matches!(c, AutoTargetCheck::Neighbors(_)));
        // 权重全零时仍要逐个中心计算独立加分。
        self.best_center(role, preferred, prefer_lowest_hp, |ids, i, lowest| {
            let unit = &state.units[i];
            let neighbors = if count_neighbors {
                state.neighbor_count(ids, i)
            } else {
                0
            };
            let rank = state.enemy_rank(i);
            // 计算生命、强度和弱点击破的基础分，完整分值由 best_blast 汇总。
            let natural = state.natural_weaknesses(i).unwrap_or_default();
            let matches = state.matches_weakness(i, element, natural);
            let breaks = u8::from(matches) + u8::from(unit.toughness_broken);
            // 单攻权重只缩放生命曲线，强度和弱点种类加分由各自的公式决定。
            let mut base_score = fixed
                + weak * 50. * f64::from(breaks)
                + state.weighted_health_score(i, rank, source, single)
                + neighbor * if neighbors == 2 { 100. } else { 10. };
            if single > 0. && source == ImplantBlast {
                base_score += single * state.implant_blast_score(i, rank, matches, neighbors)?;
            }
            if single > 0. && source == Toughness {
                let (base, extra) = if unit.toughness > 0. {
                    (1000., 300.)
                } else {
                    (800., 399.)
                };
                let weakness = match (unit.toughness_locked()?, matches) {
                    (true, _) => 0.,
                    (_, true) => 1.,
                    _ => 0.1,
                };
                let strength = [1.4, 20., 30.][rank];
                base_score += single * (base * weakness + extra + strength);
            }
            // STAT_DOT 只判断有无，多个来源和层数共用一次加分。
            if source == HealthWithDotBonus && unit.modifiers.dots().next().is_some() {
                base_score += 50.;
            }
            if let Some(op) = automatic {
                base_score += state.enemy_target_bonus(op, i, bonuses, matches, neighbors)?;
            }
            Ok(base_score + if lowest { 1. } else { 0. })
        })
    }
}
