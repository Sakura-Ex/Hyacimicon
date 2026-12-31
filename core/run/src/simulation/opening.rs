use super::{DecisionSession, Draws, Error, MatchSession, PortalId};
use crate::{
    CharacterCatalog, CharacterSpec, CrystalQuality, CrystalReward, EquipmentCatalog, Layout,
    Position, ReforgePool, StandardOpening,
    environment::*,
    generated_run_catalog::{self as data, STAR_EMBLEMS},
    spotlight::SpotlightRules,
};
use std::sync::{Arc, LazyLock};

// GridFightSeasonPortal 4.8.0 S2 IfInBook。
const PORTALS: [PortalId; 72] = [
    PortalId(101),
    PortalId(102),
    PortalId(103),
    PortalId(104),
    PortalId(105),
    PortalId(106),
    PortalId(107),
    PortalId(108),
    PortalId(109),
    PortalId(110),
    PortalId(111),
    PortalId(112),
    PortalId(113),
    PortalId(114),
    PortalId(115),
    PortalId(116),
    PortalId(117),
    PortalId(118),
    PortalId(119),
    PortalId(120),
    PortalId(121),
    PortalId(122),
    PortalId(123),
    PortalId(124),
    PortalId(131),
    PortalId(132),
    PortalId(133),
    PortalId(134),
    PortalId(135),
    PortalId(136),
    PortalId(137),
    PortalId(138),
    PortalId(144),
    PortalId(145),
    PortalId(146),
    PortalId(147),
    PortalId(149),
    PortalId(150),
    PortalId(151),
    PortalId(152),
    PortalId(2101),
    PortalId(2102),
    PortalId(2103),
    PortalId(2104),
    PortalId(2105),
    PortalId(2107),
    PortalId(2108),
    PortalId(2109),
    PortalId(2110),
    PortalId(2111),
    PortalId(2112),
    PortalId(2113),
    PortalId(2114),
    PortalId(2115),
    PortalId(2116),
    PortalId(2117),
    PortalId(2118),
    PortalId(2119),
    PortalId(2201),
    PortalId(2202),
    PortalId(2203),
    PortalId(2204),
    PortalId(2205),
    PortalId(2206),
    PortalId(2207),
    PortalId(2208),
    PortalId(2209),
    PortalId(2210),
    PortalId(2211),
    PortalId(2212),
    PortalId(2213),
    PortalId(2214),
];
pub(super) fn offer(exclude: &[PortalId], rng: &mut Draws) -> [PortalId; 3] {
    let pool: Vec<_> = PORTALS
        .into_iter()
        .filter(|p| !exclude.contains(p))
        .collect();
    rng.distinct(&pool)
}

use crate::generated_run_catalog::ROLES_BY_COST as TIERS;
pub(super) static ROLES: LazyLock<Vec<u32>> = LazyLock::new(|| TIERS.concat());
static CATALOG: LazyLock<Arc<CharacterCatalog>> = LazyLock::new(|| catalog(false));
static WISH_CATALOG: LazyLock<Arc<CharacterCatalog>> = LazyLock::new(|| catalog(true));

// 两份静态表共享同一套角色、羁绊和花园编号，愿力仅改变幻月游戏的最后一档。
fn catalog(wish: bool) -> Arc<CharacterCatalog> {
    let mut catalog =
        CharacterCatalog::new(TIERS.map(|tier| vec![CharacterSpec { max_stars: 3 }; tier.len()]));
    catalog.bind_s2_roles(&ROLES).unwrap();
    super::traits::register(&mut catalog, wish);
    Arc::new(catalog)
}

