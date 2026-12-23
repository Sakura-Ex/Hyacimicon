//! 战斗监听事件、插入请求与触发器声明。
use super::*;

/// Runtime events are dispatched even when replay recording is disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum BattleEvent {
    /// 建立本场状态后分派的全局开战事件。
    BattleStart,
    /// 每次装载新波次后分派的全局事件。
    WaveStart,
    /// 队列本批空位填充完毕，至少一名敌人入场。
    EnemyReinforced,
    /// 同一敌人完成阶段切换后分派一次，主体为该敌人。
    EnemyPhaseChanged,
    /// 敌方单位死亡且未即时复活。同实例转阶段不触发。
    EnemyDefeated,
    /// 每次负面或控制状态成功施加或刷新后分派，主体为接收者。
    DebuffApplied,
    /// 实体的行动和追击限制均已解除，且已有可选敌人。在调度边界派发一次，
    /// 主体为恢复权限者。角色自行检查资源、目标和已排队动作。
    FollowUpReadyAfterControl,
    /// 自然回合开始，选招或执行技能前分派。
    TurnStart,
    /// End of the natural turn's opening phase, after periodic damage.
    NormalTurnStartEnd,
    /// 自然回合收尾时分派。
    TurnEnd,
    /// 完整动作付费后开始执行时分派。
    ActionStart,
    /// 开始执行技能效果列表前分派。
    BeforeSkillUse,
    /// 显式攻击实例开始，或动作首次执行攻击段。
    AttackStart,
    /// 动作直接攻击在段内伤害前逐个通知首次选中的敌对目标。主体和来源为攻击者。
    BeforeAttackHit,
    /// 一次敌对攻击首次命中该单位，读取本击防御属性之前。主体为受击者，来源为攻击者。
    BeforeBeingAttacked,
    /// 一段攻击的所有目标完成结算。
    AttackSegmentEnd,
    /// 单次伤害完成扣盾扣血。
    DamageResolved,
    /// 显式攻击实例收尾或执行 AttackFinish。
    AfterAttack,
    /// 整次攻击收尾一次，携带原主目标和累计命中名单。
    AttackCompleted,
    /// A living recipient was hit by a hostile attack completed by AttackFinish.
    AfterBeingAttacked,
    /// 敌方一次攻击命中存活前台角色后通知一次，排除忆灵。主体为攻击者。
    AfterFrontCharacterAttacked,
    /// 敌方一次攻击命中存活前台目标后通知一次，包含前台忆灵。主体为攻击者。
    AfterFrontTargetAttacked,
    /// The target is about to take a scheduled Burn tick, before its defense is read.
    BeforeBurnDamage,
    /// 技能持续伤害自然跳伤前，含灼烧。
    BeforeDotDamage,
    /// 完整动作效果及收益结算后分派。
    ActionEnd,
    /// 本击扣盾扣血后分派。
    Hit,
    /// 韧性从正值扣至零时分派。
    Break,
    /// 本次削韧已足以击破，在计算击破伤害和写入破韧状态前触发。
    BeforeBreak,
    /// 实际扣血后由本人响应，此时生命可以暂时为零。
    HpLost,
    /// 受击者自身响应后通知其他监听者，保留原攻击来源和受击目标。
    UnitAttacked,
    /// 本人损血响应后通知其他监听者，早于无法战斗判定。
    UnitHpLost,
    /// 敌方攻击扣盾前，主体为本段命中的存活前台角色中生命比例最低者。
    BeforeFrontCharacterDamage,
    /// 存活前台角色实际损血后，允许其他单位响应。
    FrontCharacterHpLost,
    /// 我方单位实际损血后仍存活，含忆灵与主动耗血。
    AllyHpLost,
    /// 我方实际损血，同一次攻击对同一目标仅通知一次。主动耗血逐次通知。
    AllyHpLostOncePerAttack,
    /// 以下护盾事件以持盾者为主体，来源为施加者。
    ShieldGained,
    ShieldBroken,
    ShieldExpired,
    /// 能量变化以实际收支单位为主体，战技点变化以执行者为主体。
    EnergyGained,
    /// 回能超过上限的部分，主体、来源和目标与 EnergyGained 相同。
    EnergyOverflow,
    EnergySpent,
    SkillPointsGained,
    SkillPointsSpent,
    /// 全局时钟实际推进一次，复活罚时不计入。
    TimeAdvanced,
    /// 关联计时条自然到期，主体为拥有者，动作名为计时条的 key。
    TimerExpired,
    /// 实际主动耗血后，事件主体为付出生命的单位。
    HpConsumed,
    /// 逐目标结算治疗，事件主体为治疗者，满血也分派。
    Heal,
    /// 生命仍为零，允许保命效果在进入无法战斗前响应。
    BeforeIncapacitation,
    /// 进入无法战斗，早于系统复活。
    Death,
    /// 系统复活完成，已经扣除本轮罚时。
    Revive,
    /// 敌方目标死亡且未即时复活，事件主体为击杀来源。
    Kill,
    /// The actual recipient of lethal damage died after resolving revival.
    DeathRattle,
    /// 忆灵完成入场登记。主体和目标为本次实例，来源为主人。
    MemospriteEnter,
    /// 忆灵释放站位和行动轴后分派。主体和目标仍为退场实例，来源为主人。
    MemospriteExit,
    /// 首轮或后续轮次装载完额度后分派。
    CycleStart,
    /// 额外回合取得行动权后、重新选招前。终结技插入不计。
    ExtraTurnStart,
    /// 额外回合完成选招或因无招可用而结束。插入终结技已结算，下一额外回合尚未开始。
    ExtraTurnEnd,
    /// 当前倒计时轮次收尾时分派的全局事件。
    CycleEnd,
}

