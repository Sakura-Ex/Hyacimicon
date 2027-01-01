use crate::route::WrongRouteStage;

/// 单个投资候选的品质，按白银、黄金、棱彩顺序升档。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentQuality {
    /// 白银档，升档后为黄金。
    Silver,
    /// 黄金档，升档后为棱彩。
    Gold,
    /// 棱彩档，已达最高品质。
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

/// 当前轮次由环境指定的三格品质和刷新额度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvestmentRequirements {
    /// 从左至右三格各自要求的品质。
    pub qualities: [InvestmentQuality; 3],
    /// 环境 135 每格的额外次数。追加投资另查路线的逐格额度。
    pub extra_refreshes: u8,
}

/// 投资候选或发奖前提不符合本轮规则的原因。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentChoiceError {
    /// 该投资无法在当前位面出现。
    WrongPlane(crate::route::InvestmentId),
    /// 本局已经持有这项投资。
    AlreadyOwned(crate::route::InvestmentId),
    /// 候选中重复出现同一项投资。
    Duplicate(crate::route::InvestmentId),
    /// 角色目录缺少满足指定费用的招募对象。
    NoRecruit(u8),
    /// 没有满足条件的角色套组。
    NoTalentPack,
    /// 本局角色目录缺少套组要求的 S2 角色。
    MissingRole(u32),
    /// 需要场上已有佩佩。
    MissingPeppy,
    /// 当前缺少该投资要求的主角光环。
    MissingSpotlight,
    /// 没有可供该投资抽取的简易装备。
    NoBasicEquipment,
    /// 装备目录缺少指定类别的候选。
    NoEquipment(crate::items::EquipmentKind),
    /// 路线与当前局面不匹配，或此时无法选择投资。
    WrongStage(WrongRouteStage),
    /// 所选位置或候选不符合当前菜单的限制。
    InvalidChoice,
    /// 指定位置的投资品质与本次展示或刷新要求不符。
    WrongQuality {
        /// 出错的候选位置，从零起算。
        index: usize,
        /// 该位置经过本次升档后应有的品质。
        expected: InvestmentQuality,
        /// 提交的投资定义对应的品质。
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
