use super::{CharacterCatalog, CharacterId};
use crate::{RunState, TraitId, TraitKind};

impl RunState {
    /// 幻乐之主升费沿用原卡牌，参战和薪火转化按当前形态结算。
    pub(crate) fn battle_role(&self, character: CharacterId) -> Option<u32> {
        let role = self.catalog.s2_role(character)?;
        Some(match (role, self.character_cost(character)) {
            (151112, 5) => 151122,
            (151112, 7) => 151132,
            _ => role,
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S2RoleError {
    AlreadyBound,
    WrongCount { expected: usize, actual: usize },
    OutsidePool(u32),
    DuplicateRole(u32),
    WrongCost { role: u32, character: CharacterId },
}

impl CharacterCatalog {
    /// 建目录时同时登记 GridFightTraitBasicInfo 编号、类别与人数门槛。
    pub fn define_s2_trait(
        &mut self,
        number: u32,
        kind: TraitKind,
        thresholds: impl Into<Box<[usize]>>,
    ) -> Result<TraitId, String> {
        let range = match kind {
            TraitKind::Style => 200102..=201102,
            TraitKind::Faction => 100102..=101202,
            TraitKind::Unique => 300102..=300602,
        };
        if number % 100 != 2 || !range.contains(&number) {
            return Err(format!("invalid S2 trait {number} for {:?}", kind));
        }
        if self.s2_trait(number).is_some() {
            return Err(format!("duplicate S2 trait {number}"));
        }
        let id = self.define_trait(kind, thresholds);
        self.traits[id.index()].s2_id = Some(number);
        Ok(id)
    }

    pub(crate) fn s2_trait(&self, number: u32) -> Option<TraitId> {
        self.traits
            .iter()
            .position(|t| t.s2_id == Some(number))
            .map(TraitId::from_index)
    }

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
        // GridFightRoleStar 4.7 中白厄是唯一有四星配置的五费角色。
        if let Some(index) = roles
            .iter()
            .position(|&role| role == currency_wars_rules::PHAINON_ROLE)
        {
            self.definitions[index].max_stars = 4;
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
        100502
        | 110702
        | 121302
        | 121402
        | 131402
        | 140202
        | currency_wars_rules::PHAINON_ROLE
        | 141402
        | 150402
        | 151122
        | 151132
        | 604202 => 5,
        _ => return None,
    })
}
