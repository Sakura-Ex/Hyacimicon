//! 按声明的选择器查找当前存活目标。
use crate::{engine::*, entries::Entries};

/// 合法操作无需在当前窗口指定主目标。显式指定时保留具体拒绝原因。
pub(in crate::engine) enum NoPrimary {
    AfterLaunch,
    Unbound,
}

impl From<NoPrimary> for String {
    fn from(reason: NoPrimary) -> Self {
        match reason {
            NoPrimary::AfterLaunch => "segmented ultimate selects targets after launch",
            NoPrimary::Unbound => "action does not accept a primary enemy target",
        }
        .into()
    }
}

/// 效果执行前固定名单和顺序。单目标直接取出，前后台各四人时在栈上迭代。
pub(in crate::engine) struct Targets {
    ids: Entries<UnitId, 8>,
    next: usize,
}

impl FromIterator<UnitId> for Targets {
    fn from_iter<I: IntoIterator<Item = UnitId>>(values: I) -> Self {
        Self {
            ids: values.into_iter().collect(),
            next: 0,
        }
    }
}

impl Targets {
    pub(in crate::engine) fn one(target: UnitId) -> Self {
        Self::from_iter([target])
    }

    /// 遍历前取得本批的分母。空名单没有可分配的份额。
    pub(in crate::engine) fn selection_count(&self) -> Option<std::num::NonZeroUsize> {
        std::num::NonZeroUsize::new(self.ids.as_slice()[self.next..].len())
    }

    pub(in crate::engine) fn as_mut_slice(&mut self) -> &mut [UnitId] {
        &mut self.ids.as_mut_slice()[self.next..]
    }
}

impl Iterator for Targets {
    type Item = UnitId;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        let id = *self.ids.as_slice().get(self.next)?;
        self.next += 1;
        Some(id)
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn elite_or_boss(&self, id: UnitId) -> bool {
        self.rules().elite_enemies.contains(&id) || self.is_boss(id)
    }

    pub(in crate::engine) fn is_boss(&self, id: UnitId) -> bool {
        let m = self.rules();
        m.boss_enemies.contains(&id) || m.enemy_phases.contains_key(&id)
    }

    pub(in crate::engine) fn debuff_count(&self, i: UnitId) -> usize {
        self.debuff_count_from(i, None)
    }

    pub(in crate::engine) fn debuff_count_from(&self, i: UnitId, source: Option<UnitId>) -> usize {
        self.units[i]
            .modifiers
            .instances_from(source)
            .filter(|m| {
                m.break_tick.is_some()
                    || self.modifier_index[m.state.id]
                        .status
                        .map_or(m.dot.is_some(), |r| StatusKind::Debuff.includes(r.kind))
            })
            .count()
    }

    pub(in crate::engine) fn scored_enemy(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        key: &crate::variables::ValueKey,
        manual: bool,
    ) -> Result<Option<UnitId>, String> {
        let query = self.active_targets(actor);
        if manual {
            if let Some(i) = query.active_taunt_source() {
                return Ok(Some(i));
            }
        }
        let mut best = None;
        let mut tied = Vec::new();
        for i in query.opponents() {
            let u = &self.units[i];
            let score = (
                u.dynamic_values.get(key).copied().unwrap_or_default(),
                !manual && self.elite_or_boss(u.spec.rule_id),
                if manual { 0 } else { self.debuff_count(i) },
            );
            if best.is_none_or(|old| score > old) {
                best = Some(score);
                tied.clear();
            }
            if best == Some(score) {
                tied.push(i);
            }
        }
        if manual || tied.len() < 2 {
            Ok(tied.first().copied())
        } else {
            self.draw_target(actor, action, &tied, rng::TargetDraw::UniformEnemy)
                .map(Some)
        }
    }

    /// 救援只要求敌人仍存活，即使其暂时不能成为攻击目标。
    pub(in crate::engine) fn has_living_enemy(&self, actor: UnitId) -> bool {
        self.living_side(!self.units[actor].ally).next().is_some()
    }

