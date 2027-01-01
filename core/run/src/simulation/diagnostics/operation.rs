//! 存档只保留局内编号。还原时到当前局面查找实例，拒绝已失效或越界的引用。
use super::{Decision, State};
use crate::{
    Position, RunState,
    items::{CrystalDrop, CrystalQuality, CrystalReward, ReforgeTarget},
    route::{NodeResult, session::BattleReport},
    simulation::Operation as Op,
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
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordedSpotlight {
    Boss,
    Moon,
    Recast,
    Reselect(usize),
    Promotion(usize),
    Defeat(usize),
}
impl RecordedSpotlight {
    pub(super) fn capture(mode: SpotlightMode, run: &RunState) -> Option<Self> {
        let index = |handle| {
            run.spotlights
                .history()
                .iter()
                .position(|r| r.handle == handle)
        };
        Some(match mode {
            SpotlightMode::Boss => Self::Boss,
            SpotlightMode::Moon => Self::Moon,
            SpotlightMode::Recast => Self::Recast,
            SpotlightMode::Reselect(h) => Self::Reselect(index(h)?),
            SpotlightMode::Promotion(h) => Self::Promotion(index(h)?),
            SpotlightMode::Defeat(h) => Self::Defeat(index(h)?),
        })
    }

    fn bind(self, run: &RunState) -> Option<SpotlightMode> {
        let history = run.spotlights.history();
        Some(match self {
            Self::Boss => SpotlightMode::Boss,
            Self::Moon => SpotlightMode::Moon,
            Self::Recast => SpotlightMode::Recast,
            Self::Reselect(i) => SpotlightMode::Reselect(history.get(i)?.handle),
            Self::Promotion(i) => SpotlightMode::Promotion(history.get(i)?.handle),
            Self::Defeat(i) => SpotlightMode::Defeat(history.get(i)?.handle),
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedChimera {
    pub index: usize,
    pub stars: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordedReforge {
    BagEquipment(u32),
    Character(UnitNumber),
}

/// 战斗传入的整包矿，包含子矿。角色按图鉴编号保存。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordedDrop {
    pub quality: CrystalQuality,
    pub contents: Vec<RecordedReward>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum RecordedReward {
    Crystal(RecordedDrop),
    Coins(u32),
    ShopRefreshes(u32),
    SpotlightCredits { changes: u8, refreshes: u8 },
    Character(u32),
    Equipment(u32),
    Item(crate::items::Consumable),
    Box(crate::items::EquipmentBoxKind),
}

impl RecordedDrop {
    fn capture(drop: &CrystalDrop, run: &RunState) -> Option<Self> {
        use RecordedReward as R;
        Some(Self {
            quality: drop.quality,
            contents: drop
                .contents
                .iter()
                .map(|r| {
                    Some(match r {
                        CrystalReward::Crystal(child) => R::Crystal(Self::capture(child, run)?),
                        CrystalReward::Coins(n) => R::Coins(*n),
                        CrystalReward::ShopRefreshes(n) => R::ShopRefreshes(*n),
                        CrystalReward::SpotlightCredits { changes, refreshes } => {
                            R::SpotlightCredits {
                                changes: *changes,
                                refreshes: *refreshes,
                            }
                        }
                        CrystalReward::Character(id) => R::Character(run.catalog().s2_role(*id)?),
                        CrystalReward::Equipment(id) => R::Equipment(*id),
                        CrystalReward::Item(item) => R::Item(*item),
                        CrystalReward::Box(kind) => R::Box(*kind),
                    })
                })
                .collect::<Option<_>>()?,
        })
    }

    fn bind(&self, run: &RunState) -> Option<CrystalDrop> {
        use RecordedReward as R;
        Some(CrystalDrop {
            quality: self.quality,
            contents: self
                .contents
                .iter()
                .map(|r| {
                    Some(match r {
                        R::Crystal(child) => CrystalReward::Crystal(child.bind(run)?),
                        R::Coins(n) => CrystalReward::Coins(*n),
                        R::ShopRefreshes(n) => CrystalReward::ShopRefreshes(*n),
                        R::SpotlightCredits { changes, refreshes } => {
                            CrystalReward::SpotlightCredits {
                                changes: *changes,
                                refreshes: *refreshes,
                            }
                        }
                        R::Character(role) => {
                            CrystalReward::Character(run.catalog().s2_character(*role)?)
                        }
                        R::Equipment(id) => CrystalReward::Equipment(*id),
                        R::Item(item) => CrystalReward::Item(*item),
                        R::Box(kind) => CrystalReward::Box(*kind),
                    })
                })
                .collect::<Option<_>>()?,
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
    Buy(usize),
    UseGardenItem {
        item: ItemNumber,
        target: RecordedChimera,
    },
    OpenTrailblaze,
    BuyTrailblaze(usize),
    BuyJade(crate::traits::JadeSku),
    RefreshJade,
    CloseTrailblaze,
    BuyAha,
    EquipAha(AhaNumber),
    EquipAhaOnCharacter {
        instance: AhaNumber,
        unit: UnitNumber,
    },
    UseAhaWrench(ItemNumber),
    UseAhaPrivilege {
        card: ItemNumber,
        target: AhaNumber,
    },
    ViewAhaFurnace {
        furnace: ItemNumber,
        target: AhaNumber,
    },
    UseAhaFurnace {
        furnace: ItemNumber,
        target: AhaNumber,
        choice: usize,
    },
    BuyXp,
    RefreshShop,
    LockShop(bool),
    Sell(UnitNumber),
    SellEquipment(u32),
    UseProjector {
        kind: crate::items::ProjectorKind,
        target: UnitNumber,
    },
    UseWrench(UnitNumber),
    UseFurnace(RecordedReforge),
    UseLuckyToken(UnitNumber),
    CombineInBag(u32, u32),
    Swap(Position, Position),
    Equip {
        instance: u32,
        unit: UnitNumber,
    },
    ViewBox(Position),
    ChooseBox(Position, usize),
    UsePrivilege {
        card: ItemNumber,
        instance: u32,
    },
    SacrificeToPhainon {
        owner: UnitNumber,
        source: UnitNumber,
    },
    ChooseDancePartners {
        first: UnitNumber,
        second: UnitNumber,
    },
    ChooseRanger {
        target: UnitNumber,
    },
    ChooseImbibitorTrait(usize),
    ChooseMentor {
        student: UnitNumber,
        mentor: UnitNumber,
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
}
impl OperationKind {
    pub(in crate::simulation) fn capture(op: &Op, state: &State) -> Option<Self> {
        let run = state.game().map(|game| game.run());
        Some(match op {
            Op::SetDifficulty(stage) => Self::SetDifficulty {
                level: stage.difficulty().level(),
                progress: stage.progress(),
            },
            Op::Reveal => Self::Reveal,
            Op::Refresh => Self::Refresh,
            Op::RefreshSlot(id) => Self::RefreshSlot(*id),
            Op::Choose(id) => Self::Choose(*id),
            Op::OpenSpotlight(id) => Self::OpenSpotlight(RecordedSpotlight::capture(*id, run?)?),
            Op::ChooseSpotlight { index, unit } => Self::ChooseSpotlight {
                index: *index,
                unit: UnitNumber(unit.number()),
            },
            Op::CancelSpotlightReselection => Self::CancelSpotlightReselection,
            Op::ReturnToPreparation => Self::ReturnToPreparation,
            Op::ReturnToSelection => Self::ReturnToSelection,
            Op::OpenCrystal(id) => Self::OpenCrystal(CrystalNumber(id.number())),
            Op::Buy(id) => Self::Buy(*id),
            Op::UseGardenItem { item, target } => Self::UseGardenItem {
                item: ItemNumber(item.number()),
                target: RecordedChimera {
                    index: target.id.index(),
                    stars: target.stars,
                },
            },
            Op::OpenTrailblaze => Self::OpenTrailblaze,
            Op::BuyTrailblaze(id) => Self::BuyTrailblaze(*id),
            Op::BuyJade(sku) => Self::BuyJade(*sku),
            Op::RefreshJade => Self::RefreshJade,
            Op::CloseTrailblaze => Self::CloseTrailblaze,
            Op::BuyAha => Self::BuyAha,
            Op::EquipAha(id) => Self::EquipAha(AhaNumber(id.number())),
            Op::EquipAhaOnCharacter { instance, unit } => Self::EquipAhaOnCharacter {
                instance: AhaNumber(instance.number()),
                unit: UnitNumber(unit.number()),
            },
            Op::UseAhaWrench(id) => Self::UseAhaWrench(ItemNumber(id.number())),
            Op::UseAhaPrivilege { card, target } => Self::UseAhaPrivilege {
                card: ItemNumber(card.number()),
                target: AhaNumber(target.number()),
            },
            Op::ViewAhaFurnace { furnace, target } => Self::ViewAhaFurnace {
                furnace: ItemNumber(furnace.number()),
                target: AhaNumber(target.number()),
            },
            Op::UseAhaFurnace {
                furnace,
                target,
                choice,
            } => Self::UseAhaFurnace {
                furnace: ItemNumber(furnace.number()),
                target: AhaNumber(target.number()),
                choice: *choice,
            },
            Op::BuyXp => Self::BuyXp,
            Op::RefreshShop => Self::RefreshShop,
            Op::LockShop(locked) => Self::LockShop(*locked),
            Op::Sell(id) => Self::Sell(UnitNumber(id.number())),
            Op::SellEquipment(id) => Self::SellEquipment(*id),
            Op::UseProjector { kind, target } => Self::UseProjector {
                kind: *kind,
                target: UnitNumber(target.number()),
            },
            Op::UseWrench(id) => Self::UseWrench(UnitNumber(id.number())),
            Op::UseFurnace(id) => Self::UseFurnace(match id {
                ReforgeTarget::BagEquipment(id) => RecordedReforge::BagEquipment(*id),
                ReforgeTarget::Character(id) => RecordedReforge::Character(UnitNumber(id.number())),
            }),
            Op::UseLuckyToken(id) => Self::UseLuckyToken(UnitNumber(id.number())),
            Op::CombineInBag(id, other) => Self::CombineInBag(*id, *other),
            Op::Swap(a, b) => Self::Swap(*a, *b),
            Op::Equip { instance, unit } => Self::Equip {
                instance: *instance,
                unit: UnitNumber(unit.number()),
            },
            Op::ViewBox(pos) => Self::ViewBox(*pos),
            Op::ChooseBox(pos, slot) => Self::ChooseBox(*pos, *slot),
            Op::UsePrivilege { card, instance } => Self::UsePrivilege {
                card: ItemNumber(card.number()),
                instance: *instance,
            },
            Op::SacrificeToPhainon { owner, source } => Self::SacrificeToPhainon {
                owner: UnitNumber(owner.number()),
                source: UnitNumber(source.number()),
            },
            Op::ChooseDancePartners { first, second } => Self::ChooseDancePartners {
                first: UnitNumber(first.number()),
                second: UnitNumber(second.number()),
            },
            Op::ChooseRanger { target } => Self::ChooseRanger {
                target: UnitNumber(target.number()),
            },
            Op::ChooseImbibitorTrait(id) => Self::ChooseImbibitorTrait(id.index()),
            Op::ChooseMentor { student, mentor } => Self::ChooseMentor {
                student: UnitNumber(student.number()),
                mentor: UnitNumber(mentor.number()),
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
                    .map(|drop| RecordedDrop::capture(drop, run?))
                    .collect::<Option<_>>()?,
            },
        })
    }

    pub(super) fn bind(&self, state: &State) -> Option<Op> {
        let run = state.game().map(|game| game.run());
        let find_unit = |n: UnitNumber| {
            run?.units()
                .find(|(id, _)| id.number() == n.0)
                .map(|(id, _)| id)
        };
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
            Self::OpenSpotlight(id) => Op::OpenSpotlight(id.bind(run?)?),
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
            Self::Buy(id) => Op::Buy(*id),
            Self::UseGardenItem { item, target } => Op::UseGardenItem {
                item: find_item(*item)?,
                target: *run?
                    .traits
                    .garden()?
                    .residents()
                    .iter()
                    .find(|c| c.id.index() == target.index && c.stars == target.stars)?,
            },
            Self::OpenTrailblaze => Op::OpenTrailblaze,
            Self::BuyTrailblaze(id) => Op::BuyTrailblaze(*id),
            Self::BuyJade(sku) => Op::BuyJade(*sku),
            Self::RefreshJade => Op::RefreshJade,
            Self::CloseTrailblaze => Op::CloseTrailblaze,
            Self::BuyAha => Op::BuyAha,
            Self::EquipAha(id) => Op::EquipAha(find_aha(*id)?),
            Self::EquipAhaOnCharacter { instance, unit } => Op::EquipAhaOnCharacter {
                instance: find_aha(*instance)?,
                unit: find_unit(*unit)?,
            },
            Self::UseAhaWrench(id) => Op::UseAhaWrench(find_item(*id)?),
            Self::UseAhaPrivilege { card, target } => Op::UseAhaPrivilege {
                card: find_item(*card)?,
                target: find_aha(*target)?,
            },
            Self::ViewAhaFurnace { furnace, target } => Op::ViewAhaFurnace {
                furnace: find_item(*furnace)?,
                target: find_aha(*target)?,
            },
            Self::UseAhaFurnace {
                furnace,
                target,
                choice,
            } => Op::UseAhaFurnace {
                furnace: find_item(*furnace)?,
                target: find_aha(*target)?,
                choice: *choice,
            },
            Self::BuyXp => Op::BuyXp,
            Self::RefreshShop => Op::RefreshShop,
            Self::LockShop(locked) => Op::LockShop(*locked),
            Self::Sell(id) => Op::Sell(find_unit(*id)?),
            Self::SellEquipment(id) => Op::SellEquipment(*id),
            Self::UseProjector { kind, target } => Op::UseProjector {
                kind: *kind,
                target: find_unit(*target)?,
            },
            Self::UseWrench(id) => Op::UseWrench(find_unit(*id)?),
            Self::UseFurnace(id) => Op::UseFurnace(match id {
                RecordedReforge::BagEquipment(id) => ReforgeTarget::BagEquipment(*id),
                RecordedReforge::Character(id) => ReforgeTarget::Character(find_unit(*id)?),
            }),
            Self::UseLuckyToken(id) => Op::UseLuckyToken(find_unit(*id)?),
            Self::CombineInBag(id, other) => Op::CombineInBag(*id, *other),
            Self::Swap(a, b) => Op::Swap(*a, *b),
            Self::Equip { instance, unit } => Op::Equip {
                instance: *instance,
                unit: find_unit(*unit)?,
            },
            Self::ViewBox(pos) => Op::ViewBox(*pos),
            Self::ChooseBox(pos, slot) => Op::ChooseBox(*pos, *slot),
            Self::UsePrivilege { card, instance } => Op::UsePrivilege {
                card: find_item(*card)?,
                instance: *instance,
            },
            Self::SacrificeToPhainon { owner, source } => Op::SacrificeToPhainon {
                owner: find_unit(*owner)?,
                source: find_unit(*source)?,
            },
            Self::ChooseDancePartners { first, second } => Op::ChooseDancePartners {
                first: find_unit(*first)?,
                second: find_unit(*second)?,
            },
            Self::ChooseRanger { target } => Op::ChooseRanger {
                target: find_unit(*target)?,
            },
            Self::ChooseImbibitorTrait(i) => Op::ChooseImbibitorTrait(
                (*i < run?.catalog().trait_count())
                    .then(|| crate::traits::TraitId::from_index(*i))?,
            ),
            Self::ChooseMentor { student, mentor } => Op::ChooseMentor {
                student: find_unit(*student)?,
                mentor: find_unit(*mentor)?,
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
                        .map(|drop| drop.bind(run?))
                        .collect::<Option<_>>()?,
                }
            }
        })
    }
}
