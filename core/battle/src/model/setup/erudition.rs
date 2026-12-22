use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_assist_skill(&mut self, skill: AssistSkill) -> Result<(), String> {
        let owner = &self.allies[self.index].id;
        if self
            .mechanics
            .assist_skills
            .insert(owner.clone(), skill)
            .is_some()
        {
            return Err(format!("conflicting assist skill for {owner}"));
        }
        Ok(())
    }

    pub(crate) fn set_charge_sequence(&mut self, sequence: ChargeSequence) {
        self.mechanics
            .charge_sequences
            .insert(self.allies[self.index].id.clone(), sequence);
    }
}
