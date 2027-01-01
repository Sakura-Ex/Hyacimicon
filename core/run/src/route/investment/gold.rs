use crate::effect::{
    Buff::*, Effect, Effect::*, EntryAction::*, EntryCondition::*, MemberRule::*, Modifier::*,
    Replacement::*, Reward::*, StatReward::*, TeamRule::*, Trigger::*,
};
use crate::{
    environment::InvestmentQuality::{Prismatic, Silver},
    items::{
        Consumable::{EmployeeProjector, PerfectProjector},
        EquipmentKind::{Basic, StarEmblem},
    },
    route::{NodeKind::Boss, session::MemberBonuses},
};

/// 定期福利。
pub(super) const fn regular_benefits(now: u8, each: u8) -> [Effect; 2] {
    [
        Gold(now),
        On(Income {
            gold: each,
            entries: None,
        }),
    ]
}

/// 孪生素数。
pub(super) const fn twin_primes(xp: [u8; 5]) -> [Effect; 1] {
    [On(FirstPurchaseXp(xp))]
}

/// 加油站。
pub(super) const fn gas_station(rolls: u8, gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Refreshes(rolls as u16),
        On(Entry(FreeRolls(rolls))),
    ]
}

/// 枪在手。
pub(super) const fn armed_and_ready(now: u8, after: u8) -> [Effect; 2] {
    [
        Grant(Random(Basic, now)),
        On(Complete(Boss, Random(Basic, after))),
    ]
}

/// 小复制。
pub(super) const fn small_copy(count: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Grant(Item(EmployeeProjector, count))]
}

/// 延迟收益。
pub(super) const fn delayed_returns(av: u8, damage: u8) -> [Effect; 1] {
    [Modify(Buff(DelayedDamage { av, damage }))]
}

/// 市场活力。
pub(super) const fn market_vitality(base: u8, step: u8) -> [Effect; 1] {
    [Modify(ShopStars { base, step })]
}

/// 不要小看我们的羁绊。
pub(super) const fn strong_bonds(minimum: u8, count: u8) -> [Effect; 1] {
    [On(TraitGoal {
        minimum,
        reward: Random(StarEmblem, count),
    })]
}

/// 星级压制。
pub(super) const fn star_advantage(speed: u8, damage: u8) -> [Effect; 1] {
    [Modify(Buff(StarAdvantage { speed, damage }))]
}

/// 彩虹期货。
pub(super) const fn prismatic_futures(nodes: u8) -> [Effect; 1] {
    [super::shared::later_choice(Prismatic, nodes)]
}

/// 长期主义。
pub(super) const fn long_term(nodes: u8, gold: u8) -> [Effect; 2] {
    [
        Gold(gold),
        On(Income {
            gold,
            entries: Some(nodes),
        }),
    ]
}

/// 星变。
pub(super) const fn stellar_shift(cost: u8, stars: u8) -> [Effect; 1] {
    [Replace(BattleStars {
        cost,
        stars,
        power: 0,
    })]
}

/// 嘴硬。
pub(super) const fn stubborn(loss: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Replace(KeepStreak { extra_loss: loss })]
}

/// 固定理财。
pub(super) const fn fixed_income(xp: u8, rolls: u8) -> [Effect; 3] {
    [
        Xp(xp),
        Refreshes(rolls as u16),
        On(PlaneReward { xp, rolls }),
    ]
}

/// 市场混乱。
pub(super) const fn market_chaos(seconds: u8, count: u8) -> [Effect; 1] {
    [On(TimedRefresh {
        interval: seconds,
        count,
    })]
}

/// 大裁员。
pub(super) const fn layoffs(rolls: u8) -> [Effect; 2] {
    [SellAll(2), Refreshes(rolls as u16)]
}

/// 四费晋升。
pub(super) const fn four_cost_promotion(gold: u8) -> [Effect; 2] {
    [Gold(gold), Replace(PromotePurchase { cost: 4, stars: 2 })]
}

/// 空仓。
pub(super) const fn empty_inventory(items: u8, each: u8, now: u8) -> [Effect; 3] {
    [
        Grant(Random(Basic, items)),
        Xp(now),
        On(EntryXp(EmptyInventory, each)),
    ]
}

/// 超发货币。
pub(super) const fn money_printing(nodes: u8, bonus: u8) -> [Effect; 1] {
    [Deposit { nodes, bonus }]
}

/// 人才空洞。
pub(super) const fn talent_shortage(xp: u8, maximum: u8) -> [Effect; 1] {
    [On(EntryXp(AtMost(maximum), xp))]
}

