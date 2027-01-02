use crate::effect::{
    Buff::*, Effect, Effect::*, EntryAction::*, Modifier::*, Replacement::*, Reward::*,
    StatReward::*, TeamRule::*, Trigger::*,
};
use crate::{
    environment::InvestmentQuality::Gold as GoldTier,
    items::{
        Consumable::{EmployeeProjector, Furnace, PerfectProjector, RemovalWrench},
        EquipmentBoxKind::{Basic as BasicBox, Privilege},
        EquipmentKind::{Basic, StarEmblem},
    },
    route::NodeKind::Encounter,
};

/// 特战资金。
pub(super) const fn special_funding(gold: u8) -> [Effect; 1] {
    [On(BossGold(gold))]
}

/// 经验到账。
pub(super) const fn experience_grant(xp: u8) -> [Effect; 1] {
    [Xp(xp)]
}

/// 免费午餐。
pub(super) const fn free_lunch(rolls: u8) -> [Effect; 1] {
    [Refreshes(rolls as u16)]
}

/// 二费、三费、四费援军。
pub(super) const fn reinforcements(cost: u8, count: u8) -> [Effect; 1] {
    [Recruit {
        cost,
        stars: 1,
        count,
    }]
}

/// 存款回报。
pub(super) const fn savings(rolls: u8) -> [Effect; 1] {
    [On(Entry(UnspentRolls(rolls)))]
}

/// 尾款交付。
pub(super) const fn final_payment(gold: u8) -> [Effect; 1] {
    [On(FinalSupplyGold(gold))]
}

/// 打捞人才库。
pub(super) const fn salvage(items: u8, gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Grant(Random(Basic, items)),
        Replace(ExtraSupply),
    ]
}

/// 胜利，还是胜利。
pub(super) const fn winning_streak(wins: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Streak(wins)]
}

/// 全队的希望。
pub(super) const fn team_hope(damage: u8, hp: u8) -> [Effect; 1] {
    [Modify(SlotBonus { damage, hp })]
}

/// 黄金期货。
pub(super) const fn gold_futures(nodes: u8) -> [Effect; 1] {
    [Choice {
        nodes,
        quality: GoldTier,
        refreshes: 0,
        now: false,
    }]
}

/// 返利。
pub(super) const fn rebate(every: u8, gold: u8, initial: u8) -> [Effect; 2] {
    [
        Gold(initial),
        On(PurchaseRebate {
            cost: 5,
            every,
            gold,
        }),
    ]
}

/// 规模效应。
pub(super) const fn economies_of_scale(copies: u8, count: u8) -> [Effect; 1] {
    [On(OwnedCopies {
        copies,
        item: PerfectProjector,
        count,
    })]
}

/// 军火贸易。
pub(super) const fn arms_trade(boxes: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), Grant(Boxes(BasicBox, boxes))]
}

/// 以战养战。
pub(super) const fn battle_rewards(boxes: u8, gold: u8) -> [Effect; 2] {
    [Gold(gold), On(Complete(Encounter, Boxes(BasicBox, boxes)))]
}

/// 人才激励。
pub(super) const fn talent_incentive(now: u8, nodes: u8, later: u8) -> [Effect; 2] {
    [
        Grant(Item(EmployeeProjector, now)),
        On(AfterNodes(nodes, Item(EmployeeProjector, later))),
    ]
}

/// 成长基金。
pub(super) const fn growth_fund(gold: u8) -> [Effect; 1] {
    [On(LevelGold { level: 9, gold })]
}

/// 武力刷新。
pub(super) const fn craft_refresh(rolls: u8) -> [Effect; 1] {
    [On(Craft(rolls))]
}

/// 节省工位。
pub(super) const fn small_bench(nodes: u8, seats: u8, items: u8) -> [Effect; 1] {
    [Replace(BenchLimit {
        nodes,
        seats,
        items,
    })]
}

/// 躺平。
pub(super) const fn shop_break(nodes: u8, gold: u8) -> [Effect; 1] {
    [Replace(ShopLock { nodes, gold })]
}