/// 本次伤害、耗血或治疗结算的数值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventValue {
    /// 本场战斗内唯一的攻击实例编号。
    AttackId,
    /// 攻击实例内的段号，开始事件为零。
    SegmentIndex,
    /// 当前攻击实例累计命中次数。
    HitIndex,
    /// 当前攻击实例累计命中的不同单位实例数。
    TargetCount,
    /// 本次攻击及其附伤的累计结算量，含溢出，排除派生真实伤害。
    AttackDamage,
    /// UnitAttacked 收尾时该目标本组累计扣盾前伤害，排除真实伤害。
    TargetAttackDamage,
    /// 本次攻击已实际扣除的敌方韧性，逐目标截去溢出。
    ToughnessLoss,
    /// 经过所有倍率的扣盾前伤害，含溢出。
    Damage,
    ShieldAbsorbed,
    /// 本层增加、击破时吸收或到期时移除的盾量。
    ShieldAmount,
    /// 本次能量或战技点实际收支的绝对值，EnergyOverflow 取溢出量。
    ResourceAmount,
    /// 本次经过的行动值。
    ElapsedAv,
    /// 实际扣血，含伤害、耗血和开场直接扣血。
    HpLoss,
    /// 保底限制前的主动耗血量。
    RequestedHpCost,
    /// 实际支付的生命值。
    HpConsumed,
    /// 应用治疗加成后、按缺血量截断前的理论治疗量。
    Healing,
    /// 目标实际恢复的生命值。
    EffectiveHealing,
    /// 超出目标缺血量的部分。
    Overhealing,
    /// 扣盾与扣血之和，排除溢出。
    EffectiveDamage,
}

/// 以当前监听器持有者为参照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventFlag {
    SourceIsSelf,
    TargetIsSelf,
    Critical,
    LuckyHit,
    /// 本次伤害由附伤效果产生。
    AdditionalDamage,
    /// 当前扣血来自主动消耗。
    HpConsumption,
    /// 本次伤害令生命归零，早于即时复活。
    Lethal,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum LimitScope {
    Action,
    NaturalTurn,
}

impl BattleEvent {
    /// 事件按声明顺序连续编号，新增事件放在 CycleEnd 之前。
    pub(crate) const COUNT: usize = Self::CycleEnd as usize + 1;

    pub(crate) fn is_recipient_reaction(self) -> bool {
        matches!(
            self,
            Self::BeforeBeingAttacked | Self::AfterBeingAttacked | Self::DeathRattle | Self::HpLost
        )
    }

