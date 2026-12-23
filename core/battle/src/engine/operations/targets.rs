//! 按声明的选择器查找当前存活目标。
use crate::engine::*;

// 常见小队直接存下标，超出后再分配完整名单。
const INLINE: usize = 6;

/// 效果执行前固定目标与次序，回调期间无需持有对战场的借用。
pub(in crate::engine) enum Targets {
    One(Option<usize>),
    Small {
        indices: [usize; INLINE],
        remaining: std::ops::Range<usize>,
    },
    Many(std::vec::IntoIter<usize>),
}

impl FromIterator<usize> for Targets {
    fn from_iter<I: IntoIterator<Item = usize>>(values: I) -> Self {
        let mut values = values.into_iter();
        let mut indices = [0; INLINE];
        let mut len = 0;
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
    pub(in crate::engine) fn as_mut_slice(&mut self) -> &mut [usize] {
        match self {
            Self::One(index) => index.as_mut_slice(),
            Self::Small { indices, remaining } => &mut indices[remaining.clone()],
            Self::Many(indices) => indices.as_mut_slice(),
        }
    }
}

impl Iterator for Targets {
    type Item = usize;

    #[inline]
    fn next(&mut self) -> Option<usize> {
        match self {
            Self::One(index) => index.take(),
            Self::Small { indices, remaining } => remaining.next().map(|i| indices[i]),
            Self::Many(indices) => indices.next(),
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn elite_or_boss(&self, id: &str) -> bool {
        self.input.mechanics.elite_enemies.contains(id) || self.is_boss(id)
    }

    pub(in crate::engine) fn is_boss(&self, id: &str) -> bool {
        let m = &self.input.mechanics;
        m.boss_enemies.contains(id) || m.enemy_phases.contains_key(id)
    }

    pub(in crate::engine) fn debuff_count(&self, i: usize) -> usize {
        self.units[i]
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
        actor: usize,
        action: &str,
        key: &str,
        manual: bool,
    ) -> Result<Option<usize>, String> {
        if manual && self.event_depth == 0 && self.action_caster() == Some(actor) {
            if let Some(i) = self.active_taunt_source(actor) {
                return Ok(Some(i));
            }
        }
        let mut best = None;
        let mut tied = Vec::new();
        for i in self.candidates(actor, !self.units[actor].ally) {
            let u = &self.units[i];
            let score = (
                u.dynamic_values.get(key).copied().unwrap_or_default(),
                !manual && self.elite_or_boss(u.spec.id),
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

    /// Only living regular opponents may be selected as primary enemies.
    pub(in crate::engine) fn is_primary_enemy(&self, actor: usize, index: usize) -> bool {
        let unit = &self.units[index];
        self.selectable(actor, index) && unit.ally != self.units[actor].ally
    }

    pub(in crate::engine) fn targets_allies(&self, actor: usize, action: &Action) -> bool {
        let bindings = &self.input.mechanics.ally_target_actions;
        !bindings.is_empty()
            && self.units[actor].ally
            && bindings
                .get(self.units[actor].spec.id)
                .is_some_and(|ids| ids.contains(&action.id))
    }

    fn taunt_source(&self, actor: usize) -> Option<usize> {
        self.units[actor]
            .modifiers
            .instances
            .iter()
            .rev()
            .find_map(|m| {
                (m.values
                    .iter()
                    .any(|&(p, v)| p == Property::ForcedTaunt && v > 0.0)
                    && self.is_primary_enemy(actor, m.source_index))
                .then_some(m.source_index)
            })
    }

    pub(super) fn forced_primary(&self, actor: usize, action: &Action) -> Option<usize> {
        let source = self.taunt_source(actor)?;
        (matches!(
            action.kind,
            ActionKind::Basic | ActionKind::Skill | ActionKind::Ultimate
        ) && !self.targets_allies(actor, action)
            && self.accepts_primary(actor, action, source)
            && bound_enemy_hit(&action.effects, 0, false))
        .then_some(source)
    }

    fn active_taunt_source(&self, actor: usize) -> Option<usize> {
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

    pub(super) fn has_segment_target(&self, actor: usize) -> bool {
        self.candidates(actor, !self.units[actor].ally)
            .next()
            .is_some()
    }

    /// Return selectable runtime instances for an already validated operation.
    pub(in crate::engine) fn primary_candidates(
        &self,
        actor: usize,
        action: ActionId,
    ) -> Result<impl Iterator<Item = (usize, &str)> + '_, String> {
        let selecting_segment = self
            .segment
            .is_some_and(|s| s.actor == actor && s.action == action);
        let combo = self.combo(actor, action).is_some();
        let action = self.units[actor].spec.actions.get(action);
        if !selecting_segment && action.next_target_segment(0).is_some() {
            return Err("segmented ultimate selects targets after launch".into());
        }
        // 分段窗口由当前选敌效果声明。首段可能选友方，后续段也可以只影响资源。
        let friendly = !selecting_segment && self.targets_allies(actor, action);
        if !selecting_segment && !friendly && !combo && !has_bound_enemy_hit(&action.effects, 0) {
            return Err("action does not accept a primary enemy target".into());
        }
        let forced = if selecting_segment {
            self.active_taunt_source(actor)
        } else {
            self.forced_primary(actor, action)
        };
        Ok(self
            .candidates(actor, friendly == self.units[actor].ally)
            .filter(move |&i| forced.is_none_or(|source| source == i))
            .filter(move |&i| selecting_segment || self.accepts_primary(actor, action, i))
            .map(|index| (index, self.units[index].spec.id)))
    }

    fn candidates(&self, actor: usize, ally: bool) -> impl Iterator<Item = usize> + '_ {
        self.field
            .side(ally)
            .iter()
            .copied()
            .filter(move |&i| self.selectable(actor, i))
    }

    pub(in crate::engine) fn front_weights(
        &self,
        actor: usize,
        action: &Action,
    ) -> Option<&std::collections::BTreeMap<String, f64>> {
        self.input
            .mechanics
            .ally_target_weights
            .get(self.units[actor].spec.id)?
            .get(&action.id)
    }

    pub(in crate::engine) fn preferred_ally(
        &self,
        actor: usize,
        action: &Action,
    ) -> Result<Option<usize>, String> {
        let Some(weights) = self.front_weights(actor, action) else {
            return Ok(None);
        };
        let mut best = None;
        for i in self.candidates(actor, true) {
            if !self.accepts_primary(actor, action, i) {
                continue;
            }
            let weight = weights
                .get(self.units[i].spec.id)
                .copied()
                .unwrap_or_default();
            let score = (weight, self.total(i, Attribute::Attack)?);
            if best.is_none_or(|(previous, _)| score > previous) {
                best = Some((score, i));
            }
        }
        Ok(best.map(|(_, i)| i))
    }

    pub(in crate::engine) fn preferred_enemy(
        &self,
        actor: usize,
        action: &Action,
    ) -> Option<usize> {
        let mechanics = &self.input.mechanics;
        let owner = self.units[actor].spec.id;
        let marked = |i: usize, id: Option<ModifierId>| {
            id.is_some_and(|key| self.units[i].modifiers.contains(key))
        };
        if let Some(id) = mechanics
            .strong_enemy_targets
            .get(owner)
            .and_then(|a| a.get(&action.id))
        {
            let id = self.modifier_index.resolve(id);
            return self.candidates(actor, false).min_by_key(|&i| {
                let enemy = self.units[i].spec.id;
                (
                    !self.is_boss(enemy),
                    !self.elite_or_boss(enemy),
                    !marked(i, id),
                )
            });
        }
        let id = mechanics
            .enemy_target_modifiers
            .get(owner)?
            .get(&action.id)?;
        let id = self.modifier_index.resolve(id)?;
        self.candidates(actor, false)
            .find(|&i| self.units[i].modifiers.contains(id))
    }

    pub(in crate::engine) fn lowest_front_ally(&self, actor: usize) -> Option<usize> {
        self.lowest_hp_among(
            self.candidates(actor, self.units[actor].ally)
                .filter(|&i| self.units[i].on_row(BattleRow::Front)),
        )
    }

    pub(in crate::engine) fn lowest_hp_target(&self, actor: usize, ally: bool) -> Option<usize> {
        self.lowest_hp_among(self.candidates(actor, ally))
    }

    fn lowest_hp_among(&self, candidates: impl Iterator<Item = usize>) -> Option<usize> {
        candidates
            .map(|i| (self.units[i].hp / self.units[i].health.max_hp, i))
            .min_by(|(left, a), (right, b)| left.total_cmp(right).then(a.cmp(b)))
            .map(|(_, index)| index)
    }

    /// 按 target 取得当前存活目标，随机选择消耗目标随机流。
    // 将单目标分支内联到效果循环，避免反复搬运短名单。多目标和抽取分别处理。
    #[inline(always)]
    pub(in crate::engine) fn targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
    ) -> Result<Targets, String> {
        let side = self.units[actor].ally;
        let selected = match target {
            Target::ParticipantRoster => {
                return Err("participant_roster requires a modifier effect".into());
            }
            Target::EnemyAuraRecipients | Target::DefeatedSelf => {
                return Err("target requires a compatible modifier effect".into());
            }
            Target::EventSource => self
                .event
                .source
                .and_then(Source::unit)
                .filter(|&i| self.units[i].alive()),
            Target::EventTarget => self.event.target.filter(|&i| self.units[i].alive()),
            Target::ActionCaster => self.action_caster().filter(|&i| self.units[i].alive()),
            Target::ContextTarget => {
                let index = self
                    .context_target
                    .ok_or("context target used outside a retarget scope")?;
                self.units[index].alive().then_some(index)
            }
            Target::AbilityTarget => self.bound_target.filter(|&i| self.selectable(actor, i)),
            Target::SelfUnit => self.units[actor].alive().then_some(actor),
            Target::OwnedMemosprite => self.owned_memosprite(actor),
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

    fn all_targets(&self, actor: usize, target: Target) -> Targets {
        let ally = self.units[actor].ally == (target == Target::AllAllies);
        self.candidates(actor, ally).collect()
    }

    pub(in crate::engine) fn random_enemy(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
    ) -> Result<Option<usize>, String> {
        let side = self.units[actor].ally;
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
        Effect::Damage {
            hits: 1.., target, ..
        }
        | Effect::DynamicDamage {
            hits: 1.., target, ..
        }
        | Effect::DynamicElementalDamage {
            hits: 1.., target, ..
        }
        | Effect::ElementalDamage { target, .. }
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

fn bound_enemy_hit(effects: &[Effect], depth: usize, include_area: bool) -> bool {
    depth < 64
        && effects.iter().any(|effect| match effect {
            Effect::WithScoredEnemy { manual: true, .. } => true,
            Effect::Bounce { hits: 1.., .. }
            | Effect::DynamicBounce {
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
            } => {
                bound_enemy_hit(then_effects, depth + 1, include_area)
                    && bound_enemy_hit(else_effects, depth + 1, include_area)
            }
            Effect::Limited { effects, .. }
            | Effect::WithDynamicScope { effects, .. }
            | Effect::AttackInstance { effects }
            | Effect::LinkedAttackInstance { effects, .. }
            | Effect::WithAttackScope { effects }
            | Effect::WithAttackTypeAlias { effects, .. } => {
                bound_enemy_hit(effects, depth + 1, include_area)
            }
            _ => false,
        })
}