pub(super) use crate::generated_run_catalog::BASIC_EQUIPMENT as BASIC;
pub(super) struct Gear {
    pub advanced: Vec<u32>,
    catalog: Arc<EquipmentCatalog>,
}
pub(super) static GEAR: LazyLock<Gear> = LazyLock::new(|| {
    let (advanced, privilege): (Vec<_>, Vec<_>) = data::PRIVILEGE_UPGRADES.iter().copied().unzip();
    let upgrades = data::PRIVILEGE_UPGRADES.iter().copied().collect();
    let pool = ReforgePool::new(
        BASIC.to_vec(),
        advanced.clone(),
        privilege,
        STAR_EMBLEMS.to_vec(),
        [350601, 350602],
    );
    Gear {
        advanced,
        catalog: EquipmentCatalog::s2(pool, upgrades).into(),
    }
});

// 4.8 GridFightAffixConfig。2004 已从新局移除，旧记录仍可回放。
static OTHER_AFFIXES: LazyLock<Vec<u32>> = LazyLock::new(|| {
    (2002..=4041)
        .filter(|&id| id != 2004 && check_enemy_affix(id).is_ok())
        .collect()
});

/// 同一组无放回预抽结果。低难度跳过恶意狂化，按原顺序补位，切换难度不重抽。
#[derive(Clone, Copy)]
pub(super) struct AffixRoll {
    pub(super) all: [u32; 4],
    lower: [u32; 3],
}

impl AffixRoll {
    pub(super) fn visible(&self, difficulty: crate::Difficulty) -> &[u32] {
        let pool: &[u32] = if difficulty.has_fury() {
            &self.all
        } else {
            &self.lower
        };
        &pool[..difficulty.affix_count()]
    }
}

pub(super) fn roll_affixes(rng: &mut Draws) -> AffixRoll {
    let first = if rng.below(5) == 0 {
        rng.pick(&[1006, 1007, 1008, 1009])
    } else {
        rng.pick(&[1001, 1002, 1003, 1004, 1005])
    };
    let [b, c, d] = rng.distinct(&OTHER_AFFIXES);
    let all = [first, b, c, d];
    // 四条互异，至多过滤一条。A6 及以下最多展示三条。
    let mut available = all
        .into_iter()
        .filter(|&id| id != crate::affix::MALICIOUS_FURY.0);
    let lower = std::array::from_fn(|_| available.next().expect("three eligible affixes"));
    AffixRoll { all, lower }
}
fn inputs(selected: PortalId, id: PortalId, rng: &mut Draws) -> EnvironmentInputs {
    let mut input = EnvironmentInputs {
        equipment: GEAR.catalog.clone(),
        blue_ocean_result: (selected != id).then_some(id.0),
        unused_refreshes: Some(UnusedRefreshes::Carry),
        concept_balance: Some(ConceptBalance::AddToStandard),
        ..Default::default()
    };
    let character = |role| CATALOG.s2_character(role).unwrap();
    match id.0 {
        103 => {
            use CrystalQuality::*;
            // 玩家回忆的三位面品质，待实测复核。
            input.crystal_qualities = Some([Blue, Blue, Gold])
        }
        109 => input.recruit = Some(character(rng.pick(TIERS[3]))),
        115 | 116 => {
            input.peppy = Some(PeppyReplay {
                emblems: rng.distinct(STAR_EMBLEMS),
                transfer_on_entry: [None; 3],
            })
        }
        118 => {
            let emblem = rng.pick(STAR_EMBLEMS);
            let members: Vec<_> = data::star_emblem(emblem)
                .unwrap()
                .members
                .iter()
                .filter_map(|&r| CATALOG.s2_character(r))
                .collect();
            input.contract = Some(ContractDraws {
                emblem,
                boss_recruits: [3, 4, 5].map(|cap| {
                    let available: Vec<_> = members
                        .iter()
                        .copied()
                        .filter(|&id| CATALOG.get(id).base_cost <= cap)
                        .collect();
                    rng.pick(&available)
                }),
            })
        }
        133 => input.hero = Some(character(rng.pick(TIERS[4]))),
        134 => {
            // 4.8 玩家见过的两份完整礼物，暂按等权抽取。
            use crate::{
                Consumable::PerfectProjector,
                EquipmentBoxKind::Hiring,
                items::{DICE, WEALTH_DIAMOND},
            };
            use CrystalReward::{Coins, Equipment, Item};
            input.gift_contents = Some(if rng.below(2) == 0 {
                Box::new([Coins(20), Equipment(WEALTH_DIAMOND)])
            } else {
                Box::new([
                    CrystalReward::Box(Hiring(5)),
                    CrystalReward::Box(Hiring(5)),
                    Item(PerfectProjector),
                    Equipment(DICE),
                ])
            });
        }
        // 成长数值暂按试算，详见 simulation.md。
        136 | 137 => {
            let pool = if id.0 == 136 { &DPS[..] } else { TIERS[1] };
            input.growth_replay = Some(GrowthReplay {
                recruit: character(rng.pick(pool)),
                start: GrowthStart::Opening,
                gains: (0..20)
                    .map(|_| GrowthGain {
                        property: rng.pick(&[
                            GrowthProperty::ExtraAttackAddedRatio1,
                            GrowthProperty::ExtraSpeedAddedRatio1,
                        ]),
                        micros: 10000,
                    })
                    .collect(),
            })
        }

        _ => {}
    }
    input
}

