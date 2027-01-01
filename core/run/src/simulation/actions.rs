pub(crate) mod loot;
use super::{
    ActionError, ActionResult, AhaAction, Decision, DecisionSession, Draws, Error, GearAction,
    LineupAction, ShopAction, State, Stream,
};
use crate::{
    CharacterId, RunState, UnitId,
    environment::InvestmentQuality,
    items::{CrystalDrop, CrystalId, CrystalQuality},
    route::{
        NodeKind, NodeResult, SupplyOption,
        session::{Action as A, AttemptId, BattleReport, EncounterPool, Offer, Reroll},
    },
    spotlight::SpotlightMode,
};

/// 玩家指令及外部战斗结果。格位从零起算。Reveal 展示当前待选，Refresh 整组换，RefreshSlot 只换一格。
#[derive(Clone, Debug, PartialEq)]
pub enum Operation {
    /// 在确认开局环境前选择难度，不重抽候选。
    SetDifficulty(crate::shop::DifficultyStage),
    Reveal,
    Refresh,
    RefreshSlot(usize),
    Choose(usize),
    OpenSpotlight(SpotlightMode),
    ChooseSpotlight {
        index: usize,
        unit: UnitId,
    },
    CancelSpotlightReselection,
    ReturnToPreparation,
    ReturnToSelection,
    OpenCrystal(CrystalId),
    /// 普通货架、阿哈商品、列车商店和翡翠黑市。购买下标以当前货架为准。
    Shop(ShopAction),
    /// 阵容调整和角色选择。暂停战斗或临时返回备战时只能在允许的区域换位。
    Lineup(LineupAction),
    /// 使用角色装备、消耗品、箱典和聘用书。实例编号在本局内有效。
    Gear(GearAction),
    /// 阿哈专属栏的穿戴、卸下、升级和重铸。普通装备使用 [GearAction]。
    Aha(AhaAction),
    /// 选中奇美拉并消耗匹配的奇美拉投影仪或零食。
    UseGardenItem {
        item: crate::items::ConsumableId,
        target: crate::traits::Chimera,
    },
    Wait(u32),
    Start,
    /// 当 [crate::route::session::MatchSession::can_skip_battle] 为真时，用这个操作前进。
    SkipBattle,
    Restart,
    Pause,
    Reenter,
    /// 茶歇默认选第一项。菇菇兔首次选择先变身，下一次选择才结算。
    TeaBreak,
    RefreshTreasury,
    ClaimTreasury,
    /// 选择其它茶歇选项，默认第一项沿用 TeaBreak。
    TeaOption(crate::companion::TeaOption),
    Finish {
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        drops: Vec<CrystalDrop>,
    },
}
impl Operation {
    pub(super) fn stream(&self, state: &State) -> Stream {
        use Operation::*;
        let State::Playing(game) = state else {
            return if matches!(self, Choose(_)) {
                Stream::Opening
            } else {
                Stream::Environment
            };
        };
        match self {
            Start | Restart | Reenter => Stream::Battle,
            Choose(_) if matches!(game.decision().1, Decision::Encounters { .. }) => Stream::Battle,
            OpenSpotlight(_) | ChooseSpotlight { .. } | CancelSpotlightReselection => {
                Stream::Spotlight
            }
            Reveal | Refresh | RefreshSlot(_) => match game.decision().1 {
                Decision::Chimeras(_)
                | Decision::Mining { .. }
                | Decision::InvestmentCrystal(_) => Stream::Settlement,
                Decision::Loot { .. } => Stream::KillLoot,
                Decision::NeedSupply { .. } | Decision::RefreshableSupply(_) => Stream::Supply,
                Decision::NeedSpotlightReselection(_) | Decision::Spotlights { .. } => {
                    Stream::Spotlight
                }
                Decision::Encounters { .. } | Decision::Preparation => Stream::Encounter,
                _ => Stream::Investment,
            },
            Shop(ShopAction::Lock(_) | ShopAction::CloseTrailblaze) => Stream::Settlement,
            Shop(_) | Wait(_) => Stream::Shop,
            _ => Stream::Settlement,
        }
    }
}

fn encounter(
    game: &DecisionSession,
    pool: EncounterPool,
    previous: Option<[u8; 2]>,
    below: impl FnOnce(usize) -> usize,
) -> Result<A<'static>, Error> {
    let session = game.session();
    let run = session.run();
    let pairs: Vec<_> = pool
        .pairs_for(run, session.route().plane(), previous)
        .collect();
    if pairs.is_empty() {
        return Err(Error::Action(ActionError::InvalidEncounter));
    }
    let options = pairs[below(pairs.len())];
    Ok(if previous.is_some() {
        A::Reroll(Reroll::Encounters(options))
    } else {
        A::Offer(Offer::Encounters {
            options,
            pool,
            refreshable: run.account.group_refresh,
        })
    })
}

