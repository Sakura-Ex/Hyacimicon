//! 只保留当前步骤已经展示的候选和可见的刷新信息。
use super::super::{PortalId, View};
use crate::{
    UnitId,
    companion::SupplyReward,
    effect::EffectHandle,
    environment::InvestmentRequirements,
    items::CrystalQuality,
    route::{
        InvestmentId,
        session::{AttemptId, Decision, EncounterPool},
    },
    spotlight::{SpotlightMode, SpotlightOption},
    traits::Recruitment,
};

/// 按界面顺序排列。伙伴替换角色后这里只保留实际展示的奖励。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Supply {
    pub primary: SupplyReward,
    pub equipment: Box<[u32]>,
}

/// 当前菜单。选项下标与 [操作](crate::simulation::Operation) 的参数一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Menu {
    Environments {
        options: [PortalId; 3],
        refresh_available: bool,
    },
    NeedSpotlightReselection(EffectHandle),
    Encounters {
        options: [u8; 2],
        pool: EncounterPool,
        refresh_available: bool,
    },
    Spotlights {
        mode: SpotlightMode,
        options: [SpotlightOption; 2],
        used: u32,
        price: u32,
    },
    ChoicePreparation {
        can_move: bool,
        can_open_crystal: bool,
    },
    Chimeras(Recruitment),
    ChamberTreasury(crate::traits::ChamberVault),
    SilverWolf {
        star: u8,
        options: [crate::traits::ConsoleId; 2],
    },
    /// 从左到右保留每个选项和标价，金币不足的选项仍然可见。
    Svarog(Vec<(crate::board::EnhancementId, u32)>),
    AhaTemplates([u32; 4]),
    Preparation,
    NeedInvestments {
        plane: u8,
        requirements: Option<InvestmentRequirements>,
    },
    Endorsement {
        options: [u32; 3],
    },
    LuckyToken {
        unit: UnitId,
        options: [u32; 4],
    },
    Investments {
        options: [InvestmentId; 3],
        refreshes: [u8; 3],
    },
    NeedSupply {
        equipment_per_group: Option<usize>,
    },
    Supply {
        options: Vec<Supply>,
        refresh_available: bool,
    },
    InvestmentCrystal(CrystalQuality),
    Loot {
        remaining: u32,
    },
    Mining {
        source: CrystalQuality,
    },
    Battle(AttemptId),
    Paused,
    Finished,
}

impl From<View<'_>> for Menu {
    fn from(view: View<'_>) -> Self {
        let decision = match view {
            View::Environments {
                options,
                refresh_available,
            } => {
                return Self::Environments {
                    options,
                    refresh_available,
                };
            }
            View::Playing(decision) => decision,
        };
        match decision {
            Decision::NeedSpotlightReselection(id) => Self::NeedSpotlightReselection(id),
            Decision::Encounters {
                options,
                pool,
                refresh_available,
            } => Self::Encounters {
                options,
                pool,
                refresh_available,
            },
            Decision::Spotlights {
                mode,
                options,
                used,
                price,
            } => Self::Spotlights {
                mode,
                options,
                used,
                price,
            },
            Decision::ChoicePreparation {
                can_move,
                can_open_crystal,
            } => Self::ChoicePreparation {
                can_move,
                can_open_crystal,
            },
            Decision::SilverWolf { star, options } => Self::SilverWolf { star, options },
            Decision::Svarog(options) => Self::Svarog(
                options
                    .iter()
                    .map(|&id| {
                        (
                            id,
                            crate::generated_run_catalog::enhancement(id)
                                .expect("known upgrade")
                                .0,
                        )
                    })
                    .collect(),
            ),
            Decision::AhaTemplates(options) => Self::AhaTemplates(options),
            Decision::Chimeras(offer) => Self::Chimeras(offer),
            Decision::ChamberTreasury(v) => Self::ChamberTreasury(v),
            Decision::Preparation => Self::Preparation,
            Decision::NeedInvestments {
                plane,
                requirements,
                ..
            } => Self::NeedInvestments {
                plane,
                requirements,
            },
            Decision::Endorsement { options } => Self::Endorsement { options },
            Decision::LuckyToken { unit, options } => Self::LuckyToken { unit, options },
            Decision::Investments { options, refreshes } => Self::Investments {
                options,
                refreshes: [refreshes; 3],
            },
            Decision::InvestmentSlots { options, refreshes } => {
                Self::Investments { options, refreshes }
            }
            Decision::NeedSupply {
                equipment_per_group,
            } => Self::NeedSupply {
                equipment_per_group,
            },
            Decision::Supply(groups) | Decision::RefreshableSupply(groups) => Self::Supply {
                options: groups
                    .iter()
                    .map(|g| Supply {
                        primary: g.primary,
                        equipment: g.equipment.clone(),
                    })
                    .collect(),
                refresh_available: matches!(decision, Decision::RefreshableSupply(_)),
            },
            Decision::InvestmentCrystal(crystal) => Self::InvestmentCrystal(crystal.quality),
            Decision::Loot { remaining } => Self::Loot { remaining },
            Decision::Mining { source } => Self::Mining { source },
            Decision::Battle(id) => Self::Battle(id),
            Decision::Paused => Self::Paused,
            Decision::Finished => Self::Finished,
        }
    }
}
