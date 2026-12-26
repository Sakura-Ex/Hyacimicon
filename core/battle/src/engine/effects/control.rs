//! 状态判定、免疫与可驱散状态选择。
use super::*;

#[derive(PartialEq, Debug, Clone, Copy)]
pub(in crate::engine) struct DeathProtection {
    fraction: f64,
    heal_first: bool,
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
    /// 纯插入效果受行动禁用和控制约束。单独封锁追击时仍可救援。
    /// 直接读生效中的状态，连同不可驱散的控制、共享状态和击破控制一起检查。
    pub(in crate::engine) fn can_insert_effects(&self, actor: usize, skill: &Action) -> bool {
        let unit = &self.units[actor];
        if self
            .input
            .mechanics
            .insert_ability(unit.spec.id, &skill.id)
            .is_some_and(|rule| rule.permission == InsertPermission::Alive)
        {
            return unit.alive()
                && (unit.ally || !self.enemy_timeline_suspension.active())
                && self.character_allows(actor, skill);
        }
        self.can_rescue(actor) && self.character_allows(actor, skill)
    }

    /// 检查救援与普通插入效果共用的行动权限，包括不可驱散控制和击破控制。
    pub(super) fn can_rescue(&self, actor: usize) -> bool {
        let unit = &self.units[actor];
        self.can_act(actor)
            && !self.mutual_controlled(actor)
            && !unit
                .modifiers
                .instances
                .iter()
                .any(|m| match &m.break_tick {
                    Some(tick) => super::breaks::status_kind(tick.element) == StatusKind::Control,
                    None => self.modifier_index[m.state.id]
                        .status
                        .is_some_and(|rule| rule.kind == StatusKind::Control),
                })
    }

    /// 记录触发时的持有者，按施加者消耗整组状态，避免误删其他来源。
    fn consume_protection(
        &mut self,
        recipient: usize,
        death: bool,
    ) -> Result<Option<(Vec<usize>, DeathProtection)>, String> {
        let Some((id, source, ratio)) =
            self.units[recipient]
                .modifiers
                .instances
                .iter()
                .find_map(|m| {
                    let id = m.state.id;
                    let source = m.source_index;
                    if !self.units[source].alive() && !self.units[source].pending_zero {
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
            return Ok(None);
        };
        let holders: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .filter_map(|(i, unit)| {
                unit.modifiers
                    .instances
                    .iter()
                    .any(|m| m.source_index == source && m.state.id == id)
                    .then_some(i)
            })
            .collect();
        self.remove_modifier_from_targets(
            source,
            id,
            Some(source),
            None,
            holders.iter().copied().collect(),
        )?;
        let protection = DeathProtection {
            fraction: ratio,
            heal_first: death && self.modifier_index[id].heal_first,
        };
        if death {
            self.spent_death_guards.push((source, id));
        }
        Ok(Some((holders, protection)))
    }

    pub(in crate::engine) fn block_incoming_status(
        &mut self,
        actor: usize,
        recipient: usize,
        kind: StatusKind,
    ) -> Result<bool, String> {
        if (kind == StatusKind::Control && self.resisted_controls.contains(&(actor, recipient)))
            || self.block_status(recipient, kind)
        {
            return Ok(true);
        }
        if kind != StatusKind::Control
            || self.input.mechanics.control_resists.is_empty()
            || self.units[actor].ally == self.units[recipient].ally
        {
            return Ok(false);
        }
        let Some((holders, _)) = self.consume_protection(recipient, false)? else {
            return Ok(false);
        };
        if self.current_action.is_some() {
            self.resisted_controls
                .extend(holders.into_iter().map(|i| (actor, i)));
        }
        Ok(true)
    }

    pub(super) fn shared_death_guard(
        &mut self,
        recipient: usize,
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.input.mechanics.death_guards.is_empty() {
            return Ok(());
        }
        if !self.protected_allies.iter().any(|&(i, _)| i == recipient) {
            let Some((holders, protection)) = self.consume_protection(recipient, true)? else {
                return Ok(());
            };
            self.protected_allies
                .extend(holders.into_iter().map(|i| (i, Some(protection))));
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
        actor: usize,
        action: crate::engine::EffectOrigin<'_>,
        recipient: usize,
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
        actor: usize,
        recipient: usize,
        target: Target,
        kind: StatusKind,
        order: DispelOrder,
    ) -> Result<(), String> {
        let mut ids = Vec::new();
        let summon = self.modifier_summon(target);
        let book = match summon {
            Some(i) => &self.summons[i.0].modifiers,
            None => &self.units[recipient].modifiers,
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
                    let source = m.source_index;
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