// 普通补给触发钻石闪耀后，先等权选类别，再在 S2 星徽池中等权选一件。
fn diamond_supply(plane: u8, mut below: impl FnMut(usize) -> usize) -> u32 {
    use crate::generated_run_catalog::STAR_EMBLEMS;
    match below(if plane == 3 { 4 } else { 2 }) {
        0 => 350601,
        1 => 350602,
        2 => crate::items::WEALTH_DIAMOND,
        _ => STAR_EMBLEMS[below(STAR_EMBLEMS.len())],
    }
}

fn supply_pool(run: &RunState) -> Result<(usize, Vec<CharacterId>), Error> {
    let size = run.effects.supply_group_count(run.account.extra_supply);
    let companion = &run.companion;
    let roles: Vec<_> = if let Some(tier) = companion.supply_cost() {
        run.recruitable(tier as u8, if tier == 1 { 3 } else { 1 })
            .collect()
    } else {
        super::opening::ROLES
            .iter()
            .filter_map(|&id| run.catalog().s2_character(id))
            .filter(|&id| companion.effect() != 109004 || Some(id) != run.traits.single_star_aha())
            .collect()
    };
    if roles.len() < size {
        return Err(Error::Unexpected);
    }
    Ok((size, roles))
}

fn supply(
    game: &mut DecisionSession,
    count: usize,
    refresh: bool,
    rng: &mut Draws,
) -> Result<ActionResult, Error> {
    use super::opening::{BASIC, GEAR};
    use crate::generated_run_catalog::economy::{BASE_SUPPLY_GROUPS, EXTRA_SUPPLY_GROUPS};
    const MAX_GROUPS: usize = BASE_SUPPLY_GROUPS + EXTRA_SUPPLY_GROUPS;
    let session = game.session();
    let run = session.run();
    let companion = &run.companion;
    let (size, roles) = supply_pool(run)?;
    let characters =
        crate::sampling::distinct_prefix::<MAX_GROUPS>(roles.len(), size, |n| rng.below(n));
    let pool = if companion.supply_emblems().is_some() {
        crate::generated_run_catalog::STAR_EMBLEMS
    } else if session.route().plane() == 3 {
        &GEAR.advanced[..]
    } else {
        &BASIC[..]
    };
    // 钻石闪耀暂按每格 5%，星徽专属补给保持原池。
    let diamonds = run.account.diamond_supply && companion.supply_emblems().is_none();
    let equipment: Vec<_> = (0..size * count)
        .map(|_| {
            if diamonds && rng.below(20) == 0 {
                diamond_supply(session.route().plane(), |n| rng.below(n))
            } else {
                rng.pick(pool)
            }
        })
        .collect();
    let mut groups = Vec::with_capacity(size);
    for (i, &index) in characters[..size].iter().enumerate() {
        let character = roles[index];
        groups.push(SupplyOption {
            character,
            equipment: &equipment[i * count..(i + 1) * count],
        });
    }
    let action = if refresh {
        A::Reroll(Reroll::Supply(&groups))
    } else {
        A::Offer(Offer::Supply {
            options: &groups,
            refreshable: run.account.group_refresh,
        })
    };
    game.step(game.decision().0, action, |n| rng.below(n))
        .map_err(Error::Action)
}

// 两个入口先按当前决策解释指令。已知参数直接交给决策会话，需抽取的候选延后生成。
enum Request<'a> {
    Command(A<'a>),
    Spotlight(SpotlightMode),
    Crystal(Option<CrystalQuality>),
    Mining,
    Investments(Option<InvestmentQuality>),
    Supply { count: usize, refresh: bool },
    Encounter(EncounterPool, Option<[u8; 2]>),
    Replace(usize),
}

