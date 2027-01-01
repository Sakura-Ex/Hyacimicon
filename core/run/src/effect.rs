//! 共享的运营效果。静态配置在选择时拆分为即时奖励、修正和事件监听。
//!
//! 从 [`crate::RunState::effects`] 获取 [`Effects`]。按 [`Effects::records`] 找到具体来源，
//! 用 [`Effects::status`] 区分手动暂停、被覆盖和到期。修改来源时把原 [`EffectHandle`]
//! 交给 [`crate::RunState::set_effect_active`]。恢复持续效果时沿用已积累的进度。
mod bind;
mod economy;
mod events;
mod health;
mod member;
mod modifiers;
mod participation;
mod refresh;
mod rewards;
mod source;
#[cfg(test)]
mod source_tests;
mod timed;
mod triggers;
mod variables;

pub use member::MemberTarget;
pub use source::{EffectHandle, EffectRecord, EffectSource, EffectStatus};

pub(crate) use economy::{CuratedShop, ShopReward};
pub(crate) use health::CombatHealth;
pub(crate) use member::BasisPoints;
pub(crate) use participation::Participation;
pub(crate) use refresh::RefreshGoal;

use crate::{
    CharacterId, RunState,
    environment::InvestmentQuality,
    items::{Consumable, EquipmentBoxKind, EquipmentKind},
    route::NodeKind,
};
use modifiers::Modifiers;
use std::sync::{Arc, LazyLock};
use timed::{Expiration, Timed};
use triggers::Triggers;
use variables::{Variable, Variables};

pub(crate) type Draw<'a> = &'a mut dyn FnMut(usize) -> usize;
/// 组合奖励里的同费用、同星级随机角色。组内每份独立抽取。
#[derive(Clone, Copy, Debug)]
pub(crate) struct RecruitGroup {
    pub cost: u8,
    pub stars: u8,
    pub count: u8,
}

pub(crate) type TalentPacks = &'static [&'static [RecruitGroup]];

