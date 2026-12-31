//! S2 开局投资环境。调用方提供本局实际出现的三个候选与整组刷新结果。
//! 环境选择在路线开始前结束，和后续节点的投资策略待选分开。

use crate::{
    CharacterId, Consumable, CrystalQuality, CrystalReward, EquipmentBoxKind, EquipmentCatalog,
    EquipmentKind, OpeningError, RunState, StandardOpening, UnitId,
    choice::{ChoiceError, ChoiceState, RefreshRule, RefreshTarget},
    route::{EnvironmentRoute, RouteProgress},
};
use std::sync::Arc;

mod concept;
pub use concept::{ConceptBalance, ConceptPack};

mod contract;
pub use contract::ContractDraws;

mod countdown;
mod growth;
pub(crate) use growth::DPS;
pub use growth::{GrowthGain, GrowthProperty, GrowthReplay, GrowthStart};
mod investment;
pub(crate) use investment::QualityRule;
pub use investment::{InvestmentChoiceError, InvestmentQuality, InvestmentRequirements};

mod peppy;
pub use peppy::{Peppy, PeppyEmblem, PeppyReplay};

mod refresh;
pub use refresh::CountedRefreshes;

mod two_star;
pub use two_star::{TwoStarTrial, TwoStarTrials};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentId {
    pub season: u32,
    pub portal_id: u32,
}

