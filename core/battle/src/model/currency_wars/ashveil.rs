use crate::currency_wars::characters::hunt::ashveil_back;
use crate::model::{lineup::Team, CharacterBuild, CharacterRegistration, Scenario};

pub const ASHVEIL_SKILL: &str = "ashveil.skill";
pub const ASHVEIL_ULTIMATE: &str = "ashveil.ultimate";
pub const ASHVEIL_FOLLOW_UP: &str = "ashveil.follow_up";
pub const ASHVEIL_ENHANCED_FOLLOW_UP: &str = "ashveil.enhanced_follow_up";
pub const ASHVEIL_BAIT: &str = "ashveil.bait";
pub const ASHVEIL_CHARGE: &str = "ashveil.charge";
pub const ASHVEIL_GLUTTONY: &str = "ashveil.gluttony";

impl Scenario {
    pub(in crate::model) fn lineup_ashveil(
        &mut self,
        index: usize,
        input: &CharacterBuild,
        _: &CharacterRegistration,
        _: &mut Team,
    ) -> Result<(), String> {
        let m = &mut self.mechanics;
        let unit = &mut self.allies[index];
        let owner = &unit.id;
        let enemies = self.waves.iter().map(Vec::len).max().unwrap_or(0);
        let enemies = u32::try_from(enemies).map_err(|_| "enemy count exceeds u32")?;
        let kit = ashveil_back::back(input, unit.stats.attack, unit.max_energy, enemies)?;
        if m.ultimate_resources.contains_key(owner)
            || m.enemy_target_modifiers.contains_key(owner)
            || kit
                .modifiers
                .keys()
                .any(|k| m.modifier_definitions.contains_key(k) || m.status_rules.contains_key(k))
            || m.dynamic_values
                .get(owner)
                .is_some_and(|values| kit.variables.keys().any(|k| values.contains_key(k)))
        {
            return Err(format!("conflicting Ashveil rules for {owner:?}"));
        }
        let panel = &mut m.currency_wars[index];
        panel.front.base = kit.front;
        panel.back.base = kit.back;
        panel.base_correction = 0.5;
        panel.correction_per_eidolon = 0.;
        m.automatic_allies.insert(owner.clone());
        m.enemy_target_modifiers
            .insert(owner.clone(), kit.priorities);
        m.dynamic_values
            .entry(owner.clone())
            .or_default()
            .extend(kit.variables);
        m.modifier_definitions.extend(kit.modifiers);
        m.triggers.extend(kit.triggers);
        unit.actions = kit.actions;
        Ok(())
    }
}
