use super::{CharacterCatalog, CharacterId};
use crate::{
    catalog::S2RoleId,
    generated_run_catalog::{ROLE_COUNT, role_info},
    traits::{TraitId, TraitKind},
};

/// 本局目录可按费用重排或只取赛季子集，正反两向在绑定时一次建好。
#[derive(Debug)]
pub(super) struct RoleBindings {
    by_character: Box<[S2RoleId]>,
    by_role: [Option<CharacterId>; ROLE_COUNT],
}

/// 绑定赛季角色目录失败的原因。校验通过前保留原有绑定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum S2RoleError {
    /// 目录已有一套赛季编号映射。
    AlreadyBound,
    /// 编号总数与目录中定义的角色数不符。
    WrongCount {
        /// 当前目录中的角色数。
        expected: usize,
        /// 本次提供的编号数。
        actual: usize,
    },
    /// 编号未列入本赛季可入池的角色。
    OutsidePool(u32),
    /// 同一个赛季编号对应了多张原卡。
    DuplicateRole(u32),
    /// 原卡所在费用组与赛季定义不符。
    WrongCost {
        /// 出现冲突的赛季角色编号。
        role: u32,
        /// 本地目录中的原卡编号。
        character: CharacterId,
    },
}

impl CharacterCatalog {
    pub(crate) fn s2_trait(&self, number: u32) -> Option<TraitId> {
        self.traits
            .iter()
            .position(|t| t.s2_id == Some(number))
            .map(TraitId::from_index)
    }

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
            TraitKind::Spotlight => 400102..=400502,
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
        let mut by_role = [None; ROLE_COUNT];
        for (index, &role) in roles.iter().enumerate() {
            let (slot, cost) = role_info(S2RoleId(role)).ok_or(OutsidePool(role))?;
            let character = self.id_at(index);
            if by_role[slot].replace(character).is_some() {
                return Err(DuplicateRole(role));
            }
            if self.definitions[index].base_cost != cost {
                return Err(WrongCost { role, character });
            }
        }
        self.s2_roles = Some(Box::new(RoleBindings {
            by_character: roles.iter().copied().map(S2RoleId).collect(),
            by_role,
        }));
        // GridFightRoleStar 4.8 中白厄是唯一有四星配置的五费角色。
        if let Some(character) = self.s2_character(currency_wars_rules::PHAINON_ROLE) {
            self.definitions[character.index()].max_stars = 4;
        }
        Ok(())
    }

    /// 根据本地目录下标查询绑定的 4.8 S2 角色定义编号。
    pub fn s2_role(&self, character: CharacterId) -> Option<u32> {
        self.s2_roles
            .as_ref()?
            .by_character
            .get(character.index())
            .map(|id| id.0)
    }

    /// 按赛季角色定义编号查找本地角色。未绑定或不在本目录时返回 None。
    pub fn s2_character(&self, role: u32) -> Option<CharacterId> {
        let bindings = self.s2_roles.as_ref()?;
        let (slot, _) = role_info(S2RoleId(role))?;
        bindings.by_role[slot]
    }

    // 4.8 GridFightRoleStar 仅有一、二费全员与白厄有四星。常规合成上限单独处理。
    pub(crate) fn special_star_cap(&self, id: CharacterId) -> u8 {
        let spec = self.get(id);
        if spec.max_stars == 3
            && self
                .s2_role(id)
                .is_some_and(|n| spec.base_cost <= 2 || n == 140802)
        {
            4
        } else {
            spec.max_stars
        }
    }
}
