use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_mind_control(
        &mut self,
        mutual: &str,
        self_harm: &str,
        action: Action,
    ) -> Result<(), String> {
        if self.mechanics.mind_control.is_some() {
            return Err("conflicting mind control rules".into());
        }
        self.mechanics.mind_control = Some(MindControl {
            owner: self.allies[self.index].id.clone(),
            mutual: mutual.into(),
            self_harm: self_harm.into(),
            action,
        });
        Ok(())
    }
}
