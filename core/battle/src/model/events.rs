//! 战斗监听事件、插入请求与触发器声明。
use super::*;

/// Runtime events are dispatched even when replay recording is disabled.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum BattleEvent {
    /// 建立本场状态后分派的全局开战事件。
    BattleStart,
    /// 每批新敌人装载完成后，在开波或补位通知之前按入场顺序逐个派发。
    /// 主体和事件目标均为本次新建的实例。转阶段和原地复活沿用原实例。
    EnemyEntered,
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
    /// 弱点状态成功施加或刷新后分派一次。主体和目标为接收者，来源为施加者。
    /// 同一状态包含多个属性，或与已有弱点重叠时，仍按一次施加计。
    WeaknessApplied,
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
    /// 动作的所有直接攻击结束后、结算动作收益前，按首次预告顺序逐个通知敌方目标。
    /// 同一施放跨段、跨攻击实例去重，包含弹射候选和等待转阶段的目标。
    /// 已退场目标、召唤物代行和监听器派生的攻击不计。来源是施放者，目标是原敌人实例。
    ActionTargetResolved,
    /// 完整动作效果及收益结算后分派。
    ActionEnd,
    /// 纯效果成功入队。主体是施放者，动作名是能力 ID。有序监听在出队时才选定目标。
    InsertEffectsQueued,
    /// 出队初检通过，效果尚未执行。开始监听可能改变施放权限或患者资格，随后再次核验。
    InsertEffectsStart,
    /// 纯效果执行完成，已释放占位。监听可按当前场面申请下一次插入。
    InsertEffectsFinish,
    /// 已出队的纯效果未通过资格检查，未执行效果。主动撤销或随退场清除的请求不进入此事件。
    InsertEffectsAbort,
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
    /// 实际扣血、有效治疗、直接提高生命或复活后通知。主体和事件目标均为生命变化者。
    /// 可依据当前生命复查队伍。需要扣血量或治疗量时分别监听 UnitHpLost 或 Heal。
    HpChanged,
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
    /// 旁观者在一次攻击首次实际命中敌对目标前响应，主体为攻击者，目标为当次落点。
    /// 弹射与齐射只通知已选中的受击者。受击者自身的响应由 BeforeBeingAttacked 处理。
    BeforeFirstHit,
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
    /// 在行动边界执行指定动作的效果，不计行动次数，不派发施放和行动结束事件。
    InsertEffects,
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

/// 插入行动各自的顺序。普通插入沿用提交顺序，助战和连携按各自档位排队。
/// 这组键仅用于插入行动，与 [InsertAbilityPriority] 分别比较。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[repr(u16)]
pub enum InsertActionPriority {
    #[default]
    Normal = super::priority::InsertAction::Normal as u16,
    Assist = super::priority::InsertAction::Assist as u16,
    Chain = super::priority::InsertAction::Chain as u16,
}

/// 同一技能可以通过不同请求进入调度，例如正常施放和被动触发的免费终结技。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct InsertActionRule {
    /// 支持终结技、免费终结技、额外回合和明确作为插入行动的额外战技。
    pub kind: RequestKind,
    /// 已选定的动作 ID。重新选招的额外回合在 [Effect::RequestExtraTurn] 中指定顺序。
    pub action: String,
    pub priority: InsertActionPriority,
}

/// 同一窗口内插入能力的结算顺序。仅描述排队顺序，目标条件、扣费和效果由能力声明。
/// 同级按首次成功入队的先后执行。数值来自 4.7 的插入能力表，小值优先。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
#[repr(u32)]
pub enum InsertAbilityPriority {
    /// 自身濒危恢复，优先于普通治疗。是否允许受控时执行由能力单独指定。
    RecoverSelf = super::priority::InsertAbility::RecoverSelf as u32,
    /// 自身生命回复。
    HealSelf = super::priority::InsertAbility::HealSelf as u32,
    /// 救援队友，包括群体治疗。
    HealAlly = super::priority::InsertAbility::HealAlly as u32,
    /// 自身增益。
    BuffSelf = super::priority::InsertAbility::BuffSelf as u32,
    /// 角色本人插入攻击。
    Attack = super::priority::InsertAbility::Attack as u32,
    /// 队友增益。
    BuffAlly = super::priority::InsertAbility::BuffAlly as u32,
    /// 使队友发动攻击。
    AllyAttack = super::priority::InsertAbility::AllyAttack as u32,
    /// 敌方本人插入攻击。
    EnemyAttack = super::priority::InsertAbility::EnemyAttack as u32,
    /// 未分类的插入能力。
    Unspecified = super::priority::InsertAbility::Unspecified as u32,
}

/// 纯效果所需的执行权限。调度顺序和施放资格分别声明。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum InsertPermission {
    /// 施放者能行动且未受控制。单独禁止追击不影响插入治疗。
    #[default]
    CanAct,
    /// 被动恢复在锁血后触发，受控和禁止行动期间仍可执行。死亡或退场时撤销。
    Alive,
}

/// 插入能力的排序键和纯效果权限，按执行者与能力 ID 分别登记。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct InsertAbilityRule {
    pub priority: InsertAbilityPriority,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub permission: InsertPermission,
    /// 已绑定的主目标后来被限制指定时仍可执行。初次选人、邻位选择和死亡检查沿用原规则。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub keep_unselectable_target: bool,
}

impl Mechanics {
    /// 按登记顺序追加默认优先级的监听，保留相同筛选条件下各自的次数与期限。
    /// 角色安装使用受限的组装接口。场景规则、装备和联动在确定执行者后使用此入口。
    pub fn register_trigger(&mut self, trigger: Trigger) {
        self.triggers.push(trigger);
    }

