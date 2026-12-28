//! 按声明的选择器查找当前存活目标。
use crate::engine::*;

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

// 前后台各四人时直接存下标，更多目标沿用完整名单。
const INLINE: usize = 8;

/// 效果执行前固定目标与次序，回调期间无需持有对战场的借用。
pub(in crate::engine) enum Targets {
    One(Option<UnitId>),
    Small {
        indices: [UnitId; INLINE],
        remaining: std::ops::Range<usize>,
    },
    Many(std::vec::IntoIter<UnitId>),
}

impl FromIterator<UnitId> for Targets {
    fn from_iter<I: IntoIterator<Item = UnitId>>(values: I) -> Self {
        let mut values = values.into_iter();
        let Some(first) = values.next() else {
            return Self::One(None);
        };
        let mut indices = [first; INLINE];
        let mut len = 1;
        while let Some(i) = values.next() {
            if len == INLINE {
                let mut all =
                    Vec::with_capacity((INLINE * 2).max(INLINE + 1 + values.size_hint().0));
                all.extend(indices);
                all.push(i);
                all.extend(values);
                return Self::Many(all.into_iter());
            }
            indices[len] = i;
            len += 1;
        }
        Self::Small {
            indices,
            remaining: 0..len,
        }
    }
}

impl Targets {
    pub(in crate::engine) fn as_mut_slice(&mut self) -> &mut [UnitId] {
        match self {
            Self::One(index) => index.as_mut_slice(),
            Self::Small { indices, remaining } => &mut indices[remaining.clone()],
            Self::Many(indices) => indices.as_mut_slice(),
        }
    }
}

impl Iterator for Targets {
    type Item = UnitId;