/// 人才济济。
pub(super) const fn talent_surplus(xp: u8, minimum: u8) -> [Effect; 1] {
    [On(EntryXp(AtLeast(minimum), xp))]
}

/// 剩余价值。
pub(super) const fn residual_value(av: u8, cap: u8) -> [Effect; 1] {
    [On(Reported(GoldByAv { av, cap }))]
}

/// 成本控制。
pub(super) const fn cost_control(av: u8, cap: u8, gold: u8, hp: u8) -> [Effect; 3] {
    [Gold(gold), Health(hp), On(Reported(HealByAv { av, cap }))]
}

/// 五百强。
pub(super) const fn top_five_hundred(power: u32, gold: u8) -> [Effect; 3] {
    [
        Grant(Equipment(350202, 1)),
        Grant(Equipment(350203, 1)),
        On(PowerGoal { power, gold }),
    ]
}

/// 大扩招。
pub(super) const fn mass_recruitment(count: u8, gold: u8, cap: u8) -> [Effect; 3] {
    [
        RecruitWithGold {
            cap,
            price: 4,
            cost: 4,
        },
        Gold(gold),
        Grant(Item(PerfectProjector, count)),
    ]
}

/// 白银投资。
pub(super) const fn silver_investment(rolls: u8, nodes: u8) -> [Effect; 1] {
    [Choice {
        nodes,
        quality: Silver,
        refreshes: rolls,
        now: true,
    }]
}

/// 幸运星祝福。
pub(super) const fn lucky_star(item: u32, lucky: u8, speed: u8) -> [Effect; 3] {
    [
        Grant(Equipment(item, 1)),
        Modify(Buff(LuckyChance(lucky))),
        Modify(Buff(Speed(speed))),
    ]
}
/// 折叠小刀祝福。
pub(super) const fn folding_knife(item: u32, power: u8, damage: u8) -> [Effect; 3] {
    [
        Grant(Equipment(item, 1)),
        Modify(Buff(FrontPower(power))),
        Modify(Buff(Damage(damage))),
    ]
}
/// 和平手枪祝福。
pub(super) const fn peace_pistol(item: u32, power: u8, energy: u8) -> [Effect; 3] {
    [
        Grant(Equipment(item, 1)),
        Modify(Buff(BackPower(power))),
        Modify(Buff(FlatEnergy(energy))),
    ]
}
/// 回收计划。
pub(super) const fn recycling(advanced: u8, nodes: u8, basic: u8) -> [Effect; 3] {
    [
        Grant(Random(crate::items::EquipmentKind::Advanced, advanced)),
        On(AfterNodes(nodes, Random(Basic, basic))),
        Replace(DisassembleOnSale),
    ]
}
/// 升级锅炉。
pub(super) const fn upgrade_furnace(n: u8) -> [Effect; 2] {
    [
        Grant(Item(crate::items::Consumable::Furnace, n)),
        Replace(UpgradeBasic),
    ]
}
/// 秘密典籍。
pub(super) const fn secret_tome(count: u8, gold: u8) -> [Effect; 2] {
    [
        Gold(gold),
        Grant(Boxes(crate::items::EquipmentBoxKind::StarEmblem, count)),
    ]
}
/// 全武行。
pub(super) const fn weapon_master(count: u8, lucky: u8, damage: u8, speed: u8) -> [Effect; 2] {
    const ITEM: u32 = 35030203;
    [
        Grant(Equipment(ITEM, count)),
        Modify(Member(WornBonus {
            item: ITEM,
            bonuses: MemberBonuses {
                lucky_chance: lucky as u16,
                lucky_damage: damage as u16,
                speed: speed as u16,
                ..MemberBonuses::ZERO
            },
        })),
    ]
}
/// 这么大的钻石。
pub(super) const fn peppy_diamond() -> [Effect; 2] {
    [
        Grant(Companion(2)),
        Grant(Equipment(crate::items::WEALTH_DIAMOND, 1)),
    ]
}
/// 阿哈大悦。
pub(super) const fn aha_delight(damage: u8, choices: u8, boxes: u8) -> [Effect; 2] {
    [
        Replace(AhaTemplates { damage, choices }),
        Grant(Boxes(crate::items::EquipmentBoxKind::Basic, boxes)),
    ]
}
/// 人海战术。
pub(super) const fn strength_in_numbers(minimum: u8, power: u8, base: u8) -> [Effect; 2] {
    [
        Modify(Buff(TeamPower(base))),
        Modify(Buff(Crowd { minimum, power })),
    ]
}
/// 打通上下游•金。
pub(super) const fn supply_chain(base: u8, step: u8) -> [Effect; 2] {
    [
        Modify(Buff(Speed(base))),
        On(EntryGrowth {
            hp: 0,
            speed: step,
            power: 0,
        }),
    ]
}
/// 独狼。
pub(super) const fn lone_wolf(power: u8, reduction: u8) -> [Effect; 1] {
    [Modify(Member(Isolated { power, reduction }))]
}
/// 中产阶级。
pub(super) const fn middle_class(reduction: u8, power: u8, gold: u8) -> [Effect; 2] {
    [
        Gold(gold),
        Modify(Team(StarCount {
            stars: 2,
            power,
            reduction,
        })),
    ]
}
/// 前段发力。
pub(super) const fn early_lead(advance: u8, power: u8, decay: u8) -> [Effect; 1] {
    [Modify(Buff(DecayingPower {
        advance,
        power,
        decay,
    }))]
}
/// 三三三。
pub(super) const fn triple_three(speed: u8, power: u8) -> [Effect; 1] {
    [Modify(Member(Triple { speed, power }))]
}
/// 创伤小组。
pub(super) const fn trauma_team(hp: u8, damage: u8, penalty: u8) -> [Effect; 2] {
    [
        Modify(Buff(Damage(damage))),
        Modify(Buff(Trauma { hp, penalty })),
    ]
}
/// 绕口令。
pub(super) const fn tongue_twister(front: u8, back: u8) -> [Effect; 1] {
    [Modify(Buff(ExchangePower { front, back }))]
}
/// 榜样的力量•金。
pub(super) const fn gold_role_model(leader: u8, others: u8) -> [Effect; 1] {
    [Modify(Buff(RankedPower { leader, others }))]
}
/// OOTD•金。
pub(super) const fn outfit(hp: u8, power: u8) -> [Effect; 1] {
    [Modify(Team(UniqueEquipment { hp, power }))]
}
/// 打人就打脸•金。
pub(super) const fn lucky_vulnerability(damage: u8, turns: u8, lucky: u8) -> [Effect; 2] {
    [
        Modify(Buff(LuckyChance(lucky))),
        Modify(Buff(LuckyHit { damage, turns })),
    ]
}
/// 团队力量•金。
pub(super) const fn team_strength(power: u8, hp: u8) -> [Effect; 1] {
    [Modify(Team(ActiveTraits { power, hp }))]
}
/// 钻石恒永久。
pub(super) const fn diamonds_forever(count: u8, damage: u8) -> [Effect; 2] {
    [
        Grant(Equipment(350601, count)),
        Modify(DiamondDamage(damage)),
    ]
}