impl EnvironmentId {
    // GridFightSeasonPortal 的关联范围。关联不代表指定玩法下一定可以抽到。
    fn check_season(self) -> Result<(), EnvironmentError> {
        match (self.season, self.portal_id) {
            (
                2,
                101..=124
                | 131..=138
                | 144..=147
                | 149..=152
                | 1015
                | 2101..=2105
                | 2107..=2119
                | 2201..=2214,
            ) => Ok(()),
            _ => Err(EnvironmentError::OutsideSeason(self)),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentOption {
    pub option_id: u8,
    pub environment: EnvironmentId,
    pub refresh_available: bool,
}

/// selection_id 由调用方为每次开局唯一分配。revision 只在本次待选中计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EnvironmentAction {
    pub selection_id: u64,
    pub revision: u8,
    pub option_id: u8,
}

#[derive(Debug)]
pub struct EnvironmentSelection {
    id: u64,
    revision: u8,
    menu: Option<ChoiceState<[EnvironmentOption; 3]>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EnvironmentError {
    OutsideSeason(EnvironmentId),
    Unsupported(EnvironmentId),
    AlreadyConfirmed,
    WrongSelection,
    StaleRevision,
    UnknownOption,
    RefreshSpent,
    /// 刷新候选重复了首屏环境或同屏另一项。
    DuplicateEnvironment(EnvironmentId),
    /// 候选结构与刷新规则冲突。
    InvalidMenu(ChoiceError),
    Opening(OpeningError),
    MissingRefreshPolicy,
    MissingRotationCosts,
    MissingTwoStarTrials,
    InvalidTwoStarTrial(TwoStarTrial),
    InvalidRotationCost {
        entry: usize,
        cost: u8,
    },
    MissingBlueOceanResult,
    RecursiveBlueOcean,
    MissingEnemyAffixes,
    MissingDisabledAffix,
    UnknownEnemyAffix(u32),
    DuplicateEnemyAffix(u32),
    AffixNotGenerated(u32),
    MissingCrystalQualities,
    MissingConceptBalance,
    MissingS2Roles,
    WrongConceptRole {
        expected: u32,
        actual: u32,
    },
    InvalidConceptDraw(CharacterId),
    MissingContractDraws,
    InvalidContractEmblem(u32),
    InvalidContractMember {
        plane: u8,
        character: CharacterId,
    },
    MissingPeppyReplay,
    InvalidPeppyEmblem(u32),
    InvalidPeppyTransfer(usize),
    MissingGift,
    InvalidGift,
    MissingGrowthReplay,
    InvalidGrowthRecruit(CharacterId),
    InvalidGrowthLength {
        expected: usize,
        actual: usize,
    },
    EmptyGrowthGain {
        entry: usize,
    },
    MissingHero,
    InvalidHero(CharacterId),
    MissingRecruit,
    InvalidRecruit(CharacterId),
    MissingBoxOffers(EquipmentBoxKind),
    MissingEquipment {
        definition: u32,
        expected: EquipmentKind,
    },
}

/// 150 的剩余次数在固定模拟中跨位面保留。回放可指定过期。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UnusedRefreshes {
    Carry,
    Expire,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TrotterTheme {
    /// 105「经济过热」的次元扑满。
    Normal,
    /// 119「经济严重过热」的超级次元扑满，文案提示掉落更多、逃离更快。
    Super,
}

/// 奖励战的主题与原节点模板参数。掉落由本次战斗的实际结果提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TrotterEncounter {
    pub theme: TrotterTheme,
    pub parameter: u32,
}

/// 146 已失效的词缀及其在原展示列表中的位置，slot 从 0 起算。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DisabledAffix {
    pub id: u32,
    pub slot: usize,
}

#[derive(Debug, Default)]
pub struct EnvironmentInputs {
    /// 仅供 113 回放或试算，传入已揭晓的目标 PortalID，不从已支持集合抽样。
    pub blue_ocean_result: Option<u32>,
    /// 114 按正式入场顺序给出本局 20 次选中的费用档，每项为 1 至 5。
    pub rotation_trial_costs: Option<[u8; 20]>,
    /// 121 按实际发牌号和货位给出二星机会。显式空表表示全部按一星发牌。
    pub two_star_trials: Option<TwoStarTrials>,
    /// 115、116 已揭晓的三枚星徽和按槽位预置的转移记录。
    pub peppy: Option<PeppyReplay>,
    pub unused_refreshes: Option<UnusedRefreshes>,
    pub equipment: Arc<EquipmentCatalog>,
    /// 103 在三个正式位面依次发放的晶矿品质。金币数不决定品质。
    pub crystal_qualities: Option<[CrystalQuality; 3]>,
    /// 2201–2214 回放开局礼包时须说明初始余额口径。
    pub concept_balance: Option<ConceptBalance>,
    /// 118 开局星徽与三次进入首领节点的角色奖励。
    pub contract: Option<ContractDraws>,
    /// 134 的预置礼物内容，归零时发放。
    pub gift_contents: Option<Box<[CrystalReward]>>,
    /// 136 和 137 已抽取的角色及逐次属性增量，仅供完整记录回放。
    pub growth_replay: Option<GrowthReplay>,
    /// 133 已抽出的五费角色。
    pub hero: Option<CharacterId>,
    /// 109 已经抽到的四费角色。编号由本局角色目录签发。
    pub recruit: Option<CharacterId>,
    /// 各环境共用的已生成敌人词缀 ID，按开局展示顺序传入。
    pub enemy_affixes: Option<Box<[u32]>>,
    /// 仅当 146 生效时读取，指定本局实际失效的词缀 ID。
    pub disabled_affix: Option<u32>,
}

/// 吸星魔王只在开局吞掉左边的词缀。后续禁用它时保留这次结果。
pub(crate) const ABSORBER: u32 = 4041;

pub(crate) fn absorbed_prefix(ids: &[u32]) -> usize {
    ids.iter().position(|&id| id == ABSORBER).unwrap_or(0)
}

// 4.8 GridFightAffixConfig.ID，兼容旧回放的 2004。RuleParamList 可能相同或为空。
pub(crate) fn check_enemy_affix(id: u32) -> Result<(), EnvironmentError> {
    match id {
        1001..=1009
        | 2002..=2006
        | 3001..=3008
        | 4001..=4003
        | 4005
        | 4006
        | 4008..=4013
        | 4015..=4020
        | 4024
        | 4026
        | 4029..=4037
        | 4039..=4041 => Ok(()),
        _ => Err(EnvironmentError::UnknownEnemyAffix(id)),
    }
}

impl EnvironmentInputs {
    fn checked_enemy_affixes(&self) -> Result<Option<Vec<u32>>, EnvironmentError> {
        let Some(ids) = &self.enemy_affixes else {
            return Ok(None);
        };
        for (i, &id) in ids.iter().enumerate() {
            check_enemy_affix(id)?;
            if ids[..i].contains(&id) {
                return Err(EnvironmentError::DuplicateEnemyAffix(id));
            }
        }
        Ok(Some(ids.to_vec()))
    }
}

impl EnvironmentSelection {
    /// 保持输入顺序，不根据名称、书册标志或已实现范围重抽。
    pub fn new(id: u64, season: u32, portals: [u32; 3]) -> Result<Self, EnvironmentError> {
        Self::with_full_refresh(id, season, portals, false)
    }
    /// 解锁全盘刷新后可整组刷新一次。
    pub fn with_full_refresh(
        id: u64,
        season: u32,
        portals: [u32; 3],
        unlocked: bool,
    ) -> Result<Self, EnvironmentError> {
        let environments = portals.map(|portal_id| EnvironmentId { season, portal_id });
        for environment in environments {
            environment.check_season()?;
        }
        let options = std::array::from_fn(|slot| EnvironmentOption {
            option_id: slot as u8,
            environment: environments[slot],
            refresh_available: unlocked,
        });
        let menu = ChoiceState::new(options, RefreshRule::group(u32::from(unlocked)))
            .map_err(EnvironmentError::InvalidMenu)?;
        Ok(Self {
            id,
            revision: 0,
            menu: Some(menu),
        })
    }

    pub fn options(&self) -> Option<&[EnvironmentOption; 3]> {
        self.menu.as_ref().map(ChoiceState::options)
    }

    pub fn revision(&self) -> u8 {
        self.revision
    }

