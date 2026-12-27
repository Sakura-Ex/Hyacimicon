//! 4.7 战斗优先级对照表，依据 TurnBasedGameData 的 dfdfe3337 快照。
//!
//! 每个类型对应一张独立的表。显式判别值供核对配置使用，跨表数值没有比较意义。
//! 变体注释标记当前调度分支的接入进度。待设计项可按原配置名检索。
//!
//! # 为场景选择优先级
//!
//! - 同一事件内的监听顺序由 [登记时的优先级](super::Mechanics::register_trigger_at)
//!   决定。负值先于默认值零，正值随后，同级按登记顺序。嵌套事件先结清。
//! - 终结技、额外回合和显式指定为行动的额外战技使用 [插入行动档位](super::InsertActionPriority)。
//! - 追击、纯效果和其余额外战技使用 [插入能力档位](super::InsertAbilityPriority)。
//!
//! 调度器在成功入队时固定队列和档位。各队列内小值在前，同档按入队顺序。
//! 轮到出队时先看当前窗口允许哪些请求。通常先处理可执行的插入行动。
//! 自然回合首次选招前，能力队列中可以先执行纯效果，普通追击要等选招后。
//! 同回合续选期间，普通额外回合等待，终结技和追击可以插入。
//!
//! # 示例
//!
//! 同一终结技的普通请求和免费请求可分别设置次序。重复设置同一种请求会更新原规则。
//!
//! ```
//! use battle_core::model::{InsertActionPriority, Mechanics, RequestKind};
//!
//! let mut rules = Mechanics::default();
//! rules.set_insert_action_priority(battle_core::model::UnitId(0), RequestKind::Ultimate, "终结技", InsertActionPriority::Normal);
//! rules.set_insert_action_priority(battle_core::model::UnitId(0), RequestKind::FreeUltimate, "终结技", InsertActionPriority::Assist);
//! rules.set_insert_action_priority(battle_core::model::UnitId(0), RequestKind::FreeUltimate, "终结技", InsertActionPriority::Chain);
//! let entries = &rules.insert_action_priorities[&battle_core::model::UnitId(0)];
//! assert_eq!(entries.len(), 2);
//! assert_eq!(entries[0].priority, InsertActionPriority::Normal);
//! assert_eq!(entries[1].priority, InsertActionPriority::Chain);
//! ```

/// `InsertActionPriority` 的原始行动档位。场景通过
/// [设置插入行动优先级](super::Mechanics::set_insert_action_priority) 选择已开放的档位。
/// 特殊行动与普通终结技、额外回合相遇时的窗口仍待核对。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum InsertAction {
    /// `PROG_Default` 已接入。
    Normal = 0,
    /// `StartElationTime` 有相关机制，调度顺序待核对。
    StartMoment = 50,
    /// `RestartElationTime` 已接入换波与转阶段续放。跨队列次序待核对。
    RestartMoment = 51,
    /// `Summon_Activity` 有相关机制，调度顺序待核对。
    SummonActivity = 100,
    /// `Character_AssistSkill` 已接入。
    Assist = 101,
    /// `Character_ChainSkill` 已接入。
    Chain = 102,
    /// `ElationTime` 有相关机制，调度顺序待核对。
    Moment = 150,
    /// `Windfury` 待设计。
    Windfury = 200,
    /// `SkillInterception` 待设计。
    Interception = 300,
}