    #[inline]
    fn next(&mut self) -> Option<UnitId> {
        match self {
            Self::One(index) => index.take(),
            Self::Small { indices, remaining } => remaining.next().map(|i| indices[i]),
            Self::Many(indices) => indices.next(),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn elite_or_boss(&self, id: UnitId) -> bool {
        self.input.mechanics.elite_enemies.contains(&id) || self.is_boss(id)
    }

    pub(in crate::engine) fn is_boss(&self, id: UnitId) -> bool {
        let m = &self.input.mechanics;
        m.boss_enemies.contains(&id) || m.enemy_phases.contains_key(&id)
    }

    pub(in crate::engine) fn debuff_count(&self, i: UnitId) -> usize {
        self.debuff_count_from(i, None)
    }

    pub(in crate::engine) fn debuff_count_from(&self, i: UnitId, source: Option<UnitId>) -> usize {
        self.units[i.index()]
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
        action: crate::engine::EffectOrigin<'_>,
        key: &crate::variables::ValueKey,
        manual: bool,
    ) -> Result<Option<UnitId>, String> {
        if manual && self.event_depth == 0 && self.action_caster() == Some(actor) {
            if let Some(i) = self.active_targets(actor).active_taunt_source() {
                return Ok(Some(i));
            }
        }
        let mut best = None;
        let mut tied = Vec::new();
        for i in self.candidates(actor, !self.units[actor.index()].ally) {
            let u = &self.units[i.index()];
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
        self.field
            .side(!self.units[actor.index()].ally)
            .iter()
            .any(|&i| self.units[i.index()].alive())
    }

    /// 条件表达式和解控后的追击复查使用相同的主目标范围。
    pub(in crate::engine) fn has_selectable_enemy(&self, actor: UnitId) -> bool {
        self.candidates(actor, !self.units[actor.index()].ally)
            .next()
            .is_some()
    }

    /// Only living regular opponents may be selected as primary enemies.
    pub(in crate::engine) fn is_primary_enemy(&self, actor: UnitId, index: UnitId) -> bool {
        let unit = &self.units[index.index()];
        self.selectable(actor, index) && unit.ally != self.units[actor.index()].ally
    }

    pub(in crate::engine) fn targets_allies(&self, actor: UnitId, id: ActionId) -> bool {
        self.units[actor.index()].ally && self.selection(actor, id).friendly
    }

    pub(super) fn has_segment_target(&self, actor: UnitId) -> bool {
        self.candidates(actor, !self.units[actor.index()].ally)
            .next()
            .is_some()
    }

    /// 群攻命中当前技能阵列的所有可选敌人。主目标的来源标记和嘲讽不限制群攻范围。
    pub(in crate::engine) fn action_opponents(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> impl Iterator<Item = UnitId> + '_ {
        let unit = &self.units[actor.index()];
        self.target_query(actor, Some(unit.spec.actions.get(id).kind))
            .candidates(!unit.ally)
    }

    /// 选招预检与施放入口按同一动作的目的阵列和主目标规则检查强制嘲讽。
    pub(in crate::engine) fn forced_action_primary(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> Option<UnitId> {
        let kind = self.units[actor.index()].spec.actions.get(id).kind;
        self.target_query(actor, Some(kind)).forced_primary(id)
    }

    /// Return selectable runtime instances for an already validated operation.
    pub(in crate::engine) fn primary_candidates(
        &self,
        actor: UnitId,
        action: ActionId,
    ) -> Result<impl Iterator<Item = UnitId> + '_, NoPrimary> {
        let selecting_segment = self
            .segment
            .is_some_and(|s| s.actor == actor && s.action == action);
        let combo = self.combo(actor, action).is_some();
        let id = action;
        let action = self.units[actor.index()].spec.actions.get(action);
        if !selecting_segment && action.next_target_segment(0).is_some() {
            return Err(NoPrimary::AfterLaunch);
        }
        // 分段窗口由当前选敌效果声明。首段可能选友方，后续段也可以只影响资源。
        let friendly = !selecting_segment && self.targets_allies(actor, id);
        if !selecting_segment && !friendly && !combo && !has_bound_enemy_hit(&action.effects, 0) {
            return Err(NoPrimary::Unbound);
        }
        let party = selecting_segment && self.choosing_party_member();
        let query = self.target_query(actor, Some(action.kind));
        let forced = if party {
            None
        } else if selecting_segment {
            query.active_taunt_source()
        } else {
            query.forced_primary(id)
        };
        Ok(query
            .candidates(party || friendly == self.units[actor.index()].ally)
            .filter(move |&i| !party || self.is_participating_character(i))
            .filter(move |&i| forced.is_none_or(|source| source == i))
            .filter(move |&i| selecting_segment || self.primary_rule_matches(actor, id, i)))
    }

    pub(in crate::engine) fn candidates(
        &self,
        actor: UnitId,
        ally: bool,
    ) -> impl Iterator<Item = UnitId> + '_ {
        self.active_targets(actor).candidates(ally)
    }

    pub(in crate::engine) fn lowest_hp_target(&self, actor: UnitId, ally: bool) -> Option<UnitId> {
        self.lowest_hp_among(self.candidates(actor, ally))
    }

    /// 从已筛选的候选中选择生命比例最低者，平局保留迭代顺序。
    pub(in crate::engine) fn lowest_hp_among(
        &self,
        candidates: impl Iterator<Item = UnitId>,
    ) -> Option<UnitId> {
        // 阵营列表保持入场顺序，比例相同时保留先入场者。
        let ratio = |i: UnitId| {
            let unit = &self.units[i.index()];
            unit.hp / unit.health.max_hp
        };
        candidates.min_by(|&a, &b| ratio(a).total_cmp(&ratio(b)))
    }

    /// 按 target 取得当前存活目标，随机选择消耗目标随机流。
    // 将单目标分支内联到效果循环，避免反复搬运短名单。多目标和抽取分别处理。
    #[inline(always)]
    pub(in crate::engine) fn targets(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        let side = self.units[actor.index()].ally;
        let selected = match target {
            Target::ParticipantRoster => {
                return Err("participant_roster requires a modifier effect".into());
            }
            Target::EnemyField => return Err("enemy_field requires a dynamic value write".into()),
            Target::TeamAuraRecipients | Target::EnemyAuraRecipients | Target::DefeatedSelf => {
                return Err("target requires a compatible modifier effect".into());
            }
            Target::EventSource => self
                .event
                .source
                .and_then(Source::unit)
                .filter(|&i| self.units[i.index()].alive()),
            Target::EventTarget => self.event.target.filter(|&i| self.units[i.index()].alive()),
            Target::ActionCaster => self
                .action_caster()
                .filter(|&i| self.units[i.index()].alive()),
            Target::ContextTarget => {
                let index = self
                    .target_context
                    .target
                    .ok_or("context target used outside a retarget scope")?;
                self.units[index.index()].alive().then_some(index)
            }
            Target::AbilityTarget => self
                .bound_target
                .filter(|&i| self.can_use_bound_target(actor, action, i)),
            Target::SelfUnit => self.units[actor.index()].alive().then_some(actor),
            Target::OwnedMemosprite => self.owned_memosprite(actor),
            Target::AbilityTargetMemosprite => self
                .bound_target
                .filter(|&i| self.can_use_bound_target(actor, action, i))
                .and_then(|i| self.owned_memosprite(i)),
            Target::MemospriteOwner => self.memosprite_owner(actor),
            Target::AllyLowestHp => self.lowest_hp_target(actor, side),
            Target::EnemyLowestHp => self
                .active_targets(actor)
                .active_taunt_source()
                .or_else(|| self.lowest_hp_target(actor, !side)),
            Target::AllAllies | Target::AllEnemies => {
                return Ok(self.all_targets(actor, target));
            }
            Target::EnemyRandomUniform | Target::EnemyRandomTaunt => {
                match self.active_targets(actor).active_taunt_source() {
                    Some(source) => Some(source),
                    None => self.random_enemy(actor, action, target)?,
                }
            }
        };
        Ok(Targets::One(selected))
    }

    fn all_targets(&self, actor: UnitId, target: Target) -> Targets {
        let ally = self.units[actor.index()].ally == (target == Target::AllAllies);
        let mut targets: Targets = self.candidates(actor, ally).collect();
        targets.as_mut_slice().sort_unstable_by_key(|&i| {
            super::formation::formation_key(
                self.units[i.index()]
                    .position
                    .unwrap_or(BattlePosition::Beyond),
                self.observed_actor_index(i),
            )
        });
        targets
    }

    /// 施放前按待执行动作的阵列检查强制嘲讽。没有合法强制目标时才均匀抽取对手。
    pub(in crate::engine) fn forced_or_random_enemy(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<Option<UnitId>, String> {
        if let Some(source) = self.forced_action_primary(actor, id) {
            return Ok(Some(source));
        }
        let action = self.units[actor.index()].spec.actions.get(id);
        let pool = self
            .action_candidates(actor, id, !self.units[actor.index()].ally)
            .collect();
        self.draw_enemy(
            actor,
            (&action.id).into(),
            pool,
            rng::TargetDraw::UniformEnemy,
        )
    }

    pub(in crate::engine) fn random_enemy(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
    ) -> Result<Option<UnitId>, String> {
        let pool = self
            .candidates(actor, !self.units[actor.index()].ally)
            .collect();
        let draw = if target == Target::EnemyRandomUniform {
            rng::TargetDraw::UniformEnemy
        } else {
            rng::TargetDraw::TauntEnemy
        };
        self.draw_enemy(actor, action, pool, draw)
    }

    fn draw_enemy(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
pub(super) fn direct_attack_target(effect: &Effect) -> Option<Target> {
    match effect {
        Effect::PerformerArea { .. } => Some(Target::AllEnemies),
        Effect::Damage {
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
        | Effect::ElationDamage { target, .. }
        | Effect::TraitDamage { target, .. }
        | Effect::FixedDamage { target }
        | Effect::MaxHpTrueDamage { target, .. } => Some(*target),
        _ => None,
    }
}

/// 选招时条件尚未结算，两条分支都能使用主目标时才允许绑定。
pub(super) fn has_bound_enemy_hit(effects: &[Effect], depth: usize) -> bool {
    bound_enemy_hit(effects, depth, true)
}

pub(super) fn bound_enemy_hit(effects: &[Effect], depth: usize, include_area: bool) -> bool {
    depth < 64
        && effects.iter().any(|effect| match effect {
            Effect::WithScoredEnemy { manual: true, .. } => true,
            Effect::DynamicBounce {
                selection: BounceSelection::BoundFirst | BounceSelection::PreferUnhit,
                ..
            }
            | Effect::WithTargets {
                selection:
                    TargetSelection {
                        area: TargetArea::Blast | TargetArea::Splash,
                        ..
                    },
                ..
            } => include_area,
            Effect::AddModifier {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::Chance {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::ExitBreakState {
                target: Target::AbilityTarget,
            }
            | Effect::ResetToughness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::ResetToughnessBars {
                target: Target::AbilityTarget,
            }
            | Effect::ReduceToughnessRatio {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::TriggerBreak {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DynamicToughness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::AdditionalBreakDamage {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DynamicElementalToughness {
                hits: 1..,
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DotAttack {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DynamicInstantDot {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::InstantDot {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::SetHiddenWeakness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::RemoveDots {
                target: Target::AbilityTarget,
            }
            | Effect::ExtendDot {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::Detonate {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DetonateRandom {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::FixedElementalToughness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::ElementalToughness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::DerivedDamage {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::AdditionalDamage {
                target: Target::AbilityTarget,
                ..
            } => true,
            effect if direct_attack_target(effect) == Some(Target::AbilityTarget) => true,
            Effect::Conditional {
                then_effects,
                else_effects,
                ..
            } => {
                bound_enemy_hit(then_effects, depth + 1, include_area)
                    && bound_enemy_hit(else_effects, depth + 1, include_area)
            }
            Effect::PreselectedVolley {
                opening: effects, ..
            }
            | Effect::Limited { effects, .. }
            | Effect::WithDynamicScope { effects, .. }
            | Effect::JointAttack { effects }
            | Effect::AttackInstance { effects }
            | Effect::LinkedAttackInstance { effects, .. }
            | Effect::AttackSegment { effects }
            | Effect::WithAttackTypeAlias { effects, .. } => {
                bound_enemy_hit(effects, depth + 1, include_area)
            }
            _ => false,
        })
}
