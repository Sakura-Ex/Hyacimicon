//! 选人先根据声明构造 [TargetPlan]，在实际取值时解析绑定和候选。
//! 固定名单保留每次入选的位置，执行前按用途复查实例。弹射则在每段开始时重新选人。
mod bounce;
mod occurrence;
mod plan;
mod primary;
#[cfg(all(test, feature = "diagnostics"))]
mod tests;

pub(in crate::engine) use bounce::BounceTargets;
pub(in crate::engine) use occurrence::{TargetOccurrence, TargetValidity};
pub(in crate::engine) use plan::TargetPlan;
pub(in crate::engine) use primary::{PrimaryBinding, QueuedTarget};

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
        std::num::NonZeroUsize::new(self.as_slice().len())
    }

    pub(in crate::engine) fn as_slice(&self) -> &[UnitId] {
        &self.ids.as_slice()[self.next..]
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
        let query = self.enemy_query(actor, action, manual);
        if manual {
            if let Some(i) = query.active_taunt_source() {
                return Ok(Some(i));
            }
        }
        let mut best = None;
        let mut tied = Vec::new();
        for i in query.enemy_candidates(manual) {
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
            TargetPlan::draw_from(&tied, rng::TargetDraw::UniformEnemy).first(self, actor, action)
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

    /// 敌方主目标须在当前阵列中存活且可选。
    pub(in crate::engine) fn is_primary_enemy(&self, actor: UnitId, index: UnitId) -> bool {
        self.units[index].ally != self.units[actor].ally && self.selectable(actor, index)
    }

    pub(in crate::engine) fn targets_allies(&self, actor: UnitId, id: ActionId) -> bool {
        self.selection(actor, id).profile.friendly_primary
    }

    /// 选招和受控施放按起手窗口检查中心。后续重选独立取候选，分段终结技在启动后才选人。
    pub(in crate::engine) fn opening_targets_available(&self, actor: UnitId, id: ActionId) -> bool {
        let selection = self.selection(actor, id);
        let required = selection.required_enemy_mark.is_some()
            || ((selection.profile.friendly_primary || selection.targets.requires_primary())
                && self
                    .action_table(actor)
                    .get(id)
                    .next_target_segment(0)
                    .is_none());
        if required && self.window_candidates(actor, id, None).next().is_none() {
            return false;
        }
        // 友方中心已通过队员要求。其余动作按施放者所在阵营单独检查队员是否在场。
        (required && selection.profile.friendly_primary)
            || !self.requires_eligible_ally(actor, id)
            || self
                .action_targets(actor, id)
                .candidates(self.units[actor].ally)
                .any(|i| self.ally_rule_matches(actor, id, i))
    }

    /// 已通过操作校验的动作可手动指定的实例，含分段与嘲讽限制。
    pub(in crate::engine) fn primary_candidates(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<impl Iterator<Item = UnitId> + '_, NoPrimary> {
        let table = self.action_table(actor);
        let action = table.get(id);
        let segment = self
            .segment
            .filter(|s| s.actor == actor && s.action == id)
            .map(|s| &action.effects[s.offset]);
        if segment.is_none() {
            if action.next_target_segment(0).is_some() {
                return Err(NoPrimary::AfterLaunch);
            }
            if !self.targets_allies(actor, id)
                && table.combo(id).is_none()
                && !self.selection(actor, id).targets.accepts_primary()
            {
                return Err(NoPrimary::Unbound);
            }
        }
        Ok(self.window_candidates(actor, id, segment))
    }

    /// 展示候选、跳过空窗口和开始回调后的复查，均按本次选人节点确定阵营和权限。
    pub(super) fn window_candidates(
        &self,
        actor: UnitId,
        id: ActionId,
        segment: Option<&Effect>,
    ) -> impl Iterator<Item = UnitId> + '_ {
        let query = self.action_targets(actor, id);
        let party = matches!(segment, Some(Effect::ChoosePartyMember { .. }));
        let segment = segment.is_some();
        let (side, forced) = if party {
            (true, None)
        } else if segment {
            (!self.units[actor].ally, query.active_taunt_source())
        } else {
            (
                self.targets_allies(actor, id) == self.units[actor].ally,
                query.forced_primary(),
            )
        };
        query.candidates(side).filter(move |&i| match forced {
            Some(source) => i == source,
            None if party => self.is_participating_character(i),
            None if segment => self.can_choose_primary(actor, id, i),
            None => self.primary_rule_matches(actor, id, i),
        })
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

    /// 普通效果要求存活，直接伤害的固定落点允许同一作用域内尚未结算的死亡。
    pub(in crate::engine) fn targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        self.resolve_targets(actor, action, target, TargetValidity::Living)
    }

    pub(in crate::engine) fn impact_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
    ) -> Result<Targets, String> {
        self.resolve_targets(actor, action, target, TargetValidity::Impact)
    }

    fn resolve_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        validity: TargetValidity,
    ) -> Result<Targets, String> {
        TargetPlan::effect(target, validity)?
            .select(self, actor, action)
            .map(|(targets, _)| targets)
    }

    pub(super) fn by_formation(&self, candidates: impl Iterator<Item = UnitId>) -> Targets {
        let mut targets: Targets = candidates.collect();
        targets
            .as_mut_slice()
            .sort_unstable_by_key(|&i| self.auto_target_order(i, false));
        targets
    }

    pub(in crate::engine) fn random_enemy(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        draw: rng::TargetDraw,
    ) -> Result<Option<UnitId>, String> {
        TargetPlan::random_enemy(draw).first(self, actor, action)
    }
}