    /// 在同一事件内按优先级升序响应，平级沿用登记顺序。状态到期始终先于事件响应。
    /// 一次响应引发的嵌套事件会先结清，然后才继续处理外层事件。
    pub fn register_trigger_at(&mut self, priority: i32, trigger: Trigger) {
        if priority == 0 {
            self.register_trigger(trigger);
        } else {
            self.priority_triggers
                .entry(priority)
                .or_default()
                .push(trigger);
        }
    }

    /// 按分派顺序遍历场景声明。建场时按事件建立链表，战斗中无需重排。
    pub fn triggers_by_priority(&self) -> impl DoubleEndedIterator<Item = &Trigger> {
        self.priority_triggers
            .range(..0)
            .flat_map(|(_, v)| v)
            .chain(&self.triggers)
            .chain(self.priority_triggers.range(0..).flat_map(|(_, v)| v))
    }

    /// 声明一个执行者的一项插入能力的优先级。同名动作在不同角色之间独立。
    pub fn set_insert_ability_priority(
        &mut self,
        owner: &str,
        action: &str,
        priority: InsertAbilityPriority,
    ) -> &mut InsertAbilityRule {
        self.insert_abilities
            .entry(owner.into())
            .or_default()
            .entry(action.into())
            .and_modify(|rule| rule.priority = priority)
            .or_insert(InsertAbilityRule {
                priority,
                permission: InsertPermission::default(),
                keep_unselectable_target: false,
            })
    }

    pub(crate) fn insert_ability(&self, owner: &str, action: &str) -> Option<&InsertAbilityRule> {
        self.insert_abilities.get(owner)?.get(action)
    }

    /// 为指定执行者、请求方式和动作登记插入行动的次序。同一项再次登记时更新原值。
    pub fn set_insert_action_priority(
        &mut self,
        owner: &str,
        kind: RequestKind,
        action: &str,
        priority: InsertActionPriority,
    ) {
        let rules = self
            .insert_action_priorities
            .entry(owner.into())
            .or_default();
        if let Some(rule) = rules
            .iter_mut()
            .find(|r| r.kind == kind && r.action == action)
        {
            rule.priority = priority;
        } else {
            rules.push(InsertActionRule {
                kind,
                action: action.to_owned(),
                priority,
            });
        }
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

/// 调度边界复查的局面条件。每次响应结算完毕后重新判断，直到条件失效。
/// 条件从当前局面读取，不依赖瞬时攻击、命中或事件目标。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct PersistentListener {
    /// 初始参战队员 ID。
    pub owner: String,
    /// 角色自行决定资源阈值、冷却和形态等要求。
    pub condition: Condition,
    /// 条件成立时的响应。
    pub response: PersistentResponse,
}

/// 有序监听的候选来源。目标条件始终以 ContextTarget 为当前候选。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum OrderedSource {
    /// 按条件首次成立的先后登记，同次观察到的目标按阵位排序。
    State,
    /// 由 RequestOrdered 显式登记。没有可选候选时，可按指定顺序重新扫描。
    /// 补选必须确定，不支持随机、加权、最高分或最低护盾排序。
    Events { fallback: Option<TargetOrder> },
    /// 申请时按当前排序固定首个合格实例。执行时复查该实例，失效后下次申请才重选。
    /// 用于需要保留主目标及其邻位的救援。排序必须确定，复查不消耗随机数。
    Ranked {
        order: TargetOrder,
        /// 将候选限制为参战阵容，排除战斗中入场的忆灵和独立事件。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        roster_only: bool,
    },
}

/// 直接效果先结清，随后按登记顺序申请插入动作。各响应共用同一时刻的结算次数上限。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(
    feature = "diagnostics",
    serde(tag = "type", rename_all = "snake_case", deny_unknown_fields)
)]
pub enum PersistentResponse {
    /// 本人可追击且有可选敌人时申请。排队和执行期间按实体和动作去重。
    FollowUp {
        /// 本人已安装的追击动作 ID。
        action: String,
    },
    /// 申请预选战技的额外回合。受控、失去目标或条件失效时等待下个结算边界复查。
    ExtraTurnSkill { action: String },
    /// 有可选敌人且允许施放终结技时按 [RequestKind::FreeUltimate] 申请插入。
    /// 沿用终结技回合的优先级，免除普通能量和战技点消耗，触发次数由角色在出手时扣除。
    FreeUltimate {
        /// 本人已安装的对敌终结技 ID。
        action: String,
    },
    /// 面向友方的追击。敌人仍然存活即可申请，角色条件负责筛选当前的友方目标。
    /// 沿用普通追击的权限、去重、动作计数和事件时点。
    AllyFollowUp {
        /// 本人已安装的追击动作 ID。
        action: String,
    },
    /// 在插入窗口执行 [Action::insert_effects] 声明的零收支效果，执行前复查条件。
    InsertEffects { action: String },
    /// 施放条件由外层监听声明，目标资格独立维护。暂不可选时保留原顺序。
    /// 响应使用 AbilityTarget 读取当前首个可选目标，执行后仍符合条件者保留原位。
    Ordered {
        action: String,
        /// 允许 InsertEffects 或 FollowUp。
        kind: RequestKind,
        side: TargetSide,
        /// 省略时检查该阵营全部在场单位。
        row: Option<BattleRow>,
        /// 仅依赖当前状态和 ContextTarget，不能依赖瞬时命中上下文。
        eligible: Box<Condition>,
        source: OrderedSource,
    },
    /// 不占行动次数。每次执行后先结清战场变化，允许连续响应。
    Effects {
        /// 诊断使用的响应名称。
        id: String,
        /// 按声明顺序应用的效果。
        effects: Vec<Effect>,
    },
}