/// 红钻闪耀、蓝钻闪耀。
pub(super) const fn shining_diamond(diamond: u32, count: u8, nodes: u8) -> [Effect; 2] {
    [
        Grant(Equipment(diamond, count)),
        On(AfterEntries(
            nodes,
            Boxes(crate::items::EquipmentBoxKind::Basic, 1),
        )),
    ]
}

/// 精密拆装·金。
pub(super) const fn precision_tools(wrenches: u8, furnaces: u8, items: u8) -> [Effect; 3] {
    [
        Grant(Item(crate::items::Consumable::PrecisionWrench, wrenches)),
        Grant(Item(crate::items::Consumable::Furnace, furnaces)),
        Grant(Random(Basic, items)),
    ]
}

/// 好运令牌·金。
pub(super) const fn lucky_token(count: u8, gold: u8) -> [Effect; 2] {
    [
        Grant(Item(crate::items::Consumable::LuckyToken, count)),
        Gold(gold),
    ]
}

/// 星魂升华。
pub(super) const fn eidolon_boost(count: u8) -> [Effect; 1] {
    [Modify(Member(FrontEidolons(count)))]
}

/// 好运来。
pub(super) const fn good_luck(basic: u8, gold: u8) -> [Effect; 3] {
    [Grant(Random(Basic, basic)), Gold(gold), Replace(LuckyCraft)]
}

/// 爆仓。
pub(super) const fn liquidation(threshold: u8) -> [Effect; 1] {
    [Modify(Buff(ExecuteBelow(threshold)))]
}

/// 广聚天下英才。
pub(super) const fn recruit_tier(cost: u8) -> [Effect; 1] {
    [RecruitTier(cost)]
}

/// 黄金垃圾。金币由每件金垃圾袋的获得事件结算。
pub(super) const fn golden_trash(item: u32) -> [Effect; 1] {
    [Grant(Equipment(item, 1))]
}

/// 退化。
pub(super) const fn regression(gold: u8, levels: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Modify(Difficulty {
            levels,
            elite_only: false,
        }),
        Modify(DisableRightAffix),
    ]
}

