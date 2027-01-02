//! 存档只保留局内编号。还原时到当前局面查找实例，拒绝已失效或越界的引用。
use super::{Decision, State};
use crate::{
    items::{CrystalDrop, CrystalReward, ReforgeTarget},
    route::{NodeResult, session::BattleReport},
    simulation::{AhaAction, GearAction, LineupAction, Operation as Op, ShopAction},
    spotlight::SpotlightMode,
};
use serde::{Deserialize, Serialize};

/// 轨迹中的角色实例序号。还原操作时在当前分支重新查找实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitNumber(pub usize);

/// 轨迹中的独立道具实例编号，重放前须与当前库存匹配。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemNumber(pub u32);

/// 轨迹中的阿哈装备实例编号，使用专属部品栏和栏位绑定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhaNumber(pub u32);

/// 轨迹中的晶矿实例编号，只有仍待开启的矿可以重新绑定。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CrystalNumber(pub u32);

/// 需要指定原光环时，记录该次选择在光环历史中的下标。
pub type RecordedSpotlight = SpotlightMode<usize>;

impl<H> SpotlightMode<H> {
    fn map_handle<T>(self, convert: impl FnOnce(H) -> Option<T>) -> Option<SpotlightMode<T>> {
        use SpotlightMode::*;
        Some(match self {
            Boss => Boss,
            Moon => Moon,
            Recast => Recast,
            Reselect(id) => Reselect(convert(id)?),
            Promotion(id) => Promotion(convert(id)?),
            Defeat(id) => Defeat(convert(id)?),
        })
    }
}

/// 花园操作记录的目标。按池内种类和本次星级重新定位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedChimera {
    /// 当前花园定义池中的零基下标。
    pub index: usize,
    /// 选择目标时的星级。
    pub stars: u8,
}

/// 战斗传入的整包矿，包含子矿。角色按图鉴编号保存。
pub type RecordedDrop = CrystalDrop<u32>;

/// 存档中的单项奖励。角色以游戏定义编号保存，子矿保留全部内容。
pub type RecordedReward = CrystalReward<RecordedDrop, u32>;

impl<R: Copy> CrystalDrop<R> {
    // 捕获和绑定沿同一棵子矿树遍历。任一角色找不到对应编号时拒绝整包掉落。
    fn map_roles<T>(&self, role: &impl Fn(R) -> Option<T>) -> Option<CrystalDrop<T>> {
        use CrystalReward::*;
        let contents = self
            .contents
            .iter()
            .map(|reward| {
                Some(match *reward {
                    Crystal(ref child) => Crystal(child.map_roles(role)?),
                    Coins(n) => Coins(n),
                    ShopRefreshes(n) => ShopRefreshes(n),
                    SpotlightCredits { changes, refreshes } => {
                        SpotlightCredits { changes, refreshes }
                    }
                    Character(id) => Character(role(id)?),
                    Equipment(id) => Equipment(id),
                    Item(item) => Item(item),
                    Box(kind) => Box(kind),
                })
            })
            .collect::<Option<_>>()?;
        Some(CrystalDrop {
            quality: self.quality,
            contents,
        })
    }
}