fn request<'a>(
    game: &DecisionSession,
    op: Operation,
    rewards: &'a mut Vec<CrystalDrop>,
    seed: impl FnOnce() -> u64,
) -> Result<Request<'a>, Error> {
    use Decision as D;
    use Operation::*;
    let view = game.decision().1;
    let session = game.session();
    let run = session.run();
    let action = match op {
        SetDifficulty(_) => return Err(Error::Unexpected),
        Reveal => {
            return Ok(match view {
                D::NeedSpotlightReselection(handle) => {
                    Request::Spotlight(run.triggered_spotlight_mode(handle))
                }
                D::InvestmentCrystal(drop) => Request::Crystal(Some(drop.quality)),
                D::Loot { .. } => Request::Crystal(None),
                D::Mining { .. } => Request::Mining,
                D::NeedInvestments { requirements, .. } => {
                    Request::Investments(requirements.map(|req| req.qualities[0]))
                }
                D::NeedSupply {
                    equipment_per_group,
                } => Request::Supply {
                    count: equipment_per_group.unwrap_or(1),
                    refresh: false,
                },
                D::Preparation if session.route().current().kind == NodeKind::Encounter => {
                    let pool = if run.account.risk_hedge {
                        EncounterPool::AllFour
                    } else {
                        EncounterPool::Standard
                    };
                    Request::Encounter(pool, None)
                }
                _ => return Err(Error::Unexpected),
            });
        }
        Refresh => match view {
            D::Chimeras(_) => A::Reroll(Reroll::Chimeras),
            D::Encounters { options, pool, .. } => {
                return Ok(Request::Encounter(pool, Some(options)));
            }
            D::RefreshableSupply(groups) => {
                return Ok(Request::Supply {
                    count: groups.first().ok_or(Error::Unexpected)?.equipment.len(),
                    refresh: true,
                });
            }
            _ => return Err(Error::Unexpected),
        },
        RefreshSlot(i) => return Ok(Request::Replace(i)),
        OpenSpotlight(mode) => return Ok(Request::Spotlight(mode)),
        Choose(index) if matches!(view, D::Encounters { .. }) => A::ChooseEncounter {
            index,
            seed: seed(),
        },
        Choose(index) => A::Choose(index),
        ChooseSpotlight { index, unit } => A::ChooseSpotlight { index, unit },
        CancelSpotlightReselection => A::CancelSpotlightReselection,
        ReturnToPreparation => A::ReturnToPreparation,
        ReturnToSelection => A::ReturnToSelection,
        OpenCrystal(id) => A::OpenCrystal(id),
        Shop(trade) => A::Shop(trade),
        Gear(gear) => A::Gear(gear),
        Lineup(change) => A::Lineup(change),
        Aha(gear) => A::Aha(gear),
        UseGardenItem { item, target } => A::UseGardenItem { item, target },
        Wait(ms) => A::Wait(ms),
        SkipBattle => A::SkipBattle,
        Start if session.route().current().kind == NodeKind::Encounter => {
            return Err(Error::Unexpected);
        }
        Start => A::Start { seed: seed() },
        Restart => A::Restart,
        Pause => A::Pause,
        Reenter => A::Reenter { seed: seed() },
        RefreshTreasury => A::RefreshTreasury,
        ClaimTreasury if matches!(view, D::ChamberTreasury(_)) => A::ClaimChamber,
        ClaimTreasury if run.companion.treasury().is_some() => A::TeaBreak(rewards),
        ClaimTreasury => return Err(Error::Unexpected),
        TeaBreak | TeaOption(_) if run.companion.treasury().is_some() => {
            return Err(Error::Unexpected);
        }
        TeaBreak | TeaOption(crate::companion::TeaOption::Event)
            if run.companion.waiting_for_mimic() =>
        {
            A::RevealMimic
        }
        TeaBreak => A::TeaBreak(rewards),
        TeaOption(choice) => A::TeaOption(choice, rewards),
        Finish {
            attempt,
            result,
            progress,
            report,
            drops,
        } => {
            *rewards = drops;
            A::Finish {
                attempt,
                result,
                progress,
                report,
                drops: rewards,
            }
        }
    };
    Ok(Request::Command(action))
}

fn replacement(
    game: &DecisionSession,
    index: usize,
    below: impl FnMut(usize) -> usize,
) -> Result<Reroll<'static>, Error> {
    Ok(match game.decision().1 {
        Decision::InvestmentSlots { .. } => Reroll::InvestmentSlot {
            index,
            replacement: game
                .draw_investment_replacement(index, |_| 1, below)
                .map_err(Error::Investment)?,
        },
        Decision::Spotlights { .. } => Reroll::Spotlight {
            index,
            replacement: game
                .draw_s2_spotlight_replacement(index, below)
                .map_err(|e| Error::Action(ActionError::Spotlight(e)))?,
        },
        _ => return Err(Error::Unexpected),
    })
}