    fn option(
        &mut self,
        action: EnvironmentAction,
    ) -> Result<(&mut ChoiceState<[EnvironmentOption; 3]>, usize), EnvironmentError> {
        let menu = self
            .menu
            .as_mut()
            .ok_or(EnvironmentError::AlreadyConfirmed)?;
        if action.selection_id != self.id {
            return Err(EnvironmentError::WrongSelection);
        }
        if action.revision != self.revision {
            return Err(EnvironmentError::StaleRevision);
        }
        let slot = menu
            .options()
            .iter()
            .position(|opt| opt.option_id == action.option_id)
            .ok_or(EnvironmentError::UnknownOption)?;
        Ok((menu, slot))
    }

    /// 用当前任一选项校验动作身份。三项校验全部通过后一起换号。
    pub fn refresh(
        &mut self,
        action: EnvironmentAction,
        replacement: [u32; 3],
    ) -> Result<(), EnvironmentError> {
        let (menu, _) = self.option(action)?;
        let target = RefreshTarget::All;
        menu.preview(target).map_err(|err| match err {
            ChoiceError::Spent => EnvironmentError::RefreshSpent,
            other => EnvironmentError::InvalidMenu(other),
        })?;
        let mut next = *menu.options();
        for (option, portal) in next.iter_mut().zip(replacement) {
            option.environment.portal_id = portal;
            option.environment.check_season()?;
            option.option_id += 3;
            option.refresh_available = false;
        }
        for (index, option) in next.iter().enumerate() {
            if menu
                .options()
                .iter()
                .chain(&next[..index])
                .any(|other| other.environment == option.environment)
            {
                return Err(EnvironmentError::DuplicateEnvironment(option.environment));
            }
        }
        menu.refresh(target, next, None)
            .map_err(EnvironmentError::InvalidMenu)?;
        self.revision += 1;
        Ok(())
    }

    /// 成功后关闭选择，返回可交给 MatchSession::new 的 1-1 局面。
    pub fn choose<const N: usize>(
        &mut self,
        action: EnvironmentAction,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(RunState, RouteProgress), EnvironmentError> {
        self.choose_inner(action, opening, inputs, None, below)
    }
    pub(crate) fn choose_inner<const N: usize>(
        &mut self,
        action: EnvironmentAction,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        simulation: Option<(crate::DifficultyStage, crate::MoonRoute)>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(RunState, RouteProgress), EnvironmentError> {
        let (menu, slot) = self.option(action)?;
        let id = menu.options()[slot].environment;
        let mut active = ActiveEnvironment::resolve(id, opening, inputs, simulation.is_some())?;
        let expected = if matches!(active.effect, Effect::TalentReserve) {
            3
        } else {
            4
        };
        if N != expected {
            return Err(EnvironmentError::Opening(OpeningError::WrongLineupSize {
                expected,
                actual: N,
            }));
        }
        let mut run = opening
            .prepare()
            .map_err(EnvironmentError::Opening)?
            .with_equipment_catalog(Arc::clone(&inputs.equipment));
        if let Some((stage, moon)) = simulation {
            assert!(run.set_difficulty_stage(stage));
            // 经验路线从 1-1 起响应正式入场，在首刷前结算。其余路线仍在开局抽取后启用。
            if moon == crate::MoonRoute::Experience {
                run.enable_moon_game(moon);
            }
            let rank = stage.difficulty();
            // DivisionStage 20601：初始生命值独立于后续词缀扣血和累计损失。
            if rank.at_least(crate::Difficulty::A5) {
                run.health.current = run.health.maximum.min(80);
            }
            run.grant_consumable(if rank.at_least(crate::Difficulty::A6) {
                crate::Consumable::RemovalWrench
            } else {
                crate::Consumable::PrecisionWrench
            });
        }
        if matches!(active.effect, Effect::TalentReserve) {
            for (character, _) in opening.lineup {
                if opening.catalog.get(character).base_cost != 3 {
                    return Err(EnvironmentError::Opening(
                        OpeningError::InvalidReserveMember(character),
                    ));
                }
            }
        } else if let Effect::Concept(pack, balance) = active.effect {
            pack.check_lineup(opening)?;
            let members = active
                .id
                .concept_members()
                .ok_or(EnvironmentError::Unsupported(active.id))?;
            run.pool
                .as_mut()
                .expect("标准开局已建立牌库")
                .double_shop_weights(members);
            match balance {
                ConceptBalance::FromPack => run.set_coins(pack.pack_coins),
                ConceptBalance::Standard => {}
                ConceptBalance::AddToStandard => {
                    run.credit(pack.pack_coins);
                }
            }
        } else {
            let mut costs =
                std::array::from_fn(|i| opening.catalog.get(opening.lineup[i].0).base_cost);
            costs.sort_unstable();
            if !matches!(costs, [1, 1, 2, 2] | [1, 1, 1, 3]) {
                return Err(EnvironmentError::Opening(OpeningError::InvalidCosts(costs)));
            }
        }
        let recruit = match &mut active.effect {
            Effect::Hero { unit, .. } => {
                let character = inputs.hero.ok_or(EnvironmentError::MissingHero)?;
                if !opening.catalog.tier_range(4).contains(&character.index())
                    || opening.catalog.get(character).max_stars < 2
                {
                    return Err(EnvironmentError::InvalidHero(character));
                }
                Some((unit, character))
            }
            Effect::Growth { unit, replay, .. } => Some((unit, replay.recruit)),
            _ => None,
        };
        if let Some((unit, character)) = recruit {
            let pos = run.board.reward_position();
            let holder = run.insert_unit(crate::Unit {
                character,
                stars: 2,
            });
            run.write_position(pos, Some(holder));
            *unit = Some(holder);
        }
        // 先按目标环境设置余额，蓝海的额外金币只在确认时结算一次。
        if active.selected != active.id {
            run.credit(6);
        }
        run.last_attempt = crate::route::session::AttemptId::initial(Some((action, id, active.id)));
        if let Effect::Peppy(companion) = &mut active.effect {
            companion.place(&mut run);
        }
        active.install(&mut run);
        run.environment = Some(active);
        run.apply_opening_affixes();
        let route = RouteProgress::opening(&mut run, opening.bonuses, below);
        self.menu = None;
        self.revision += 1;
        Ok((run, route))
    }
}

#[derive(Clone)]
pub(crate) struct ActiveEnvironment {
    selected: EnvironmentId,
    id: EnvironmentId,
    effect: Effect,
    original_affixes: Option<Arc<[u32]>>,
    affixes: Option<Arc<[u32]>>,
}

// 诊断只显示礼物剩余步数。晶矿品质由已发放的待开列表提供。
impl std::fmt::Debug for ActiveEnvironment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut state = f.debug_struct("ActiveEnvironment");
        state
            .field("selected", &self.selected)
            .field("id", &self.id);
        if let Effect::Gift { remaining, .. } = &self.effect {
            state.field("gift_wait", remaining);
        } else if !matches!(self.effect, Effect::CoinCrystals(_)) {
            state.field("effect", &self.effect);
        }
        state.finish()
    }
}

#[derive(Clone, Copy)]
struct Rotation {
    costs: Option<[u8; 20]>,
    current: u8,
}

// 局面和对局的调试输出也只显示当前费用。
impl std::fmt::Debug for Rotation {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Rotation")
            .field("current", &self.current)
            .finish_non_exhaustive()
    }
}

