use super::{DecisionSession, Draws, Error, MatchSession, PortalId};
use crate::{
    Layout, Position,
    board::{CharacterCatalog, CharacterSpec},
    environment::*,
    generated_run_catalog::{self as data, STAR_EMBLEMS},
    items::{CrystalQuality, CrystalReward, EquipmentCatalog, ReforgePool},
    route::StandardOpening,
    spotlight::SpotlightRules,
};
use std::sync::{Arc, LazyLock};

// GridFightSeasonPortal 4.8.0 S2 IfInBook。抽样按表中次序进行，名称仅用于诊断。
macro_rules! portals {
    ($($id:literal => $name:literal),+ $(,)?) => {
        const PORTALS: [PortalId; 72] = [$(PortalId($id)),+];
        #[cfg(feature = "diagnostics")]
        const PORTAL_NAMES: [&str; PORTALS.len()] = [$($name),+];
    };
}
portals! {
    101 => "火药味",
    102 => "特权阶级",
    103 => "增发货币",
    104 => "深井角斗场",
    105 => "经济过热",
    106 => "二手市场",
    107 => "人身意外险",
    108 => "过剩经费",
    109 => "人才引进",
    110 => "彩虹时代",
    111 => "黄金时代",
    112 => "白银时代",
    113 => "蓝海",
    114 => "轮岗",
    115 => "三星佩佩",
    116 => "粗星佩佩",
    117 => "战争边疆",
    118 => "劳务派遣合同",
    119 => "经济严重过热",
    120 => "长线利好",
    121 => "人才下沉",
    122 => "联席决策",
    123 => "头彩",
    124 => "尾彩",
    131 => "红钻贵族",
    132 => "蓝钻贵族",
    133 => "英雄登场",
    134 => "命运礼物",
    135 => "银•金•彩",
    136 => "战力提升",
    137 => "战力飙升",
    138 => "成功经验",
    144 => "人才储备",
    145 => "进化算法",
    146 => "敌后破坏",
    147 => "策略大师",
    149 => "提前登场",
    150 => "刷刷刷",
    151 => "光环采购",
    152 => "青梅牛马",
    2101 => "仙舟舰队邀请",
    2102 => "奇兽花园邀请",
    2103 => "幻月游戏邀请",
    2104 => "星间旅人邀请",
    2105 => "开拓银轨邀请",
    2107 => "星核猎手邀请",
    2108 => "小小巨人邀请",
    2109 => "梦境交织邀请",
    2110 => "黄金大饭店邀请",
    2111 => "追击邀请",
    2112 => "持续伤害邀请",
    2113 => "群攻邀请",
    2114 => "连击邀请",
    2115 => "击破邀请",
    2116 => "召唤邀请",
    2117 => "欢愉邀请",
    2118 => "反击邀请",
    2119 => "能量邀请",
    2201 => "仙舟舰队概念股",
    2202 => "奇兽花园概念股",
    2203 => "幻月游戏概念股",
    2204 => "开拓银轨概念股",
    2205 => "千星商会概念股",
    2206 => "追击概念股",
    2207 => "持续伤害概念股",
    2208 => "群攻概念股",
    2209 => "连击概念股",
    2210 => "击破概念股",
    2211 => "召唤概念股",
    2212 => "欢愉概念股",
    2213 => "反击概念股",
    2214 => "能量概念股",
}

#[cfg(feature = "diagnostics")]
/// 读取开局候选在 S2 图鉴中的环境名。
pub fn portal_name(id: PortalId) -> &'static str {
    let index = PORTALS
        .iter()
        .position(|&entry| entry == id)
        .expect("opening issues IDs from PORTALS");
    PORTAL_NAMES[index]
}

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
    catalog
        .bind_s2_roles(&ROLES)
        .expect("S2 角色目录与费用表一一对应");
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
    let character = |role| CATALOG.s2_character(role).expect("角色从 S2 费用表抽取");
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
                .expect("星徽目录包含已抽取的星徽")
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
            use crate::items::{
                Consumable::PerfectProjector, DICE, EquipmentBoxKind::Hiring, WEALTH_DIAMOND,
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
    moon: crate::traits::MoonRoute,
) -> StandardOpening<N> {
    let mut front = 0;
    let mut back = crate::board::FRONT_SLOTS;
    let mut index = 0;
    StandardOpening {
        catalog: if moon == crate::traits::MoonRoute::Wish {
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
        bonuses: crate::route::OpeningBonuses {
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
            (
                CATALOG.s2_character(role).expect("角色从 S2 费用表抽取"),
                pos,
            )
        }),
    }
}

pub(super) fn start(
    owner: super::StepKey,
    stage: crate::shop::DifficultyStage,
    (options, index): ([PortalId; 3], usize),
    account: super::RunAccount,
    (plan, moon): (Arc<crate::opponents::Plan>, crate::traits::MoonRoute),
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
        selection.choose_inner(action, &opening, &input, Some(stage), |n| rng.below(n))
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
            Some(stage),
            |n| rng.below(n),
        )
    }
    .map_err(Error::Environment)?;
    run.account = account;
    run.set_health_bonuses(account.long_campaign, account.insurance);
    run.set_streak_bonuses(crate::route::StreakBonuses {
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
    run.traits.enable_character_offers();
    run.enable_s2_trailblaze_shop();
    let trait_id = |n| CATALOG.s2_trait(n).expect("开局羁绊已在 S2 目录登记");
    let elation = trait_id(200702);
    assert!(run.enable_aha(elation, |n| rng.below(n)));
    // 4.8 图鉴给出五、六欢愉的商品档位。第五格暂按以下相对权重抽取。
    let five = crate::shop::AhaShopWeights {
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
        crate::shop::AhaShopWeights {
            character: 5,
            basic: 1,
            advanced: 2,
            privilege_card: 1,
            ..five
        },
    );
    run.enable_imbibitor(
        CATALOG.s2_character(121302).expect("S2 目录包含饮月"),
        [200602, 200402, 201002, 200802].map(trait_id),
    );
    // 幻乐之主只占一份库存，随升费切换实际角色和费用。
    assert!(run.enable_moon_lord(crate::traits::MoonLordRules::new(
        CATALOG.s2_character(151112).expect("S2 目录包含阿哈"),
        elation,
        trait_id(100302),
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
    enable_moon(&mut run, moon, &mut |n| rng.below(n));
    Ok(MatchSession::new(run, route)
        .map_err(Error::Route)?
        .into_decisions(|n| rng.below(n)))
}

// GridFightTraitBonus 10030211 -> 23161..23170 -> 123151..123160 -> 23151..23160。
// 21060 取本地整局记录的两本五费聘用书。角色和星徽在开局封存，开矿才入账。
fn enable_moon(
    run: &mut crate::RunState,
    moon: crate::traits::MoonRoute,
    draw: crate::effect::Draw<'_>,
) {
    use crate::items::{Consumable as I, CrystalReward as R, EquipmentBoxKind as BoxKind};
    if moon == crate::traits::MoonRoute::Wish {
        let mut role = |cost| {
            R::Character(
                crate::sampling::pick(run.characters_at_cost(cost), draw)
                    .expect("S2 character tier"),
            )
        };
        let aha = R::Character(
            run.catalog()
                .s2_character(151112)
                .expect("愿力目录包含阿哈"),
        );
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
        assert!(
            run.enable_wish(
                run.catalog()
                    .s2_trait(100302)
                    .expect("愿力目录包含幻月游戏"),
                rewards
            )
        );
    }
    run.enable_moon_game(moon);
}

#[cfg(test)]
pub(super) mod tests;
