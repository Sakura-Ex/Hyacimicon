use crate::route::WrongRouteStage;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentQuality {
    Silver,
    Gold,
    Prismatic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QualityRule {
    Always(InvestmentQuality),
    PrismaticAt(&'static str),
    Mixed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvestmentRequirements {
    pub qualities: [InvestmentQuality; 3],
    /// 135 提供的额外次数。如何在各格间分配由策略服务按已确认的规则处理。
    pub extra_refreshes: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InvestmentChoiceError {
    WrongStage(WrongRouteStage),
    InvalidChoice,
    WrongQuality {
        index: usize,
        expected: InvestmentQuality,
        actual: InvestmentQuality,
    },
}

impl QualityRule {
    pub(crate) fn for_node(self, node: &str) -> Option<InvestmentRequirements> {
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