    /// Global events have no unit subject and tick every present owner's lifetime.
    pub fn is_global(self) -> bool {
        matches!(
            self,
            Self::TimeAdvanced
                | Self::BattleStart
                | Self::WaveStart
                | Self::EnemyReinforced
                | Self::CycleStart
                | Self::CycleEnd
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 后续动作采用的付费、选招及回合调度方式。
pub enum RequestKind {
    /// 固定释放终结技的额外回合，取得执行权后付费。
    Ultimate,
    /// 通过施放权限检查后免费施放指定终结技。
    FreeUltimate,
    /// 额外回合，可预选动作或在取得执行权后选招。
    ExtraTurn,
    /// 复用本人的对敌战技与原主目标，免战技点，在动作边界直接执行。
    ExtraSkill,
    /// 同一施放者只保留一次急救。EventTarget 锁定损血者，SelfUnit 在执行时重选生命比例最低的前台友方。
    EmergencyHeal,
    /// 在完整动作边界调度、直接执行的追击。
    FollowUp,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 单位或传统召唤物在匹配事件上执行效果的监听规则。
///
/// `owner` 决定谁执行效果，`subject` 筛选事件主体，`action` 筛选动作。
/// 例如监听 [BattleEvent::TimerExpired] 时，主体为持有计时条的单位，动作名是计时条的键。
/// 单位监听按场上实例计次。同名单位补位或换波后重新计次。传统召唤物按轴位
/// 保存自己的监听寿命，主人和召唤物可以分别响应同一事件。
///
/// 使用 [Trigger::new] 创建常驻监听。有限次数在执行效果前扣除，
/// 到期检查先于该事件的监听执行，避免嵌套事件重复使用最后一次机会。
pub struct Trigger {
    /// 监听器所属的单位或传统召唤物 ID。
    pub owner: String,
    /// 监听或寿命计时匹配的规则事件。
    pub event: BattleEvent,
    /// 事件主体的 ID。省略时不限制主体，全局事件应省略。
    pub subject: Option<String>,
    /// 可选动作标识或该执行者动作列表中的索引。
    pub action: Option<String>,
    /// 剩余可触发次数。零表示不限次数。
    pub uses: u32,
    /// 依次执行的子效果。
    pub effects: Vec<Effect>,
    /// 触发寿命扣减的事件。全局事件对在场拥有者生效，单位事件要求主体为拥有者。
    pub expires_on: Option<BattleEvent>,
    /// 设置 `expires_on` 时提供正数，常驻监听使用零。
    pub duration: u32,
}

impl Trigger {
    /// 创建无次数和期限限制的监听。可通过结构体更新语法指定筛选条件与寿命。
    pub fn new(owner: impl Into<String>, event: BattleEvent, effects: Vec<Effect>) -> Self {
        Self {
            owner: owner.into(),
            event,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects,
        }
    }
}

impl Mechanics {
    /// 按登记顺序追加监听，保留相同筛选条件下各自的次数与期限。
    /// 角色安装使用受限的组装接口。场景规则、装备和联动在确定执行者后使用此入口。
    pub fn register_trigger(&mut self, trigger: Trigger) {
        self.triggers.push(trigger);
    }
}

impl Trigger {
    /// 只响应指定实例名下该键的自然到期。取消与重设均不产生到期事件。
    pub fn on_timer(
        owner: impl Into<String>,
        key: impl Into<String>,
        effects: Vec<Effect>,
    ) -> Self {
        let owner = owner.into();
        Self {
            subject: Some(owner.clone()),
            action: Some(key.into()),
            ..Self::new(owner, BattleEvent::TimerExpired, effects)
        }
    }
}

/// 持续监听参战队员的追击条件。一个施放者的每个动作只能登记一次。
///
/// 调度边界和动作执行前均检查余额、权限、目标及附加条件。追击动作自行
/// 扣减资源。若结算后主资源和预存资源的总量未减少，暂停该余额下的自动重试，直到余额变化。
/// 需要逐次保留的独立触发机会应使用另一个动作 ID 和普通事件请求。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct PersistentFollowUp {
    /// 初始参战队员 ID。
    pub owner: String,
    /// 已安装的追击动作 ID。
    pub action: String,
    /// 本人已初始化的动态资源名。
    pub resource: String,
    /// 可选的同单位预存资源。只用于比较动作前后总余额，达标仍只看主资源。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub reserve: Option<String>,
    /// 余额达到该正数即可申请一次追击。实际扣减量由动作定义。
    pub threshold: f64,
    /// 可选的局面条件，例如自身没有冷却状态。读取当前局面，避免依赖命中上下文。
    pub condition: Option<Condition>,
}

/// 参战队员的自动状态转换。条件成立时立即应用效果，不占行动或追击队列。
/// 效果应使条件失效，例如进入形态后由该形态本身阻止再次进入。
/// 条件和效果读取当前局面，不能依赖上次攻击的目标与事件上下文。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct PersistentTransition {
    /// 初始参战队员 ID。
    pub owner: String,
    /// 诊断记录使用的转换名称。
    pub id: String,
    /// 包含资源、形态以及目标可用性等角色要求。
    pub condition: Condition,
    /// 按声明顺序执行。引擎先结清由此产生的战场变化，再复查其他规则。
    pub effects: Vec<Effect>,
}