#[derive(Clone, Debug)]
enum Effect {
    Gift {
        remaining: u8,
        contents: Box<[CrystalReward]>,
    },
    Concept(ConceptPack, ConceptBalance),
    Contract(ContractDraws),
    Peppy(Box<peppy::Companion>),
    Route(EnvironmentRoute),
    Spotlight(crate::spotlight::Environment),
    Rotation(Rotation),
    TwoStar(Box<two_star::TwoStarShelf>),
    DisableAffix(DisabledAffix),
    NoAffixes,
    SecondHand {
        scope: CountedRefreshes,
    },
    LongTerm,
    CoinCrystals([CrystalQuality; 3]),
    Arena,
    Experience,
    RookieVeterans,
    Recruit(CharacterId),
    Hero {
        unit: Option<UnitId>,
        remaining: u8,
    },
    TalentReserve,
    Growth {
        unit: Option<UnitId>,
        replay: Arc<GrowthReplay>,
        count: usize,
    },
    Evolution(std::collections::HashMap<UnitId, u8>),
    Diamond(u32),
    Emblem(u32),
    FreeRefreshes {
        policy: UnusedRefreshes,
    },
    Boxes {
        plane: usize,
        kind: EquipmentBoxKind,
        count: u8,
    },
}

impl ActiveEnvironment {
    fn install(&self, run: &mut RunState) {
        use crate::effect::{Effect::On, Reward, Trigger::*};
        let at_opening = |definition| On(PlaneItems(0, Reward::Equipment(definition, 1)));
        let effects: &[_] = match &self.effect {
            Effect::SecondHand { scope } => &[On(ManualRefresh(crate::effect::RefreshGoal {
                scope: *scope,
                count: 20,
                gold: 30,
                projector: true,
                price_after: None,
            }))],
            Effect::LongTerm => &[On(ManualRefresh(crate::effect::RefreshGoal {
                scope: CountedRefreshes::PaidOnly,
                count: 30,
                gold: 20,
                projector: false,
                price_after: Some(1),
            }))],
            Effect::FreeRefreshes { policy } => &[On(PlaneRefreshes {
                grants: [2, 3, 4],
                policy: *policy,
            })],
            Effect::CoinCrystals([first, second, third]) => &[
                On(PlaneItems(0, Reward::coin_crystal(*first, 6))),
                On(PlaneItems(1, Reward::coin_crystal(*second, 8))),
                On(PlaneItems(2, Reward::coin_crystal(*third, 12))),
            ],
            Effect::Recruit(character) => &[On(PlaneItems(0, Reward::Character(*character)))],
            Effect::Arena => &[On(StreakEquipment {
                wins: 5,
                item: crate::items::WEALTH_DIAMOND,
            })],
            Effect::Experience => &[On(LevelEntryXp {
                minimum: 8,
                entries: 3,
                xp: 12,
            })],
            Effect::RookieVeterans => &[
                On(PlaneItems(0, Reward::Item(Consumable::InternProjector, 2))),
                On(PromotionPair {
                    cost: 1,
                    stars: 3,
                    reward: Consumable::PerfectProjector,
                }),
            ],
            Effect::Concept(pack, _) => &[at_opening(pack.equipment)],
            Effect::Contract(ContractDraws { emblem, .. }) | Effect::Emblem(emblem) => {
                &[at_opening(*emblem)]
            }
            Effect::Diamond(item) => &[
                at_opening(*item),
                On(PlaneItems(0, Reward::Boxes(EquipmentBoxKind::Basic, 1))),
            ],
            Effect::Boxes { plane, kind, count } => {
                &[On(PlaneItems(*plane, Reward::Boxes(*kind, *count)))]
            }
            _ => return,
        };
        run.bind_effects(crate::EffectSource::Environment(self.id), effects);
    }

