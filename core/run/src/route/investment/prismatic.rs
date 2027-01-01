use crate::effect::{
    Buff::*, Effect, Effect::*, EntryAction::*, MemberRule::WornBonus, Modifier::*, Replacement::*,
    Reward::*, TeamRule::*, Trigger::*,
};
use crate::items::{Consumable::*, EquipmentBoxKind::Basic as BasicBox};
use crate::{
    environment::InvestmentQuality::Gold as GoldTier, items::WEALTH_DIAMOND,
    route::session::MemberBonuses,
};

/// 开源节流。
pub(super) const fn thrift(gold: u8, cap: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Modify(InterestCap(cap)),
        On(Entry(UnspentInterest)),
    ]
}
/// 商业间谍。
pub(super) const fn espionage(discount: u8, n: u8) -> [Effect; 2] {
    [
        Modify(XpDiscount {
            level: 1,
            amount: discount,
        }),
        On(StealOnLevel(n)),
    ]
}
/// 概率事件。
pub(super) const fn probability(chance: u8) -> [Effect; 1] {
    [On(RefundRefresh(chance))]
}
/// 天降救兵。
pub(super) const fn rescue(boxes: u8) -> [Effect; 2] {
    [
        Recruit {
            cost: 1,
            stars: 3,
            count: 1,
        },
        Grant(Boxes(BasicBox, boxes)),
    ]
}
/// 被动收入。
pub(super) const fn passive_income() -> [Effect; 1] {
    [On(Entry(LeftBenchXp))]
}
/// 及时雨。
pub(super) const fn timely_rain(units: u8, items: u8, rolls: u8) -> [Effect; 3] {
    [
        Recruit {
            cost: 4,
            stars: 2,
            count: units,
        },
        Grant(Item(PerfectProjector, items)),
        Refreshes(rolls as u16),
    ]
}
/// 利息上调。
pub(super) const fn interest_raise(gold: u8, cap: u8) -> [Effect; 2] {
    [Gold(gold), Modify(InterestCap(cap))]
}
/// 买断制。
pub(super) const fn buyout(gold: u8, xp: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Replace(DisableInterest),
        On(Entry(AlwaysXp(xp))),
    ]
}
/// 本金充裕。
pub(super) const fn capital(gold: u8, threshold: u8) -> [Effect; 2] {
    [
        Gold(gold),
        On(Entry(SurplusRolls {
            threshold,
            step: 10,
            cap: 3,
        })),
    ]
}
/// 节节高升。
pub(super) const fn rising_star(gold: u8) -> [Effect; 1] {
    [On(LevelRecruit {
        gold,
        offset: 4,
        stars: 2,
    })]
}
/// 彩虹矿。
pub(super) const fn rainbow_crystal(orb: u32) -> [Effect; 1] {
    [On(NextRewardCrystal(orb))]
}
/// 晋升名额。
pub(super) const fn promotion() -> [Effect; 1] {
    [On(PromoteOnXp)]
}
/// 公司严选。
pub(super) const fn curated(count: u8, cost: u8, gold: u8) -> [Effect; 1] {
    [On(PlaneShop { count, cost, gold })]
}
/// 淘金客。
pub(super) const fn prospector(xp: u8) -> [Effect; 1] {
    [On(PaidRefreshXp(xp))]
}
/// 高效决策。
pub(super) const fn quick_decisions(rolls: u16, seconds: u8) -> [Effect; 2] {
    [Refreshes(rolls), On(ExpireRefreshes(seconds))]
}
/// 奋斗协议。
pub(super) const fn effort(hp: u8, heal: u8) -> [Effect; 2] {
    [
        Replace(XpPayment(crate::transaction::ShopXpPrice::Health(
            hp as u32,
        ))),
        On(BossHeal(heal)),
    ]
}
/// 临时工合约。
pub(super) const fn temporary_workers(count: u8) -> [Effect; 2] {
    [Grant(Item(EmployeeProjector, count)), On(ExpireEmployees)]
}
/// 武装突入。
pub(super) const fn armed_entry(factor: u8, boxes: u8) -> [Effect; 2] {
    [
        Modify(EncounterRewards(factor)),
        Grant(Boxes(BasicBox, boxes)),
    ]
}
/// 黄晶矿工。
pub(super) const fn gold_miner(chance: u8) -> [Effect; 2] {
    [
        Grant(Crystal(crate::items::CrystalQuality::Gold)),
        On(MineCrystal(chance)),
    ]
}
/// 黄金投资。
pub(super) const fn gold_investment(rolls: u8, nodes: u8) -> [Effect; 1] {
    [Choice {
        nodes,
        quality: GoldTier,
        refreshes: rolls,
        now: true,
    }]
}
/// 决议：娱乐星球。
pub(super) const fn entertainment_planet(threshold: u8, gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Modify(LossFactor(2)),
        Replace(RewardRoute(threshold)),
    ]
}
/// 伟大征服。
pub(super) const fn great_conquest(factor: u8, xp: u8) -> [Effect; 3] {
    [
        Xp(xp),
        Modify(StreakMultiplier(factor)),
        Modify(StreakDifficulty),
    ]
}

