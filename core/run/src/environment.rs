//! 4.7 S2 开局投资环境。调用方提供本局实际出现的三个候选与单格刷新结果。
//! 环境选择在路线开始前结束，和后续节点的投资策略待选分开。

use crate::{
    CharacterId, Consumable, CrystalQuality, CrystalReward, EquipmentBoxKind, EquipmentCatalog,
    EquipmentKind, OpeningError, RunState, StandardOpening, Unit, UnitId,
    route::{EnvironmentRoute, RouteProgress},
};
use std::sync::Arc;

mod concept;
pub use concept::{ConceptBalance, ConceptPack};

mod contract;
pub use contract::ContractDraws;

mod countdown;
mod growth;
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
    options: Option<[EnvironmentOption; 3]>,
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
    Opening(OpeningError),
    MissingRefreshPolicy,
    MissingRefreshScope,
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
    InvalidEmblemBinding(u32),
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

/// 150 的剩余次数能否跨位面沿用仍待实测，试算须明确选择一种口径。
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
    /// 106 的刷新计数范围。零价手刷是否计次仍待实测。
    pub counted_refreshes: Option<CountedRefreshes>,
    /// 114 按正式入场顺序给出本局 20 次选中的费用档，每项为 1 至 5。
    pub rotation_trial_costs: Option<[u8; 20]>,
    /// 121 按实际发牌号和货位给出二星机会。显式空表表示全部按一星发牌。
    pub two_star_trials: Option<TwoStarTrials>,
    /// 115、116 已揭晓的三枚星徽和按槽位预置的转移记录。
    pub peppy: Option<PeppyReplay>,
    /// 已解锁普通光环的两次额外低价刷新，149 每轮由六次延至八次。
    pub extended_spotlight_discount: bool,
    /// 试算同一枚财富宝钻由同一上阵角色连续穿戴，每完成三次备战提供一枚金币。
    pub count_crown_income: bool,
    pub unused_refreshes: Option<UnusedRefreshes>,
    pub equipment: Arc<EquipmentCatalog>,
    /// 103 在三个正式位面依次发放的晶矿品质。金币数不决定品质。
    pub crystal_qualities: Option<[CrystalQuality; 3]>,
    /// 2201–2214 仅回放已揭晓的开局礼包，须说明初始余额口径。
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

// 4.7 GridFightAffixConfig.ID。不同词缀的 RuleParamList 可能相同或为空，按 ID 识别。
fn check_enemy_affix(id: u32) -> Result<(), EnvironmentError> {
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
        let environments = portals.map(|portal_id| EnvironmentId { season, portal_id });
        for environment in environments {
            environment.check_season()?;
        }
        Ok(Self {
            id,
            revision: 0,
            options: Some(std::array::from_fn(|slot| EnvironmentOption {
                option_id: slot as u8,
                environment: environments[slot],
                refresh_available: true,
            })),
        })
    }

    pub fn options(&self) -> Option<&[EnvironmentOption; 3]> {
        self.options.as_ref()
    }

    pub fn revision(&self) -> u8 {
        self.revision
    }

    fn option(
        &mut self,
        action: EnvironmentAction,
    ) -> Result<&mut EnvironmentOption, EnvironmentError> {
        let options = self
            .options
            .as_mut()
            .ok_or(EnvironmentError::AlreadyConfirmed)?;
        if action.selection_id != self.id {
            return Err(EnvironmentError::WrongSelection);
        }
        if action.revision != self.revision {
            return Err(EnvironmentError::StaleRevision);
        }
        options
            .iter_mut()
            .find(|opt| opt.option_id == action.option_id)
            .ok_or(EnvironmentError::UnknownOption)
    }

    /// 只替换选中的一格。即使刷新到相同环境，新选项也有独立身份。
    pub fn refresh(
        &mut self,
        action: EnvironmentAction,
        replacement: u32,
    ) -> Result<(), EnvironmentError> {
        let option = self.option(action)?;
        if !option.refresh_available {
            return Err(EnvironmentError::RefreshSpent);
        }
        let environment = EnvironmentId {
            portal_id: replacement,
            ..option.environment
        };
        environment.check_season()?;
        option.environment = environment;
        option.option_id += 3;
        option.refresh_available = false;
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
        let id = self.option(action)?.environment;
        let mut active = ActiveEnvironment::resolve(id, opening, inputs)?;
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
            if balance == ConceptBalance::FromPack {
                run.set_coins(pack.pack_coins);
            }
        } else {
            let mut costs =
                std::array::from_fn(|i| opening.catalog.get(opening.lineup[i].0).base_cost);
            costs.sort_unstable();
            if !matches!(costs, [1, 1, 2, 2] | [1, 1, 1, 3]) {
                return Err(EnvironmentError::Opening(OpeningError::InvalidCosts(costs)));
            }
        }
        run.check_emblem_bindings(&active.effect)?;
        if inputs.count_crown_income {
            run.enable_crown_income();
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
            run.coins += 6;
        }
        run.last_attempt = crate::route::session::AttemptId::initial(Some((action, id, active.id)));
        run.environment = Some(active);
        let route = RouteProgress::opening(&mut run, opening.bonuses, below);
        self.options = None;
        self.revision += 1;
        Ok((run, route))
    }
}

