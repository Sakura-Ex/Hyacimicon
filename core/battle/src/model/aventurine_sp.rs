use super::*;
use crate::characters::elation::aventurine_sp as wave;
use crate::currency_wars::characters::elation::aventurine_sp as war;

impl Scenario {
    pub(super) fn lineup_aventurine_sp(
        &mut self,
        index: usize,
        input: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &mut super::lineup::Team,
    ) -> Result<(), String> {
        if self.mechanics.aventurine_sp.is_some() {
            return Err("duplicate Aventurine SP in lineup".into());
        }
        let count = team
            .paths
            .values()
            .filter(|&&p| p == CharacterPath::Elation)
            .count();
        let mut kit = AventurineSp::base(input, count);
        if reg.form == CharacterForm::FrontTalent {
            war::front(self, index, input.stars, count, &mut kit)?;
        }
        wave::install(self, index, input, kit)?;
        let m = &mut self.mechanics;
        let owner = &input.owner;
        let vars = m.dynamic_values.entry(owner.clone()).or_default();
        for key in [
            wave::HEAT,
            wave::PENDING,
            wave::CASTS,
            wave::READY,
            wave::SPENT,
            wave::USED,
        ] {
            if vars.insert(key.into(), 0.).is_some() {
                return Err(format!("duplicate variable {key}"));
            }
        }
        if m.elation_skills
            .insert(owner.clone(), kit.elation_rules())
            .is_some()
        {
            return Err("duplicate Aventurine SP rules".into());
        }
        m.aventurine_sp = Some((owner.clone(), kit));
        // The finale installer may already have consumed the team axis.
        let moment = team
            .input
            .moment
            .as_mut()
            .or(m.aha_moment.as_mut())
            .ok_or("Aventurine SP requires team moment settings")?;
        if let Some(p) = moment.performers.iter().find(|p| p.owner == *owner) {
            if p.action != wave::ELATION || p.promoted_action.is_some() {
                return Err("conflicting Aventurine SP performance".into());
            }
        } else {
            let mut number = index as u32 + 1;
            while moment.performers.iter().any(|p| p.number == number) {
                number = number.checked_add(1).ok_or("performer order overflow")?;
            }
            moment.performers.push(AhaPerformer {
                owner: owner.clone(),
                number,
                action: wave::ELATION.into(),
                promoted_action: None,
            });
            moment.performers.sort_by_key(|p| p.number);
        }
        if let Some(moment) = &self.mechanics.aha_moment {
            moment.validate(self, self.mechanics.aha.as_ref(), true)?;
        }
        Ok(())
    }
}