/// 孪生姵姵。按当前站位复制第一只佩佩的可见装备。
pub(super) const fn twin_peppy() -> [Effect; 1] {
    [CopyPeppy]
}

/// 节假日礼盒。领取时即请求实际掉落。
pub(super) const fn holiday_gift(orb: u32) -> [Effect; 1] {
    [Grant(Orb(crate::items::CrystalQuality::Rainbow, orb))]
}

/// 藏一手。
pub(super) const fn ace_in_the_hole(hp: u8, xp: u8, gold: u8) -> [Effect; 1] {
    [On(BeforeDefeat { hp, xp, gold })]
}

/// 控制规模。先发放宝钻，再限制等级。场上超员时等待玩家调整。
pub(super) const fn downsize(level: u8, gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Grant(Equipment(WEALTH_DIAMOND, 1)),
        Replace(LevelCap(level)),
    ]
}

/// 星际和平保险。
pub(super) const fn ipc_insurance(heal: u8) -> [Effect; 2] {
    [GoldForMissingHealth, On(BattleHeal(heal))]
}

/// 星徽大使叽米。随机一次，按份数复制同一枚星徽。
pub(super) const fn emblem_ambassador(count: u8) -> [Effect; 2] {
    [
        Grant(EquippedNpc {
            npc_id: 902,
            equipment: [Some(WEALTH_DIAMOND); 3],
        }),
        Grant(EquipmentCopies {
            pool: crate::generated_run_catalog::STAR_EMBLEMS,
            count,
        }),
    ]
}

/// 星徽套组。角色按 S2 入池形态解析，成品与星徽各自按配置数量发放。
pub(super) const fn emblem_kit(
    emblem: u32,
    emblems: u8,
    role: crate::catalog::S2RoleId,
    units: u8,
    items: u8,
    equipment: u32,
) -> [Effect; 3] {
    [
        Grant(Equipment(emblem, emblems)),
        RecruitRole { role, count: units },
        Grant(Equipment(equipment, items)),
    ]
}

/// 优势火力论。
pub(super) const fn firepower(cards: u8, boxes: u8) -> [Effect; 2] {
    [
        Grant(Item(PrivilegeCard, cards)),
        Grant(Boxes(BasicBox, boxes)),
    ]
}

/// 财富就是力量。按开战时穿戴的财富宝钻逐件叠加。
pub(super) const fn wealth_is_power(power: u8, speed: u8) -> [Effect; 2] {
    [
        Grant(Equipment(WEALTH_DIAMOND, 1)),
        Modify(Member(WornBonus {
            item: WEALTH_DIAMOND,
            bonuses: MemberBonuses {
                power: power as u16,
                speed: speed as u16,
                ..MemberBonuses::ZERO
            },
        })),
    ]
}

/// 复印件。
pub(super) const fn photocopy(xp: u8) -> [Effect; 2] {
    [Grant(OwnedEmblem), Xp(xp)]
}

/// 客制化服务。
pub(super) const fn custom_service(count: u8) -> [Effect; 2] {
    [Grant(Equipment(350204, count)), Replace(RecommendedDice)]
}

