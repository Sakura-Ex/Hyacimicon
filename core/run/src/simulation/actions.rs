pub(crate) mod loot;
use super::{ActionError, ActionResult, Decision, DecisionSession, Draws, Error, State, Stream};
use crate::{
    Position, UnitId,
    environment::InvestmentQuality,
    items::{CrystalDrop, CrystalId},
    route::{
        NodeKind, NodeResult, SupplyOption,
        session::{Action as A, AttemptId, BattleReport, EncounterPool},
    },
    spotlight::SpotlightMode,
    traits::TraitId,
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
    Buy(usize),
    /// 选中奇美拉并消耗匹配的奇美拉投影仪或零食。
    UseGardenItem {
        item: crate::items::ConsumableId,
        target: crate::traits::Chimera,
    },
    /// 本节点首次开店时揭示货位。
    OpenTrailblaze,
    BuyTrailblaze(usize),
    /// 购买当前黑市的一组招牌或轮换商品。
    BuyJade(crate::traits::JadeSku),
    /// 解锁三星黑市后免费重抽轮换商品。
    RefreshJade,
    CloseTrailblaze,
    BuyAha,
    /// 将专属栏的一件装备穿给阿哈。
    EquipAha(crate::items::AhaEquipmentId),
    /// 将专属栏的一件装备穿给普通角色，需持有独乐乐不如众乐乐。
    EquipAhaOnCharacter {
        instance: crate::items::AhaEquipmentId,
        unit: UnitId,
    },
    UseAhaWrench(crate::items::ConsumableId),
    UseAhaPrivilege {
        card: crate::items::ConsumableId,
        target: crate::items::AhaEquipmentId,
    },
    ViewAhaFurnace {
        furnace: crate::items::ConsumableId,
        target: crate::items::AhaEquipmentId,
    },
    UseAhaFurnace {
        furnace: crate::items::ConsumableId,
        target: crate::items::AhaEquipmentId,
        choice: usize,
    },
    BuyXp,
    RefreshShop,
    LockShop(bool),
    Sell(UnitId),
    /// 出售指定实例的部品栏装备。
    SellEquipment(u32),
    /// 消耗指定种类的投影仪复制目标角色。
    UseProjector {
        kind: crate::items::ProjectorKind,
        target: UnitId,
    },
    /// 优先用精密扳手卸下指定角色的装备。
    UseWrench(UnitId),
    /// 用普通冶金炉重铸部品栏装备或指定角色穿戴的装备。
    UseFurnace(crate::items::ReforgeTarget),
    /// 从该角色的推荐装备中抽取四件，使用 Choose 选一件放入部品栏。
    UseLuckyToken(UnitId),
    /// 使用部品栏中两件装备的实例编号合成。
    CombineInBag(u32, u32),
    Swap(Position, Position),
    Equip {
        instance: u32,
        unit: UnitId,
    },
    ViewBox(Position),
    ChooseBox(Position, usize),
    /// 消耗指定普通特权卡升级装备，产物回到部品栏。
    UsePrivilege {
        card: crate::items::ConsumableId,
        instance: u32,
    },
    /// 将一张符合条件的卡转化为场上白厄的永久薪火。
    SacrificeToPhainon {
        owner: UnitId,
        source: UnitId,
    },
    /// 为梦境交织指定两位场上舞伴。
    ChooseDancePartners {
        first: UnitId,
        second: UnitId,
    },
    /// 任命一名前台角色为巡海游侠。
    ChooseRanger {
        target: UnitId,
    },
    ChooseImbibitorTrait(TraitId),
    /// 为持有从师的场上角色指定另一名场上角色为师父。
    ChooseMentor {
        student: UnitId,
        mentor: UnitId,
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
            OpenTrailblaze | BuyTrailblaze(_) | RefreshJade | BuyJade(_) | Buy(_) | BuyXp
            | BuyAha | RefreshShop | Wait(_) => Stream::Shop,
            _ => Stream::Settlement,
        }
    }
}

fn encounter(
    game: &DecisionSession,
    pool: EncounterPool,
    previous: Option<[u8; 2]>,
    rng: &mut Draws,
) -> Result<[u8; 2], Error> {
    let pairs: Vec<_> = pool
        .pairs_for(
            game.session().run(),
            game.session().route().plane(),
            previous,
        )
        .collect();
    if pairs.is_empty() {
        Err(Error::Action(ActionError::InvalidEncounter))
    } else {
        Ok(rng.pick(&pairs))
    }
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

fn supply(
    game: &mut DecisionSession,
    count: usize,
    refresh: bool,
    rng: &mut Draws,
) -> Result<ActionResult, Error> {
    use super::opening::{BASIC, GEAR, ROLES};
    use crate::generated_run_catalog::economy::{BASE_SUPPLY_GROUPS, EXTRA_SUPPLY_GROUPS};
    const MAX_GROUPS: usize = BASE_SUPPLY_GROUPS + EXTRA_SUPPLY_GROUPS;
    let session = game.session();
    let size = session
        .run()
        .effects
        .supply_group_count(session.run().account.extra_supply);
    let companion = &session.run().companion;
    let run = session.run();
    let roles: Vec<_> = if let Some(tier) = companion.supply_cost() {
        run.recruitable(tier as u8, if tier == 1 { 3 } else { 1 })
            .collect()
    } else {
        ROLES
            .iter()
            .filter_map(|&id| run.catalog().s2_character(id))
            .filter(|&id| companion.effect() != 109004 || Some(id) != run.traits.single_star_aha())
            .collect()
    };
    if roles.len() < size {
        return Err(Error::Unexpected);
    }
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
        A::RefreshSupply(&groups)
    } else if run.account.group_refresh {
        A::OfferRefreshableSupply(&groups)
    } else {
        A::OfferSupply(&groups)
    };
    game.step(game.decision().0, action, |n| rng.below(n))
        .map_err(Error::Action)
}

