use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_performer(
        &mut self,
        team: &mut Team,
        index: usize,
        owner: &str,
        action: &str,
    ) -> Result<(), String> {
        // The finale installer may already have consumed the team axis.
        let moment = team
            .input
            .moment
            .as_mut()
            .or(self.mechanics.aha_moment.as_mut())
            .ok_or("Elation requires team moment settings")?;
        if let Some(p) = moment.performers.iter().find(|p| p.owner == owner) {
            if p.action != action || p.promoted_action.is_some() {
                return Err("conflicting Elation performance".into());
            }
        } else {
            let mut number = index as u32 + 1;
            while moment.performers.iter().any(|p| p.number == number) {
                number = number.checked_add(1).ok_or("performer order overflow")?;
            }
            moment.performers.push(AhaPerformer {
                owner: owner.to_owned(),
                number,
                action: action.into(),
                promoted_action: None,
            });
            moment.performers.sort_by_key(|p| p.number);
        }
        if let Some(moment) = &self.mechanics.aha_moment {
            moment.validate_setup(self, self.mechanics.aha.as_ref(), true)?;
        }
        Ok(())
    }
}