/// 军备供应链。
pub(super) const fn arms_supply(first: u8, entries: u8, count: u8) -> [Effect; 2] {
    [
        Grant(Boxes(BasicBox, first)),
        On(FollowingEntries(entries, Boxes(BasicBox, count))),
    ]
}

/// 公司军火更新·彩。
pub(super) const fn rearmament(count: u8) -> [Effect; 2] {
    [
        Grant(Random(crate::items::EquipmentKind::Privilege, count)),
        On(Entry(RerollBag)),
    ]
}

/// 手枪发烧友。
pub(super) const fn pistol_enthusiast(item: u32, count: u8, chance: u8) -> [Effect; 2] {
    [
        Grant(Equipment(item, count)),
        Modify(Member(WornBonus {
            item,
            bonuses: MemberBonuses {
                lucky_chance: chance as u16,
                ..MemberBonuses::ZERO
            },
        })),
    ]
}

/// 多元化团队。
pub(super) const fn diverse_team(count: u8, cap: u8) -> [Effect; 2] {
    [
        Grant(Equipment(WEALTH_DIAMOND, count)),
        Replace(TraitCap(cap)),
    ]
}

/// 终身学习。获得时发放本位面的星徽秘典。
pub(super) const fn lifelong_learning() -> [Effect; 3] {
    let book = Boxes(crate::items::EquipmentBoxKind::StarEmblem, 1);
    [
        Grant(book),
        On(PlaneItems(1, book)),
        On(PlaneItems(2, book)),
    ]
}

/// 佩佩客串。
pub(super) const fn guest_peppy(nodes: u8) -> [Effect; 2] {
    [Grant(Companion(6)), On(GuestPeppy(nodes))]
}

/// 入职礼包。
pub(super) const fn welcome_package(worn: u8, limit: u8) -> [Effect; 1] {
    [Replace(WelcomePackage { worn, limit })]
}

/// 独家代言。
pub(super) const fn exclusive_endorsement() -> [Effect; 1] {
    [ChooseEndorsement]
}

/// 幸运之子。
pub(super) const fn lucky_child(chance: u8, damage: u8) -> [Effect; 2] {
    [
        Modify(Buff(LuckyChance(chance))),
        Modify(Buff(FullLuckyDamage(damage))),
    ]
}

/// 超光速提拔。
pub(super) const fn fast_promotion(cost: u8, stars: u8, power: u8) -> [Effect; 1] {
    [Replace(BattleStars { cost, stars, power })]
}

const fn kill_energy(ordinary: u8, elite: u8) -> Effect {
    Modify(Buff(KillEnergy { ordinary, elite }))
}

/// 战术义眼。
pub(super) const fn tactical_eye(ordinary: u8, elite: u8) -> [Effect; 1] {
    [kill_energy(ordinary, elite)]
}

/// 战术义眼+。
pub(super) const fn tactical_eye_basic(ordinary: u8, elite: u8) -> [Effect; 2] {
    [kill_energy(ordinary, elite), Grant(Boxes(BasicBox, 1))]
}

/// 战术义眼++。
pub(super) const fn tactical_eye_advanced(ordinary: u8, elite: u8) -> [Effect; 2] {
    [
        kill_energy(ordinary, elite),
        Grant(Boxes(crate::items::EquipmentBoxKind::Advanced, 1)),
    ]
}

/// 榜样的力量·彩。
pub(super) const fn role_model(power: u8, damage: u8) -> [Effect; 2] {
    [
        Modify(Buff(LeaderPower(power))),
        Modify(Buff(LeaderTrueDamage(damage))),
    ]
}

/// 佩佩驾到。
pub(super) const fn peppy_arrives(gold: u8) -> [Effect; 2] {
    [Grant(EmblemCompanion(4)), Gold(gold)]
}

/// 万箭齐发。
pub(super) const fn wind_volley(multiplier: u8, extra: u8) -> [Effect; 1] {
    [Modify(Team(WindVolley { multiplier, extra }))]
}

/// 后勤超响应。
pub(super) const fn logistics(power: u8) -> [Effect; 1] {
    [Modify(Team(BackStarPower(power)))]
}

