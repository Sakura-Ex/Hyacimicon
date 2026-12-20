use super::{CharacterCatalog, CharacterId};
use crate::{TraitId, TraitKind};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S2RoleError {
    AlreadyBound,
    WrongCount { expected: usize, actual: usize },
    OutsidePool(u32),
    DuplicateRole(u32),
    WrongCost { role: u32, character: CharacterId },
}

impl CharacterCatalog {
    /// 目录提供方在共享前按本地行顺序绑定一次。可取赛季子集，须覆盖当前目录。
    pub fn bind_s2_roles(&mut self, roles: &[u32]) -> Result<(), S2RoleError> {
        use S2RoleError::*;
        if self.s2_roles.is_some() {
            return Err(AlreadyBound);
        }
        if roles.len() != self.definitions.len() {
            return Err(WrongCount {
                expected: self.definitions.len(),
                actual: roles.len(),
            });
        }
        for (index, &role) in roles.iter().enumerate() {
            let cost = s2_cost(role).ok_or(OutsidePool(role))?;
            if roles[..index].contains(&role) {
                return Err(DuplicateRole(role));
            }
            if self.definitions[index].base_cost != cost {
                return Err(WrongCost {
                    role,
                    character: self.id_at(index),
                });
            }
        }
        self.s2_roles = Some(roles.into());
        Ok(())
    }

    /// 根据本地目录下标查询绑定的 4.7 S2 角色定义编号。
    pub fn s2_role(&self, character: CharacterId) -> Option<u32> {
        self.s2_roles.as_ref()?.get(character.index()).copied()
    }

    /// 按赛季角色定义编号查找本地角色。未绑定或不在本目录时返回 None。
    pub fn s2_character(&self, role: u32) -> Option<CharacterId> {
        self.s2_roles
            .as_ref()?
            .iter()
            .position(|&id| id == role)
            .map(|i| self.id_at(i))
    }

    /// 4.7 GridFightRoleBasicInfo 中雪衣的两项固有羁绊各属一类。
    pub(crate) fn s2_trait_ids(&self) -> impl Iterator<Item = (TraitId, u32)> + '_ {
        self.s2_character(121402)
            .into_iter()
            .flat_map(|character| self.get(character).innate_traits.iter())
            .map(|&id| {
                let number = match self.trait_definition(id).kind {
                    TraitKind::Faction => 100102, // 仙舟舰队
                    TraitKind::Style => 200502,   // 击破
                };
                (id, number)
            })
    }
}

// 4.7 GridFightRoleBasicInfo 中 SeasonID = 2 且 IsInPool 的 ID 按 Rarity 分组。
fn s2_cost(role: u32) -> Option<u8> {
    Some(match role {
        100402 | 111202 | 120402 | 121002 | 122202 | 122402 | 122502 | 130702 | 131502 | 140502
        | 141202 | 141302 | 150102 | 150302 => 1,
        110502 | 121102 | 122102 | 130602 | 130902 | 131002 | 131302 | 140102 | 140402 | 141002
        | 150502 | 151202 => 2,
        120302 | 120802 | 121202 | 121802 | 122002 | 131702 | 132102 | 140602 | 140702 | 150202
        | 150602 | 800902 => 3,
        110302 | 120502 | 121502 | 121702 | 130402 | 130802 | 140302 | 140902 | 141502 | 150702
        | 151002 | 151112 | 151302 => 4,
        100502 | 110702 | 121302 | 121402 | 131402 | 140202 | 140802 | 141402 | 150402 | 151122
        | 151132 | 604202 => 5,
        _ => return None,
    })
}
