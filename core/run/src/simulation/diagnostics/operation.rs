//! 存档只保留局内编号。还原时到当前局面查找实例，拒绝已失效或越界的引用。
use super::{Decision, State};
use crate::{
    items::{CrystalDrop, CrystalReward, ReforgeTarget},
    route::{NodeResult, session::BattleReport},
    simulation::{AhaAction, GearAction, LineupAction, Operation as Op, ShopAction},
    spotlight::SpotlightMode,
};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnitNumber(pub usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ItemNumber(pub u32);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AhaNumber(pub u32);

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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedChimera {
    pub index: usize,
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
    Opening,
    SetDifficulty {
        level: u8,
        progress: u32,
    },
    Reveal,
    Refresh,
    RefreshSlot(usize),
    Choose(usize),
    OpenSpotlight(RecordedSpotlight),
    ChooseSpotlight {
        index: usize,
        unit: UnitNumber,
    },
    CancelSpotlightReselection,
    ReturnToPreparation,
    ReturnToSelection,
    OpenCrystal(CrystalNumber),
    UseGardenItem {
        item: ItemNumber,
        target: RecordedChimera,
    },
    Wait(u32),
    Start,
    SkipBattle,
    Restart,
    Pause,
    Reenter,
    TeaBreak,
    RefreshTreasury,
    ClaimTreasury,
    TeaOption(crate::companion::TeaOption),
    Finish {
        result: NodeResult,
        progress_bits: u64,
        report: BattleReport,
        drops: Vec<RecordedDrop>,
    },
    // 子指令沿用版本 33 的操作名，存档中省略分组层。
    #[serde(untagged)]
    Shop(ShopAction),
    #[serde(untagged)]
    Lineup(LineupAction<UnitNumber, usize>),
    #[serde(untagged)]
    Gear(GearAction<UnitNumber, ItemNumber>),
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