/// 三五成群。达到五人时使用第二档。
pub(super) const fn groups_of_three_and_five(
    speed3: u8,
    speed5: u8,
    power3: u8,
    power5: u8,
) -> [Effect; 1] {
    [Modify(Team(BackRowTiers {
        speed: [speed3, speed5],
        power: [power3, power5],
    }))]
}

/// 更快，更幸运。
pub(super) const fn faster_and_luckier(speed: u8, chance: u8, interval: u8) -> [Effect; 1] {
    [Modify(Buff(SpeedAndLuck {
        speed,
        chance,
        interval,
    }))]
}

/// 打通上下游·彩。
pub(super) const fn supply_chain(base: u8, step: u8) -> [Effect; 2] {
    [
        Modify(Buff(TeamPower(base))),
        On(EntryGrowth {
            hp: 0,
            power: step,
            speed: 0,
        }),
    ]
}

/// 野蛮成长。
pub(super) const fn wild_growth(count: u8, front: u8, back: u8) -> [Effect; 1] {
    [Modify(RandomRowPower { count, front, back })]
}

/// 攻防一体。
pub(super) const fn offense_and_defense(reduction: u8) -> [Effect; 1] {
    [Modify(Buff(DefenseToDamage(reduction)))]
}

/// 幸运闪避EX。
pub(super) const fn lucky_dodge(scale: u8, chance: u8) -> [Effect; 2] {
    [
        Modify(Buff(LuckyDodge(scale))),
        Modify(Buff(LuckyChance(chance))),
    ]
}

/// 羁绊的力量。
pub(super) const fn trait_strength(damage: u8, reduction: u8) -> [Effect; 1] {
    [Modify(Team(TraitDefense { damage, reduction }))]
}

/// 精密拆装·彩。
pub(super) const fn precision_tools(dice: u32, wrenches: u8, count: u8) -> [Effect; 2] {
    [
        Grant(Item(PrecisionWrench, wrenches)),
        Grant(Equipment(dice, count)),
    ]
}

/// 金币大使叽米。
pub(super) const fn gold_ambassador(gold: u8) -> [Effect; 3] {
    [
        Grant(Companion(901)),
        Gold(gold),
        On(Income {
            gold,
            entries: None,
        }),
    ]
}

/// 好运令牌·彩。
pub(super) const fn lucky_token(first: u8, nodes: u8, count: u8) -> [Effect; 2] {
    [
        Grant(Item(LuckyToken, first)),
        On(EveryEntries(nodes, Item(LuckyToken, count))),
    ]
}

/// 分解万物。
pub(super) const fn dissolution(rule: &'static crate::route::session::Dissolution) -> [Effect; 2] {
    [
        Replace(Dissolve(rule)),
        Grant(Equipment(rule.equipment[0], 1)),
    ]
}

/// 脱颖而出。
pub(super) const fn stand_out(worn: u8) -> [Effect; 1] {
    [Replace(TemporaryPrivilege(worn))]
}

/// 融合召唤。
pub(super) const fn fusion(boxes: u8) -> [Effect; 2] {
    [Replace(FuseEquipment), Grant(Boxes(BasicBox, boxes))]
}

/// 定点爆破。
pub(super) const fn demolition(damage: u32, boss_cap: u8) -> [Effect; 1] {
    [Modify(Buff(Hammer { damage, boss_cap }))]
}

/// 武器批发商。
pub(super) const fn arms_dealer(count: u8) -> [Effect; 1] {
    [On(NextBoss(crate::effect::BossReward::BasicSet(count)))]
}

/// 远见。
pub(super) const fn foresight(gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        RandomInvestment(GoldTier),
        Replace(AutoInvestment(
            crate::environment::InvestmentQuality::Prismatic,
        )),
    ]
}

/// 搜打撤。
pub(super) const fn extraction(rolls: u8) -> [Effect; 2] {
    [
        On(Entry(FreeRolls(rolls))),
        On(NextBoss(crate::effect::BossReward::SaleValue)),
    ]
}

/// 不等价交换。
pub(super) const fn unequal_exchange() -> [Effect; 1] {
    [ExchangeHealth]
}