fn lineup<const N: usize>(
    roles: [u32; N],
    account: super::RunAccount,
    moon: crate::MoonRoute,
) -> StandardOpening<N> {
    let mut front = 0;
    let mut back = crate::FRONT_SLOTS;
    let mut index = 0;
    StandardOpening {
        catalog: if moon == crate::MoonRoute::Wish {
            WISH_CATALOG.clone()
        } else {
            CATALOG.clone()
        },
        layout: Layout {
            offers: 5,
            field: 13,
            bench: 9,
        },
        starting_hp: 100,
        bonuses: crate::OpeningBonuses {
            coin_blessing_unlocked: account.coin_blessing,
            cleared_first_plane_last_run: account.cleared_first_plane_last_run,
        },
        lineup: roles.map(|role| {
            let pos = if index >= 3 {
                Position::Bench(0)
            } else if currency_wars_rules::requires_back_row(role) {
                back += 1;
                Position::Field(back - 1)
            } else {
                front += 1;
                Position::Field(front - 1)
            };
            index += 1;
            (CATALOG.s2_character(role).unwrap(), pos)
        }),
    }
}

pub(super) fn start(
    owner: super::StepKey,
    stage: crate::DifficultyStage,
    (options, index): ([PortalId; 3], usize),
    account: super::RunAccount,
    (plan, moon): (Arc<crate::opponents::Plan>, crate::MoonRoute),
    affixes: &[u32],
    rng: &mut Draws,
) -> Result<DecisionSession, Error> {
    let selected = *options
        .get(index)
        .ok_or(Error::Action(super::ActionError::InvalidChoice))?;
    let id = if selected.0 == 113 {
        let pool: Vec<_> = PORTALS.into_iter().filter(|p| *p != selected).collect();
        rng.pick(&pool)
    } else {
        selected
    };
    let mut input = inputs(selected, id, rng);
    input.enemy_affixes = Some(affixes.into());
    if id.0 == 146 && !affixes.is_empty() {
        input.disabled_affix = Some(rng.pick(&affixes[absorbed_prefix(affixes)..]));
    }
    // 待选和确认都限定在本次调用内，外部的输入序号由 RunSession 核对。
    let mut selection = EnvironmentSelection::new(owner.0, 2, options.map(PortalId::number))
        .map_err(Error::Environment)?;
    let action = EnvironmentAction {
        selection_id: owner.0,
        revision: 0,
        option_id: index as u8,
    };
    let (mut run, mut route) = if id.0 == 144 {
        let opening = lineup::<3>(rng.distinct(TIERS[2]), account, moon);
        selection.choose_inner(action, &opening, &input, Some((stage, moon)), |n| {
            rng.below(n)
        })
    } else {
        let roles = if let Some((pack, _)) = data::concept_pack(id.0) {
            let [a, b] = pack.roles;
            let extra: Vec<_> = TIERS[0]
                .iter()
                .copied()
                .filter(|r| !pack.roles.contains(r))
                .collect();
            let [c, d] = rng.distinct(&extra);
            [a, b, c, d]
        } else if rng.below(2) == 0 {
            let [a, b] = rng.distinct(TIERS[0]);
            let [c, d] = rng.distinct(TIERS[1]);
            [a, b, c, d]
        } else {
            let [a, b, c] = rng.distinct(TIERS[0]);
            [a, b, c, rng.pick(TIERS[2])]
        };
        selection.choose_inner(
            action,
            &lineup(roles, account, moon),
            &input,
            Some((stage, moon)),
            |n| rng.below(n),
        )
    }
    .map_err(Error::Environment)?;
    run.account = account;
    run.set_health_bonuses(account.long_campaign, account.insurance);
    run.set_streak_bonuses(crate::StreakBonuses {
        claims_business: account.claims_business,
        fantastic_animals: account.fantastic_animals,
    });
    if account.long_campaign {
        run.add_crystal(
            CrystalQuality::Blue,
            [CrystalReward::Equipment(rng.pick(&BASIC))],
        );
    }
    route.reveal_opponents(&mut run, plan);
    run.companion.prepare_turbulence(&mut |n| rng.below(n));
    run.start_welt(&mut |n| rng.below(n));
    run.start_apprentice();
    run.enable_character_offers();
    run.enable_s2_trailblaze_shop();
    assert!(run.enable_aha(CATALOG.s2_trait(200702).unwrap(), |n| rng.below(n)));
    // 4.8 图鉴给出五、六欢愉的商品档位。第五格暂按以下相对权重抽取。
    let five = crate::AhaShopWeights {
        character: 6,
        basic: 2,
        advanced: 1,
        basic_box: 1,
        wrench: 1,
        furnace: 1,
        privilege_card: 0,
    };
    run.set_aha_shop_weights(
        five,
        crate::AhaShopWeights {
            character: 5,
            basic: 1,
            advanced: 2,
            privilege_card: 1,
            ..five
        },
    );
    run.enable_imbibitor(
        CATALOG.s2_character(121302).unwrap(),
        [200602, 200402, 201002, 200802].map(|n| CATALOG.s2_trait(n).unwrap()),
    );
    // 幻乐之主只占一份库存，随升费切换实际角色和费用。
    assert!(run.enable_moon_lord(crate::MoonLordRules::new(
        CATALOG.s2_character(151112).unwrap(),
        CATALOG.s2_trait(200702).unwrap(),
        CATALOG.s2_trait(100302).unwrap(),
    )));
    run.enable_spotlights(SpotlightRules {
        extended_discount: account.extended_discount,
        reselection: account.spotlight_reselection,
        great_victory: account.great_victory,
    });
    if matches!(run.companion.effect(), 106005 | 106006) {
        // GridFightOrb 122007 -> 22007，开矿才触发金垃圾袋的金币与累计奖励。
        run.add_crystal(
            CrystalQuality::Gold,
            [CrystalReward::Equipment(data::GOLD_TRASH)],
        );
    }
    run.begin_contract(&mut |n| rng.below(n));
    run.draw_templates(&mut |n| rng.below(n));
    if moon != crate::MoonRoute::Experience {
        enable_moon(&mut run, moon, &mut |n| rng.below(n));
    }
    Ok(MatchSession::new(run, route)
        .map_err(Error::Route)?
        .into_decisions(|n| rng.below(n)))
}

