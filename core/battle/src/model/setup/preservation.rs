use super::*;
use crate::elements::Element;
use std::collections::BTreeMap;

impl CharacterSetup<'_> {
    // 先登记新效果，重名时保留原效果及其关联的分摊、保命或抵抗规则。
    pub(crate) fn register_death_guard<'a>(
        &mut self,
        id: &'a str,
        definition: ModifierDefinition,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), &'a str> {
        self.register_modifier(id, definition, None)?;
        self.mechanics.death_guards.insert(id.into(), fraction);
        if heal_first {
            self.mechanics.heal_first_death_guards.insert(id.into());
        }
        Ok(())
    }

    pub(crate) fn register_damage_share<'a>(
        &mut self,
        id: &'a str,
        definition: ModifierDefinition,
        fraction: f64,
    ) -> Result<(), &'a str> {
        self.register_modifier(id, definition, None)?;
        self.mechanics.damage_shares.insert(id.into(), fraction);
        Ok(())
    }

    pub(crate) fn register_team_damage_share<'a>(
        &mut self,
        id: &'a str,
        definition: ModifierDefinition,
        weight: Option<f64>,
    ) -> Result<(), &'a str> {
        self.register_modifier(id, definition, None)?;
        self.mechanics.team_damage_shares.insert(id.into(), weight);
        Ok(())
    }

    pub(crate) fn register_control_resist<'a>(
        &mut self,
        id: &'a str,
        definition: ModifierDefinition,
    ) -> Result<(), &'a str> {
        self.register_modifier(id, definition, None)?;
        self.mechanics.control_resists.insert(id.into());
        Ok(())
    }

    pub(crate) fn set_shield_bonuses(&mut self, key: u32, bonuses: ShieldBonuses) {
        self.mechanics
            .shield_bonuses
            .entry(self.allies[self.index].id.clone())
            .or_default()
            .insert(key, bonuses);
    }

    pub(crate) fn prepare_ally_defenses(&mut self) {
        let m = &mut *self.mechanics;
        for unit in self
            .allies
            .iter()
            .chain(m.memosprites.iter().map(|sprite| &sprite.unit))
        {
            m.base_defense
                .entry(unit.id.clone())
                .or_insert(unit.stats.defense);
        }
    }

    pub(crate) fn add_lucky_hit_rate(&mut self, personal: f64, team: f64) {
        self.mechanics.currency_wars[self.index].lucky_hit_rate += personal;
        for panel in &mut self.mechanics.currency_wars {
            panel.lucky_hit_rate += team;
        }
    }

    pub(crate) fn add_crit_rate(&mut self, amount: f64) {
        self.allies[self.index].stats.crit_rate += amount;
    }

    pub(crate) fn add_speed(&mut self, amount: f64) {
        self.allies[self.index].stats.speed += amount;
    }

    /// 按实际前台顺序补齐附伤所需的属性，保留手写队员和各波敌人已有的数值。
    pub(crate) fn prepare_front_elements(
        &mut self,
        elements: &BTreeMap<String, Element>,
        fallback: Element,
    ) -> Vec<(usize, Element)> {
        let mut front = Vec::new();
        for (i, ally) in self.allies.iter().enumerate() {
            if self.mechanics.line_row(i) == Some(BattleRow::Front) {
                let element = elements.get(&ally.id).copied().unwrap_or(fallback);
                self.mechanics
                    .prepare_element(&ally.id, self.waves, element);
                front.push((i, element));
            }
        }
        front
    }

    pub(crate) fn prepare_element_with_resistance(&mut self, element: Element) {
        self.prepare_element(element);
        let unit = &self.allies[self.index];
        if let Some(profile) = self.mechanics.element_profiles.get_mut(&unit.id) {
            profile
                .resistance
                .entry(element)
                .or_insert(unit.stats.resistance);
        }
    }
}