/// 诊断指令。Opening 为首屏，Finish 绑定当前战斗，进度按浮点原始位保存。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum OperationKind {
    /// 生成环境首屏的第零步，回放初始化时核验。
    Opening,
    /// 确认环境前设置大难度和小难度进度。
    SetDifficulty {
        /// 大难度数字，A0 至 A8 分别写作 0 至 8。
        level: u8,
        /// 大难度内从 1 起算的小难度进度。
        progress: u32,
    },
    /// 重算当前决策所需的抽取，包括菜单或待生成的晶矿。
    Reveal,
    /// 按当前决策整组刷新候选。
    Refresh,
    /// 按记录的零基位置刷新一格投资或光环。
    RefreshSlot(usize),
    /// 按展示时的零基下标确认选项。
    Choose(usize),
    /// 打开指定模式的光环选择。涉及旧光环时用历史下标重绑。
    OpenSpotlight(RecordedSpotlight),
    /// 将指定光环候选授予重新定位的上阵实例。
    ChooseSpotlight {
        /// 当前两格光环中的零基位置。
        index: usize,
        /// 接受光环的角色存档序号。
        unit: UnitNumber,
    },
    /// 取消本轮重选，保留原光环。
    CancelSpotlightReselection,
    /// 暂存候选，进入允许换位或开矿的受限备战。
    ReturnToPreparation,
    /// 恢复已暂存的候选和刷新进度。
    ReturnToSelection,
    /// 按存档编号重新定位并开启晶矿。
    OpenCrystal(CrystalNumber),
    /// 为当前在住的奇美拉使用独立道具。
    UseGardenItem {
        /// 本次消耗的道具存档编号。
        item: ItemNumber,
        /// 使用前的居民种类与星级。
        target: RecordedChimera,
    },
    /// 累计推进的本次备战毫秒数。
    Wait(u32),
    /// 由战斗流重建开战种子并签发本次尝试。
    Start,
    /// 用免战牌跳过当前普通战斗。
    SkipBattle,
    /// 沿用种子重开，回放会话自行签发新编号。
    Restart,
    /// 暂离战斗，使上一次尝试失效。
    Pause,
    /// 按当前站位和新种子重新进入战斗。
    Reenter,
    /// 确认茶歇默认项或先揭晓伙伴变身。
    TeaBreak,
    /// 整组刷新当前可见宝库。
    RefreshTreasury,
    /// 领取当前宝库全部已展示的奖励。
    ClaimTreasury,
    /// 确认茶歇菜单中的指定选项。
    TeaOption(crate::companion::TeaOption),
    /// 将记录的胜负、进度、战报和掉落绑定到回放中的当前尝试。
    Finish {
        /// 实际提交的原始战斗结果。
        result: NodeResult,
        /// 进度百分数的 `f64::to_bits` 原始位，回放时按位还原。
        progress_bits: u64,
        /// 本次提交的累计计数和战斗统计。
        report: BattleReport,
        /// 按原顺序保存的晶矿奖励，含嵌套子矿及角色定义编号。
        drops: Vec<RecordedDrop>,
    },
    // 子指令沿用版本 33 的操作名，存档中省略分组层。
    /// 记录直接按货位、商品编号或开关状态重放的商店指令。
    #[serde(untagged)]
    Shop(ShopAction),
    /// 阵容指令。角色按实例序号、羁绊按局内目录下标重绑。
    #[serde(untagged)]
    Lineup(LineupAction<UnitNumber, usize>),
    /// 普通装备和道具指令。保留装备编号，重绑角色和道具实例。
    #[serde(untagged)]
    Gear(GearAction<UnitNumber, ItemNumber>),
    /// 阿哈装备指令。按专属装备、消耗品和普通角色各自的编号重绑。
    #[serde(untagged)]
    Aha(AhaAction<AhaNumber, ItemNumber, UnitNumber>),
}
impl OperationKind {
    pub(in crate::simulation) fn capture(op: &Op, state: &State) -> Option<Self> {
        let run = state.game().map(|game| game.run());
        let unit = |id: crate::UnitId| Some(UnitNumber(id.number()));
        let item = |id: crate::items::ConsumableId| Some(ItemNumber(id.number()));
        Some(match op {
            Op::SetDifficulty(stage) => Self::SetDifficulty {
                level: stage.difficulty().level(),
                progress: stage.progress(),
            },
            Op::Reveal => Self::Reveal,
            Op::Refresh => Self::Refresh,
            Op::RefreshSlot(id) => Self::RefreshSlot(*id),
            Op::Choose(id) => Self::Choose(*id),
            Op::OpenSpotlight(mode) => {
                let history = run?.spotlights.history();
                Self::OpenSpotlight(
                    mode.map_handle(|handle| history.iter().position(|r| r.handle == handle))?,
                )
            }
            Op::ChooseSpotlight { index, unit } => Self::ChooseSpotlight {
                index: *index,
                unit: UnitNumber(unit.number()),
            },
            Op::CancelSpotlightReselection => Self::CancelSpotlightReselection,
            Op::ReturnToPreparation => Self::ReturnToPreparation,
            Op::ReturnToSelection => Self::ReturnToSelection,
            Op::OpenCrystal(id) => Self::OpenCrystal(CrystalNumber(id.number())),
            Op::Shop(a) => Self::Shop(*a),
            Op::Lineup(a) => Self::Lineup(a.map_ids(unit, |id| Some(id.index()))?),
            Op::Gear(a) => Self::Gear(a.map_ids(unit, item)?),
            Op::Aha(a) => Self::Aha(a.map_ids(|id| Some(AhaNumber(id.number())), item, unit)?),
            Op::UseGardenItem { item, target } => Self::UseGardenItem {
                item: ItemNumber(item.number()),
                target: RecordedChimera {
                    index: target.id.index(),
                    stars: target.stars,
                },
            },

            Op::Wait(ms) => Self::Wait(*ms),
            Op::Start => Self::Start,
            Op::SkipBattle => Self::SkipBattle,
            Op::Restart => Self::Restart,
            Op::Pause => Self::Pause,
            Op::Reenter => Self::Reenter,
            Op::TeaBreak => Self::TeaBreak,
            Op::RefreshTreasury => Self::RefreshTreasury,
            Op::ClaimTreasury => Self::ClaimTreasury,
            Op::TeaOption(option) => Self::TeaOption(*option),
            Op::Finish {
                result,
                progress,
                report,
                drops,
                ..
            } => Self::Finish {
                result: *result,
                progress_bits: progress.to_bits(),
                report: *report,
                drops: drops
                    .iter()
                    .map(|drop| drop.map_roles(&|role| run?.catalog().s2_role(role)))
                    .collect::<Option<_>>()?,
            },
        })
    }

