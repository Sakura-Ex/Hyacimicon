use super::{Effect, EnvironmentError, ReplayError, RequiredInput};
use crate::{CharacterId, board::CharacterCatalog};

/// 118 已揭晓的星徽物品编号和按位面顺序排列的三个局内角色编号。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct ContractDraws {
    /// 开局合约选中的星徽定义编号。
    pub emblem: u32,
    /// 按第一至第三位面排列的首领节点入场奖励。每名角色都须属于该星徽的成员表。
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
            .ok_or(Replay(ReplayError::ContractEmblem(self.emblem)))?
            .members;
        for (index, character) in self.boss_recruits.into_iter().enumerate() {
            match catalog.s2_role(character) {
                Some(role) if members.contains(&role) => {}
                None if character.index() < catalog.tier_range(4).end => {
                    return Err(Missing(RequiredInput::S2Roles));
                }
                _ => {
                    return Err(Replay(ReplayError::ContractMember {
                        plane: index as u8 + 1,
                        character,
                    }));
                }
            }
        }
        Ok(())
    }
}

impl super::ActiveEnvironment {
    pub(crate) fn boss_recruit(&self, plane: usize) -> Option<CharacterId> {
        let Effect::Contract(draws) = &self.effect else {
            return None;
        };
        draws.boss_recruits.get(plane).copied()
    }
}