#[derive(Clone)]
pub(crate) struct ActiveEnvironment {
    selected: EnvironmentId,
    id: EnvironmentId,
    effect: Effect,
    affixes: Option<Arc<[u32]>>,
    pub(crate) route_step: crate::route::RouteStep,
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
        state.field("route_step", &self.route_step).finish()
    }
}

#[derive(Clone, Copy)]
struct Rotation {
    costs: [u8; 20],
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
    Rotation(Rotation),
    TwoStar(Box<two_star::TwoStarShelf>),
    DisableAffix(DisabledAffix),
    SecondHand {
        left: u8,
        scope: CountedRefreshes,
    },
    LongTerm {
        left: u8,
    },
    CoinCrystals([CrystalQuality; 3]),
    Arena {
        granted: bool,
    },
    Experience {
        entries_left: u8,
    },
    RookieVeterans {
        perfect_granted: bool,
    },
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
        remaining: u8,
    },
    Boxes {
        plane: usize,
        kind: EquipmentBoxKind,
        count: u8,
    },
}

impl ActiveEnvironment {
    fn resolve<const N: usize>(
        selected: EnvironmentId,
        opening: &StandardOpening<N>,
        inputs: &EnvironmentInputs,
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
            (2, 104) => Effect::Arena { granted: false },
            (2, 105) => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Normal)),
            (2, 106) => Effect::SecondHand {
                left: 20,
                scope: inputs
                    .counted_refreshes
                    .ok_or(EnvironmentError::MissingRefreshScope)?,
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
                    costs,
                })
            }
            (2, 115) => Effect::Peppy(peppy::Companion::resolve(4, inputs)?),
            (2, 116) => Effect::Peppy(peppy::Companion::resolve(7, inputs)?),
            (2, 117) => Effect::Route(EnvironmentRoute::ThirdPlaneEncounters),
            (2, 118) => {
                let draws = inputs
                    .contract
                    .ok_or(EnvironmentError::MissingContractDraws)?;
                draws.check_members(&opening.catalog)?;
                Effect::Contract(draws)
            }
            (2, 119) => Effect::Route(EnvironmentRoute::Trotters(TrotterTheme::Super)),
            (2, 120) => Effect::LongTerm { left: 30 },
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
            (2, 122) => Effect::Route(EnvironmentRoute::ExtraInvestment("2-6")),
            (2, 123) => Effect::Route(EnvironmentRoute::Quality(QualityRule::PrismaticAt("1-3"))),
            (2, 124) => Effect::Route(EnvironmentRoute::Quality(QualityRule::PrismaticAt("3-2"))),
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
                // 礼物最快在 1-7 到期。即使余额为零，也要能同时发放节点基础金币。
                if !countdown::valid_rewards(
                    contents,
                    crate::route::economy::STANDARD_NODE_GOLD,
                    &opening.catalog,
                    &inputs.equipment,
                ) {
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
            (2, 138) => Effect::Experience { entries_left: 3 },
            (2, 144) => Effect::TalentReserve,
            (2, 145) => Effect::Evolution(Default::default()),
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
                Effect::DisableAffix(DisabledAffix { id, slot })
            }
            (2, 147) => Effect::Route(EnvironmentRoute::StrategyMaster),
            (2, 149) => Effect::Route(EnvironmentRoute::EarlySpotlight {
                extended_discount: inputs.extended_spotlight_discount,
            }),
            (2, 150) => Effect::FreeRefreshes {
                policy: inputs
                    .unused_refreshes
                    .ok_or(EnvironmentError::MissingRefreshPolicy)?,
                remaining: 0,
            },
            (2, 151) => Effect::Route(EnvironmentRoute::SpotlightPurchase),
            (2, 152) => Effect::RookieVeterans {
                perfect_granted: false,
            },
            // 4.7 S2 使用 ShowBonusIDList 对应的物品编号，不能从效果参数推算星徽。
            (2, 2101) => Effect::Emblem(355100102),
            (2, 2102) => Effect::Emblem(355100202),
            (2, 2103) => Effect::Emblem(355100302),
            (2, 2104) => Effect::Emblem(355100402),
            (2, 2105) => Effect::Emblem(355100502),
            (2, 2107) => Effect::Emblem(355100802),
            (2, 2108) => Effect::Emblem(355100902),
            (2, 2109) => Effect::Emblem(355101002),
            (2, 2110) => Effect::Emblem(355101202),
            (2, 2111) => Effect::Emblem(355200102),
            (2, 2112) => Effect::Emblem(355200202),
            (2, 2113) => Effect::Emblem(355200302),
            (2, 2114) => Effect::Emblem(355200402),
            (2, 2115) => Effect::Emblem(355200502),
            (2, 2116) => Effect::Emblem(355200602),
            (2, 2117) => Effect::Emblem(355200702),
            (2, 2118) => Effect::Emblem(355200802),
            (2, 2119) => Effect::Emblem(355200902),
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
            effect,
            affixes: affixes.map(Arc::from),
            route_step: Default::default(),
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

    /// 仍生效的敌人词缀，保持原顺序。未提供返回 None，已知无生效项返回空切片。
    pub fn enemy_affixes(&self) -> Option<&[u32]> {
        self.environment.as_ref()?.affixes.as_deref()
    }

    pub fn disabled_enemy_affix(&self) -> Option<DisabledAffix> {
        match self.environment.as_ref()?.effect {
            Effect::DisableAffix(affix) => Some(affix),
            _ => None,
        }
    }

    pub(crate) fn environment_route(&self) -> EnvironmentRoute {
        match self.environment.as_ref().map(|active| &active.effect) {
            Some(Effect::Route(route)) => *route,
            _ => EnvironmentRoute::Standard,
        }
    }

    pub(crate) fn enter_environment_plane(&mut self, plane: usize) {
        let Some(active) = &mut self.environment else {
            return;
        };
        match &mut active.effect {
            Effect::CoinCrystals(qualities) => {
                let quality = qualities[plane];
                self.add_crystal(quality, [CrystalReward::Coins([6, 8, 12][plane])]);
            }
            Effect::Gift { .. }
            | Effect::Hero { .. }
            | Effect::TalentReserve
            | Effect::Growth { .. }
            | Effect::Evolution(_)
            | Effect::Arena { .. }
            | Effect::Route(_)
            | Effect::Peppy(_)
            | Effect::Rotation(_)
            | Effect::DisableAffix(_)
            | Effect::TwoStar(_)
            | Effect::Experience { .. }
            | Effect::SecondHand { .. }
            | Effect::LongTerm { .. } => {}
            Effect::RookieVeterans { .. } => {
                if plane == 0 {
                    for _ in 0..2 {
                        self.grant_consumable(Consumable::InternProjector);
                    }
                }
            }
            Effect::Recruit(character) => {
                if plane == 0 {
                    let character = *character;
                    self.grant_reward_character(character);
                }
            }
            Effect::Concept(pack, _) => {
                if plane == 0 {
                    let equipment = pack.equipment;
                    self.add_equipment(equipment);
                }
            }
            Effect::Contract(ContractDraws {
                emblem: definition, ..
            })
            | Effect::Diamond(definition)
            | Effect::Emblem(definition) => {
                if plane == 0 {
                    let definition = *definition;
                    let with_box = matches!(active.effect, Effect::Diamond(_));
                    self.add_equipment(definition);
                    if with_box {
                        self.grant_reward_box(EquipmentBoxKind::Basic);
                    }
                }
            }
            Effect::FreeRefreshes { policy, remaining } => {
                let grant = [2, 3, 4][plane];
                *remaining = match policy {
                    UnusedRefreshes::Carry => *remaining + grant,
                    UnusedRefreshes::Expire => grant,
                };
            }
            Effect::Boxes {
                plane: target,
                kind,
                count,
            } => {
                if *target == plane {
                    let kind = *kind;
                    for _ in 0..*count {
                        self.grant_reward_box(kind);
                    }
                }
            }
        }
    }

    pub(crate) fn grant_arena_reward(&mut self) {
        if self.win_streak() == 5
            && let Some(ActiveEnvironment {
                effect: Effect::Arena { granted },
                ..
            }) = &mut self.environment
            && !*granted
        {
            *granted = true;
            self.add_equipment(crate::items::WEALTH_CROWN);
        }
    }

    pub(crate) fn check_environment_promotion(&mut self, survivor: UnitId) {
        let Some(ActiveEnvironment {
            effect: Effect::RookieVeterans {
                perfect_granted: false,
            },
            ..
        }) = &self.environment
        else {
            return;
        };
        let eligible =
            |unit: &Unit| unit.stars == 3 && self.catalog.get(unit.character).base_cost == 1;
        if !eligible(self.unit(survivor)) {
            return;
        }
        // 未放置的实例也在 units() 中，仅统计场上、备战席和溢出格的角色。
        let has_partner = self.units().any(|(id, unit)| {
            id != survivor && eligible(unit) && self.board.position_of(id).is_some()
        });
        if has_partner && let Some(active) = &mut self.environment {
            active.effect = Effect::RookieVeterans {
                perfect_granted: true,
            };
            self.grant_consumable(Consumable::PerfectProjector);
        }
    }

    /// 114 本次备战阶段选中的费用，手刷或升级时保持不变。
    pub fn rotation_cost(&self) -> Option<u8> {
        match &self.environment.as_ref()?.effect {
            Effect::Rotation(rotation) => Some(rotation.current),
            _ => None,
        }
    }

    pub(crate) fn apply_environment_entry(&mut self, entry: usize) {
        let level = self.shop_level();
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
                    *stacks.entry(unit).or_default() += 1;
                }
            }
            Effect::Peppy(companion) => companion.enter(entry, &mut self.items),
            Effect::Rotation(rotation) => rotation.current = rotation.costs[entry - 1],
            Effect::Experience { entries_left } if level >= 8 && *entries_left > 0 => {
                *entries_left -= 1;
                self.add_shop_xp(12);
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
            affixes: None,
            route_step: Default::default(),
        });
        run
    }
    #[test]
    fn environment_credits_are_used_before_permanent_credits() {
        let mut run = run_with(
            150,
            Effect::FreeRefreshes {
                policy: UnusedRefreshes::Expire,
                remaining: 1,
            },
        );
        run.grant_free_refreshes(1);
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
        assert_eq!(run.free_shop_refreshes(), 2);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.environment_free_refreshes(), 0);
        assert_eq!(run.shop_refresh_price(), 0);
        run.buy_shop_refresh(|_| 0).unwrap();
        assert_eq!(run.free_shop_refreshes(), 0);
        assert_eq!(run.shop_refresh_price(), crate::SHOP_REFRESH_PRICE);
    }
    #[test]
    fn green_shop_reserves_each_two_star_once() {
        let trials = TwoStarTrials::new([
            TwoStarTrial { deal: 1, slot: 0 },
            TwoStarTrial { deal: 3, slot: 1 },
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
        run.refresh_shop_at_cost(1, |_| 0);
        assert_eq!(run.two_star_deals(), Some(3));
        assert_eq!(run.shop_unit(1).unwrap().stars, 2);
        assert_eq!(run.card_pool().unwrap().remaining(ch), 26);
    }
}
