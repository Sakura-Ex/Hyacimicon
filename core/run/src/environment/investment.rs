use crate::route::WrongRouteStage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentQuality {
    Silver,
    Gold,
    Prismatic,
}

impl InvestmentQuality {
    pub(crate) fn promoted(self) -> Self {
        match self {
            Self::Silver => Self::Gold,
            Self::Gold | Self::Prismatic => Self::Prismatic,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QualityRule {
    Always(InvestmentQuality),
    PrismaticAt(crate::route::NodeId),
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvestmentRequirements {
    pub qualities: [InvestmentQuality; 3],
    /// 环境 135 每格的额外次数。追加投资另查路线的逐格额度。
    pub extra_refreshes: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentChoiceError {
    WrongPlane(crate::route::InvestmentId),
    AlreadyOwned(crate::route::InvestmentId),
    Duplicate(crate::route::InvestmentId),
    NoRecruit(u8),
    NoTalentPack,
    /// 本局角色目录缺少套组要求的 S2 角色。
    MissingRole(u32),
    /// 需要场上已有佩佩。
    MissingPeppy,
    MissingSpotlight,
    NoBasicEquipment,
    NoEquipment(crate::items::EquipmentKind),
    WrongStage(WrongRouteStage),
    InvalidChoice,
    WrongQuality {
        index: usize,
        expected: InvestmentQuality,
        actual: InvestmentQuality,
    },
}

impl QualityRule {
    pub(crate) fn for_node(self, node: crate::route::NodeId) -> Option<InvestmentRequirements> {
        use InvestmentQuality::{Gold, Prismatic, Silver};
        let (qualities, extra_refreshes) = match self {
            Self::Always(quality) => ([quality; 3], 0),
            Self::PrismaticAt(id) if node == id => ([Prismatic; 3], 0),
            Self::PrismaticAt(_) => return None,
            Self::Mixed => ([Silver, Gold, Prismatic], 2),
        };
        Some(InvestmentRequirements {
            qualities,
            extra_refreshes,
        })
    }
}