    fn resolve<const N: usize>(
        selected: EnvironmentId,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
        simulate: bool,
    ) -> Result<Self, EnvironmentError> {
        let id = match (selected.season, selected.portal_id) {
            (2, 113) => {
                let portal_id = inputs
                    .blue_ocean_result
                    .ok_or(EnvironmentError::MissingBlueOceanResult)?;
                let target = EnvironmentId {
                    portal_id,
                    ..selected
                };
                if target == selected {
                    return Err(EnvironmentError::RecursiveBlueOcean);
                }
                target.check_season()?;
                target
            }
            _ => selected,
        };
        use InvestmentQuality::{Gold, Prismatic, Silver};
        let mut affixes = inputs.checked_enemy_affixes()?;
        let original_affixes = affixes.as_deref().map(Arc::<[u32]>::from);
        let absorbed = affixes.as_deref().map_or(0, absorbed_prefix);
        if let Some(list) = &mut affixes {
            list.drain(..absorbed);
        }
        let effect = match (id.season, id.portal_id) {
            (2, 101) => Effect::Boxes {
                plane: 0,
                kind: EquipmentBoxKind::Basic,
                count: 2,
            },
            (2, 102) => Effect::Boxes {
                plane: 1,
                kind: EquipmentBoxKind::Privilege,
                count: 1,
            },
            (2, 103) => Effect::CoinCrystals(
                inputs
                    .crystal_qualities
                    .ok_or(EnvironmentError::MissingCrystalQualities)?,
            ),
            (2, 104) => Effect::Arena,
            (2, 105) => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Normal)),
            (2, 106) => Effect::SecondHand {
                scope: CountedRefreshes::AllManual,
            },
            (2, 107) => Effect::Route(EnvironmentRoute::SupplyBeforeBoss),
            (2, 108) => Effect::Route(EnvironmentRoute::TwoSupplyItems),
            (2, 109) => {
                let character = inputs.recruit.ok_or(EnvironmentError::MissingRecruit)?;
                if !opening.catalog.tier_range(3).contains(&character.index()) {
                    return Err(EnvironmentError::InvalidRecruit(character));
                }
                Effect::Recruit(character)
            }
            (2, 110) => Effect::Route(EnvironmentRoute::Quality(QualityRule::Always(Prismatic))),
            (2, 111) => Effect::Route(EnvironmentRoute::Quality(QualityRule::Always(Gold))),
            (2, 112) => Effect::Route(EnvironmentRoute::Quality(QualityRule::Always(Silver))),
            (2, 114) if simulate => Effect::Rotation(Rotation {
                current: 1,
                costs: None,
            }),
            (2, 114) => {
                let costs = inputs
                    .rotation_trial_costs
                    .ok_or(EnvironmentError::MissingRotationCosts)?;
                for (index, &cost) in costs.iter().enumerate() {
                    if !(1..=5).contains(&cost) {
                        return Err(EnvironmentError::InvalidRotationCost {
                            entry: index + 1,
                            cost,
                        });
                    }
                }
                Effect::Rotation(Rotation {
                    current: costs[0],
                    costs: Some(costs),
                })
            }
            (2, 115) => Effect::Peppy(peppy::Companion::resolve(4, inputs, false)?),
            (2, 116) => Effect::Peppy(peppy::Companion::resolve(7, inputs, simulate)?),
            (2, 117) => Effect::Route(EnvironmentRoute::ThirdPlaneEncounters),
            (2, 118) => {
                let draws = inputs
                    .contract
                    .ok_or(EnvironmentError::MissingContractDraws)?;
                draws.check_members(&opening.catalog)?;
                Effect::Contract(draws)
            }
            (2, 119) => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Super)),
            (2, 120) => Effect::LongTerm,
            (2, 121) if simulate => Effect::TwoStar(Box::new(two_star::TwoStarShelf::random())),
            (2, 121) => {
                let trials = inputs
                    .two_star_trials
                    .as_ref()
                    .ok_or(EnvironmentError::MissingTwoStarTrials)?;
                Effect::TwoStar(Box::new(two_star::TwoStarShelf::new(
                    trials,
                    opening.layout.offers,
                )?))
            }
            (2, 122) => Effect::Route(EnvironmentRoute::ExtraInvestment(crate::route::NodeId(
                2, 6,
            ))),
            (2, 123) => Effect::Route(EnvironmentRoute::Quality(QualityRule::PrismaticAt(
                crate::route::NodeId(1, 3),
            ))),
            (2, 124) => Effect::Route(EnvironmentRoute::Quality(QualityRule::PrismaticAt(
                crate::route::NodeId(3, 2),
            ))),
            (2, 131) => Effect::Diamond(350601),
            (2, 132) => Effect::Diamond(350602),
            (2, 133) => Effect::Hero {
                unit: None,
                remaining: 19,
            },
            (2, 134) => {
                let contents = inputs
                    .gift_contents
                    .as_deref()
                    .ok_or(EnvironmentError::MissingGift)?;
                if !CrystalReward::valid_contents(contents, &opening.catalog, &inputs.equipment) {
                    return Err(EnvironmentError::InvalidGift);
                }
                Effect::Gift {
                    remaining: 12,
                    contents: contents.into(),
                }
            }
            (2, 135) => Effect::Route(EnvironmentRoute::Quality(QualityRule::Mixed)),
            (2, 136 | 137) => Effect::Growth {
                unit: None,
                replay: GrowthReplay::resolve(id.portal_id, &opening.catalog, inputs)?,
                count: 0,
            },
            (2, 138) => Effect::Experience,
            (2, 144) => Effect::TalentReserve,
            (2, 145) => Effect::Evolution(Default::default()),
            (2, 146) if simulate && affixes.as_ref().is_some_and(Vec::is_empty) => {
                Effect::NoAffixes
            }
            (2, 146) => {
                let id = inputs
                    .disabled_affix
                    .ok_or(EnvironmentError::MissingDisabledAffix)?;
                check_enemy_affix(id)?;
                let ids = affixes
                    .as_mut()
                    .ok_or(EnvironmentError::MissingEnemyAffixes)?;
                let slot = ids
                    .iter()
                    .position(|&item| item == id)
                    .ok_or(EnvironmentError::AffixNotGenerated(id))?;
                ids.remove(slot);
                Effect::DisableAffix(DisabledAffix {
                    id,
                    slot: slot + absorbed,
                })
            }
            (2, 147) => Effect::Route(EnvironmentRoute::StrategyMaster),
            (2, 149) => Effect::Spotlight(crate::spotlight::Environment::Early),
            (2, 151) => Effect::Spotlight(crate::spotlight::Environment::Purchase),
            (2, 150) => Effect::FreeRefreshes {
                policy: inputs
                    .unused_refreshes
                    .ok_or(EnvironmentError::MissingRefreshPolicy)?,
            },
            (2, 152) => Effect::RookieVeterans,
            (2, portal @ 2100..=2199) => Effect::Emblem(
                crate::generated_run_catalog::invitation_emblem(portal)
                    .ok_or(EnvironmentError::Unsupported(id))?,
            ),
            _ => Effect::Concept(
                id.concept_pack().ok_or(EnvironmentError::Unsupported(id))?,
                inputs
                    .concept_balance
                    .ok_or(EnvironmentError::MissingConceptBalance)?,
            ),
        };
        let required_equipment = match effect {
            Effect::Concept(pack, _) => Some((pack.equipment, EquipmentKind::Basic)),
            Effect::Diamond(definition) => Some((definition, EquipmentKind::Diamond)),
            Effect::Contract(ContractDraws {
                emblem: definition, ..
            })
            | Effect::Emblem(definition) => Some((definition, EquipmentKind::StarEmblem)),
            _ => None,
        };
        if let Some((definition, expected)) = required_equipment
            && inputs.equipment.kind(definition) != Some(expected)
        {
            return Err(EnvironmentError::MissingEquipment {
                definition,
                expected,
            });
        }
        let box_kind = match effect {
            Effect::Boxes { kind, .. } => Some(kind),
            Effect::Diamond(_) => Some(EquipmentBoxKind::Basic),
            _ => None,
        };
        if let Some(kind) = box_kind
            && !inputs.equipment.can_offer_box(kind)
        {
            return Err(EnvironmentError::MissingBoxOffers(kind));
        }
        Ok(Self {
            selected,
            id,
            affixes: if absorbed == 0 && !matches!(effect, Effect::DisableAffix(_)) {
                original_affixes.clone()
            } else {
                affixes.map(Arc::from)
            },
            original_affixes,
            effect,
        })
    }
}