// GridFightTraitBonus 10030211 -> 23161..23170 -> 123151..123160 -> 23151..23160。
// 21060 取本地整局记录的两本五费聘用书。角色和星徽在开局封存，开矿才入账。
fn enable_moon(run: &mut crate::RunState, moon: crate::MoonRoute, draw: crate::effect::Draw<'_>) {
    use crate::{Consumable as I, CrystalReward as R, EquipmentBoxKind as BoxKind};
    if moon == crate::MoonRoute::Wish {
        let mut role = |cost| {
            R::Character(
                crate::sampling::pick(run.characters_at_cost(cost), draw)
                    .expect("S2 character tier"),
            )
        };
        let aha = R::Character(run.catalog().s2_character(151112).unwrap());
        let rewards: [Box<[R]>; 10] = [
            Box::new([R::Coins(3)]),
            Box::new([role(1), role(2), role(3)]),
            Box::new([role(4), R::Coins(2), R::Item(I::Furnace)]),
            Box::new([R::Box(BoxKind::Basic), R::Coins(3)]),
            Box::new([R::Box(BoxKind::Hiring(5)), R::Box(BoxKind::Hiring(5))]),
            Box::new([
                R::SpotlightCredits {
                    changes: 1,
                    refreshes: 8,
                },
                R::Equipment(STAR_EMBLEMS[draw(STAR_EMBLEMS.len())]),
            ]),
            Box::new([
                R::Item(I::PrivilegeCard),
                R::Box(BoxKind::Basic),
                R::Item(I::Furnace),
            ]),
            Box::new([R::Equipment(crate::items::WEALTH_DIAMOND)]),
            Box::new([R::Coins(30), R::Box(BoxKind::Privilege)]),
            Box::new([R::Coins(99), aha.clone(), aha.clone(), aha]),
        ];
        assert!(run.enable_wish(run.catalog().s2_trait(100302).unwrap(), rewards));
    }
    run.enable_moon_game(moon);
}