/// `InsertAbilityPriority` 的原始能力档位。场景通过
/// [设置插入能力优先级](super::Mechanics::set_insert_ability_priority) 选择已开放的档位。
/// 攻击后续结算、关卡强制行为、敌方和欢愉时刻的队列边界仍待核对。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum InsertAbility {
    /// `Highest` 待设计。
    Highest = 0,
    /// `LevelPerformAvatarInsert` 待设计。
    StageAllyInsert = 14,
    /// `LevelPerformAvatar` 待设计。
    StageAlly = 15,
    /// `LevelPerformMonster` 待设计。
    StageEnemy = 25,
    /// `MonsterForceKill` 待设计。
    EnemyForceKill = 34,
    /// `MonsterChangePhase` 有相关机制，调度顺序待核对。
    EnemyChangePhase = 35,
    /// `UseElationSkill` 有相关机制，调度顺序待核对。
    ElationSkill = 44,
    /// `AvatarReviveSelf` 已接入。
    RecoverSelf = 45,
    /// `AvatarHealSelf` 已接入。
    HealSelf = 48,
    /// `AvatarReviveOthers` 待设计。
    ReviveAlly = 55,
    /// `AvatarHealOthers` 已接入。
    HealAlly = 58,
    /// `MonsterBattleCry` 敌人入场战吼。
    EnemyBattleCry = 60,
    /// `MonsterChangeState` 敌人阶段切换。
    EnemyChangeState = 62,
    /// `DuringElationTime_MonsterReviveSelf` 待设计。
    MomentEnemyReviveSelf = 71,
    /// `DuringElationTime_MonsterHealSelf` 待设计。
    MomentEnemyHealSelf = 72,
    /// `DuringElationTime_MonsterReviveOthers` 待设计。
    MomentEnemyReviveAlly = 73,
    /// `DuringElationTime_MonsterHealOthers` 待设计。
    MomentEnemyHealAlly = 74,
    /// `DuringElationTime_MonsterBuffSelf_Elation` 待设计。
    MomentEnemyBuffSelf = 75,
    /// `DuringElationTime_MonsterBuffOthers_Elation` 待设计。
    MomentEnemyBuffAlly = 76,
    /// `DuringElationTime_MonsterDeathRattleByLevel` 待设计。
    MomentStageDeathRattle = 77,
    /// `DuringElationTime_MonsterDeathRattleTogether` 待设计。
    MomentJointDeathRattle = 78,
    /// `DuringElationTime_MonsterDeathRattle` 待设计。
    MomentDeathRattle = 79,
    /// `DuringElationTime_MonsterSummon` 待设计。
    MomentSummon = 80,
    /// `DuringElationTime_UseElationSkill` 待设计。
    MomentSkill = 81,
    /// `AvatarBuffSelf` 已接入。
    BuffSelf = 85,
    /// `AvatarInsertAttackSelf` 已接入。
    Attack = 95,
    /// `AvatarInsertAttackSelfResolve` 待设计。
    ResolveAttack = 96,
    /// `AvatarBuffOthers` 已声明，待接入角色。
    BuffAlly = 125,
    /// `AvatarInsertAttackOthers` 已声明，待接入角色。
    AllyAttack = 135,
    /// `AvatarInsertAttackOthersResolve` 待设计。
    ResolveAllyAttack = 136,
    /// `PROG_AvatarLowest` 待设计。
    AllyLowest = 145,
    /// `MonsterReviveSelf` 有相关机制，调度顺序待核对。
    EnemyReviveSelf = 165,
    /// `MonsterHealSelf` 待设计。
    EnemyHealSelf = 168,
    /// `MonsterReviveOthers` 待设计。
    EnemyReviveAlly = 175,
    /// `MonsterHealOthers` 待设计。
    EnemyHealAlly = 178,
    /// `MonsterBuffSelf` 敌方自身状态变化。
    EnemyBuffSelf = 185,
    /// `MonsterBuffSelf_Elation` 待设计。
    EnemyElationBuffSelf = 186,
    /// `MonsterInsertAttackSelf` 已接入。
    EnemyAttack = 195,
    /// `MonsterInsertAttackSelfResolve` 待设计。
    ResolveEnemyAttack = 196,
    /// `MonsterBuffOthers` 待设计。
    EnemyBuffAlly = 225,
    /// `MonsterBuffOthers_Elation` 待设计。
    EnemyElationBuffAlly = 226,
    /// `MonsterInsertAttackOthers` 待设计。
    EnemyAllyAttack = 235,
    /// `MonsterInsertAttackOthersResolve` 待设计。
    ResolveEnemyAllyAttack = 236,
    /// `MonsterDeathRattleByLevel` 有相关机制，调度顺序待核对。
    StageDeathRattle = 243,
    /// `MonsterDeathRattleTogether` 有相关机制，调度顺序待核对。
    JointDeathRattle = 244,
    /// `MonsterDeathRattle` 有相关机制，调度顺序待核对。
    DeathRattle = 245,
    /// `MonsterSummon` 有相关机制，调度顺序待核对。
    EnemySummon = 246,
    /// `PROG_MonsterLowest` 待设计。
    EnemyLowest = 247,
    /// `PROG_Default` 已接入。
    Unspecified = 999999,
}