    /// 条件表达式和解控后的追击复查使用相同的主目标范围。
    pub(in crate::engine) fn has_selectable_enemy(&self, actor: UnitId) -> bool {
        self.active_targets(actor).opponents().next().is_some()
    }

    /// Only living regular opponents may be selected as primary enemies.
    pub(in crate::engine) fn is_primary_enemy(&self, actor: UnitId, index: UnitId) -> bool {
        self.units[index].ally != self.units[actor].ally && self.selectable(actor, index)
    }

    /// 弹射首段和齐射落点已确定，沿用直接命中的存活、阵位和禁选检查。
    pub(in crate::engine) fn can_hit_bound_enemy(&self, actor: UnitId, target: UnitId) -> bool {
        self.units[target].ally != self.units[actor].ally
            && self.active_targets(actor).attack_target(target)
    }

    pub(in crate::engine) fn targets_allies(&self, actor: UnitId, id: ActionId) -> bool {
        self.units[actor].ally && self.selection(actor, id).friendly
    }

    /// 与手动分段共用当前嘲讽和目的阵列。首段绑定可能已退场或失去可选资格。
    pub(super) fn automatic_segment_target(
        &mut self,
        actor: UnitId,
        action: ActionId,
        mode: AutoSegmentTarget,
    ) -> Result<Option<UnitId>, String> {
        if let Some(source) = self.active_targets(actor).active_taunt_source() {
            return Ok(Some(source));
        }
        if mode == AutoSegmentTarget::Retain
            && self.bound_target.is_some_and(|i| {
                self.is_primary_enemy(actor, i) && self.can_choose_primary(actor, action, i)
            })
        {
            return Ok(self.bound_target);
        }
        self.default_primary(actor, action)
    }

    /// Return selectable runtime instances for an already validated operation.
    pub(in crate::engine) fn primary_candidates(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<impl Iterator<Item = UnitId> + '_, NoPrimary> {
        let segment = self
            .segment
            .is_some_and(|s| s.actor == actor && s.action == id);
        let table = self.action_table(actor);
        let action = table.get(id);
        // 分段窗口由当前选敌效果声明。首段可能选友方，后续段也可以只影响资源。
        let party = segment && self.choosing_party_member();
        let friendly = !segment && self.targets_allies(actor, id);
        if !segment {
            if action.next_target_segment(0).is_some() {
                return Err(NoPrimary::AfterLaunch);
            }
            if !friendly && table.combo(id).is_none() && !self.selection(actor, id).targets.primary
            {
                return Err(NoPrimary::Unbound);
            }
        }
        let query = self.action_targets(actor, id);
        let forced = if party {
            None
        } else if segment {
            query.active_taunt_source()
        } else {
            query.forced_primary()
        };
        let side = party || friendly == self.units[actor].ally;
        Ok(query.candidates(side).filter(move |&i| match forced {
            Some(source) => i == source,
            None if party => self.is_participating_character(i),
            None if segment => self.can_choose_primary(actor, id, i),
            None => self.primary_rule_matches(actor, id, i),
        }))
    }

    pub(in crate::engine) fn hp_ratio(&self, i: UnitId) -> f64 {
        let unit = &self.units[i];
        unit.hp / unit.health.max_hp
    }

    pub(in crate::engine) fn lowest_hp_target(&self, actor: UnitId, ally: bool) -> Option<UnitId> {
        self.lowest_hp_among(self.active_targets(actor).candidates(ally))
    }

    /// 从已筛选的候选中选择生命比例最低者，平局保留迭代顺序。
    pub(in crate::engine) fn lowest_hp_among(
        &self,
        candidates: impl Iterator<Item = UnitId>,
    ) -> Option<UnitId> {
        self.lowest_hp_by_formation(candidates, false)
    }

    /// 只有显式登记的自动选敌才按当前格号裁决同分。
    pub(in crate::engine) fn lowest_hp_by_formation(
        &self,
        candidates: impl Iterator<Item = UnitId>,
        by_slot: bool,
    ) -> Option<UnitId> {
        let order = |i| by_slot.then(|| self.auto_target_order(i, false));
        candidates.min_by(|&a, &b| {
            self.hp_ratio(a)
                .total_cmp(&self.hp_ratio(b))
                .then_with(|| order(a).cmp(&order(b)))
        })
    }