/// 公司人才流动。
pub(super) const fn turnover(gold: u8) -> [Effect; 2] {
    [Gold(gold), On(Entry(RerollRight(3)))]
}

/// 市场干预。
pub(super) const fn market_intervention(every: u8, cost: u8, rolls: u8) -> [Effect; 2] {
    [
        Refreshes(rolls as u16),
        On(RefreshTier {
            every,
            first: true,
            cost: Some(cost),
        }),
    ]
}

/// 恢复生机。
pub(super) const fn revival(hp: u8) -> [Effect; 1] {
    [On(FinalBossHeal(hp))]
}

/// 扩充团队。
pub(super) const fn expand_team(one: u8, two: u8, three: u8) -> [Effect; 3] {
    [
        Recruit {
            cost: 1,
            stars: 1,
            count: one,
        },
        Recruit {
            cost: 2,
            stars: 1,
            count: two,
        },
        Recruit {
            cost: 3,
            stars: 1,
            count: three,
        },
    ]
}

/// 武装支援。
pub(super) const fn armed_support(items: u8, cost: u8, count: u8, gold: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Recruit {
            cost,
            stars: 1,
            count,
        },
        Grant(Random(Basic, items)),
    ]
}

/// 全员晋升。
pub(super) const fn promote_team(wrenches: u8) -> [Effect; 2] {
    [PromoteField, Grant(Item(RemovalWrench, wrenches))]
}

/// 合并同类项。
pub(super) const fn duplicate_offers(gold: u8, rolls: u8) -> [Effect; 2] {
    [Refreshes(rolls as u16), On(DuplicateGold(gold))]
}

/// 无伤通关。
pub(super) const fn no_casualties(gold: u8, items: u8) -> [Effect; 2] {
    [
        Grant(Equipment(350205, items)),
        On(Reported(NoKnockout(gold))),
    ]
}

/// 气氛组。
pub(super) const fn cheering(xp: u8, now: u8) -> [Effect; 2] {
    [Xp(now), On(Reported(ZeroDamageXp { members: 2, xp }))]
}

/// 健康充值。
pub(super) const fn health_top_up(amount: u8) -> [Effect; 1] {
    [Health(amount)]
}

/// 溜佩佩。
pub(super) const fn walk_peppy(gold: u8, power: u8) -> [Effect; 3] {
    [
        Gold(gold),
        Grant(Companion(1)),
        Modify(Team(CompanionPower { npc_id: 1, power })),
    ]
}

/// 招财狗。
pub(super) const fn lucky_dog() -> [Effect; 2] {
    [Grant(Companion(5)), On(PayCompanions)]
}

/// 买彩票。
pub(super) const fn lottery(count: u8, furnaces: u8) -> [Effect; 2] {
    [
        Grant(Random(StarEmblem, count)),
        Grant(Item(Furnace, furnaces)),
    ]
}

/// 许诺特权。
pub(super) const fn promised_privilege(nodes: u8, count: u8) -> [Effect; 1] {
    [On(AfterEntries(nodes, Boxes(Privilege, count)))]
}

/// 赌神•银。
pub(super) const fn gambler() -> [Effect; 1] {
    [Grant(Equipment(crate::items::DICE, 1))]
}

/// 钻石商人。
pub(super) const fn diamond_merchant() -> [Effect; 1] {
    [On(LevelEquipment(9, crate::items::WEALTH_DIAMOND))]
}

/// 保险。
pub(super) const fn insurance(loss: u8, gold: u8, items: u8) -> [Effect; 1] {
    [On(HealthLoss {
        every: loss,
        gold,
        items,
    })]
}

/// 自由市场。
pub(super) const fn free_market(count: u8) -> [Effect; 2] {
    [Replace(BasicItem(BasicBox)), Grant(Boxes(BasicBox, count))]
}

/// 先亏后盈。
pub(super) const fn loss_leader(loss: u8, nodes: u8, count: u8) -> [Effect; 2] {
    [
        LoseHealth(loss),
        On(AfterNodes(nodes, Boxes(BasicBox, count))),
    ]
}

/// 团队力量•银。
pub(super) const fn team_power(power: u8) -> [Effect; 1] {
    [Modify(Team(TraitPower(power)))]
}

