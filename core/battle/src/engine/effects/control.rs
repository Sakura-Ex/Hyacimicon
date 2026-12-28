//! 状态判定、免疫与可驱散状态选择。
use super::*;

#[derive(PartialEq, Debug, Clone, Copy)]
pub(in crate::engine) struct DeathProtection {
    fraction: f64,
    heal_first: bool,
}

enum ProtectionTrigger {
    Control(UnitId),
    Death,
}

#[derive(Clone, Copy)]
pub(super) enum DispelOrder {
    Oldest(Option<u16>),
    Latest,
}

pub(super) fn dispellable(
    m: &crate::modifiers::ModifierInstance<'_>,
    kind: StatusKind,
    rules: &crate::engine::modifier_index::ModifierIndex<'_>,
) -> bool {
    !m.shared()
        && match &m.break_tick {
            Some(tick) => kind.includes(super::breaks::status_kind(tick.element)),
            None => rules[m.state.id]
                .status
                .is_some_and(|r| r.dispellable && kind.includes(r.kind)),
        }
}

impl<F: DamageFormula> State<'_, F> {
    /// 同时复查行动权限和能力自身的条件。
    pub(in crate::engine) fn insert_effect_ready(
        &mut self,
        actor: UnitId,
        id: ActionId,
    ) -> Result<bool, String> {
        if !self.can_insert_effects(actor, id) {
            return Ok(false);
        }
        match self.units[actor.index()].spec.actions.choices.selections[id.0]
            .ability
            .and_then(|rule| rule.condition.as_ref())
        {
            Some(condition) => self.condition(actor, condition),
            None => Ok(true),
        }
    }

    /// 纯插入效果受行动禁用和控制约束。单独封锁追击时仍可救援。
    /// 直接读生效中的状态，连同不可驱散的控制、共享状态和击破控制一起检查。
    pub(in crate::engine) fn can_insert_effects(&self, actor: UnitId, id: ActionId) -> bool {
        let unit = &self.units[actor.index()];
        if unit.spec.actions.choices.selections[id.0]
            .ability
            .is_some_and(|r| r.permission == InsertPermission::Alive)
        {
            return unit.alive()
                && (unit.ally || !self.enemy_timeline_suspension.active())
                && self.character_allows(actor, id);
        }
        self.can_rescue(actor) && self.character_allows(actor, id)
    }

    /// 检查救援与普通插入效果共用的行动权限，包括不可驱散控制和击破控制。
    pub(in crate::engine) fn can_rescue(&self, actor: UnitId) -> bool {
        self.can_act(actor) && !self.has_status_kind(actor, StatusKind::Control)
    }

    pub(super) fn has_status_kind(&self, actor: UnitId, kind: StatusKind) -> bool {
        (kind.includes(StatusKind::Control) && self.mutual_controlled(actor))
            || self.units[actor.index()]
                .modifiers
                .instances
                .iter()
                .any(|m| match &m.break_tick {
                    Some(tick) => kind.includes(super::breaks::status_kind(tick.element)),
                    None => self.modifier_index[m.state.id]
                        .status
                        .is_some_and(|rule| kind.includes(rule.kind)),
                })
    }

    /// 记录触发时的持有者，按施加者消耗整组状态，避免误删其他来源。
    fn consume_protection(
        &mut self,
        recipient: UnitId,
        trigger: ProtectionTrigger,
        before_removal: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<bool, String> {
        let death = matches!(trigger, ProtectionTrigger::Death);
        let Some((id, source, ratio)) = self.units[recipient.index()]
            .modifiers
            .instances
            .iter()
            .find_map(|m| {
                let id = m.state.id;
                let source = m.state.source;
                if !self.units[source.index()].alive() && !self.units[source.index()].pending_zero {
                    return None;
                }
                let ratio = if death {
                    self.modifier_index[id].death_guard?
                } else {
                    self.modifier_index[id].control_resist.then_some(1.)?
                };
                Some((id, source, ratio))
            })
        else {
            return Ok(false);
        };
        let mut holders: Targets = self
            .entrants()
            .filter_map(|(i, unit)| {
                unit.modifiers
                    .instances
                    .iter()
                    .any(|m| m.state.source == source && m.state.id == id)
                    .then_some(i)
            })
            .collect();
        // 移除回调可再次施加控制或造成致命伤害。先登记整组保护和已用的免死来源。
        let group = holders.as_mut_slice().iter().copied();
        match trigger {
            ProtectionTrigger::Control(actor) if self.current_action.is_some() => {
                self.resisted_controls.extend(group.map(|i| (actor, i)));
            }
            ProtectionTrigger::Control(_) => {}
            ProtectionTrigger::Death => {
                let protection = DeathProtection {
                    fraction: ratio,
                    heal_first: self.modifier_index[id].heal_first,
                };
                self.spent_death_guards.push((source, id));
                self.protected_allies
                    .extend(group.map(|i| (i, Some(protection))));
            }
        }
        // 链接按本次行动已登记的抵抗结清整组持有者，再开始移除和回能。
        before_removal(self)?;
        // 行动外的免死只属于本段。回调里的另一段伤害会独立结清自己的保护。
        let segment = (death && self.current_action.is_none())
            .then(|| std::mem::take(&mut self.protected_allies));
        let result = self.remove_protection(source, id, holders);
        if let Some(guards) = segment {
            self.protected_allies = guards;
        }
        result.map(|()| true)
    }

    pub(in crate::engine) fn block_incoming_status(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        kind: StatusKind,
    ) -> Result<bool, String> {
        self.block_status_before_resist(actor, recipient, kind, |_| Ok(()))
    }

    /// 只有即将消耗免控保护时才调用 before_removal。链接可在保护回能前结清已拒收的镜像。
    pub(in crate::engine) fn block_status_before_resist(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        kind: StatusKind,
        before_removal: impl FnOnce(&mut Self) -> Result<(), String>,
    ) -> Result<bool, String> {
        if (kind == StatusKind::Control && self.resisted_controls.contains(&(actor, recipient)))
            || self.block_status(recipient, kind)
        {
            return Ok(true);
        }
        if kind != StatusKind::Control
            || self.input.mechanics.control_resists.is_empty()
            || self.units[actor.index()].ally == self.units[recipient.index()].ally
        {
            return Ok(false);
        }
        self.consume_protection(recipient, ProtectionTrigger::Control(actor), before_removal)
    }

    pub(super) fn shared_death_guard(
        &mut self,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.input.mechanics.death_guards.is_empty() {
            return Ok(());
        }
        if !self.protected_allies.iter().any(|&(i, _)| i == recipient)
            && !self.consume_protection(recipient, ProtectionTrigger::Death, |_| Ok(()))?
        {
            return Ok(());
        }
        let heal = self
            .protected_allies
            .iter_mut()
            .find(|(i, _)| *i == recipient)
            .and_then(|(_, protection)| protection.take());
        if let Some(protection) = heal {
            self.revive_with_heal(
                recipient,
                action,
                protection.fraction,
                protection.heal_first,
            )?;
        }
        Ok(())
    }

    pub(super) fn check_chance(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        chance: Chance,
        control: bool,
    ) -> Result<bool, String> {
        let rate = match chance {
            Chance::Fixed(rate) => rate,
            Chance::Base(base) => {
                let hit = self.total(actor, Attribute::EffectHit)?;
                let resistance = self.total(recipient, Attribute::EffectRes)?;
                let special = if control {
                    self.total(recipient, Attribute::ControlRes)?
                } else {
                    0.0
                };
                finite(
                    base * (1.0 + hit).max(0.0)
                        * (1.0 - resistance).max(0.0)
                        * (1.0 - special).max(0.0),
                    "effect chance",
                )?
                .clamp(0.0, 1.0)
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
            Some(recipient),
            Some(action.label()),
            Some(rate),
            None
        );
        Ok(success)
    }

    pub(super) fn dispel(
        &mut self,
        actor: UnitId,
        recipient: UnitId,
        target: Target,
        kind: StatusKind,
        order: DispelOrder,
    ) -> Result<(), String> {
        let mut ids = Vec::new();
        let summon = self.modifier_summon(target);
        let book = match summon {
            Some(i) => &self.summons[i.0].modifiers,
            None => &self.units[recipient.index()].modifiers,
        };
        let mut instances = book.instances.iter();
        let count = match order {
            DispelOrder::Oldest(count) => count,
            DispelOrder::Latest => Some(1),
        };
        while let Some(m) = match order {
            DispelOrder::Oldest(_) => instances.next(),
            DispelOrder::Latest => instances.next_back(),
        } {
            let id = m.state.id;
            if dispellable(m, kind, &self.modifier_index) && !ids.contains(&id) {
                if matches!(order, DispelOrder::Latest) {
                    let source = m.state.source;
                    self.remove_modifier_from_targets(
                        actor,
                        id,
                        Some(source),
                        summon,
                        Targets::One(Some(recipient)),
                    )?;
                    return self.sync_speeds();
                }
                ids.push(id);
                if count.is_some_and(|n| ids.len() == usize::from(n)) {
                    break;
                }
            }
        }
        for id in ids {
            self.remove_modifier_from_targets(
                actor,
                id,
                None,
                summon,
                Targets::One(Some(recipient)),
            )?;
        }
        self.sync_speeds()
    }
}
