use super::{EnvironmentError, EnvironmentId, ReplayError, RequiredInput, StandardOpening};

/// 固定模拟采用 AddToStandard，保留两种旧记录的余额口径。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConceptBalance {
    /// 回放沿用普通开局金币的记录。
    Standard,
    /// 回放以礼包金币作为全部开局余额的记录。
    FromPack,
    /// 角色替换普通开局，礼包金币另加。
    AddToStandard,
}

/// 4.8 S2 概念股的两名指定角色、简易装备和候选余额。角色使用赛季定义编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConceptPack {
    /// 礼包指定的两名角色的 S2 角色编号，按开局校验顺序排列。
    pub roles: [u32; 2],
    /// 礼包内一件简易装备的定义编号。
    pub equipment: u32,
    /// 礼包金币数。初始余额按 [`ConceptBalance`] 计算。
    pub pack_coins: u32,
}

impl EnvironmentId {
    fn concept(self) -> Option<(ConceptPack, u32)> {
        if self.season != 2 {
            return None;
        }
        crate::generated_run_catalog::concept_pack(self.portal_id)
    }

    // 商店使用该羁绊的全部固有成员，包含两名指定角色以外的成员。
    pub(super) fn concept_members(self) -> Option<&'static [u32]> {
        let (_, emblem) = self.concept()?;
        Some(crate::generated_run_catalog::star_emblem(emblem)?.members)
    }

    /// 查询 S2 图鉴中概念股的指定角色、装备和可选开局余额。
    pub fn concept_pack(self) -> Option<ConceptPack> {
        self.concept().map(|(pack, _)| pack)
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
            let actual = opening
                .catalog
                .s2_role(character)
                .ok_or(Missing(RequiredInput::S2Roles))?;
            if actual != expected {
                return Err(Replay(ReplayError::WrongConceptRole { expected, actual }));
            }
        }
        for &(character, _) in &opening.lineup[2..] {
            if opening.catalog.get(character).base_cost != 1 {
                return Err(Replay(ReplayError::ConceptDraw(character)));
            }
        }
        Ok(())
    }
}
