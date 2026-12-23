use super::{Effect, EnvironmentError};
use crate::{
    CharacterCatalog, CharacterId, RunState, TraitId,
    traits::emblems::{EMBLEM_OFFSET, emblem_members},
};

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
        let members = emblem_members(self.emblem).ok_or(InvalidContractEmblem(self.emblem))?;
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
    /// 只有两份目录都登记了同一枚星徽时，才核对该赛季羁绊的固有成员。
    pub(super) fn check_emblem_bindings(&self, effect: &Effect) -> Result<(), EnvironmentError> {
        use EnvironmentError::{InvalidEmblemBinding, MissingS2Roles};
        let mut bound = false;
        let catalog = self.catalog();
        for index in 0..catalog.trait_count() {
            let id = TraitId::from_index(index);
            let Some(number) = catalog.trait_definition(id).s2_id else {
                continue;
            };
            let definition = EMBLEM_OFFSET + number;
            let Some(members) = emblem_members(definition) else {
                continue;
            };
            if self.emblem_trait(definition).is_none() {
                continue;
            }
            bound = true;
            for row in 0..catalog.tier_range(4).end {
                let ch = catalog.id_at(row);
                let role = catalog.s2_role(ch).ok_or(MissingS2Roles)?;
                if members.contains(&role) != catalog.get(ch).innate_traits.contains(&id) {
                    return Err(InvalidEmblemBinding(definition));
                }
            }
        }
        if let Some(emblem) = effect
            .counted_emblems()
            .find(|&item| self.emblem_trait(item).is_none())
        {
            return Err(InvalidEmblemBinding(emblem));
        }
        if bound
            && let Effect::Contract(ContractDraws { emblem, .. }) | Effect::Emblem(emblem) = effect
            && self.emblem_trait(*emblem).is_none()
        {
            return Err(InvalidEmblemBinding(*emblem));
        }
        Ok(())
    }

    pub(crate) fn enter_environment_boss(&mut self, plane: usize) {
        if let Some(Effect::Contract(draws)) =
            self.environment.as_ref().map(|active| &active.effect)
        {
            self.grant_reward_character(draws.boss_recruits[plane]);
        }
    }
}
