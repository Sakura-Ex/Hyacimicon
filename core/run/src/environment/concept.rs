use super::{EnvironmentError, EnvironmentId, StandardOpening};

/// 组合首项如何结算仍待实测。两种口径均只设一次开局余额。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConceptBalance {
    Standard,
    FromPack,
}

/// 4.7 S2 概念股的两名指定角色、简易装备和候选余额。角色使用赛季定义编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConceptPack {
    pub roles: [u32; 2],
    pub equipment: u32,
    pub pack_coins: u32,
}

impl EnvironmentId {
    /// 按 GridFightCombinationBonus 42001–42014 的顺序查询，1015 单独保留。
    pub fn concept_pack(self) -> Option<ConceptPack> {
        let (roles, equipment, pack_coins) = match (self.season, self.portal_id) {
            (2, 2201) => ([122102, 122202], 350202, 5),
            (2, 2202) => ([140502, 140402], 350201, 5),
            (2, 2203) => ([150502, 150302], 350202, 5),
            (2, 2204) => ([100402, 131302], 350208, 5),
            (2, 2205) => ([111202, 150302], 350201, 6),
            (2, 2206) => ([122002, 111202], 350201, 4),
            (2, 2207) => ([121002, 130702], 350203, 6),
            (2, 2208) => ([140102, 122202], 350204, 5),
            (2, 2209) => ([140502, 131302], 350202, 5),
            (2, 2210) => ([131002, 122502], 350207, 5),
            (2, 2211) => ([120402, 141302], 350202, 6),
            (2, 2212) => ([130602, 150102], 350208, 5),
            (2, 2213) => ([122102, 120802], 350206, 3),
            (2, 2214) => ([150502, 151202], 350208, 4),
            _ => return None,
        };
        Some(ConceptPack {
            roles,
            equipment,
            pack_coins,
        })
    }
}

impl ConceptPack {
    /// prepare 已检查四个角色下标和位置。前两项按包内顺序核对，后两项由调用方揭晓。
    pub(super) fn check_lineup<const N: usize>(
        self,
        opening: &StandardOpening<N>,
    ) -> Result<(), EnvironmentError> {
        use EnvironmentError::*;
        for (expected, (character, _)) in self.roles.into_iter().zip(opening.lineup) {
            let actual = opening.catalog.s2_role(character).ok_or(MissingS2Roles)?;
            if actual != expected {
                return Err(WrongConceptRole { expected, actual });
            }
        }
        for &(character, _) in &opening.lineup[2..] {
            if opening.catalog.get(character).base_cost != 1 {
                return Err(InvalidConceptDraw(character));
            }
        }
        Ok(())
    }
}
