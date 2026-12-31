use super::{Effect, EnvironmentError};
use crate::{CharacterCatalog, CharacterId, RunState};

/// 118 已揭晓的星徽物品编号和按位面顺序排列的三个局内角色编号。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ContractDraws {
    pub emblem: u32,
    pub boss_recruits: [CharacterId; 3],
}

// 预置的首领发牌只在实际发放后通过局面可见。
impl std::fmt::Debug for ContractDraws {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ContractDraws")
            .field("emblem", &self.emblem)
            .finish_non_exhaustive()
    }
}

impl ContractDraws {
    pub(super) fn check_members(self, catalog: &CharacterCatalog) -> Result<(), EnvironmentError> {
        use EnvironmentError::*;
        let members = crate::generated_run_catalog::star_emblem(self.emblem)
            .ok_or(InvalidContractEmblem(self.emblem))?
            .members;
        for (index, character) in self.boss_recruits.into_iter().enumerate() {
            match catalog.s2_role(character) {
                Some(role) if members.contains(&role) => {}
                None if character.index() < catalog.tier_range(4).end => {
                    return Err(MissingS2Roles);
                }
                _ => {
                    return Err(InvalidContractMember {
                        plane: index as u8 + 1,
                        character,
                    });
                }
            }
        }
        Ok(())
    }
}

impl RunState {
    pub(crate) fn boss_recruit(&self, plane: usize) -> Option<CharacterId> {
        if let Some(Effect::Contract(draws)) =
            self.environment.as_ref().map(|active| &active.effect)
        {
            Some(draws.boss_recruits[plane])
        } else {
            None
        }
    }

    pub(crate) fn enter_environment_boss(&mut self, plane: usize) {
        if let Some(id) = self.boss_recruit(plane) {
            self.grant_reward_character(id);
        }
    }
}