impl InsertAbility {
    /// `PROG_DynamicLowest` 与 [Self::Unspecified] 同值，待核对两种来源的适用条件。
    pub const DYNAMIC_LOWEST: Self = Self::Unspecified;
}

/// `ModifierEffectPriority`，状态效果。待设计同刻状态结算与事件监听之间的先后。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum ModifierEffect {
    /// `HardControl` 待设计。
    HardControl = 0,
    /// `DealDamageBlackSwan` 待设计。
    BlackSwanDamage = 9,
    /// `DealDamage` 待设计。
    Damage = 10,
    /// `SoftControl` 待设计。
    SoftControl = 20,
    /// `Debuff` 待设计。
    Debuff = 30,
    /// `Buff` 待设计。
    Buff = 40,
    /// `Counter` 待设计。
    Counter = 50,
    /// `Marker` 待设计。
    Marker = 60,
    /// `PROG_Default` 待设计。
    Default = 999999,
}

/// `ModifierOverrideOnHitEffectPriority`，受击效果覆盖。待核对自身与其他单位改写同一效果的规则。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HitOverride {
    /// `ModifySelf` 待设计。
    SelfOnly = 0,
    /// `ModifyOthers` 待设计。
    Others = 1,
}

impl HitOverride {
    /// `PROG_Default` 与 [Self::SelfOnly] 同值，待核对两种来源的适用条件。
    pub const DEFAULT: Self = Self::SelfOnly;
}

/// `SpecialBpPriority`，特殊战技点。待核对替代资源的消耗、返还和溢出顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum SpecialSkillPoint {
    /// `High` 待设计。
    High = 0,
    /// `Middle` 待设计。
    Middle = 10,
    /// `Low` 待设计。
    Low = 20,
    /// `PROG_Default` 待设计。
    Default = 21,
}

/// `AIUltraSkillPriority`，自动终结技。待核对多个角色同时可用时的策略选择。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AutoUltimate {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `OnlyBuff` 用于云璃本体和前台的格挡终结技。
    Buff = 10,
    /// `DamageAndBuff` 待设计。
    DamageAndBuff = 20,
    /// `InsertActionAndBuff` 待设计。
    InsertAndBuff = 25,
    /// `DamageBeforeHeal` 待设计。
    DamageBeforeHeal = 30,
    /// `AddHP` 待设计。
    Heal = 40,
    /// `DamageAfterHeal`，治疗之后插入伤害终结技。
    DamageAfterHeal = 50,
    /// `AddSP` 待设计。
    AddSp = 60,
    /// `AddTeamSP` 待设计。
    AddTeamSp = 70,
    /// `MakeTeammateUnableToUseUltraSkill` 待设计。
    BlockAllyUltimate = 80,
    /// `ChargeAllOtherSP` 待设计。
    ChargeOthers = 90,
}

/// `CrazyAIBehaviorPriority`，特殊自动行为。待核对禁止开大的适用窗口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AutoBehavior {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `NoUltra` 待设计。
    NoUltimate = 1,
}

/// `AIUpperGroupPriority`，策略来源。待核对强制指令、玩家指定和队伍集火的覆盖顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AutoGroup {
    /// `Game_Force` 待设计。
    Forced = 99999,
    /// `Player_Specified` 待设计。
    Player = 1200,
    /// `Level_High` 待设计。
    StageHigh = 1000,
    /// `Activity_High` 待设计。
    ActivityHigh = 900,
    /// `Monster_High` 待设计。
    EnemyHigh = 500,
    /// `Avatar_High` 待设计。
    CharacterHigh = 200,
    /// `Avatar_TeamFocus` 待设计。
    TeamFocus = 80,
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `Level_Low` 待设计。
    StageLow = -1000,
}