const QUALITIES: [InvestmentQuality; 3] = [
    InvestmentQuality::Silver,
    InvestmentQuality::Gold,
    InvestmentQuality::Prismatic,
];

// 试抽固定取首项。品质未确定时检查每个可抽的池，保留会话的全部随机流。
pub(super) fn validate(game: &DecisionSession, op: &Operation) -> Result<(), Error> {
    let mut rewards = Vec::new();
    match request(game, op.clone(), &mut rewards, || 0)? {
        Request::Command(action) => game.check_command(action).map_err(Error::Action),
        Request::Spotlight(mode) => {
            game.can_offer_spotlights(mode)
                .then_some(())
                .ok_or(Error::Action(ActionError::Spotlight(
                    crate::spotlight::SpotlightError::Unavailable,
                )))
        }
        Request::Investments(fixed) => {
            for &quality in fixed.as_ref().map_or(&QUALITIES[..], std::slice::from_ref) {
                game.draw_investments(quality, |_| 1, |_| 0)
                    .map_err(Error::Investment)?;
            }
            Ok(())
        }
        Request::Encounter(pool, previous) => game
            .check_command(encounter(game, pool, previous, |_| 0)?)
            .map_err(Error::Action),
        Request::Supply { .. } => supply_pool(game.session().run()).map(|_| ()),
        Request::Replace(i) => replacement(game, i, |_| 0).map(|_| ()),
        Request::Mining | Request::Crystal(_) => Ok(()),
    }
}

pub(super) fn apply(
    game: &mut DecisionSession,
    op: Operation,
    rng: &mut Draws,
) -> Result<ActionResult, Error> {
    let mut rewards = Vec::new();
    let session = game.session();
    let run = session.run();
    let action = match request(game, op, &mut rewards, || rng.battle_seed())? {
        Request::Command(mut action) => {
            if let A::TeaBreak(drops) | A::TeaOption(_, drops) = &mut action {
                **drops = if let Some(vault) = run.companion.treasury() {
                    vault
                        .ores
                        .into_iter()
                        .map(|q| loot::crystal(run, q, rng))
                        .collect()
                } else {
                    loot::reward_node(run, session.route().current().key, true, rng)
                };
            }
            action
        }
        Request::Spotlight(mode) => A::Offer(Offer::Spotlights {
            mode,
            options: game
                .draw_s2_spotlights(mode, |n| rng.below(n))
                .map_err(|e| Error::Action(ActionError::Spotlight(e)))?,
        }),
        Request::Crystal(fixed) => {
            use CrystalQuality::*;
            let quality = fixed.unwrap_or_else(|| rng.pick(&[White, Blue, Gold]));
            A::Drop(loot::crystal(run, quality, rng))
        }
        Request::Mining => A::Mining {
            rare: rng.below(100) == 0,
        },
        Request::Investments(fixed) => {
            let quality = fixed.unwrap_or_else(|| rng.pick(&QUALITIES));
            A::Offer(Offer::InvestmentSlots {
                options: game
                    .draw_investments(quality, |_| 1, |n| rng.below(n))
                    .map_err(Error::Investment)?,
                base_refreshes_per_slot: u8::from(run.account.investment_refresh),
            })
        }
        Request::Supply { count, refresh } => return supply(game, count, refresh, rng),
        Request::Encounter(pool, previous) => encounter(game, pool, previous, |n| rng.below(n))?,
        Request::Replace(i) => A::Reroll(replacement(game, i, |n| rng.below(n))?),
    };
    game.step(game.decision().0, action, |n| rng.below(n))
        .map_err(Error::Action)
}
#[test]
fn only_third_plane_diamond_supply_can_roll_crown_and_emblems() {
    use crate::generated_run_catalog::STAR_EMBLEMS;
    for plane in 1..=3 {
        for (i, id) in [350601, 350602].into_iter().enumerate() {
            assert_eq!(
                diamond_supply(plane, |n| {
                    assert_eq!(n, if plane == 3 { 4 } else { 2 });
                    i
                }),
                id
            );
        }
    }
    assert_eq!(diamond_supply(3, |_| 2), crate::items::WEALTH_DIAMOND);
    for (index, &id) in STAR_EMBLEMS.iter().enumerate() {
        let mut draws = [(4, 3), (STAR_EMBLEMS.len(), index)].into_iter();
        assert_eq!(
            diamond_supply(3, |n| {
                let (size, value) = draws.next().unwrap();
                assert_eq!(size, n);
                value
            }),
            id
        );
        assert!(draws.next().is_none());
    }
}
