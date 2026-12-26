use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_assist_skill(&mut self, skill: AssistSkill) -> Result<(), String> {
        let owner = self.owner();
        if self.mechanics.assist_skills.insert(owner, skill).is_some() {
            return Err(format!("conflicting assist skill for {owner}"));
        }
        Ok(())
    }

    pub(crate) fn set_charge_sequence(&mut self, sequence: ChargeSequence) {
        self.mechanics
            .charge_sequences
            .insert(self.allies[self.index].id, sequence);
    }
}
