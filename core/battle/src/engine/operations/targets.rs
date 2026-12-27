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
        self.units[i.index()]
            .modifiers
            .instances
            .iter()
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
            if let Some(i) = self.active_taunt_source(actor) {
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
        self.field
            .side(!self.units[actor.index()].ally)
            .iter()
            .any(|&i| self.is_primary_enemy(actor, i))
    }

    /// Only living regular opponents may be selected as primary enemies.
    pub(in crate::engine) fn is_primary_enemy(&self, actor: UnitId, index: UnitId) -> bool {
        let unit = &self.units[index.index()];
        self.selectable(actor, index) && unit.ally != self.units[actor.index()].ally
    }

    pub(in crate::engine) fn targets_allies(&self, actor: UnitId, id: ActionId) -> bool {
        self.units[actor.index()].ally && self.selection(actor, id).friendly
    }

    fn taunt_source(&self, actor: UnitId) -> Option<UnitId> {
        self.units[actor.index()]
            .modifiers
            .instances
            .iter()
            .rev()
            .find_map(|m| {
                (m.values
                    .iter()
                    .any(|&(p, v)| p == Property::ForcedTaunt && v > 0.0)
                    && self.is_primary_enemy(actor, m.state.source))
                .then_some(m.state.source)
            })
    }

    pub(super) fn forced_primary(&self, actor: UnitId, id: ActionId) -> Option<UnitId> {
        let action = self.units[actor.index()].spec.actions.get(id);
        let source = self.taunt_source(actor)?;
        (matches!(
            action.kind,
            ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
        ) && !self.targets_allies(actor, id)
            && self.accepts_primary(actor, id, source)
            && enemy_hit(&action.effects, 0, EnemyAim::Taunt))
        .then_some(source)
    }

    fn active_taunt_source(&self, actor: UnitId) -> Option<UnitId> {
        let active = self.current_action?;
        if self.event_depth != 0
            || self.current_summon.is_some()
            || active.actor != actor
            || matches!(active.mode, CastMode::Controlled(_))
            || !matches!(
                active.kind,
                ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
            )
        {
            return None;
        }
        self.taunt_source(actor)
    }

    pub(super) fn has_segment_target(&self, actor: UnitId) -> bool {
        self.candidates(actor, !self.units[actor.index()].ally)
            .next()
            .is_some()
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
        let forced = if selecting_segment {
            self.active_taunt_source(actor)
        } else {
            self.forced_primary(actor, id)
        };
        Ok(self
            .candidates(actor, friendly == self.units[actor.index()].ally)
            .filter(move |&i| forced.is_none_or(|source| source == i))
            .filter(move |&i| selecting_segment || self.accepts_primary(actor, id, i)))
    }

    pub(in crate::engine) fn candidates(
        &self,
        actor: UnitId,
        ally: bool,
    ) -> impl Iterator<Item = UnitId> + '_ {
        self.field
            .side(ally)
            .iter()
            .copied()
            .filter(move |&i| self.selectable(actor, i))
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
                    .context_target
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
                .active_taunt_source(actor)
                .or_else(|| self.lowest_hp_target(actor, !side)),
            Target::AllAllies | Target::AllEnemies => {
                return Ok(self.all_targets(actor, target));
            }
            Target::EnemyRandomUniform | Target::EnemyRandomTaunt => {
                match self.active_taunt_source(actor) {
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

    pub(in crate::engine) fn random_enemy(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
    ) -> Result<Option<UnitId>, String> {
        let side = self.units[actor.index()].ally;
        let mut candidates: Targets = self.candidates(actor, !side).collect();
        let candidates = candidates.as_mut_slice();
        if candidates.is_empty() {
            return Ok(None);
        }
        let draw = if target == Target::EnemyRandomUniform {
            rng::TargetDraw::UniformEnemy
        } else {
            rng::TargetDraw::TauntEnemy
        };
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

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnemyAim {
    Taunt,
    Primary,
    Cast,
}

pub(super) fn has_enemy_cast(effects: &[Effect]) -> bool {
    enemy_hit(effects, 0, EnemyAim::Cast)
}

fn selects_enemy(effect: &Effect) -> bool {
    let target = match effect {
        Effect::WithTargets { selection, .. } => return selection.side == TargetSide::Opposing,
        Effect::DynamicBounce { .. }
        | Effect::PreselectedVolley { .. }
        | Effect::SplitElationDamage { .. }
        | Effect::SplitMomentDamage { .. }
        | Effect::WithScoredEnemy { .. }
        | Effect::WithEnemyTargets { .. }
        | Effect::SelectNextEnemy { .. } => return true,
        Effect::AddModifier { target, .. }
        | Effect::Chance { target, .. }
        | Effect::AdditionalDamage { target, .. }
        | Effect::TrueDamage { target, .. }
        | Effect::ElationAdditionalDamage { target, .. }
        | Effect::AdditionalBreakDamage { target, .. }
        | Effect::Toughness { target, .. }
        | Effect::DynamicToughness { target, .. }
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
        _ => direct_attack_target(effect),
    };
    matches!(
        target,
        Some(
            Target::AbilityTarget
                | Target::AllEnemies
                | Target::EnemyLowestHp
                | Target::EnemyRandomTaunt
                | Target::EnemyRandomUniform
        )
    )
}

/// 选招时条件尚未结算，两条分支都能使用主目标时才允许绑定。
pub(super) fn has_bound_enemy_hit(effects: &[Effect], depth: usize) -> bool {
    enemy_hit(effects, depth, EnemyAim::Primary)
}

fn enemy_hit(effects: &[Effect], depth: usize, aim: EnemyAim) -> bool {
    depth < 64
        && effects.iter().any(|effect| match effect {
            effect if aim == EnemyAim::Cast && selects_enemy(effect) => true,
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
            } => aim != EnemyAim::Taunt,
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
            | Effect::AdditionalDamage {
                target: Target::AbilityTarget,
                ..
            } => true,
            effect if direct_attack_target(effect) == Some(Target::AbilityTarget) => true,
            Effect::Conditional {
                then_effects,
                else_effects,
                ..
            }
            | Effect::RetargetAttackRandom {
                effects: then_effects,
                empty_effects: else_effects,
            } if aim == EnemyAim::Cast => {
                enemy_hit(then_effects, depth + 1, aim) || enemy_hit(else_effects, depth + 1, aim)
            }
            Effect::Conditional {
                then_effects,
                else_effects,
                ..
            } => enemy_hit(then_effects, depth + 1, aim) && enemy_hit(else_effects, depth + 1, aim),
            Effect::Repeat { effects, .. }
            | Effect::ForEachAttackTarget { effects }
            | Effect::Chance { effects, .. }
            | Effect::DynamicChance { effects, .. }
                if aim == EnemyAim::Cast =>
            {
                enemy_hit(effects, depth + 1, aim)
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
            | Effect::WithAttackTypeAlias { effects, .. } => enemy_hit(effects, depth + 1, aim),
            _ => false,
        })
}
