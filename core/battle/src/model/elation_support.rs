use super::lineup::Team;
use super::*;
use crate::characters::elation::{silver_wolf_999, yao_guang};
use crate::currency_wars::characters::elation as war;

impl Scenario {
    pub(super) fn lineup_yao_guang(
        &mut self,
        index: usize,
        input: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &mut Team,
    ) -> Result<(), String> {
        if self.mechanics.yao_guang.is_some() {
            return Err("duplicate Yao Guang in lineup".into());
        }
        let mut kit = YaoGuang::base(input);
        if reg.form == CharacterForm::Back {
            war::yao_guang::back(self, index, input.stars, &mut kit)?;
        }
        for &element in team.elements.values() {
            self.prepare_element(index, element);
        }
        kit.ally_elements = team.elements.clone();
        yao_guang::install(self, index, input, &kit)?;
        if self
            .mechanics
            .elation_skills
            .insert(input.owner.clone(), kit.elation_rules())
            .is_some()
        {
            return Err("duplicate Yao Guang rules".into());
        }
        self.mechanics.yao_guang = Some(kit);
        self.register_performer(team, index, &input.owner, yao_guang::ELATION)
    }

    pub(super) fn lineup_silver_wolf_999(
        &mut self,
        index: usize,
        input: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &mut Team,
    ) -> Result<(), String> {
        if self.mechanics.silver_wolf_999.is_some() {
            return Err("duplicate Silver Wolf LV.999 in lineup".into());
        }
        let mut kit = SilverWolf999::base(input);
        if reg.form == CharacterForm::FrontTalent {
            war::silver_wolf_999::front(self, index, input.stars, &mut kit)?;
            war::silver_wolf_999::console(
                &mut kit,
                &input.silver_wolf_console,
                team.equipment_ids.iter().copied(),
            )?;
        }
        let vars = self
            .mechanics
            .dynamic_values
            .entry(input.owner.clone())
            .or_default();
        for (key, value) in kit.variables() {
            if vars.insert(key.into(), value).is_some() {
                return Err(format!("duplicate variable {key}"));
            }
        }
        if self
            .mechanics
            .elation_skills
            .insert(input.owner.clone(), kit.elation_rules())
            .is_some()
        {
            return Err("duplicate Silver Wolf LV.999 rules".into());
        }
        silver_wolf_999::install(self, index, input, kit)?;
        self.register_performer(team, index, &input.owner, silver_wolf_999::ELATION)
    }

    pub(super) fn register_performer(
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
            moment.validate(self, self.mechanics.aha.as_ref(), true)?;
        }
        Ok(())
    }
}