/// `AISkillPrecheckPriority`，策略预检。待核对助战与普通技能的资格检查顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AutoPrecheck {
    /// `Assist` 待设计。
    Assist = 1,
    /// `PROG_Default` 待设计。
    Default = 0,
}

/// `SwitchBattleAreaPriority`，战场切换。待确认是否会改变目标名单或可执行窗口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BattleArea {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `GamePlay` 待设计。
    Mode = 100,
    /// `Monster` 待设计。
    Enemy = 200,
    /// `Character` 待设计。
    Character = 300,
    /// `Force` 待设计。
    Forced = 99999,
}

/// `OnEnterBattle`，进入战斗。待核对创建实体、装载状态、开场伤害与插入申请的先后。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum EnterBattle {
    /// `GlobalBuffInit` 已接入银狼 LV.999 的防火墙监听。
    GlobalBuff = -93,
    /// `ServantCreate` 已接入阿格莱雅秘技的衣匠创建。
    CreateMemosprite = -92,
    /// `DefineHPSharedGroup` 待设计。
    SharedHp = -91,
    /// `LevelBuff` 已接入千冶·刃的淬刀分配。
    StageBuff = -90,
    /// `CharacterBeforeBattle` 已接入图鉴前五位的对应开场效果。
    BeforeBattle = -85,
    /// `CharacterBuffAdv` 待设计。
    EarlyBuff = -81,
    /// `CharacterBuff` 已接入图鉴前三十一位的对应开场增益。
    CharacterBuff = -80,
    /// `CharacterLateBuff` 已接入砂金开场护盾。
    LateBuff = -79,
    /// `StanceBreak` 待设计。
    StanceBreak = -70,
    /// `AvatarDamage` 已接入前三十一位的对应开场攻击或申请，实际施放按各自动作结算。
    CharacterDamage = -60,
    /// `FeverBreak` 待设计。
    FeverBreak = -59,
    /// `AvatarInsertAbility` 已接入翡翠后台签约、昔涟开波追击、姬子·启行和银狼 LV.999 秘技、爻光领域及后台罗刹结界的申请。
    CharacterInsert = -55,
    /// `MonsterDamage` 待设计。
    EnemyDamage = -50,
    /// `MonsterInsertAbility` 待设计。
    EnemyInsert = -45,
    /// `PROG_Default` 已接入寒鸦的开场速度快照。
    Default = 0,
    /// `AvatarLateExcute` 待设计。
    LateCharacter = 10001,
    /// `AfterAllEnterBattle` 待设计。
    AfterAll = 999999,
}

/// `OnLimboWaitHeal`，濒死救援。待核对生命连接、转阶段与各类救援的竞争。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum FatalRescue {
    /// `BloodLink` 待设计。
    BloodLink = -100,
    /// `ChangePhase` 有相关机制，调度顺序待核对。
    ChangePhase = -90,
    /// `RemoveSpecialMod` 待设计。
    RemoveSpecialStatus = -89,
    /// `AvatarReviveSelf` 已接入。
    SelfRescue = -80,
    /// `AvatarReviveOthers` 已接入。
    AllyRescue = -70,
    /// `CastoriceReviveOthers` 遐蝶全局技「月茧」在角色自救和队友救援后响应，
    /// 使本次行动中仍受到致命攻击的我方角色保留 1 点生命。
    CastoriceRescue = -69,
    /// `RogueBuff` 待设计。
    RogueBuff = -60,
    /// `MonsterReviveSelf` 待设计。
    EnemySelfRescue = -50,
    /// `MonsterReviveOthers` 待设计。
    EnemyAllyRescue = -40,
    /// `PROG_Default` 待设计。
    Default = 0,
}