#[cfg(test)]
pub(crate) fn s2_fixture() -> crate::RunState {
    fixture(&CATALOG)
}

#[cfg(test)]
fn fixture(catalog: &Arc<CharacterCatalog>) -> crate::RunState {
    use crate::{CardPool, Health, RunState};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        CardPool::new(Arc::clone(catalog)),
    )
    .with_equipment_catalog(GEAR.catalog.clone());
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    assert!(run.set_shop_progress(10, 0));
    run
}

#[cfg(test)]
mod fury;
#[cfg(test)]
mod moon;

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn fixed_rewards_follow_plane_limits_and_grant_whole_gifts() {
        use crate::{
            BenchOccupant, EquipmentBoxKind, ProjectorKind,
            items::{DICE, WEALTH_DIAMOND},
        };
        use CrystalQuality::{Blue, Gold};
        let mut seen = [false; 2];
        for seed in 0..128 {
            let mut rng = super::super::Streams::new(seed).begin(
                super::super::Stream::Opening,
                #[cfg(feature = "diagnostics")]
                false,
            );
            let mut draw = |n| inputs(PortalId(n), PortalId(n), &mut rng);
            assert_eq!(draw(103).crystal_qualities, Some([Blue, Blue, Gold]));
            for id in [115, 116] {
                let [a, b, c] = draw(id).peppy.unwrap().emblems;
                assert!(a != b && b != c && a != c);
            }
            let contract = draw(118).contract.unwrap();
            for (ch, cap) in contract.boss_recruits.into_iter().zip([3, 4, 5]) {
                assert!(CATALOG.get(ch).base_cost <= cap);
                assert!(
                    data::star_emblem(contract.emblem)
                        .unwrap()
                        .members
                        .contains(&CATALOG.s2_role(ch).unwrap())
                );
            }
            let id = PortalId(134);
            let game = start(
                super::super::StepKey::next(),
                crate::Difficulty::A5.first_stage(),
                ([id, PortalId(101), PortalId(102)], 0),
                super::super::RunAccount::STANDARD,
                (
                    Arc::new(crate::opponents::Plan::draw(false, |_| 0)),
                    crate::MoonRoute::Experience,
                ),
                &[1001, 2002],
                &mut rng,
            )
            .unwrap();
            let mut run = game.session().run().clone();
            let before = run.coins();
            assert!(run.advance_environment_countdown(11).is_none());
            let gift = run.advance_environment_countdown(1).unwrap();
            run.grant_bundle(gift);
            assert!(run.advance_environment_countdown(1).is_none());
            let hiring=run.bench().iter().flatten().filter(|slot|matches!(slot,BenchOccupant::Box(b) if b.kind==EquipmentBoxKind::Hiring(5))).count();
            assert_eq!(run.equipment().len(), 1);
            match run.equipment()[0].definition_id {
                WEALTH_DIAMOND => {
                    seen[0] = true;
                    assert_eq!(
                        (
                            run.coins(),
                            hiring,
                            run.projector_uses(ProjectorKind::Perfect)
                        ),
                        (before + 20, 0, 0)
                    );
                }
                DICE => {
                    seen[1] = true;
                    assert_eq!(
                        (
                            run.coins(),
                            hiring,
                            run.projector_uses(ProjectorKind::Perfect)
                        ),
                        (before, 2, 1)
                    );
                }
                _ => panic!(),
            }
        }
        assert_eq!(seen, [true, true]);
    }
    #[test]
    fn opening_moon_experience_starts_at_the_first_formal_entry() {
        use crate::{MoonRoute, NodeResult};
        let play = |seed, moon| {
            let mut rng = super::super::Streams::new(seed).begin(
                super::super::Stream::Opening,
                #[cfg(feature = "diagnostics")]
                false,
            );
            start(
                super::super::StepKey::next(),
                crate::Difficulty::A5.first_stage(),
                ([PortalId(2203), PortalId(101), PortalId(102)], 0),
                super::super::RunAccount::STANDARD,
                (Arc::new(crate::opponents::Plan::draw(false, |_| 0)), moon),
                &[1001, 2002],
                &mut rng,
            )
            .unwrap()
            .session()
            .clone()
        };
        let seed = (0..64)
            .find(|&seed| {
                play(seed, MoonRoute::Experience)
                    .run()
                    .moon_game()
                    .unwrap()
                    .tier
                    == 3
            })
            .unwrap();
        let mut experience = play(seed, MoonRoute::Experience);
        let mut control = play(seed, MoonRoute::Calling);
        assert_eq!(experience.run().field(), control.run().field());
        assert_eq!(control.run().moon_game().unwrap().tier, 3);
        for node in [1, 2] {
            assert_eq!(experience.route().entered_nodes(), node);
            let mut expected = control.run().clone();
            expected.add_shop_xp(node as u32);
            assert_eq!(
                (
                    experience.run().shop_level(),
                    experience.run().shop_experience()
                ),
                (expected.shop_level(), expected.shop_experience())
            );
            if node == 1 {
                for game in [&mut experience, &mut control] {
                    let _first = game.start_battle(|| 42).unwrap();
                    let retry = game.restart_battle().unwrap();
                    game.finish_battle(retry.id, NodeResult::Win, 100., &mut vec![], |_| 0)
                        .unwrap();
                }
            }
        }
    }

    #[test]
    fn all_openings() {
        assert_eq!(GEAR.advanced.len(), 36);
        assert_eq!(OTHER_AFFIXES.len(), 43);
        for seed in 0..32 {
            let mut rng = super::super::Streams::new(seed).begin(
                super::super::Stream::Opening,
                #[cfg(feature = "diagnostics")]
                false,
            );
            for id in PORTALS {
                let [a, b, _] = offer(&[id], &mut rng);
                let game = start(
                    super::super::StepKey::next(),
                    crate::Difficulty::A5.first_stage(),
                    ([id, a, b], 0),
                    super::super::RunAccount::STANDARD,
                    (
                        Arc::new(crate::opponents::Plan::draw(false, |_| 0)),
                        crate::MoonRoute::Experience,
                    ),
                    &[1001, 2002],
                    &mut rng,
                )
                .unwrap_or_else(|e| panic!("{seed} {id:?} {e:?}"));
                assert!(game.session().run().moon_lord_progress().is_some());
                if let Some((pack, _)) = data::concept_pack(id.0) {
                    assert_eq!(game.session().run().coins(), 3 + pack.pack_coins);
                }
                assert_eq!(
                    game.session()
                        .run()
                        .selected_environment()
                        .unwrap()
                        .portal_id,
                    id.0
                );
            }
        }
    }
}