/// 145 按单个在场实例累计的环境修正。百分数以整数百分点表示，尚未计入战斗面板。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EvolutionBoost {
    pub stacks: u8,
    pub front_and_back_percent: u16,
    pub damage_reduction_percent: u16,
}

/// 144 的三费角色升星修正。读取当前星级，升到三星时替换二星的数值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ReserveBoost {
    pub speed_percent: u8,
    pub damage_percent: u8,
}

impl RunState {
    /// 返回当前持有的实例自入场以来累计的层数。离场停加，重新上场后延续。
    pub fn evolution_boost(&self, unit: UnitId) -> Option<EvolutionBoost> {
        let Effect::Evolution(stacks) = &self.environment.as_ref()?.effect else {
            return None;
        };
        if !self.has_unit(unit) {
            return None;
        }
        let stacks = stacks.get(&unit).copied().unwrap_or(0);
        Some(EvolutionBoost {
            stacks,
            front_and_back_percent: 4 * u16::from(stacks),
            damage_reduction_percent: 2 * u16::from(stacks),
        })
    }

    pub fn reserve_boost(&self, unit: UnitId) -> Option<ReserveBoost> {
        if !matches!(self.environment.as_ref()?.effect, Effect::TalentReserve)
            || !self.has_unit(unit)
        {
            return None;
        }
        let unit = self.unit(unit);
        if self.catalog.get(unit.character).base_cost != 3 {
            return None;
        }
        let (speed_percent, damage_percent) = match unit.stars {
            2 => (11, 22),
            3 => (33, 66),
            _ => return None,
        };
        Some(ReserveBoost {
            speed_percent,
            damage_percent,
        })
    }