#[derive(Clone, Copy, Debug)]
pub(crate) enum Reward {
    TrailblazePower(u8),
    TalentPack(TalentPacks),
    RandomCharacters {
        cost: u8,
        count: u8,
    },
    SpotlightCredits {
        changes: u8,
        refreshes: u8,
    },
    OwnedEmblem,
    EmblemCompanion(u32),
    Character(CharacterId),
    CoinCrystal(rewards::CoinCrystal),
    Companion(u32),
    EquippedNpc {
        npc_id: u32,
        equipment: [Option<u32>; 3],
    },
    EquipmentCopies {
        pool: &'static [u32],
        count: u8,
    },
    Orb(crate::items::CrystalQuality, u32),
    Equipment(u32, u8),
    Crystal(crate::items::CrystalQuality),
    Item(Consumable, u8),
    Boxes(EquipmentBoxKind, u8),
    Random(EquipmentKind, u8),
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum RosterDraw {
    Half { after: u8 },
    Sample(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum Effect {
    DismissSpotlights,
    ExchangeHealth,
    RecruitRoster {
        roles: &'static [u32],
        draw: RosterDraw,
    },
    RecruitTier(u8),
    RandomInvestment(InvestmentQuality),
    GoldForMissingHealth,
    CopyPeppy,
    ChooseEndorsement,
    RecruitRole {
        role: crate::catalog::S2RoleId,
        count: u8,
    },
    Gold(u8),
    Xp(u8),
    Refreshes(u16),
    Health(u8),
    LoseHealth(u8),
    Streak(u8),
    Grant(Reward),
    Recruit {
        cost: u8,
        stars: u8,
        count: u8,
    },
    RepeatRecruit {
        cost: u8,
        stars: u8,
        after_supply: u8,
    },
    RecruitWithGold {
        cap: u8,
        price: u8,
        cost: u8,
    },
    SellAll(u8),
    PromoteField,
    Deposit {
        nodes: u8,
        bonus: u8,
    },
    Choice {
        nodes: u8,
        quality: InvestmentQuality,
        refreshes: u8,
        now: bool,
    },
    On(Trigger),
    Modify(Modifier),
    Replace(Replacement),
}
/// 下个首领节点结束时发放的一次性奖励。
#[derive(Clone, Copy, Debug)]
pub(crate) enum BossReward {
    BasicSet(u8),
    SaleValue,
}

/// 按事件登记的动作。计数器在选择时按来源分配。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Trigger {
    Participated(MemberTarget, Participation),
    RetainParticipants,
    ManualRefresh(RefreshGoal),
    PlaneRefreshes {
        grants: [u8; 3],
        policy: crate::environment::UnusedRefreshes,
    },
    /// 初次抽到的角色固定到该来源，恢复监听后继续招募同一角色。
    RecurringRecruit {
        character: CharacterId,
        after_supply: u8,
    },
    /// 第一、二、三位面分别为 0、1、2。
    PlaneItems(usize, Reward),
    StreakEquipment {
        wins: u8,
        item: u32,
    },
    NewHire,
    SpotlightRefresh(u8),
    ThreeStarGold(u8),
    PromotionPair {
        cost: u8,
        stars: u8,
        reward: Consumable,
    },
    LevelEntryXp {
        minimum: u8,
        entries: u8,
        xp: u8,
    },
    Income {
        gold: u8,
        entries: Option<u8>,
    },
    Entry(EntryAction),
    EntryXp(EntryCondition, u8),
    Reported(StatReward),
    NextBoss(BossReward),
    Enter(NodeKind, Reward),
    Complete(NodeKind, Reward),
    AfterNodes(u8, Reward),
    AfterEntries(u8, Reward),
    EveryEntries(u8, Reward),
    FollowingEntries(u8, Reward),
    GuestPeppy(u8),
    LevelEquipment(u8, u32),
    LevelGold {
        level: u8,
        gold: u8,
    },
    FinalSupplyGold(u8),
    BossGold(u8),
    PlaneReward {
        xp: u8,
        rolls: u8,
    },
    DuplicateGold(u8),
    Craft(u8),
    OwnedCopies {
        copies: u8,
        item: Consumable,
        count: u8,
    },
    UpgradeNextInvestment,
    ProgressiveTraits {
        initial: u8,
        rewards: &'static [Reward],
    },
    TraitGoal {
        minimum: u8,
        reward: Reward,
    },
    PowerGoal {
        power: u32,
        gold: u8,
    },
    HealthLoss {
        every: u8,
        gold: u8,
        items: u8,
    },
    PurchaseRebate {
        cost: u8,
        every: u8,
        gold: u8,
    },
    FirstPurchaseXp([u8; 5]),
    RefreshTier {
        every: u8,
        first: bool,
        cost: Option<u8>,
    },
    TimedRefresh {
        interval: u8,
        count: u8,
    },
    PayCompanions,
    FinalBossHeal(u8),
    KillDrop(u8),
    EntryGrowth {
        speed: u8,
        power: u8,
        hp: u8,
    },
    LevelResources {
        gold: u8,
        energy: u8,
    },
    StealOnLevel(u8),
    RefundRefresh(u8),
    LevelRecruit {
        gold: u8,
        offset: u8,
        stars: u8,
    },
    NextRewardCrystal(u32),
    PromoteOnXp,
    PlaneShop {
        count: u8,
        cost: u8,
        gold: u8,
    },
    PaidRefreshXp(u8),
    ExpireRefreshes(u8),
    BossHeal(u8),
    BattleHeal(u8),
    BeforeDefeat {
        hp: u8,
        xp: u8,
        gold: u8,
    },
    ExpireEmployees,
    MineCrystal(u8),
}

/// 可合并的常驻修正，结算时直接读取。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Modifier {
    ShopStars {
        base: u8,
        step: u8,
    },
    Difficulty {
        levels: u8,
        elite_only: bool,
    },
    SlotBonus {
        damage: u8,
        hp: u8,
    },
    Population(u8),
    FleetPrivilege(u8),
    SharedAha(u8),
    Buff(Buff),
    Team(TeamRule),
    Member(MemberRule),
    RandomRowPower {
        count: u8,
        front: u8,
        back: u8,
    },
    DiamondDamage(u8),
    InterestCap(u8),
    /// 每实际获得 1 金币利息独立判定一次免费刷新。
    RefreshPerInterest(u8),
    XpDiscount {
        level: u8,
        amount: u8,
    },
    DisableRightAffix,
    EncounterRewardLevel(u8),
    EncounterRewards(u8),
    LossFactor(u8),
    StreakMultiplier(u8),
    StreakDifficulty,
}

/// 替换基础行为或限制可用操作。先确定使用哪条规则，再计算金额。
#[derive(Clone, Copy, Debug)]
pub(crate) enum Replacement {
    ShopLock { nodes: u8, gold: u8 },
    BenchLimit { nodes: u8, seats: u8, items: u8 },
    PromotePurchase { cost: u8, stars: u8 },
    ExtraSupply,
    TakeAllSupply { fewer: u8, supplies: u8 },
    Dissolve(&'static crate::route::session::Dissolution),
    TemporaryPrivilege(u8),
    FuseEquipment,
    AutoInvestment(InvestmentQuality),
    EquipmentSales,
    SkipBattles(u8),
    PromoteEachCost(u8),
    ExtremeEncounters,
    LuckyCraft,
    RecommendedDice,
    WelcomePackage { worn: u8, limit: u8 },
    BasicItem(EquipmentBoxKind),
    KeepStreak { extra_loss: u8 },
    BattleStars { cost: u8, stars: u8, power: u8 },
    DisassembleOnSale,
    UpgradeBasic,
    AhaTemplates { damage: u8, choices: u8 },
    DisableInterest,
    XpPayment(crate::transaction::ShopXpPrice),
    Endorsement { materials: [u32; 2], product: u32 },
    TraitCap(u8),
    LevelCap(u8),
    RewardRoute(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryCondition {
    AtMost(u8),
    AtLeast(u8),
    EmptyInventory,
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum EntryAction {
    RerollBag,
    RerollLeft(u8),
    RerollRight(u8),
    FreeRolls(u8),
    UnspentRolls(u8),
    UnspentInterest,
    LeftBenchXp,
    AlwaysXp(u8),
    SurplusRolls { threshold: u8, step: u8, cap: u8 },
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum StatReward {
    ZeroDamageXp { members: u8, xp: u8 },
    HealByAv { av: u8, cap: u8 },
    GoldByAv { av: u8, cap: u8 },
    NoKnockout(u8),
}
#[derive(Clone, Copy, Debug)]
pub(crate) enum Buff {
    Mitigation(u8),
    TrainDamage(u8),
    ExtraUltimates(u8),
    SummonPower(u8),
    Reflection { per_hit: u8, limit: u8 },
    ExecuteBelow(u8),
    Hammer { damage: u32, boss_cap: u8 },
    DelayedDamage { av: u8, damage: u8 },
    Wave { damage: u8, vulnerability: u8 },
    EarlyPower { power: u8, progress: u8 },
    Energy(u8),
    LeaderPower(u8),
    LeaderTrueDamage(u8),
    FullLuckyDamage(u8),
    SpeedAndLuck { speed: u8, chance: u8, interval: u8 },
    DefenseToDamage(u8),
    LuckyDodge(u8),
    KillEnergy { ordinary: u8, elite: u8 },
    StarAdvantage { speed: u8, damage: u8 },
    Speed(u8),
    FrontPower(u8),
    BackPower(u8),
    LuckyChance(u8),
    ExcessLuck { threshold: u8, damage: u8 },
    LuckyDamage(u8),
    FlatEnergy(u8),
    Damage(u8),
    Crowd { minimum: u8, power: u8 },
    DecayingPower { advance: u8, power: u8, decay: u8 },
    Trauma { hp: u8, penalty: u8 },
    ExchangePower { front: u8, back: u8 },
    RankedPower { leader: u8, others: u8 },
    LuckyHit { damage: u8, turns: u8 },
    TeamPower(u8),
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum MemberRule {
    FrontEidolons(u8),
    Targeted {
        target: MemberTarget,
        bonuses: crate::route::session::MemberBonuses,
    },
    Isolated {
        power: u8,
        reduction: u8,
    },
    Triple {
        speed: u8,
        power: u8,
    },
    WornBonus {
        item: u32,
        bonuses: crate::route::session::MemberBonuses,
    },
}

#[derive(Clone, Copy, Debug)]
pub(crate) enum TeamRule {
    StarCount {
        stars: u8,
        power: u8,
        reduction: u8,
    },
    ActiveTraits {
        power: u8,
        hp: u8,
    },
    UniqueEquipment {
        hp: u8,
        power: u8,
    },
    TraitPower(u8),
    TraitDefense {
        damage: u8,
        reduction: u8,
    },
    WindVolley {
        multiplier: u8,
        extra: u8,
    },
    BackStarPower(u8),
    BackRowTiers {
        speed: [u8; 2],
        power: [u8; 2],
    },
    CompanionPower {
        npc_id: u32,
        power: u8,
    },
    BackRowSpeed {
        minimum: u8,
        speed: u8,
    },
    CostBonus {
        cost: u8,
        speed: u8,
        reduction: u8,
        scale: u8,
    },
}
#[derive(Clone, Debug, Default)]
struct Bindings {
    shop: economy::ShopRules,
    node: economy::NodeRules,
    modifiers: Modifiers,
    triggers: Triggers,
}

/// 局内持续规则的来源、变量和待结算奖励。查询登记与启停状态时使用本局签发的 [`EffectHandle`]。
#[derive(Clone, Debug)]
pub struct Effects {
    due: participation::Due,
    retained: Vec<crate::UnitId>,
    bindings: Arc<Bindings>,
    sources: Arc<Vec<source::Registration>>,
    vars: Variables,
    spent: bool,
    timed: Timed,
    pending: economy::Pending,
    diamond_stacks: Vec<(crate::UnitId, Variable)>,
}
impl Default for Effects {
    fn default() -> Self {
        static EMPTY: LazyLock<Arc<Bindings>> = LazyLock::new(Arc::default);
        Self {
            bindings: Arc::clone(&EMPTY),
            due: Default::default(),
            retained: Vec::new(),
            sources: Arc::default(),
            vars: Variables::default(),
            spent: false,
            timed: Timed::default(),
            pending: Default::default(),
            diamond_stacks: Vec::new(),
        }
    }
}