/// `OnPhase1`，第一阶段。待核对被动伤害、状态计时和回合上限检查的时点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PhaseOne {
    /// `TurnLimitCheck` 待设计。
    TurnLimit = -12,
    /// `Phase1StartMark` 待设计。
    StartMark = -11,
    /// `AvatarPassiveBeforeDamage` 待设计。
    BeforeDamage = -10,
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `XP_Elite01_02_Passive` 待设计。
    ElitePassive = 80,
    /// `BlackSwanPassive` 待设计。
    BlackSwanPassive = 90,
    /// `HarscylinePassive` 待设计。
    HarscylinePassive = 91,
    /// `AvatarPassiveAfterDamage` 待设计。
    AfterDamage = 100,
    /// `AvatarBuffLifeStepMoment` 待设计。
    BuffTick = 200,
}

/// `OnPhase2`，第二阶段。待核对计数器推进时点。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum PhaseTwo {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `CounterLifeStepMoment` 待设计。
    CounterTick = 100,
}

/// `OnBeforeBeingHeal`，治疗前。待区分治疗量修改完成与最终统计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BeforeHeal {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `ModifyHealDataFinish` 待设计。
    FinishModifiers = 100,
    /// `FinalStatistics` 待设计。
    FinalStats = 200,
}

/// `OnHPChange`，生命变化。待核对特殊处理与普通生命通知的关系。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum HpChange {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `GluttonyProcess` 待设计。
    Gluttony = 100,
}

/// `OnAfterAttack`，攻击结束。待区分攻击标记关闭、最终伤害、汇总和处决。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum AfterAttack {
    /// `ForAttackFlagClose` 待设计。
    CloseAttackFlag = -100,
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `FeverBreak` 待设计。
    FeverBreak = 100,
    /// `FinalDamage` 待设计。
    FinalDamage = 400,
    /// `DamageSum` 待设计。
    DamageSum = 500,
    /// `Execute` 待设计。
    Execute = 600,
}

/// `OnListenCharacterCreate`，角色创建。待核对单个实例与全部实例完成创建的边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CharacterCreated {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `AfterAllListenCharacterCreate` 待设计。
    AfterAll = 1000,
}

/// `OnListenBattleEventCreate`，战斗事件单位创建。待核对批量创建完成的边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BattleEventCreated {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `AfterAllListenBattleEventCreate` 待设计。
    AfterAll = 1000,
}

/// `OnListenCharacterDie`，角色死亡。待核对群体死亡和立即复活时的通知顺序。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CharacterDied {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `AfterAllListenCharacterDie` 待设计。
    AfterAll = 1000,
}

/// `OnListenCharmMakeDamage`，Charm 伤害。待确认触发来源及伤害类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum CharmDamage {
    /// `BeforeDamage` 待设计。
    BeforeDamage = -100,
    /// `PROG_Default` 待设计。
    Default = 0,
}

/// `OnListenElationTimeStart`，欢愉时刻开始。待核对关卡处理前后的监听。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MomentStart {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `StageElation` 待设计。
    Stage = 100,
    /// `AfterStageElation` 待设计。
    AfterStage = 101,
}

/// `OnListenElationTimeEnd`，欢愉时刻结束。待核对关卡结算与普通请求恢复的先后。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum MomentEnd {
    /// `BeforeStageElation` 待设计。
    BeforeStage = -101,
    /// `StageElation` 待设计。
    Stage = -100,
    /// `PROG_Default` 待设计。
    Default = 0,
}

/// `OnBeforeSkillUse`，技能使用前。待核对与扣费、锁定目标的先后。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BeforeSkill {
    /// `BeforeSkillUse` 待设计。
    BeforeUse = -100,
    /// `PROG_Default` 待设计。
    Default = 0,
}

/// `OnBeforeMortallyWonded`，致命伤前。待核对最终处理与濒死救援的边界。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum BeforeMortalWound {
    /// `PROG_Default` 待设计。
    Default = 0,
    /// `FinalProcess` 待设计。
    FinalProcess = 100,
}