    /// 玩家实际确认的环境。113 转入其他环境后仍返回 113。
    pub fn selected_environment(&self) -> Option<EnvironmentId> {
        self.environment.as_ref().map(|active| active.selected)
    }

    /// 本局实际生效的环境。
    pub fn environment(&self) -> Option<EnvironmentId> {
        self.environment.as_ref().map(|active| active.id)
    }

    /// 按开局展示顺序返回全部词缀，包含后来失效的项。
    pub fn original_enemy_affixes(&self) -> Option<&[u32]> {
        self.environment.as_ref()?.original_affixes.as_deref()
    }

    /// 吸星魔王在开局禁用的左侧词缀。本人失效后这些词缀仍保持禁用。
    pub fn absorbed_enemy_affixes(&self) -> &[u32] {
        let original = self.original_enemy_affixes().unwrap_or_default();
        &original[..absorbed_prefix(original)]
    }

    /// 仍生效的敌人词缀，保持原顺序。未提供返回 None，已知无生效项返回空切片。
    pub fn enemy_affixes(&self) -> Option<&[u32]> {
        let active = self.environment.as_ref()?.affixes.as_deref()?;
        let end = active
            .len()
            .saturating_sub(usize::from(self.effects.node().disable_right_affix));
        Some(&active[..end])
    }

    pub(crate) fn remove_companion_affix(&mut self, index: usize) {
        let env = self.environment.as_mut().expect("S2 environment");
        let mut values = env.affixes.as_ref().expect("issued affixes").to_vec();
        values.remove(index);
        env.affixes = Some(values.into());
    }

    pub fn disabled_enemy_affix(&self) -> Option<DisabledAffix> {
        match self.environment.as_ref()?.effect {
            Effect::DisableAffix(affix) => Some(affix),
            _ => None,
        }
    }

    pub(crate) fn spotlight_environment(&self) -> Option<crate::spotlight::Environment> {
        match self.environment.as_ref()?.effect {
            Effect::Spotlight(policy) => Some(policy),
            _ => None,
        }
    }

