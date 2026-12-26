use crate::content::currency_wars::characters::destruction::blade;
use crate::content::prelude::{BattleRow, InsertAbilityPriority};

impl super::CharacterSetup<'_> {
    /// 为整队组装中的前台刃登记转化、追击与充能监听。
    pub(crate) fn install_blade_front_talents(
        &mut self,
        kit: blade::BladeFront,
    ) -> Result<(), String> {
        let owner = self.owner();
        if self.line_row(self.index()) != Some(BattleRow::Front)
            || self.mechanics.support_costs.contains_key(owner)
            || self.modifier_id_in_use(&kit.damage_id)
            || kit.variables.keys().any(|key| self.value(key).is_some())
            || self
                .unit()
                .actions
                .iter()
                .any(|a| kit.actions.iter().any(|new| new.id == a.id))
        {
            return Err(format!(
                "incompatible Blade front talent configuration for {owner:?}"
            ));
        }
        let owner = owner.to_owned();
        self.mechanics
            .support_costs
            .insert(owner.clone(), kit.support);
        self.mechanics
            .dynamic_values
            .entry(owner)
            .or_default()
            .extend(
                kit.variables
                    .into_iter()
                    .map(|(key, value)| (key.into(), value)),
            );
        self.mechanics
            .modifier_definitions
            .insert(kit.damage_id, kit.damage);
        for action in kit.actions {
            self.set_insert_ability_priority(&action.id, InsertAbilityPriority::Attack);
            self.add_action(action);
        }
        self.add_triggers(kit.triggers);
        self.add_persistent_listener(kit.charged.0, kit.charged.1);
        Ok(())
    }
}