pub(super) fn apply(
    game: &mut DecisionSession,
    op: Operation,
    rng: &mut Draws,
) -> Result<ActionResult, Error> {
    use Operation::*;
    let (id, view) = game.decision();
    let mut rewards = Vec::new();
    let action = match op {
        SetDifficulty(_) => return Err(Error::Unexpected),
        Reveal => match view {
            Decision::NeedSpotlightReselection(handle) => {
                let mode = game.session().run().triggered_spotlight_mode(handle);
                A::OfferSpotlights {
                    mode,
                    options: game
                        .draw_s2_spotlights(mode, |n| rng.below(n))
                        .map_err(|e| Error::Action(ActionError::Spotlight(e)))?,
                }
            }
            Decision::InvestmentCrystal(request) => {
                A::Drop(loot::crystal(game.session().run(), request.quality, rng))
            }
            Decision::Loot { .. } => {
                use crate::items::CrystalQuality::*;
                let quality = rng.pick(&[White, Blue, Gold]);
                A::Drop(loot::crystal(game.session().run(), quality, rng))
            }
            Decision::Mining { .. } => A::Mining {
                rare: rng.below(100) == 0,
            },
            Decision::NeedInvestments { requirements, .. } => {
                use InvestmentQuality::*;
                let quality = match requirements {
                    Some(req) => req.qualities[0],
                    None => rng.pick(&[Silver, Gold, Prismatic]),
                };
                let options = game
                    .draw_investments(quality, |_| 1, |n| rng.below(n))
                    .map_err(Error::Investment)?;
                A::OfferInvestmentSlots {
                    options,
                    base_refreshes_per_slot: u8::from(
                        game.session().run().account.investment_refresh,
                    ),
                }
            }
            Decision::NeedSupply {
                equipment_per_group,
            } => return supply(game, equipment_per_group.unwrap_or(1), false, rng),
            Decision::Preparation
                if game.session().route().current().kind == NodeKind::Encounter =>
            {
                let pool = if game.session().run().account.risk_hedge {
                    EncounterPool::AllFour
                } else {
                    EncounterPool::Standard
                };
                A::OfferEncounters {
                    options: encounter(game, pool, None, rng)?,
                    pool,
                    refreshable: game.session().run().account.group_refresh,
                }
            }
            _ => return Err(Error::Unexpected),
        },
        Refresh => match view {
            Decision::Chimeras(_) => A::RefreshChimeras,
            Decision::Encounters { options, pool, .. } => {
                A::RefreshEncounters(encounter(game, pool, Some(options), rng)?)
            }
            Decision::RefreshableSupply(groups) => {
                return supply(game, groups[0].equipment.len(), true, rng);
            }
            _ => return Err(Error::Unexpected),
        },
        RefreshSlot(index) => match view {
            Decision::InvestmentSlots { .. } => A::RefreshInvestmentSlot {
                index,
                replacement: game
                    .draw_investment_replacement(index, |_| 1, |n| rng.below(n))
                    .map_err(Error::Investment)?,
            },
            Decision::Spotlights { .. } => A::RefreshSpotlight {
                index,
                replacement: game
                    .draw_s2_spotlight_replacement(index, |n| rng.below(n))
                    .map_err(|e| Error::Action(ActionError::Spotlight(e)))?,
            },
            _ => return Err(Error::Unexpected),
        },
        OpenSpotlight(mode) => A::OfferSpotlights {
            mode,
            options: game
                .draw_s2_spotlights(mode, |n| rng.below(n))
                .map_err(|e| Error::Action(ActionError::Spotlight(e)))?,
        },
        ClaimTreasury if matches!(view, Decision::Preparation) => {
            let run = game.session().run();
            let vault = run.companion.treasury().ok_or(Error::Unexpected)?;
            rewards = vault
                .ores
                .into_iter()
                .map(|q| loot::crystal(run, q, rng))
                .collect();
            A::TeaBreak(&mut rewards)
        }
        TeaBreak | TeaOption(_) => {
            let session = game.session();
            if !reveals_mimic(session, &op) {
                rewards =
                    loot::reward_node(session.run(), session.route().current().key, true, rng);
            }
            command(game, op, &mut rewards, || {
                unreachable!("tea uses no battle seed")
            })?
        }
        other => command(game, other, &mut rewards, || rng.battle_seed())?,
    };
    game.step(id, action, |n| rng.below(n))
        .map_err(Error::Action)
}