/// 黄金星徽套组。
pub(super) const fn emblem_pair(
    emblem: u32,
    emblems: u8,
    role: crate::catalog::S2RoleId,
    units: u8,
) -> [Effect; 2] {
    [
        Grant(Equipment(emblem, emblems)),
        RecruitRole { role, count: units },
    ]
}

/// 双星馈赠。
pub(super) const fn double_emblems(count: u8) -> [Effect; 1] {
    [Grant(Random(StarEmblem, count))]
}

/// 人才大礼包。三档分别从对应组合奖励中抽一套。
pub(super) const fn talent_pack(packs: crate::effect::TalentPacks) -> [Effect; 1] {
    [Grant(TalentPack(packs))]
}

/// 新人报到。
pub(super) const fn new_hire() -> [Effect; 1] {
    [On(NewHire)]
}

/// 换角开演。
pub(super) const fn recast(changes: u8, refreshes: u8) -> [Effect; 1] {
    [Grant(SpotlightCredits { changes, refreshes })]
}

/// 刷新连锁。
pub(super) const fn refresh_chain(rolls: u8, refreshes: u8) -> [Effect; 2] {
    [
        Grant(SpotlightCredits {
            changes: 0,
            refreshes,
        }),
        On(SpotlightRefresh(rolls)),
    ]
}

/// 奇美成长记。
pub(super) const fn chimera_growth(
    role: crate::catalog::S2RoleId,
    energy: u8,
    gold: u8,
    count: u8,
    projectors: u8,
) -> [Effect; 3] {
    [
        On(LevelResources { gold, energy }),
        RecruitRole { role, count },
        Grant(Item(crate::items::Consumable::ChimeraProjector, projectors)),
    ]
}

/// 舰装焕新。
pub(super) const fn fleet_refit(chance: u8, boxes: u8) -> [Effect; 2] {
    [
        Modify(FleetPrivilege(chance)),
        Grant(Boxes(crate::items::EquipmentBoxKind::Basic, boxes)),
    ]
}

/// 幻月集结。
pub(super) const fn moon_rally(roles: &'static [u32], after: u8) -> [Effect; 2] {
    [
        RecruitRoster {
            roles,
            draw: crate::effect::RosterDraw::Half { after },
        },
        On(AfterEntries(
            after,
            Boxes(crate::items::EquipmentBoxKind::Basic, 1),
        )),
    ]
}

/// 全速开拓与全速开拓+。
pub(super) const fn full_speed(power: u8, damage: u8) -> [Effect; 4] {
    let reward = TrailblazePower(power);
    [
        Grant(reward),
        On(PlaneItems(1, reward)),
        On(PlaneItems(2, reward)),
        Modify(Buff(TrainDamage(damage))),
    ]
}

/// 终结加演。
pub(super) const fn encore(item: u32, extra: u8, gold: u8) -> [Effect; 3] {
    [
        Modify(Buff(ExtraUltimates(extra))),
        Grant(Equipment(item, 1)),
        Gold(gold),
    ]
}

/// 伙伴总动员。
pub(super) const fn companion_rally(power: u8, xp: u8) -> [Effect; 3] {
    [
        Grant(Companion(1)),
        Modify(Buff(SummonPower(power))),
        Xp(xp),
    ]
}

/// 愈挫愈烈。
pub(super) const fn counter_rally(per_hit: u8, limit: u8) -> [Effect; 1] {
    [Modify(Buff(Reflection { per_hit, limit }))]
}

/// 终身雇佣。
pub(super) const fn lifetime(step: u8) -> [Effect; 2] {
    [
        On(RetainParticipants),
        On(EntryGrowth {
            hp: step,
            power: step,
            speed: 0,
        }),
    ]
}

/// 再议一次·金。
pub(super) const fn reconsider(nodes: u8) -> [Effect; 2] {
    [
        Grant(Boxes(crate::items::EquipmentBoxKind::Basic, 1)),
        super::shared::later_choice(crate::environment::InvestmentQuality::Gold, nodes),
    ]
}

/// 高端人才投资。
pub(super) const fn high_end(xp: u8, bonus: u8) -> [Effect; 2] {
    [
        On(Entry(AlwaysXp(xp))),
        super::shared::cost_bonus(5, bonus, bonus),
    ]
}

/// 超额幸运。
pub(super) const fn excess_luck(chance: u8, threshold: u8, damage: u8) -> [Effect; 2] {
    [
        Modify(Buff(LuckyChance(chance))),
        Modify(Buff(ExcessLuck { threshold, damage })),
    ]
}