    pub(super) fn bind(&self, state: &State) -> Option<Op> {
        let run = state.game().map(|game| game.run());
        let find_unit = |n: UnitNumber| run?.units.live_id(n.0);
        let find_item = |n: ItemNumber| {
            run?.items
                .consumables()
                .iter()
                .find(|item| item.id.number() == n.0)
                .map(|item| item.id)
        };
        let find_aha = |n: AhaNumber| {
            run?.items
                .aha_bag()
                .iter()
                .chain(run?.traits.aha_slots().iter().flatten())
                .find(|e| e.instance_id.number() == n.0)
                .map(|e| e.instance_id)
        };
        Some(match self {
            Self::Opening => return None,
            Self::SetDifficulty { level, progress } => {
                Op::SetDifficulty(crate::Difficulty::try_from(*level).ok()?.stage(*progress)?)
            }
            Self::Reveal => Op::Reveal,
            Self::Refresh => Op::Refresh,
            Self::RefreshSlot(id) => Op::RefreshSlot(*id),
            Self::Choose(id) => Op::Choose(*id),
            Self::OpenSpotlight(mode) => {
                let history = run?.spotlights.history();
                Op::OpenSpotlight(mode.map_handle(|i| Some(history.get(i)?.handle))?)
            }
            Self::ChooseSpotlight { index, unit } => Op::ChooseSpotlight {
                index: *index,
                unit: find_unit(*unit)?,
            },
            Self::CancelSpotlightReselection => Op::CancelSpotlightReselection,
            Self::ReturnToPreparation => Op::ReturnToPreparation,
            Self::ReturnToSelection => Op::ReturnToSelection,
            Self::OpenCrystal(id) => Op::OpenCrystal(
                run?.crystals
                    .pending()
                    .find(|(current, _)| current.number() == id.0)?
                    .0,
            ),
            Self::Shop(a) => Op::Shop(*a),
            Self::Lineup(a) => Op::Lineup(a.map_ids(find_unit, |i| {
                (i < run?.catalog().trait_count()).then(|| crate::traits::TraitId::from_index(i))
            })?),
            Self::Gear(a) => Op::Gear(a.map_ids(find_unit, find_item)?),
            Self::Aha(a) => Op::Aha(a.map_ids(find_aha, find_item, find_unit)?),
            Self::UseGardenItem { item, target } => Op::UseGardenItem {
                item: find_item(*item)?,
                target: *run?
                    .traits
                    .garden()?
                    .residents()
                    .iter()
                    .find(|c| c.id.index() == target.index && c.stars == target.stars)?,
            },

            Self::Wait(ms) => Op::Wait(*ms),
            Self::Start => Op::Start,
            Self::SkipBattle => Op::SkipBattle,
            Self::Restart => Op::Restart,
            Self::Pause => Op::Pause,
            Self::Reenter => Op::Reenter,
            Self::TeaBreak => Op::TeaBreak,
            Self::RefreshTreasury => Op::RefreshTreasury,
            Self::ClaimTreasury => Op::ClaimTreasury,
            Self::TeaOption(option) => Op::TeaOption(*option),
            Self::Finish {
                result,
                progress_bits,
                report,
                drops,
            } => {
                let State::Playing(game) = state else {
                    return None;
                };
                let Decision::Battle(attempt) = game.decision().1 else {
                    return None;
                };
                Op::Finish {
                    attempt,
                    result: *result,
                    progress: f64::from_bits(*progress_bits),
                    report: *report,
                    drops: drops
                        .iter()
                        .map(|drop| drop.map_roles(&|role| run?.catalog().s2_character(role)))
                        .collect::<Option<_>>()?,
                }
            }
        })
    }
}