    pub(crate) fn environment_route(&self) -> EnvironmentRoute {
        match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::Route(route)) => *route,
            _ => EnvironmentRoute::Standard,
        }
    }

    /// 114 本次备战阶段选中的费用，手刷或升级时保持不变。
    pub fn rotation_cost(&self) -> Option<u8> {
        match &self.environment.as_ref()?.effect {
            Effect::Rotation(rotation) => Some(rotation.current),
            _ => None,
        }
    }

    pub(crate) fn apply_environment_entry(
        &mut self,
        entry: usize,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        let Some(active) = &mut self.environment else {
            return;
        };
        match &mut active.effect {
            Effect::Growth { replay, count, .. } => {
                // 以正式入场序号露出已发生的增量。策略待选、补给和重开不推进。
                *count = entry.saturating_sub(replay.start.skipped_entries());
            }
            Effect::Evolution(stacks) => {
                for unit in self.board.fielded_units() {
                    let count = stacks.entry(unit).or_default();
                    *count = count.saturating_add(1);
                }
            }
            Effect::Peppy(companion) => {
                if let Some(id) = companion.enter(entry, below, &mut self.board, &mut self.items) {
                    self.sync_emblems(crate::FieldOccupant::Npc(id));
                }
            }
            Effect::Rotation(rotation) => {
                rotation.current = rotation
                    .costs
                    .as_ref()
                    .map_or_else(|| below(5) as u8 + 1, |c| c[entry - 1])
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod shop_tests {
    use super::*;
    fn run_with(portal_id: u32, effect: Effect) -> RunState {
        let mut run = RunState::with_card_pool(
            crate::Layout {
                offers: 2,
                field: 0,
                bench: 1,
            },
            crate::CardPool::new(crate::tests::catalog([1, 0, 0, 0, 0], 3)),
        );
        let id = EnvironmentId {
            season: 2,
            portal_id,
        };
        run.environment = Some(ActiveEnvironment {
            selected: id,
            id,
            effect,
            original_affixes: None,
            affixes: None,
        });
        run
    }
    #[test]
    fn environment_credits_are_used_before_permanent_credits() {
        let mut run = run_with(
            150,
            Effect::FreeRefreshes {
                policy: UnusedRefreshes::Expire,
            },
        );
        run.bind_effects(
            crate::EffectSource::Environment(run.environment().unwrap()),
            &[crate::effect::Effect::On(
                crate::effect::Trigger::PlaneRefreshes {
                    grants: [1, 0, 0],
                    policy: UnusedRefreshes::Expire,
                },
            )],
        );
        run.effects.grant_plane_credits(0);
        run.grant_free_refreshes(1);
        assert_eq!(
            run.preview_shop_refresh(0).unwrap().payment,
            crate::RefreshPayment::ZeroPrice
        );
        assert_eq!(
            run.preview_shop_refresh(2).unwrap().payment,
            crate::RefreshPayment::EnvironmentCredit
        );
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.free_shop_refreshes(), 2);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.effects.plane_credits(), 0);
        assert_eq!(
            run.preview_shop_refresh(2).unwrap().payment,
            crate::RefreshPayment::ShopCredit
        );
        assert_eq!(run.shop_refresh_price(), 0);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.free_shop_refreshes(), 0);
        assert_eq!(run.shop_refresh_price(), crate::SHOP_REFRESH_PRICE);
    }

    #[test]
    fn sold_out_blocks_fixed_shops_and_discards_reserved_stars() {
        use crate::{CharacterCost, ShopOffer};
        let mut run = run_with(120, Effect::LongTerm);
        let env = run.environment.as_mut().unwrap();
        env.affixes = Some(Arc::from([4040]));
        env.original_affixes = env.affixes.clone();
        let ch = run.catalog().character_id(1, 0);
        let stock = |run: &RunState| run.card_pool().unwrap().remaining(ch);
        run.refresh_two_star_shop(|n| n - 1);
        assert_eq!(stock(&run), 24);
        run.refresh_shop_at_cost(CharacterCost::ONE, |n| {
            assert_eq!(n, 10);
            0
        });
        assert_eq!(stock(&run), 30);
        assert_eq!(run.shop_offer(1), Some(ShopOffer::SoldOut));
        let mut mask = [0, 1].into_iter();
        run.open_curated_shop(
            crate::effect::CuratedShop {
                count: 2,
                cost: 1,
                gold: 0,
            },
            |_| mask.next().unwrap_or(0),
        );
        assert_eq!(run.shop_offer(0), Some(ShopOffer::SoldOut));
        assert_eq!(run.shop_offer(1), Some(ShopOffer::Character(ch)));
        assert_eq!(stock(&run), 29);
    }

    #[test]
    fn green_shop_reserves_each_two_star_once() {
        let trials = TwoStarTrials::new([
            TwoStarTrial { deal: 1, slot: 0 },
            TwoStarTrial { deal: 3, slot: 1 },
            TwoStarTrial { deal: 4, slot: 0 },
        ]);
        let mut run = run_with(
            121,
            Effect::TwoStar(Box::new(two_star::TwoStarShelf::new(&trials, 2).unwrap())),
        );
        run.refresh_two_star_shop(|_| 0);
        let ch = run.offers()[0].unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(ch), 24);
        run.refresh_shop(|_| 0);
        assert_eq!(run.card_pool().unwrap().remaining(ch), 28);
        run.refresh_shop_at_cost(crate::CharacterCost::ONE, |_| 0);
        assert_eq!(run.two_star_deals(), Some(3));
        assert_eq!(run.shop_unit(1).unwrap().stars, 2);
        assert_eq!(run.card_pool().unwrap().remaining(ch), 26);
        run.set_shop_locked(true);
        run.open_curated_shop(
            crate::effect::CuratedShop {
                count: 2,
                cost: 1,
                gold: 3,
            },
            |_| 0,
        );
        assert_eq!(run.two_star_deals(), Some(4));
        assert_eq!(run.shop_unit(0).unwrap().stars, 2);
        assert_eq!(run.shop_unit(1), None);
        assert_eq!(run.card_pool().unwrap().remaining(ch), 27);
        assert!(!run.shop_locked());
    }
}