/// 着眼当下。
pub(super) const fn live_for_today(stars: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Replace(PromoteEachCost(stars))]
}

/// 环保大使叽米。
pub(super) const fn eco_ambassador(item: u32, count: u8) -> [Effect; 2] {
    [
        Grant(EquippedNpc {
            npc_id: 903,
            equipment: [Some(item); 3],
        }),
        Grant(Equipment(item, count)),
    ]
}

/// 乱成一锅粥。
pub(super) const fn scramble(slots: u8, rolls: u16, gold: u8) -> [Effect; 3] {
    [Refreshes(rolls), Gold(gold), On(Entry(RerollLeft(slots)))]
}

/// 装备变现。选中时首轮入场已经结束，从下个位面开始发简易装备。
pub(super) const fn equipment_sales(boxes: u8, count: u8) -> [Effect; 4] {
    let basic = Random(crate::items::EquipmentKind::Basic, count);
    [
        Replace(EquipmentSales),
        Grant(Boxes(BasicBox, boxes)),
        On(PlaneItems(1, basic)),
        On(PlaneItems(2, basic)),
    ]
}

/// 中坚接力。
pub(super) const fn core_relay(count: u8) -> [Effect; 2] {
    let reward = RandomCharacters { cost: 3, count };
    [Grant(reward), On(EveryEntries(1, reward))]
}

/// 人脉网络。
pub(super) const fn network(count: u8, gold: u8) -> [Effect; 2] {
    [
        Grant(Random(crate::items::EquipmentKind::StarEmblem, count)),
        Gold(gold),
    ]
}

/// 人脉网络+。
pub(super) const fn network_plus(count: u8, furnaces: u8, gold: u8) -> [Effect; 3] {
    let [emblems, coins] = network(count, gold);
    [emblems, Grant(Item(Furnace, furnaces)), coins]
}

/// 跨界礼包。
pub(super) const fn crossover(material: u32, count: u8, basic: u8, gold: u8) -> [Effect; 3] {
    [
        Grant(Equipment(material, count)),
        Grant(Random(crate::items::EquipmentKind::Basic, basic)),
        Gold(gold),
    ]
}

/// 扩张的代价。
pub(super) const fn expansion(population: u8, reduction: u8, loss: u8) -> [Effect; 3] {
    [
        Modify(Population(population)),
        Modify(Buff(Mitigation(reduction))),
        Modify(LossFactor(loss)),
    ]
}

/// 扩编筹备。
pub(super) const fn preparations(diamond: u32, count: u8, nodes: u8, items: u8) -> [Effect; 2] {
    [
        Grant(Random(crate::items::EquipmentKind::StarEmblem, count)),
        On(AfterEntries(nodes, Equipment(diamond, items))),
    ]
}

/// 人脉进阶。
pub(super) const fn network_goals(count: u8, initial: u8) -> [Effect; 2] {
    [
        Grant(Random(crate::items::EquipmentKind::StarEmblem, count)),
        On(ProgressiveTraits {
            initial,
            rewards: super::generated_investment::NETWORK_ORBS,
        }),
    ]
}

/// 再议一次·彩。
pub(super) const fn reconsider(nodes: u8, gold: u8) -> [Effect; 3] {
    [
        Grant(Boxes(BasicBox, 1)),
        Gold(gold),
        super::shared::later_choice(crate::environment::InvestmentQuality::Prismatic, nodes),
    ]
}

/// 分批扩招。延迟批次与首领入场批次独立结算。
pub(super) const fn recruit_waves(count: u8, nodes: u8) -> [Effect; 3] {
    let reward = RandomCharacters { cost: 4, count };
    [
        Grant(reward),
        On(AfterEntries(nodes, reward)),
        On(Enter(crate::route::NodeKind::Boss, reward)),
    ]
}

/// 独乐乐不如众乐乐。
pub(super) const fn shared_joy(roles: &'static [u32], extra: u8, count: u8) -> [Effect; 2] {
    [
        RecruitRoster {
            roles,
            draw: crate::effect::RosterDraw::Sample(count),
        },
        Modify(SharedAha(extra)),
    ]
}
