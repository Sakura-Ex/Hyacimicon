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
    /// 本组实际展示的角色与星级，或伙伴替换后的武装箱。
    pub primary: SupplyReward,
    /// 随主奖励一同发放的装备定义编号，按原顺序排列。
    pub equipment: Box<[u32]>,
}

/// 当前菜单。选项下标与 [操作](crate::simulation::Operation) 的参数一致。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Menu {
    /// 开局环境三选一，此时仍可切换难度。
    Environments {
        /// 从左至右展示的三个赛季环境编号。
        options: [PortalId; 3],
        /// 当前账号是否还可整组刷新一次。
        refresh_available: bool,
    },
    /// 等待揭晓一次已触发的光环重选，携带原光环登记编号。
    NeedSpotlightReselection(EffectHandle),
    /// 已展示的遭遇二选一。选择后直接进入对应战斗。
    Encounters {
        /// 从低到高排列的两档难度。
        options: [u8; 2],
        /// 本局已解锁的遭遇组合范围。
        pool: EncounterPool,
        /// 当前两档难度能否整组重抽。
        refresh_available: bool,
    },
    /// 当前光环二选一。确认时还要指定本次上阵的目标实例。
    Spotlights {
        /// 本次选择的来源与重选对象。
        mode: SpotlightMode,
        /// 两格已经揭晓的光环定义及参数。
        options: [SpotlightOption; 2],
        /// 本轮累计刷新次数，含免费刷新。
        used: u32,
        /// 下一次单格刷新的应付金币。
        price: u32,
    },
    /// 暂存选择后的受限备战。返回时恢复原菜单。
    ChoicePreparation {
        /// 当前是否允许调整站位。
        can_move: bool,
        /// 当前是否允许开启待开晶矿。
        can_open_crystal: bool,
    },
    /// 花园招聘的三格可见选项和本轮刷新资格。
    Chimeras(Recruitment),
    /// 本次千星城宝库展示的四格奖励，按整组领取。
    ChamberTreasury(crate::traits::ChamberVault),
    /// 银狼 LV.999 的本次控制台改件选择。
    SilverWolf {
        /// 正在确认的星级，连升时逐轮处理。
        star: u8,
        /// 本轮可选的两个控制台改件编号。
        options: [crate::traits::ConsoleId; 2],
    },
    /// 从左到右保留每个选项和标价，金币不足的选项仍然可见。
    Svarog(Vec<(crate::board::EnhancementId, u32)>),
    /// 当前阿哈初始模板展示的四件简易装备定义。
    AhaTemplates([u32; 4]),
    /// 正常备战，可进行的具体操作由本次合法动作列表给出。
    Preparation,
    /// 等待生成本轮投资，候选尚未展示。
    NeedInvestments {
        /// 生成候选所用的位面，从 1 起算。
        plane: u8,
        /// 环境指定的逐格品质和额外刷新次数，普通轮次可为空。
        requirements: Option<InvestmentRequirements>,
    },
    /// 独家代言待确认的三选一。
    Endorsement {
        /// 三件进阶装备的定义编号。
        options: [u32; 3],
    },
    /// 已打开的好运令牌推荐装备选择，确认后扣除一枚。
    LuckyToken {
        /// 本次推荐依据的角色实例。
        unit: UnitId,
        /// 按展示顺序排列的四件装备定义。
        options: [u32; 4],
    },
    /// 已揭晓的投资候选和可用刷新次数。
    Investments {
        /// 三格各自的投资编号。
        options: [InvestmentId; 3],
        /// 每格可用的刷新次数，整组刷新时三格显示同一个剩余值。
        refreshes: [u8; 3],
    },
    /// 补给待揭晓，尚无可选的奖励组。
    NeedSupply {
        /// 本轮每组指定的装备件数，未限定时为 `None`。
        equipment_per_group: Option<usize>,
    },
    /// 本次已展示的全部补给组。
    Supply {
        /// 按屏幕顺序给出的实际奖励。
        options: Vec<Supply>,
        /// 是否还允许整批替换一次。
        refresh_available: bool,
    },
    /// 等待生成投资晶矿，当前公开已确定的品质。
    InvestmentCrystal(CrystalQuality),
    /// 等待按顺序生成战利品晶矿。
    Loot {
        /// 本批还需生成的晶矿枚数。
        remaining: u32,
    },
    /// 等待黄晶矿工的额外产出判定。
    Mining {
        /// 已开启的母矿品质。
        source: CrystalQuality,
    },
    /// 已经开战，携带本次尝试编号。战斗驱动按此编号另取完整输入。
    Battle(AttemptId),
    /// 战斗暂离，允许场内换位和重入。
    Paused,
    /// 本局已结束，使用 [`crate::simulation::Observation::outcome`] 区分通关与失败。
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