    /// 需要主目标时按当前动作选敌。借用其他伤害来源的效果在切换出手者前调用。
    #[inline]
    pub(in crate::engine) fn bind_effect_primary(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<(), String> {
        if self.controlled_opening_pending
            && self.event_depth == 0
            && matches!(
                target,
                Target::AbilityTarget | Target::AbilityTargetMemosprite
            )
        {
            self.bind_controlled_primary(actor, action)?;
        }
        Ok(())
    }

    /// 按 target 取得当前存活目标，随机选择消耗目标随机流。
    #[inline(always)]
    pub(in crate::engine) fn targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        self.resolve_targets(actor, action, target, false)
    }

    /// 直接命中和同段生命结算可以继续使用归零的落点，重新随机选择仍只抽存活者。
    #[inline(always)]
    pub(in crate::engine) fn impact_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        self.resolve_targets(actor, action, target, self.deferred_deaths.is_some())
    }

    #[inline(always)]
    fn resolve_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        allow_pending: bool,
    ) -> Result<Targets, String> {
        self.bind_effect_primary(actor, action, target)?;
        let side = self.units[actor].ally;
        let selected = match target {
            Target::ParticipantRoster => {
                return Err("participant_roster requires a modifier effect".into());
            }
            Target::EnemyField => return Err("enemy_field requires a dynamic value write".into()),
            Target::TeamAuraRecipients | Target::EnemyAuraRecipients | Target::DefeatedSelf => {
                return Err("target requires a compatible modifier effect".into());
            }
            Target::ContextTarget if self.target_context.target.is_none() => {
                return Err("context target used outside a retarget scope".into())
            }
            Target::AbilityTarget | Target::AbilityTargetMemosprite => {
                let bound = self.bound_target.filter(|&i| {
                    (allow_pending || self.units[i].alive())
                        && self.can_use_bound_target(actor, action, i)
                });
                if target == Target::AbilityTarget {
                    bound
                } else {
                    bound.and_then(|i| self.owned_memosprite(i))
                }
            }
            Target::AllyLowestHp => self.lowest_hp_target(actor, side),
            Target::EnemyLowestHp | Target::EnemyRandomUniform | Target::EnemyRandomTaunt => {
                let query = self.active_targets(actor);
                match query.active_taunt_source() {
                    Some(source) => Some(source),
                    None if target == Target::EnemyLowestHp => {
                        self.lowest_hp_among(query.opponents())
                    }
                    None => {
                        let draw = if target == Target::EnemyRandomUniform {
                            rng::TargetDraw::UniformEnemy
                        } else {
                            rng::TargetDraw::TauntEnemy
                        };
                        self.draw_enemy(actor, action, query.opponents().collect(), draw)?
                    }
                }
            }
            Target::AllAllies | Target::AllEnemies => {
                let ally = side == (target == Target::AllAllies);
                let query = self.active_targets(actor);
                if allow_pending && target == Target::AllEnemies {
                    return Ok(self.by_formation(
                        self.field
                            .side(ally)
                            .iter()
                            .copied()
                            .filter(|&i| query.attack_target(i)),
                    ));
                }
                return Ok(self.by_formation(query.candidates(ally)));
            }
            _ => super::ValueContext::Query(self)
                .unit_binding(actor, target, Some("effect"))?
                .filter(|&i| {
                    if allow_pending && target == Target::ContextTarget {
                        self.can_hit(i)
                    } else {
                        self.units[i].alive()
                    }
                }),
        };
        Ok(Targets::from_iter(selected))
    }

    pub(super) fn by_formation(&self, candidates: impl Iterator<Item = UnitId>) -> Targets {
        let mut targets: Targets = candidates.collect();
        targets
            .as_mut_slice()
            .sort_unstable_by_key(|&i| self.auto_target_order(i, false));
        targets
    }

    /// 施放前按待执行动作的阵列检查强制嘲讽。没有合法强制目标时才均匀抽取对手。
    pub(in crate::engine) fn forced_or_random_enemy(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<Option<UnitId>, String> {
        if let Some(source) = self.action_targets(actor, id).forced_primary() {
            return Ok(Some(source));
        }
        self.draw_action_enemy(actor, id)
    }

    /// 已排除强制目标后，从该动作的合法对手中均匀抽取一名。
    pub(super) fn draw_action_enemy(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<Option<UnitId>, String> {
        let action = self.action_table(actor).get(id).id.as_str();
        let pool = self
            .action_candidates(actor, id, !self.units[actor].ally)
            .collect();
        self.draw_enemy(actor, action.into(), pool, rng::TargetDraw::UniformEnemy)
    }

    pub(in crate::engine) fn random_enemy(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        draw: rng::TargetDraw,
    ) -> Result<Option<UnitId>, String> {
        let pool = self.active_targets(actor).opponents().collect();
        self.draw_enemy(actor, action, pool, draw)
    }

    fn draw_enemy(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        mut pool: Targets,
        draw: rng::TargetDraw,
    ) -> Result<Option<UnitId>, String> {
        let candidates = pool.as_mut_slice();
        if candidates.is_empty() {
            return Ok(None);
        }
        self.draw_target(actor, action, candidates, draw).map(Some)
    }
}

/// 选招与攻击预告共用能直接确定落点的攻击类型。
pub(in crate::engine) fn direct_attack_target(effect: &Effect) -> Option<Target> {
    match effect {
        Effect::PerformerArea { .. } => Some(Target::AllEnemies),
        Effect::DynamicElationDamage {
            target,
            additional: false,
            ..
        }
        | Effect::ElationDamageBy {
            target,
            additional: false,
            ..
        }
        | Effect::Damage {
            hits: 1.., target, ..
        }
        | Effect::DynamicDamage {
            hits: 1.., target, ..
        }
        | Effect::DynamicElementalDamage {
            hits: 1.., target, ..
        }
        | Effect::FormulaDamage { target, .. }
        | Effect::ElementalDamage { target, .. }
        | Effect::ElementalDamageBy { target, .. }
        | Effect::ElationDamage { target, .. }
        | Effect::TraitDamage { target, .. }
        | Effect::FixedDamage { target }
        | Effect::MaxHpTrueDamage { target, .. } => Some(*target),
        _ => None,
    }
}

/// 受控首击只检查正在执行的节点。子效果通过条件和概率检查后各自进入执行器。
pub(super) fn uses_primary_now(effect: &Effect) -> bool {
    // 攻击开始时只预告首个子效果已确定的主目标。前置效果可能选敌或改变嘲讽。
    let current = match effect {
        Effect::AttackInstance { effects } | Effect::AttackSegment { effects } => effects.first(),
        _ => Some(effect),
    };
    let Some(current) = current else { return false };
    // 预告、选区中心和弹射起点直接读取绑定。其他效果按执行顺序在首次取值时选敌。
    match current {
        Effect::WithTargets { selection, .. } | Effect::WithFilteredTargets { selection, .. } => {
            selection.side != TargetSide::Friendly
                && matches!(selection.area, TargetArea::Blast | TargetArea::Splash)
        }
        Effect::DynamicBounce { selection, .. } => matches!(
            selection,
            BounceSelection::BoundFirst | BounceSelection::PreferUnhit
        ),
        Effect::DotAttack { target, .. } => *target == Target::AbilityTarget,
        // 借用面板的攻击要等到确认面板提供者仍在场后才取主目标。
        Effect::DynamicElationDamage {
            source: Some(_), ..
        }
        | Effect::ElationDamageBy { .. }
        | Effect::ElementalDamageBy { .. } => false,
        _ => direct_attack_target(current) == Some(Target::AbilityTarget),
    }
}

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct EnemyTargets {
    pub primary: bool,
    pub taunt: bool,
    pub cast: bool,
    pub area: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Aim {
    Other,
    Primary,
    Opposing,
    AllEnemies,
}

impl Aim {
    fn resolve(self, target: Target) -> Self {
        match target {
            Target::AbilityTarget => Self::Primary,
            Target::ContextTarget => self,
            Target::AllEnemies => Self::AllEnemies,
            Target::EnemyLowestHp | Target::EnemyRandomTaunt | Target::EnemyRandomUniform => {
                Self::Opposing
            }
            _ => Self::Other,
        }
    }
}

fn offensive_target(effect: &Effect) -> Option<Target> {
    match effect {
        Effect::DynamicSplitElationDamage { .. }
        | Effect::SplitElationDamage { .. }
        | Effect::SplitMomentDamage { .. } => Some(Target::AllEnemies),
        Effect::CriticalAdditionalDamage { .. } => Some(Target::ContextTarget),
        Effect::AdditionalDamage { target, .. }
        | Effect::AdditionalDamageBy { target, .. }
        | Effect::DerivedDamage { target, .. }
        | Effect::TrueDamage { target, .. }
        | Effect::ElationAdditionalDamage { target, .. }
        | Effect::DynamicElationDamage { target, .. }
        | Effect::ElationDamageBy { target, .. }
        | Effect::AdditionalBreakDamage { target, .. }
        | Effect::AdditionalBreakDamageBy { target, .. }
        | Effect::Toughness { target, .. }
        | Effect::DynamicToughness { target, .. }
        | Effect::ElementalToughnessOnly { target, .. }
        | Effect::DynamicElementalToughness {
            hits: 1.., target, ..
        }
        | Effect::FixedElementalToughness { target, .. }
        | Effect::ElementalToughness { target, .. }
        | Effect::ImaginaryToughness { target, .. }
        | Effect::TriggerBreak { target, .. }
        | Effect::ReduceToughnessRatio { target, .. }
        | Effect::DotAttack { target, .. }
        | Effect::DynamicInstantDot { target, .. }
        | Effect::InstantDot { target, .. }
        | Effect::ExtendDot { target, .. }
        | Effect::Detonate { target, .. }
        | Effect::DetonateRandom { target, .. } => Some(*target),
        _ => effect.added_modifier_target(),
    }
}

impl EnemyTargets {
    pub(in crate::engine) fn analyze(effects: &[Effect], depth: usize) -> Self {
        let mut result = Self::default();
        let preparing = matches!(effects.first(), Some(Effect::PrepareSkill { .. }));
        result.visit(effects, Aim::Other, depth, preparing);
        result
    }

    fn visit(&mut self, effects: &[Effect], context: Aim, depth: usize, preparing: bool) {
        if depth >= 64 {
            return;
        }
        for effect in effects {
            let direct = direct_attack_target(effect);
            let context = if let Some(target) = direct.or_else(|| offensive_target(effect)) {
                let aim = context.resolve(target);
                self.cast |= aim != Aim::Other;
                self.primary |= aim == Aim::Primary;
                self.taunt |= aim == Aim::Primary;
                self.area |= aim == Aim::AllEnemies
                    && (direct.is_some()
                        || matches!(
                            effect,
                            Effect::AdditionalDamage { .. }
                                | Effect::AdditionalDamageBy { .. }
                                | Effect::DerivedDamage { .. }
                        ));
                // 施加本身先确定选敌范围。两条结果分支都以接收者为 ContextTarget。
                if !matches!(effect, Effect::ApplyModifier { .. }) {
                    continue;
                }
                aim
            } else {
                context
            };
            let visit = |targets: &mut Self, child: &[Effect], aim| {
                targets.visit(child, aim, depth + 1, preparing);
            };
            let branches = match effect {
                Effect::Conditional {
                    then_effects,
                    else_effects,
                    ..
                } => Some((then_effects, context, else_effects)),
                Effect::ApplyModifier { options, .. } => {
                    if !options.on_resisted.is_empty() {
                        if preparing {
                            visit(self, &options.on_resisted, context);
                        } else {
                            // 抵抗是失败的子集。仅这个分支用到主目标时，等实际进入再选。
                            let mut resisted = Self::default();
                            visit(&mut resisted, &options.on_resisted, context);
                            self.cast |= resisted.cast;
                            self.area |= resisted.area;
                        }
                    }
                    Some((&options.on_success, context, &options.on_failure))
                }
                Effect::WithNamedTarget {
                    effects,
                    empty_effects,
                    ..
                } => Some((effects, Aim::Other, empty_effects)),
                _ => None,
            };
            if let Some((then_effects, then_context, else_effects)) = branches {
                // 准备输入先选目标。普通动作只预先绑定两条分支共同需要的主目标。
                if preparing {
                    visit(self, then_effects, then_context);
                    visit(self, else_effects, context);
                    continue;
                }
                let mut yes = Self::default();
                let mut no = Self::default();
                visit(&mut yes, then_effects, then_context);
                visit(&mut no, else_effects, context);
                self.primary |= yes.primary && no.primary;
                self.taunt |= yes.taunt && no.taunt;
                self.cast |= yes.cast || no.cast;
                self.area |= yes.area || no.area;
                continue;
            }
            let nested = match effect {
                Effect::WithTargets { selection, effects }
                | Effect::WithFilteredTargets {
                    selection, effects, ..
                } => {
                    self.primary |= uses_primary_now(effect);
                    let aim = match (selection.side, selection.area, selection.count) {
                        (TargetSide::Friendly, ..) => Aim::Other,
                        (
                            _,
                            TargetArea::All
                            | TargetArea::AllIncludingPendingDeath {
                                include_unselectable: false,
                            },
                            None,
                        ) => Aim::AllEnemies,
                        _ => Aim::Opposing,
                    };
                    visit(self, effects, aim);
                    if let Effect::WithFilteredTargets { empty_effects, .. } = effect {
                        // 空集分支沿用外层的 ContextTarget。
                        visit(self, empty_effects, context);
                    }
                    continue;
                }
                Effect::DynamicBounce { .. } => {
                    self.primary |= uses_primary_now(effect);
                    Aim::Opposing
                }
                Effect::WithEnemyTargets { selection, .. } => match selection {
                    EnemyTargetSelection::All => Aim::AllEnemies,
                    EnemyTargetSelection::RandomUniform => Aim::Opposing,
                },
                Effect::WithScoredEnemy { manual, .. } => {
                    let segment = *manual && depth == 0 && !preparing;
                    self.primary |= segment;
                    self.taunt |= segment;
                    Aim::Opposing
                }
                Effect::AddAbility { target, .. }
                | Effect::RemoveAbility { target, .. }
                | Effect::BindNamedTarget { target, .. }
                | Effect::RemoveDots { target }
                | Effect::SetHiddenWeakness { target, .. }
                | Effect::ExitBreakState { target }
                | Effect::ResetToughness { target, .. }
                | Effect::ResetToughnessBars { target }
                | Effect::Chance { target, .. } => {
                    let aim = context.resolve(*target);
                    self.primary |= aim == Aim::Primary;
                    self.taunt |= aim == Aim::Primary;
                    aim
                }
                Effect::PreselectedVolley {
                    count,
                    opening,
                    effects,
                } => {
                    visit(self, opening, context);
                    if !matches!(count, crate::expression::Expression::Constant { value: 0. }) {
                        visit(self, effects, Aim::Opposing);
                    }
                    continue;
                }
                Effect::ForEachAttackTarget { .. }
                | Effect::ChoosePartyMember { .. }
                | Effect::SummonEnemyWith { .. } => Aim::Other,
                Effect::RetargetAttackRandom {
                    effects,
                    empty_effects,
                } => {
                    visit(self, effects, Aim::Other);
                    visit(self, empty_effects, context);
                    continue;
                }
                Effect::RepeatWhile {
                    max_count: Some(crate::expression::Expression::Constant { value: 0. }),
                    ..
                }
                | Effect::Repeat {
                    count: crate::expression::Expression::Constant { value: 0. },
                    ..
                } => continue,
                _ => context,
            };
            for child in effect.nested_effects() {
                visit(self, child, nested);
            }
        }
    }
}
