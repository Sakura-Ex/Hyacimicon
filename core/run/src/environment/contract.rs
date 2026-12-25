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

// 4.7 S2 赛季物品经装备的 EquipFuncParamList 对应角色的固有 TraitList。
// 这里只核对固有成员关系，不能据此确定实际抽取池。
pub(super) fn emblem_members(definition: u32) -> Option<&'static [u32]> {
    Some(match definition {
        355100102 => &[121002, 121402, 121502, 121802, 122002, 122102, 122202],
        355100202 => &[140202, 140402, 140502, 140602, 140902, 141002, 141302],
        355100302 => &[131302, 150102, 150302, 150402, 150502, 150602, 150702],
        355100402 => &[110502, 110702, 120302, 122502, 130402, 131502, 140102],
        355100502 => &[100402, 121302, 122402, 131302, 151002, 604202, 800902],
        355100602 => &[111202, 131402, 150202, 150302, 151202, 151302],
        355100802 => &[100502, 131002, 150602, 150702, 800902],
        355100902 => &[120802, 121702, 130602, 140302, 141202],
        355101002 => &[130602, 130702, 130802, 132102, 141302],
        355101202 => &[140402, 140702, currency_wars_rules::PHAINON_ROLE, 141502],
        355200102 => &[111202, 122002, 122402, 130402, 130902, 140302, 150402],
        355200202 => &[100502, 110302, 110502, 121002, 121802, 130702, 141002],
        355200302 => &[100402, 122202, 130802, 131402, 140102, 140602, 150702],
        355200402 => &[121102, 121202, 121502, 131302, 140202, 140502, 141202],
        355200502 => &[121402, 122502, 131002, 131502, 131702, 132102],
        355200602 => &[120402, 140702, 140902, 141302, 141502, 151202],
        355200702 => &[
            130602, 150102, 150202, 150602, 151112, 151122, 151132, 151302,
        ],
        355200802 => &[110702, 120502, 120802, 122102, 140402],
        355200902 => &[121702, 150502, 151002, 151202, 800902],
        355201002 => &[110502, 120302, 121102, 121702, 122202, 140902],
        355201102 => &[120802, 130402, 150302],
        _ => return None,
    })
}