// 记录与还原共用同一份字段对应关系。存档的编号只有在本局找到对应实例后才能交给操作层。
impl<U, T> LineupAction<U, T> {
    fn map_ids<X, Y>(
        self,
        unit: impl Fn(U) -> Option<X>,
        rule: impl Fn(T) -> Option<Y>,
    ) -> Option<LineupAction<X, Y>> {
        use LineupAction::*;
        Some(match self {
            Swap(a, b) => Swap(a, b),
            Sell(id) => Sell(unit(id)?),
            SacrificeToPhainon { owner, source } => SacrificeToPhainon {
                owner: unit(owner)?,
                source: unit(source)?,
            },
            ChooseDancePartners { first, second } => ChooseDancePartners {
                first: unit(first)?,
                second: unit(second)?,
            },
            ChooseRanger { target } => ChooseRanger {
                target: unit(target)?,
            },
            ChooseMentor { student, mentor } => ChooseMentor {
                student: unit(student)?,
                mentor: unit(mentor)?,
            },
            ChooseImbibitorTrait(id) => ChooseImbibitorTrait(rule(id)?),
        })
    }
}

impl<U, I> GearAction<U, I> {
    fn map_ids<X, Y>(
        self,
        unit: impl Fn(U) -> Option<X>,
        item: impl Fn(I) -> Option<Y>,
    ) -> Option<GearAction<X, Y>> {
        use GearAction::*;
        Some(match self {
            SellEquipment(i) => SellEquipment(i),
            CombineInBag(a, b) => CombineInBag(a, b),
            Equip { instance, unit: id } => Equip {
                instance,
                unit: unit(id)?,
            },
            UseWrench(id) => UseWrench(unit(id)?),
            UseLuckyToken(id) => UseLuckyToken(unit(id)?),
            UseProjector { kind, target } => UseProjector {
                kind,
                target: unit(target)?,
            },
            UsePrivilege { card, instance } => UsePrivilege {
                card: item(card)?,
                instance,
            },
            UseFurnace(target) => UseFurnace(match target {
                ReforgeTarget::BagEquipment(i) => ReforgeTarget::BagEquipment(i),
                ReforgeTarget::Character(id) => ReforgeTarget::Character(unit(id)?),
            }),
            ViewBox(pos) => ViewBox(pos),
            ChooseBox(pos, i) => ChooseBox(pos, i),
        })
    }
}

impl<A, I, U> AhaAction<A, I, U> {
    fn map_ids<X, Y, Z>(
        self,
        aha: impl Fn(A) -> Option<X>,
        item: impl Fn(I) -> Option<Y>,
        unit: impl Fn(U) -> Option<Z>,
    ) -> Option<AhaAction<X, Y, Z>> {
        use AhaAction::*;
        Some(match self {
            Equip(id) => Equip(aha(id)?),
            EquipOnCharacter { instance, unit: id } => EquipOnCharacter {
                instance: aha(instance)?,
                unit: unit(id)?,
            },
            UseWrench(id) => UseWrench(item(id)?),
            UsePrivilege { card, target } => UsePrivilege {
                card: item(card)?,
                target: aha(target)?,
            },
            ViewFurnace { furnace, target } => ViewFurnace {
                furnace: item(furnace)?,
                target: aha(target)?,
            },
            UseFurnace {
                furnace,
                target,
                choice,
            } => UseFurnace {
                furnace: item(furnace)?,
                target: aha(target)?,
                choice,
            },
        })
    }
}