fn reveals_mimic(session: &crate::route::session::MatchSession, op: &Operation) -> bool {
    matches!(
        op,
        Operation::TeaBreak | Operation::TeaOption(crate::companion::TeaOption::Event)
    ) && session.run().companion.waiting_for_mimic()
}

// 已知参数的指令由查询和提交共用。只有正式签发战斗时才从会话取种子。
pub(super) fn command<'a>(
    game: &DecisionSession,
    op: Operation,
    rewards: &'a mut Vec<CrystalDrop>,
    seed: impl FnOnce() -> u64,
) -> Result<A<'a>, Error> {
    use Operation::*;
    let view = game.decision().1;
    Ok(match op {
        Reveal | Refresh | RefreshSlot(_) | OpenSpotlight(_) | SetDifficulty(_) => {
            return Err(Error::Unexpected);
        }
        Choose(index) if matches!(view, Decision::Encounters { .. }) => A::ChooseEncounter {
            index,
            seed: seed(),
        },
        Choose(index) => A::Choose(index),
        ChooseSpotlight { index, unit } => A::ChooseSpotlight { index, unit },
        CancelSpotlightReselection => A::CancelSpotlightReselection,
        ReturnToPreparation => A::ReturnToPreparation,
        ReturnToSelection => A::ReturnToSelection,
        OpenCrystal(x) => A::OpenCrystal(x),
        Buy(i) => A::Buy(i),
        UseGardenItem { item, target } => A::UseGardenItem { item, target },
        OpenTrailblaze => A::OpenTrailblaze,
        BuyTrailblaze(i) => A::BuyTrailblaze(i),
        BuyJade(sku) => A::BuyJade(sku),
        RefreshJade => A::RefreshJade,
        CloseTrailblaze => A::CloseTrailblaze,
        EquipAha(id) => A::EquipAha(id),
        EquipAhaOnCharacter { instance, unit } => A::EquipAhaOnCharacter { instance, unit },
        UseAhaWrench(id) => A::UseAhaWrench(id),
        UseAhaPrivilege { card, target } => A::UseAhaPrivilege { card, target },
        ViewAhaFurnace { furnace, target } => A::ViewAhaFurnace { furnace, target },
        UseAhaFurnace {
            furnace,
            target,
            choice,
        } => A::UseAhaFurnace {
            furnace,
            target,
            choice,
        },
        BuyAha => A::BuyAha,
        BuyXp => A::BuyXp,
        RefreshShop => A::RefreshShop,
        LockShop(x) => A::LockShop(x),
        Sell(x) => A::Sell(x),
        SellEquipment(id) => A::SellEquipment(id),
        UseWrench(unit) => A::UseWrench(unit),
        UseFurnace(target) => A::UseFurnace(target),
        UseLuckyToken(unit) => A::UseLuckyToken(unit),
        CombineInBag(first, second) => A::CombineInBag(first, second),
        UseProjector { kind, target } => A::UseProjector { kind, target },
        Swap(a, b) => A::Swap(a, b),
        Equip { instance, unit } => A::Equip { instance, unit },
        ViewBox(p) => A::ViewBox(p),
        ChooseBox(p, i) => A::ChooseBox(p, i),
        UsePrivilege { card, instance } => A::UsePrivilege { card, instance },
        SacrificeToPhainon { owner, source } => A::SacrificeToPhainon { owner, source },
        ChooseDancePartners { first, second } => A::ChooseDancePartners { first, second },
        ChooseRanger { target } => A::ChooseRanger { target },
        ChooseImbibitorTrait(t) => A::ChooseImbibitorTrait(t),
        ChooseMentor { student, mentor } => A::ChooseMentor { student, mentor },
        Wait(ms) => A::Wait(ms),
        SkipBattle => A::SkipBattle,
        Start if game.session().route().current().kind == NodeKind::Encounter => {
            return Err(Error::Unexpected);
        }
        Start => A::Start { seed: seed() },
        Restart => A::Restart,
        Pause => A::Pause,
        Reenter => A::Reenter { seed: seed() },
        RefreshTreasury => A::RefreshTreasury,
        ClaimTreasury if matches!(view, Decision::ChamberTreasury(_)) => A::ClaimChamber,
        ClaimTreasury if game.session().run().companion.treasury().is_some() => {
            A::TeaBreak(rewards)
        }
        ClaimTreasury => return Err(Error::Unexpected),
        TeaBreak | TeaOption(_) if game.session().run().companion.treasury().is_some() => {
            return Err(Error::Unexpected);
        }
        TeaBreak | TeaOption(_) if reveals_mimic(game.session(), &op) => A::RevealMimic,
        TeaBreak => A::TeaBreak(rewards),
        TeaOption(option) => A::TeaOption(option, rewards),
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
    })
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
