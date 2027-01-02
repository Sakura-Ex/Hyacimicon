//! 状态判定、免疫与可驱散状态选择。
use super::status::Removal;
use super::*;
use crate::engine::outcome::OutcomeAmounts;
use crate::entries::Entries;
use crate::model::{EffectStatus, OutcomeKind};
use crate::modifiers::{ActiveModifier, ModifierInstance};

#[derive(PartialEq, Debug, Clone, Copy)]
pub(in crate::engine) struct DeathProtection {
    fraction: f64,
    heal_first: bool,
}

#[derive(Clone, Copy)]
pub(super) enum DispelOrder<'a> {
    Oldest {
        kind: StatusKind,
        count: Option<u16>,
    },
    Latest {
        category: DispelCategory,
        limit: usize,
        any_of: &'a [DispelFilter],
        options: &'a DispelOptions,
    },
}

pub(super) fn dispellable(
    m: &ModifierInstance<'_>,
    kind: StatusKind,
    rules: &modifier_index::ModifierIndex<'_>,
) -> bool {
    !m.shared() && matches_status(m, kind, rules, true)
}

fn matches_status(
    m: &ModifierInstance<'_>,
    kind: StatusKind,
    rules: &modifier_index::ModifierIndex<'_>,
    require_dispel: bool,
) -> bool {
    match &m.break_tick {
        Some(tick) => kind.includes(breaks::status_kind(tick.element)),
        None => rules[m.state.id]
            .status
            .is_some_and(|r| (!require_dispel || r.dispellable) && kind.includes(r.kind)),
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(in crate::engine) enum StatusCheck {
    Passed,
    Resisted,
    Immune,
    Failed,
}

impl StatusCheck {
    pub(in crate::engine) fn blocked(self) -> bool {
        self != Self::Passed
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同时复查行动权限和能力自身的条件。
    pub(in crate::engine) fn insert_effect_ready(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<bool, String> {
        if !self.can_insert_effects(actor, id)? {
            return Ok(false);
        }
        let ability = self.selection(actor, id).ability;
        match ability.and_then(|rule| rule.condition.as_ref()) {
            Some(condition) => self.condition(actor, condition),
            None => Ok(true),
        }
    }

    /// 纯插入效果受行动禁用和控制约束。单独封锁追击时仍可救援。
    /// 直接读生效中的状态，连同不可驱散的控制、共享状态和击破控制一起检查。
    pub(in crate::engine) fn can_insert_effects(
        &self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<bool, String> {
        let ability = self.selection(actor, id).ability;
        let ready = if ability.is_some_and(|rule| rule.permission == InsertPermission::Alive) {
            let unit = &self.units[actor];
            unit.alive() && (unit.ally || !self.enemy_timeline_suspension.active())
        } else {
            self.can_rescue(actor)
        };
        Ok(ready && self.character_allows(actor, id)?)
    }

    /// 检查救援与普通插入效果共用的行动权限，包括不可驱散控制和击破控制。
    pub(in crate::engine) fn can_rescue(&self, actor: UnitId) -> bool {
        self.can_act(actor) && !self.has_status_kind(actor, StatusKind::Control)
    }

    pub(super) fn has_status_kind(&self, actor: UnitId, kind: StatusKind) -> bool {
        (kind.includes(StatusKind::Control) && self.mutual_controlled(actor))
            || self.units[actor]
                .modifiers
                .instances
                .iter()
                .any(|m| matches_status(m, kind, &self.modifier_index, false))
    }

    fn protection_candidates(
        &self,
        recipient: UnitId,
    ) -> impl Iterator<Item = ActiveModifier> + '_ {
        let book = &self.units[recipient].modifiers;
        book.instances.iter().filter_map(move |m| {
            let source = &self.units[m.state.source];
            (source.alive() || source.pending_zero).then_some(m.state)
        })
    }

    /// 记录触发时的持有者，按施加者消耗整组状态，避免误删其他来源。
    fn protection_holders(&self, guard: ActiveModifier) -> Targets {
        self.entrants()
            .filter_map(|(i, unit)| {
                unit.modifiers
                    .instances_from(Some(guard.source))
                    .any(|m| m.state.id == guard.id)
                    .then_some(i)
            })
            .collect()
    }

    pub(super) fn block_incoming_status(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        kind: StatusKind,
    ) -> Result<StatusCheck, String> {
        self.check_status(actor, recipient, kind, |s, guard, holders| {
            s.remove_protection(guard.source, guard.id, holders, &mut StatusBatch::default())
        })
    }

    /// 只有消耗免控保护时才调用 consume。镜像接收可将整组保护并入当前写入。
    pub(in crate::engine) fn check_status(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        kind: StatusKind,
        consume: impl FnOnce(&mut Self, ActiveModifier, Targets) -> Result<(), String>,
    ) -> Result<StatusCheck, String> {
        if kind == StatusKind::Control && self.resisted_controls.contains(&(actor, recipient)) {
            return Ok(StatusCheck::Resisted);
        }
        if self.block_status(recipient, kind) {
            return Ok(StatusCheck::Immune);
        }
        if kind != StatusKind::Control
            || self.rules().control_resists.is_empty()
            || self.units[actor].ally == self.units[recipient].ally
        {
            return Ok(StatusCheck::Passed);
        }
        let Some(guard) = self
            .protection_candidates(recipient)
            .find(|m| self.modifier_index[m.id].control_resist)
        else {
            return Ok(StatusCheck::Passed);
        };
        let mut holders = self.protection_holders(guard);
        if self.current_action.is_some() {
            let group = holders.as_mut_slice();
            self.resisted_controls
                .extend(group.iter().map(|&i| (actor, i)));
        }
        consume(self, guard, holders)?;
        Ok(StatusCheck::Resisted)
    }

    pub(super) fn shared_death_guard(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.rules().death_guards.is_empty() {
            return Ok(());
        }
        if !self.protected_allies.iter().any(|&(i, _)| i == recipient) {
            let Some((guard, fraction)) = self
                .protection_candidates(recipient)
                .find_map(|m| Some((m, self.modifier_index[m.id].death_guard?)))
            else {
                return Ok(());
            };
            let mut holders = self.protection_holders(guard);
            let protection = DeathProtection {
                fraction,
                heal_first: self.modifier_index[guard.id].heal_first,
            };
            // 移除回调可再次施加控制或造成致命伤害。先登记整组保护和已用的免死来源。
            self.spent_death_guards.push((guard.source, guard.id));
            let group = holders.as_mut_slice();
            self.protected_allies
                .extend(group.iter().map(|&i| (i, Some(protection))));
            // 行动外的免死只属于本段。回调里的另一段伤害会独立结清自己的保护。
            let segment = self
                .current_action
                .is_none()
                .then(|| std::mem::take(&mut self.protected_allies));
            let result = self.remove_protection(
                guard.source,
                guard.id,
                holders,
                &mut StatusBatch::default(),
            );
            if let Some(guards) = segment {
                self.protected_allies = guards;
            }
            result?;
        }
        let heal = self
            .protected_allies
            .iter_mut()
            .find(|(i, _)| *i == recipient)
            .and_then(|(_, protection)| protection.take());
        if let Some(heal) = heal {
            self.revive_with_heal(recipient, action, heal.fraction, heal.heal_first)?;
        }
        Ok(())
    }

    pub(super) fn check_chance(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        chance: Chance,
        control: bool,
    ) -> Result<bool, String> {
        let rate = match chance {
            Chance::Fixed(rate) => rate,
            Chance::Base(base) => {
                let mut rate = base * (1.0 + self.total(actor, Attribute::EffectHit)?).max(0.0);
                rate *= (1.0 - self.total(recipient, Attribute::EffectRes)?).max(0.0);
                if control {
                    rate *= (1.0 - self.total(recipient, Attribute::ControlRes)?).max(0.0);
                }
                finite(rate, "effect chance")?.clamp(0.0, 1.0)
            }
        };
        let success = self.roll_effect(actor, action, recipient, rate)?;
        trace!(
            self,
            if success {
                "effect_success"
            } else {
                "effect_failed"
            },
            actor,
            recipient,
            action.label(),
            rate
        );
        Ok(success)
    }

    /// 保留单体绑定的身份。活着的目标仍须通过常规选人检查。
    pub(super) fn dispel_targets(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        include_defeated: bool,
    ) -> Result<Targets, String> {
        if include_defeated {
            let bound = self.effect_values(actor, action).unit_binding(
                actor,
                target,
                Some("dispel including defeated units"),
            )?;
            if let Some(unit) = bound.filter(|&i| !self.units[i].alive()) {
                return Ok(Targets::one(unit));
            }
        }
        self.targets(actor, action, target)
    }

    /// 按候选自身的来源与类别筛选。持有者条件由调用方在固定本批序号前检查一次。
    fn matches_dispel(
        &self,
        recipient: UnitId,
        m: &ModifierInstance<'_>,
        category: DispelCategory,
        any_of: &[DispelFilter],
        options: &DispelOptions,
    ) -> bool {
        if m.shared() {
            return false;
        }
        if let Some(side) = options.source_side {
            let source = m.state.source;
            let friendly = self.units[source].ally == self.units[recipient].ally;
            if self.is_opening_event(source) || friendly != (side == TargetSide::Friendly) {
                return false;
            }
        }
        let eligible = match category {
            DispelCategory::Status(kind) => {
                matches_status(m, kind, &self.modifier_index, !options.include_protected)
            }
            DispelCategory::Other => self.modifier_index[m.state.id]
                .other_dispellable
                .is_some_and(|allowed| allowed || options.include_protected),
        };
        eligible
            && (any_of.is_empty()
                || any_of.iter().any(|flag| match *flag {
                    DispelFilter::Control => {
                        matches_status(m, StatusKind::Control, &self.modifier_index, false)
                    }
                    DispelFilter::Restricts(permission) => m.restricts(permission),
                    DispelFilter::WeaknessBreak => m.break_tick.is_some(),
                }))
    }

    /// 逐名持有者记录直接驱散。按名称分配名额时，一份名额可以移除多个实例。
    /// 无上限时请求量取本轮固定的候选实例数。复活清理直接调用内部驱散。
    /// 按原名单编号后再跳过失效接收者。移除通知可能改变场上状态，故在驱散前保存生命和选区。
    pub(super) fn dispel_effect(
        &mut self,
        actor: UnitId,
        recipients: Targets,
        target: Target,
        include_defeated: bool,
        order: DispelOrder<'_>,
    ) -> Result<usize, String> {
        let base = self.selected_frame(target, self.bound_target(), 1);
        let mut total = 0;
        for occurrence in recipients.effect_occurrences(target, base) {
            let recipient = occurrence.target;
            let frame = occurrence.frame;
            if !include_defeated && !self.units[recipient].alive() {
                continue;
            }
            let life = self.unit_life(recipient);
            let (status, requested, removed) =
                self.resolve_dispel(actor, recipient, target, order)?;
            self.record_outcome(
                OutcomeKind::Dispel,
                Some((life, frame)),
                status,
                OutcomeAmounts {
                    requested: requested as f64,
                    actual: removed as f64,
                    ..Default::default()
                },
            );
            total += removed;
        }
        Ok(total)
    }
    pub(super) fn dispel(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        target: Target,
        order: DispelOrder<'_>,
    ) -> Result<usize, String> {
        self.resolve_dispel(actor, recipient, target, order)
            .map(|(_, _, removed)| removed)
    }

    /// 先固定候选，再沿原移除路径累计实际摘下的实例，跳过回调已替换的旧件。
    fn resolve_dispel(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        target: Target,
        order: DispelOrder<'_>,
    ) -> Result<(EffectStatus, usize, usize), String> {
        let summon = self.modifier_summon(target);
        let book = self.modifier_book(recipient, summon);
        let remove = |state: &mut Self, references: &[state::ModifierRef]| {
            state.remove_instances(
                actor,
                Removal::Dispelled(references),
                summon,
                Targets::one(recipient),
            )
        };
        let mut removed = 0;
        let requested;
        match order {
            DispelOrder::Latest {
                category,
                limit,
                any_of,
                options,
            } => {
                if options.unless_holder_has.iter().any(|id| {
                    self.modifier_index
                        .resolve(id)
                        .is_some_and(|key| book.contains(key))
                }) {
                    return Ok((
                        EffectStatus::Blocked,
                        if limit == usize::MAX { 0 } else { limit },
                        0,
                    ));
                }
                let matches = book
                    .instances
                    .iter()
                    .filter(|m| self.matches_dispel(recipient, m, category, any_of, options));
                // 原位替换会分配新序号，叠层则沿用旧序号。存储位置无法表示新旧。
                let mut candidates: Entries<_, 4> = matches
                    .map(|m| state::ModifierRef::capture(recipient, summon, m))
                    .collect();
                candidates
                    .as_mut_slice()
                    .sort_unstable_by_key(|r| std::cmp::Reverse(r.serial()));
                requested = if limit == usize::MAX {
                    candidates.as_slice().len()
                } else {
                    limit
                };
                for &reference in candidates.iter().take(limit) {
                    removed += remove(self, &[reference])?;
                }
            }
            DispelOrder::Oldest { kind, count } => {
                // 名额按首次出现的状态名分配。即使名额已满，后面仍可能有入选名字的独立实例。
                let mut groups: Vec<(ModifierId, Entries<state::ModifierRef>)> = Vec::new();
                for m in book
                    .instances
                    .iter()
                    .filter(|m| dispellable(m, kind, &self.modifier_index))
                {
                    let reference = state::ModifierRef::capture(recipient, summon, m);
                    if let Some((_, group)) = groups.iter_mut().find(|(key, _)| *key == m.state.id)
                    {
                        group.push(reference);
                    } else if count.is_none_or(|n| groups.len() < usize::from(n)) {
                        groups.push((m.state.id, Entries::One(reference)));
                    }
                }
                requested = count.map_or_else(
                    || groups.iter().map(|(_, group)| group.as_slice().len()).sum(),
                    usize::from,
                );
                for (_, group) in groups {
                    removed += remove(self, group.as_slice())?;
                }
            }
        }
        let status = if removed == 0 {
            EffectStatus::Skipped
        } else {
            EffectStatus::Applied
        };
        Ok((status, requested, removed))
    }
}