/// 应援团。
pub(super) const fn fan_club(speed: u8) -> [Effect; 1] {
    [Modify(Team(BackRowSpeed { minimum: 4, speed }))]
}

/// 正能量。
pub(super) const fn positive_energy(energy: u8) -> [Effect; 1] {
    [Modify(Buff(Energy(energy)))]
}

/// 完美开局。
pub(super) const fn perfect_start(power: u8, progress: u8) -> [Effect; 1] {
    [Modify(Buff(EarlyPower { power, progress }))]
}

/// 基层贡献。
pub(super) const fn grassroots(speed: u8, reduction: u8, scale: u8) -> [Effect; 1] {
    [Modify(Team(CostBonus {
        cost: 1,
        speed,
        reduction,
        scale,
    }))]
}

/// 榜样的力量•银。
pub(super) const fn role_model(power: u8) -> [Effect; 1] {
    [Modify(Buff(LeaderPower(power)))]
}

/// 当头一棒。
pub(super) const fn opening_blow(damage: u8, vulnerability: u8) -> [Effect; 1] {
    [Modify(Buff(Wave {
        damage,
        vulnerability,
    }))]
}

/// 简单模式。
pub(super) const fn easy_mode(levels: u8) -> [Effect; 1] {
    [Modify(Difficulty {
        levels,
        elite_only: false,
    })]
}

/// 难度修改器。
pub(super) const fn difficulty_modifier(levels: u8) -> [Effect; 1] {
    [Modify(Difficulty {
        levels,
        elite_only: true,
    })]
}

/// 精密拆装·银。
pub(super) const fn precision_tools(wrenches: u8, items: u8) -> [Effect; 2] {
    [
        Grant(Item(crate::items::Consumable::PrecisionWrench, wrenches)),
        Grant(Random(Basic, items)),
    ]
}

/// 好运令牌·银。
pub(super) const fn lucky_token(nodes: u8, count: u8) -> [Effect; 1] {
    [On(AfterEntries(
        nodes,
        Item(crate::items::Consumable::LuckyToken, count),
    ))]
}

/// 幸运喷雾。
pub(super) const fn lucky_spray(damage: u8) -> [Effect; 1] {
    [Modify(Buff(LuckyDamage(damage)))]
}

/// 成长的快乐。
pub(super) const fn joy_of_growth(level: u8, amount: u8, xp: u8) -> [Effect; 2] {
    [Xp(xp), Modify(XpDiscount { level, amount })]
}

/// 二极管。
pub(super) const fn diode(health: u8, gold: u8) -> [Effect; 3] {
    [Health(health), Gold(gold), Replace(ExtremeEncounters)]
}

/// 免费升舱。
pub(super) const fn free_upgrade(levels: u8) -> [Effect; 1] {
    [Modify(EncounterRewardLevel(levels))]
}

/// 无害垃圾。
pub(super) const fn harmless_trash(item: u32, gold: u8) -> [Effect; 2] {
    [Grant(Equipment(item, 1)), Gold(gold)]
}

/// 免战牌。
pub(super) const fn truce(count: u8, xp: u8) -> [Effect; 2] {
    [Xp(xp), Replace(SkipBattles(count))]
}

/// 星星相印。
pub(super) const fn star_pair(gold: u8, count: u8) -> [Effect; 2] {
    [
        Grant(Item(EmployeeProjector, count)),
        On(ThreeStarGold(gold)),
    ]
}

/// 片场解散。
pub(super) const fn disband() -> [Effect; 1] {
    [DismissSpotlights]
}

/// 投资升级。
pub(super) const fn upgrade_investment() -> [Effect; 1] {
    [On(UpgradeNextInvestment)]
}

/// 实习生培养计划。
pub(super) const fn interns(now: u8, nodes: u8, power: u8, later: u8) -> [Effect; 3] {
    use crate::items::Consumable::InternProjector;
    [
        Grant(Item(InternProjector, now)),
        On(AfterEntries(nodes, Item(InternProjector, later))),
        super::shared::cost_bonus(1, power, 0),
    ]
}
