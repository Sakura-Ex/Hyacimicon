//! 为场景声明事件响应、持续条件和插入请求。
//!
//! 需要读取这一击的伤害或这次治疗的目标时，用 [Trigger] 监听相应的 [BattleEvent]，
//! 通过 [Mechanics::register_trigger] 登记。需要等到可以出手时再检查局面，
//! 将 [PersistentListener] 加入 [Mechanics::persistent_listeners]。
//! 多名候选有先后次序时，用 [OrderedSource] 决定何时选人。
//!
//! 监听器可以当场执行效果，也可以申请后续动作。后者由 [RequestKind] 决定调度方式，
//! 同一次事件内的响应次序与成功入队后的执行次序分别设置。
use super::*;

/// 引擎在结算过程中分派的事件，关闭回放记录后仍可监听。
///
/// 用 [`Mechanics::register_trigger`] 登记监听。事件主体用于匹配 [`Trigger::subject`]，
/// 效果通过 [`Target::EventSource`] 和 [`Target::EventTarget`] 读取来源与目标。
/// [Self::BeforeBeingAttacked]、[Self::AfterBeingAttacked]、[Self::HpLost] 和
/// [Self::DeathRattle] 由接收者本人响应。队友观察损血时用 [Self::UnitHpLost]。
///
/// [`Self::BeforeAttackHit`] 预告选中的目标，[`Self::DamageResolved`] 报告已结算的伤害。
/// 分组收尾用 [`Self::AfterAttack`]，整次攻击收尾用 [`Self::AttackCompleted`]。
/// 要按一次施放统计预告过的不同敌人，用 [`Self::ActionTargetResolved`]。
///
/// 同一通知的监听器沿用派发时的来源、目标和事件读数。嵌套事件返回后恢复外层读数。
/// 查询余额、生命和属性时读取当前战场，包含前序响应已经提交的变化。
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
    /// 存活成员获得共享阶段的生效标记后派发。主体和目标为成员，动作名为阶段名。
    SharedPhaseEntered,
    /// 存活成员因提前退出、阶段重设或到期失去生效标记。主体和目标为成员，动作名为阶段名。
    SharedPhaseExited,
    /// 敌方单位死亡且未即时复活。同实例转阶段不触发。
    EnemyDefeated,
    /// 增益成功施加、刷新或直接增加已有层数后分派。主体为接收者，来源为本次操作者。
    BuffApplied,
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
    /// 自然回合开始阶段结束，周期伤害已结算。
    NormalTurnStartEnd,
    /// 自然回合收尾时分派。
    TurnEnd,
    /// 施放开始。普通动作先扣清费用并完成耗尽标记的移除响应，再派发本事件。
    /// 随后按本次付款记录通知消耗，并派发 [`Self::BeforeSkillUse`]。
    ActionStart,
    /// 对敌动作已经选定目标，原动作尚未付款。可用 [`Effect::CopyAction`] 请求先施放一次副本。
    /// 窗口和副本返回时分别复查原施放者、费用与主目标。施放者复活时取消尚未开始的动作。
    BeforeActionCopy,
    /// 临时形态退出，原队员返回并完成资源回写后，以原持有者为事件主体分派。
    FormExit,
    /// 开始执行技能效果列表前分派。
    BeforeSkillUse,
    /// 显式攻击实例开始，或动作首次执行攻击段。
    /// 可控召唤物从攻击开始到收尾都以召唤轴为主体，事件来源为执行本次攻击的主人。
    AttackStart,
    /// 同一次攻击按敌方目标去重预告。当前段已能确定的落点可提前通知，依赖重选或随机抽取的落点等选定后通知。
    /// 每次预告前核对出手时的生命。回调使出手者失效时，保留已预告目标，停止后续预告。
    /// 预告本身不抽取随机目标。核对实际伤害用 [`Self::DamageResolved`]。
    BeforeAttackHit,
    /// 其他单位的一次攻击首次命中该单位（含同阵营），读取本击防御属性之前。主体为受击者，来源为攻击者。
    BeforeBeingAttacked,
    /// 已开启的攻击段收尾。出手者中途失效时保留此前成立的命中。
    AttackSegmentEnd,
    /// 每个伤害目标在读取防御与命中条件前分派，主体和来源为攻击者。
    /// 可查命中类型、追加伤害和击破标记，伤害量与暴击结果须等到结算后读取。
    BeforeDamage,
    /// 扣盾扣血后的伤害通知。计作命中时先派发 [`Self::Hit`]。同段分摊先结清各份额，再按顺序通知。
    /// 目标或共享生命池换命后，旧伤害尚未派发的通知停止，实扣保留。
    DamageResolved,
    /// 当前攻击组收尾。以 [`Effect::AttackFinish`] 分组时，每组读取当时的主目标。
    AfterAttack,
    /// 整次攻击收尾一次，携带攻击开始时的主目标和跨组累计的命中名单。
    AttackCompleted,
    /// 其他单位的攻击收尾时，实际受击且仍存活的单位响应，包含同阵营直接命中。
    AfterBeingAttacked,
    /// 敌方一次攻击命中存活前台角色后通知一次，排除忆灵。主体为攻击者。
    AfterFrontCharacterAttacked,
    /// 敌方一次攻击命中存活前台目标后通知一次，包含前台忆灵。主体为攻击者。
    AfterFrontTargetAttacked,
    /// 技能或击破灼烧自然跳伤及引爆前分派。主体为受伤目标，来源为灼烧施加者。
    BeforeBurnDamage,
    /// 技能持续伤害自然跳伤前，含灼烧。
    BeforeDotDamage,
    /// 持续伤害扣盾扣血前通知原目标，含引爆、即时和击破持续伤害，排除分摊。
    BeforeDotHit,
    /// 动作的所有直接攻击结束后、结算动作收益前，按首次预告顺序逐个通知敌方目标。
    /// 同一施放跨段、跨攻击实例去重，包含弹射候选和等待转阶段的目标。
    /// 即使原攻击中断，已登记的目标仍按首次预告顺序结算。
    /// 已退场目标、召唤物代行和监听器派生的攻击不计。来源是施放者，目标是原敌人实例。
    ActionTargetResolved,
    /// 本次施放完成。分段选人、蓄力和连击共享一次动作结束通知，独立副本另计一次。
    /// 施放者在开始响应中复活时，保留本次扣款和结束通知，跳过尚未开始的技能及其收益。
    ActionEnd,
    /// 纯效果成功入队。主体是施放者，动作名是能力 ID。重复申请被合并时不再通知。
    /// 已绑定的主目标随事件传递，按名单选人的请求到出队时才确定目标。
    InsertEffectsQueued,
    /// 出队初检通过，效果尚未执行。开始监听结束后复查权限、条件和原目标。
    /// 若名单首个合格目标改变，本次中止，后续申请再选人。
    InsertEffectsStart,
    /// 纯效果执行完成，已释放占位。监听可按当前场面申请下一次插入。
    InsertEffectsFinish,
    /// 已出队的纯效果未通过资格检查，未执行效果。主动撤销或随退场清除的请求不进入此事件。
    InsertEffectsAbort,
    /// 单位插入动作出队后、施放前因权限、条件、原目标或费用检查失败而作废。
    /// 主体和来源是请求的执行者，动作名和事件目标沿用已绑定的技能及主目标。
    /// 未选招的额外回合没有动作名。纯效果使用 [Self::InsertEffectsAbort]。
    /// 已转换为保留状态或替代回合的请求、主动撤销和退场清队列均不触发。
    InsertActionAbort,
    /// 对计作命中的伤害，在扣盾扣血和适用的损血通知后分派。目标为实际受击单位，损血通知指向生命池持有者。
    Hit,
    /// 韧性从正值扣至零时分派。
    Break,
    /// 每条额外韧性归零后、计算本次击破伤害前派发。主体是被击破者。
    ExoBreak,
    /// 本次削韧已足以击破，在计算击破伤害和写入破韧状态前触发。
    BeforeBreak,
    /// 单位结束击破状态，事件主体、来源和目标均为该单位。
    BreakEnded,
    /// 中间主韧性条耗尽，已切到下一条。主体和目标为被削韧者，来源为攻击者。
    ToughnessBarDepleted,
    /// 主韧性重置后派发。主体、来源和目标均为重置者，独立于击破结束。
    ToughnessRecovered,
    /// 实际扣血后由本人响应，此时生命可以暂时为零。
    HpLost,
    /// 受击者自身响应后通知其他监听者，保留原攻击来源和受击目标。
    UnitAttacked,
    /// 本人损血响应后通知其他监听者，早于无法战斗判定。
    UnitHpLost,
    /// 在 [Self::HpChanged] 前检查仍存活的损血者或刚从零血恢复的单位。
    ///
    /// 主体和目标均为生命变化者。同段分摊中暂时归零、尚在场的防护者也能响应，
    /// 可检查和消耗自己的防护状态与次数。
    /// 普通治疗跳过这项检查。监听每次实际扣血用 [Self::UnitHpLost]。
    HpGuardCheck,
    /// 实际扣血、有效治疗、直接提高生命或复活后通知。主体和事件目标均为生命变化者。
    /// 用 [EventFlag::RecoveredFromZero] 识别从零血恢复。损失量或治疗量见 [Self::UnitHpLost] 和 [Self::Heal]。
    HpChanged,
    /// 敌方攻击扣盾前，主体为本段命中的存活前台角色中生命比例最低者。
    BeforeFrontCharacterDamage,
    /// 存活前台角色实际损血后，允许其他单位响应。
    FrontCharacterHpLost,
    /// 我方单位实际损血后仍存活，含忆灵与主动耗血。
    AllyHpLost,
    /// 我方实际损血，同一次攻击对同一目标仅通知一次。主动耗血逐次通知。
    AllyHpLostOncePerAttack,
    /// 获得护盾。三种护盾事件均以持盾者为主体，以施加者为来源。
    ShieldGained,
    /// 盾层被击破，按层通知。
    ShieldBroken,
    /// 盾层到期移除，可读取到期时剩余的盾量。
    ShieldExpired,
    /// 普通能量结算后按接收者通知一次，早于实际收支和溢出事件。
    /// 非零请求或显式带标签的请求都通知，含满能量和仅持有专属资源的接收者。
    /// [EventValue::RequestedEnergy] 保留方向，[EventValue::ResourceAmount] 读取实际收支的绝对值。
    EnergyChanged,
    /// 获得能量，主体是收取能量的单位。
    EnergyGained,
    /// 回能超过上限的部分，主体、来源和目标与 EnergyGained 相同。
    EnergyOverflow,
    /// 消耗能量，主体是实际支付者。
    EnergySpent,
    /// 获得战技点，主体是执行者。
    SkillPointsGained,
    /// 战技点恢复请求按执行者分派，ResourceAmount 包括因上限截断的部分。
    SkillPointsRestored,
    /// 消耗战技点。主体为执行者，通常报告实付点数。准备输入可按 [`Effect::PrepareSkill`] 的选项报告标价。
    /// 回合累计始终取实扣值。
    SkillPointsSpent,
    /// 我方共享笑点增加。全场监听，单位提供时 EventSource 指向提供者。
    PunchlinesGained,
    /// 参演者依次完成欢愉技、获得好活并结清笑点后触发一次，常规和额外时刻共用。
    AhaMomentEnd,
    /// 全局时钟实际推进一次，复活罚时不计入。
    TimeAdvanced,
    /// 单位持久变量已有数值且实际写入值改变。主体和目标为持有者，来源为写入者。
    /// 用 [Trigger::on_dynamic_value_change] 按持有者和键监听。
    DynamicValueChanged,
    /// 关联计时条自然到期，主体为持有者。用 [Trigger::on_timer] 指定要监听的键。
    TimerExpired,
    /// 实际主动耗血后，事件主体为付出生命的单位。
    HpConsumed,
    /// 逐目标结算治疗，事件主体为治疗者，满血也分派。
    Heal,
    /// 生命仍为零，允许保命效果在进入无法战斗前响应。
    /// 同段分摊伤害后，仍在场且等待濒死判定的保命者也能救援队友。
    BeforeIncapacitation,
    /// 进入无法战斗，早于系统复活。
    Death,
    /// 系统复活完成，已经扣除本轮罚时。
    Revive,
    /// 敌方目标死亡且未即时复活，事件主体为击杀来源。
    Kill,
    /// 复活处理结束后，实际承受致命伤且仍死亡的单位响应亡语。
    DeathRattle,
    /// 忆灵完成入场登记。主体和目标为本次实例，来源为主人。
    MemospriteEnter,
    /// 忆灵释放站位和行动轴后分派。主体和目标仍为退场实例，来源为主人。
    MemospriteExit,
    /// 首轮或后续轮次装载完额度后分派。
    CycleStart,
    /// 额外回合取得行动权、登记本层额度后分派。开场响应结清后，按更新的资源与权限重新选招。
    /// 插入终结技沿用自己的施放时点。
    ExtraTurnStart,
    /// 额外回合完成选招或因无招可用而结束。插入终结技已结算，下一额外回合尚未开始。
    ExtraTurnEnd,
    /// 旁观者在本次攻击首次对各敌方目标进行受击判定时响应，主体为攻击者，目标为当次落点。
    /// 弹射与齐射只通知已选中的受击者。受击者自身的响应由 BeforeBeingAttacked 处理。
    BeforeFirstHit,
    /// 每组攻击首次对各敌方目标进行受击判定时分派，早于 [`Self::BeforeFirstHit`]。
    /// [`Effect::AttackFinish`] 后再次命中同一目标会重新分派。
    BeforeGroupHit,
    /// 本次成功安装一个新状态。独立实例各触发一次，同一来源刷新已有状态时改用刷新事件。
    ModifierAdded,
    /// 重施已有状态或续期成功。满层重施仍会刷新。
    ModifierRefreshed,
    /// 已有实例的层数实际增加。直接加层和叠层重施按各实例分别通知。
    ModifierStacked,
    /// 每次施加成功后通知，包括刷新和续期。即时寿命结算完毕后仍报告本次成功。
    ModifierSucceeded,
    /// 接收者直接免疫该状态。在失败事件前通知。
    ModifierImmune,
    /// 基础概率未命中或触发成组免控保护。在失败事件前通知。
    ModifierResisted,
    /// 免疫、抵抗或固定概率判定未命中。未选到接收者时没有施加结果。
    ModifierFailed,
    /// 状态被驱散。每个实际撤下的实例在移除事件前通知一次。
    ModifierDispelled,
    /// 单位的状态实例被移除或到期。主体和目标是原持有者，来源是原施加者。
    /// 同一实例刷新或增加层数不触发。同组替换和转移完成后再通知。
    ModifierRemoved,
    /// 一个脚本效果已进入，尚未执行。按 [Lifecycle::on_start] 筛选类型。
    /// 事件目标取进入时已有的上下文目标或技能主目标，选人和掷骰仍由效果自身完成。
    EffectStart,
    /// 本次效果及子任务已正常返回。抵抗、无目标和空分支也能正常结束。
    /// 执行错误会中止分派。用 [Lifecycle::on_end] 筛选类型。
    EffectEnd,
    /// 独立事件的该次排期已结束。主体为最后的主人，动作名为实例名。
    /// 由 [EventInstance::notify_removal] 启用，每次到期或主动撤销最多一次。
    EventRetired,
    /// 当前倒计时轮次收尾时分派的全局事件。
    CycleEnd,
}

/// 从当前事件读取的结算数值。嵌套事件返回后恢复外层事件的数据。
///
/// 字段要求对应的结算记录。满血治疗的 [Self::EffectiveHealing] 为零，
/// 在没有治疗记录的事件上读取该字段则求值报错。攻击编号和累计值要求攻击上下文。
/// [Self::AttackDamage] 优先读取同一攻击实例的实时累计值，攻击已切换时读取事件快照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventValue {
    /// 本场战斗内唯一的攻击实例编号。
    AttackId,
    /// 攻击实例内的段号，开始事件为零。
    SegmentIndex,
    /// 当前攻击实例累计命中次数。直接伤害的 [`BattleEvent::BeforeDamage`] 预览计入本击，收尾统计已确认的命中。
    HitIndex,
    /// 当前攻击实例命中的不同单位数。与 [`Self::HitIndex`] 使用同一预览时点，重复命中同一实例只计一人。
    TargetCount,
    /// 本次攻击及其附伤的累计结算量，含溢出，排除派生真实伤害。
    /// 延后死亡时若仍在同一攻击内，包含致死命中后的伤害。
    AttackDamage,
    /// 伤害事件读取本次结算后该目标的累计扣盾前伤害，联合攻击跨出手者累计。
    /// UnitAttacked 沿用单次攻击分组的总量。普通攻击累计排除派生真伤，独立伤害取本击。
    /// 延后死亡通知沿用使目标归零时的伤害记录。
    TargetAttackDamage,
    /// 本次攻击已实际扣除的敌方韧性，逐目标截去溢出。
    ToughnessLoss,
    /// 经过所有倍率的扣盾前伤害，含溢出。
    Damage,
    /// 本击由各层护盾合计吸收的伤害量。
    ShieldAbsorbed,
    /// 本层增加、击破时吸收或到期时移除的盾量。
    ShieldAmount,
    /// 本次笑点、能量或战技点实际收支的绝对值。[BattleEvent::EnergyOverflow] 取溢出量，
    /// [BattleEvent::SkillPointsRestored] 取含溢出的恢复请求量。
    ResourceAmount,
    /// 普通能量结算中应用恢复效率后、余额截断前的有符号点数。支付和扣减为负。
    /// 可在 [BattleEvent::EnergyChanged]、实际收支和溢出回调中读取。
    RequestedEnergy,
    /// 本次普通能量结算实际改变的点数。扣减为负数，未能入账时为零。
    EnergyDelta,
    /// 本次普通能量增加超过上限的点数。扣减、支付与专属资源转换返回零。
    EnergyOverflowAmount,
    /// 本次笑点增加后的总量，嵌套结算保留外层快照。
    PunchlineTotal,
    /// 状态新增、刷新、叠层或成功事件中，本次写入前的层数。新实例为零。
    ModifierStacksBefore,
    /// 本次写入且按上限截断后的层数，保留通知前的快照。
    ModifierStacksAfter,
    /// [BattleEvent::DynamicValueChanged] 写入前的值。
    DynamicValueBefore,
    /// 本次动态变量写入经限幅后保存的值。
    DynamicValueAfter,
    /// 本次动态变量写入的实际变化量，等于写入后减写入前，减少时为负。
    DynamicValueDelta,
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

/// 判断本次事件的来源、目标或结算结果。缺少对应信息时该项为假。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum EventFlag {
    /// 事件来源是监听者本人。独立行动轴来源不匹配单位。
    SourceIsSelf,
    /// 事件目标是监听者本人。
    TargetIsSelf,
    /// 当前普通能量事件带有 [Effect::TaggedEnergy] 指定的标签。来源单位另用 [Self::SourceIsSelf] 判断。
    EnergyTag(u32),
    /// 仅当本次 [BattleEvent::DebuffApplied] 的状态含正值减防贡献时成立。
    /// 同一目标已有的其他状态不参与判断。
    DefenseDownApplied,
    /// 本次伤害发生暴击。
    Critical,
    /// 本次伤害触发幸运一击。
    LuckyHit,
    /// 本次伤害由附伤效果产生。
    AdditionalDamage,
    /// 当前扣血来自主动消耗。
    HpConsumption,
    /// 本次伤害令生命归零，早于即时复活。
    Lethal,
    /// [BattleEvent::HpGuardCheck] 和 [BattleEvent::HpChanged] 中的本次变化将生命从零恢复为正值。
    /// 保命和系统复活都能触发该标记。
    RecoveredFromZero,
    /// 当前伤害处于联合攻击范围内。
    JointAttack,
    /// 当前目标承接的分摊份额。原受击者保留的伤害不带此标记。
    SharedDamage,
    /// 当前伤害带有灼烧标记，包含被视为灼烧的风属性奥迹。
    BurnDamage,
    /// 本次结算为击破伤害、超击破或击破衍生的持续伤害。
    BreakDamage,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// [Effect::Limited] 按来源和键累计使用次数的区间。
/// 区间外跳过子效果。上限必须为正数，执行子效果前先计次。
pub enum LimitScope {
    /// 同一完整动作内共享次数，包括动作期间的事件响应。
    Action,
    /// 同一自然回合内共享次数，回合中的多个动作可共同消耗。
    NaturalTurn,
    /// 开场即可计次，任意自然回合结束后重置。回合外的插入动作也占次数。
    UntilTurnEnd,
    /// 开场即可计次，仅在该来源自己的自然回合开始时重置。
    OwnerTurn,
}

impl BattleEvent {
    /// 事件按声明顺序连续编号，新增事件放在 CycleEnd 之前。
    pub(crate) const COUNT: usize = Self::CycleEnd as usize + 1;

    pub(crate) fn is_effect(self) -> bool {
        matches!(self, EffectKind::START | EffectKind::END)
    }

    pub(crate) fn guards_callback(self) -> bool {
        self.is_effect() || ModifierMoment::guards(self)
    }

    pub(crate) fn is_recipient_reaction(self) -> bool {
        matches!(
            self,
            Self::BeforeBeingAttacked | Self::AfterBeingAttacked | Self::DeathRattle | Self::HpLost
        )
    }

    /// 判断事件是否没有单位主体，并为所有在场持有者推进匹配的监听寿命。
    /// 例如开波事件是全局事件，同一批敌人各自的入场事件则以新实例为主体。
    pub fn is_global(self) -> bool {
        matches!(
            self,
            Self::TimeAdvanced
                | Self::PunchlinesGained
                | Self::AhaMomentEnd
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
///
/// 通过 [`Effect::Request`] 申请。终结技和额外回合按[插入行动](Mechanics::set_insert_action_priority)排队，
/// 追击和纯效果按[插入能力](Mechanics::set_insert_ability_priority)排队。额外战技默认按能力排队，
/// 登记 [`InsertActionRule`] 后按行动排队。入队时确定优先级，同级按入队顺序处理，出队时复查资格。
///
/// [`Effect::Request`] 按名称和下列类别一起匹配。普通终结技、免费终结技、预选额外回合和追击
/// 取声明顺序中首个匹配项。额外战技在同名战技中要求唯一。纯效果名称须在整张表中唯一。
/// 费用和权限在选定动作后检查，失效时保留原选择供中止事件使用。
pub enum RequestKind {
    /// 指定 [`ActionKind::Ultimate`]，取得执行权后付费。插入终结技跳过额外回合开始事件。
    Ultimate,
    /// 通过施放权限检查后免费施放指定的 [`ActionKind::Ultimate`]。
    FreeUltimate,
    /// 额外回合，可预选 [`ActionKind::Basic`] 或 [`ActionKind::Skill`]，也可在取得执行权后选招。
    /// [`PersistentResponse::ExtraTurnSkill`] 限定为战技。
    ExtraTurn,
    /// 在动作边界免战技点施放本人的 [`ActionKind::Skill`]。对敌战技继承主目标，指定队友时用 [`Target::ContextTarget`] 绑定队友。
    ExtraSkill,
    /// 在行动边界执行 [`Action::insert_effects`] 定义的零收支效果，不计行动次数，不派发施放和行动结束事件。
    InsertEffects,
    /// 在完整动作边界调度 [`ActionKind::FollowUp`]。要沿用队友攻击的主目标，见 [`Effect::RequestFollowUpOnAllyAttack`]。
    FollowUp,
}

impl RequestKind {
    /// 具名请求和优先级声明共用的候选类别。候选顺序由执行者的动作表决定。
    pub(crate) fn action_kinds(self) -> &'static [ActionKind] {
        use ActionKind::*;
        match self {
            Self::Ultimate | Self::FreeUltimate => &[Ultimate],
            Self::ExtraTurn => ActionKind::TURN_ACTIONS,
            Self::ExtraSkill => &[Skill],
            Self::InsertEffects => &[InsertEffects],
            Self::FollowUp => &[FollowUp],
        }
    }
}

/// 事件参与者和行动轴的身份。传统召唤物与独立轴有各自的名字，
/// 关联计时条用主人和计时条的局部键标识。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(untagged, deny_unknown_fields)
)]
pub enum EventId {
    /// 本次战斗中的单位实例。
    Unit(UnitId),
    /// 传统召唤物、独立轴或开场事件的实例名。配置编号见 [`Mechanics::battle_event_id`]。
    Axis(String),
    /// 单位名下的计时条。
    Timer {
        owner: UnitId,
        key: crate::variables::ValueKey,
    },
}

impl From<UnitId> for EventId {
    fn from(owner: UnitId) -> Self {
        Self::Unit(owner)
    }
}

impl Mechanics {
    /// 从已绑定的事件实例或行动条身份读取场景登记的配置编号。
    ///
    /// 查询与排期、显示和存活状态无关。普通单位、计时条和未登记的轴返回 `None`。
    /// 已绑定列表候选时，可将返回的编号作为 [`Condition::Compare`] 左侧常量，
    /// 右侧使用执行时求值的目标编号。候选范围和顺序由调用方确定。
    /// 判断本次施放用 [`Condition::BattleEventId`]，限定同号实例用 [`Trigger::subject`]。
    ///
    /// ```
    /// use battle_core::model::{EventId, Mechanics, ScheduledEvent, UnitId};
    /// let mut rules = Mechanics::default();
    /// rules.scheduled_events.push(ScheduledEvent {
    ///     id: "relay".into(), speed: 120., enemy: false, effects: vec![],
    /// });
    /// rules.battle_event_ids.insert("relay".into(), 81);
    /// assert_eq!(rules.battle_event_id(&EventId::Axis("relay".into())), Some(81));
    /// assert_eq!(rules.battle_event_id(&EventId::Unit(UnitId(81))), None);
    /// ```
    pub fn battle_event_id(&self, instance: &EventId) -> Option<u32> {
        let EventId::Axis(name) = instance else {
            return None;
        };
        self.battle_event_ids.get(name).copied()
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 以状态原施加者的身份响应事件。按状态名登记在 [`Mechanics::modifier_triggers`] 时，持有者是事件主体。
/// 要让受击者身上的状态响应以攻击者为主体的 [`BattleEvent::Hit`]，登记在 [`Mechanics::modifier_target_triggers`]。
/// 执行前复查原实例。濒死救援时，生命已归零的持有者也可响应，成功救援后停止。
///
/// ```
/// use battle_core::model::{BattleEvent, Effect, ModifierTrigger, Target};
/// let listener = ModifierTrigger {
///     event: BattleEvent::AfterBeingAttacked,
///     effects: vec![Effect::Energy { amount: 1., target: Target::EventTarget }],
/// };
/// assert_eq!(listener.event, BattleEvent::AfterBeingAttacked);
/// ```
pub struct ModifierTrigger {
    /// 监听持有者的单位事件。
    pub event: BattleEvent,
    /// 依次执行。[`Target::SelfUnit`] 指施加者，[`Target::EventTarget`] 仍指本次事件的目标。
    pub effects: Vec<Effect>,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 单位或传统召唤物在匹配事件上执行效果的监听规则。
///
/// `owner` 决定谁执行效果，`subject` 筛选事件主体，`action` 筛选动作。
/// 监听 [BattleEvent::TimerExpired] 或 [BattleEvent::DynamicValueChanged] 时，主体为持有者。
/// 建场时把 `action` 声明的键名绑定到 [数字键](crate::variables::ValueKey)，按键筛选。
/// 单位监听按场上实例计次。补位、换波或重召的新实例单独计次。传统召唤物按轴位
/// 保存自己的监听寿命，主人和召唤物可以分别响应同一事件。
///
/// 用 [`Trigger::new`] 创建常驻监听，再调用 [`Mechanics::register_trigger`] 登记。按动作或效果筛选起止时点见 [`Lifecycle`]。
/// 先检查到期，再响应事件。有限次数在执行效果前扣除，避免嵌套事件重复使用最后一次机会。
pub struct Trigger {
    /// 监听器所属的单位或传统召唤物 ID。
    pub owner: EventId,
    /// 监听或寿命计时匹配的规则事件。
    pub event: BattleEvent,
    /// 事件主体的 ID。省略时不限制主体，全局事件应省略。
    /// 登记了 [`Mechanics::battle_event_ids`] 的传统召唤物在动作开始、施放前和动作结束时
    /// 也可按轴名监听。按主人监听与原有计时规则保持不变。
    pub subject: Option<EventId>,
    /// 来源筛选条件。普通动作填动作 ID，计时条到期和变量变化填装配时的键名，省略则不限。
    /// 效果开始和结束时按 [EffectKind::name] 匹配，建议通过 [Lifecycle] 生成。
    /// [ModifierKey::on_add] 等状态事件按修饰器标识匹配，省略时接受所有同类通知。
    pub action: Option<String>,
    /// 剩余可触发次数。零表示不限次数。
    pub uses: u32,
    /// 依次执行的子效果。
    pub effects: Vec<Effect>,
    /// 触发寿命扣减的事件。全局事件对在场拥有者生效，单位事件要求主体为拥有者。
    pub expires_on: Option<BattleEvent>,
    /// 寿命事件的剩余次数。设置 `expires_on` 时必须为正，否则建场报错。
    /// 若寿命事件和响应事件相同，填 1 会在首次匹配的寿命事件上先到期。
    pub duration: u32,
}

/// [Trigger::new] 接受的事件与可选名称。直接传入 [BattleEvent] 时匹配该事件的所有来源。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TriggerPoint {
    event: BattleEvent,
    name: Option<String>,
}

impl TriggerPoint {
    fn named(event: BattleEvent, name: &str) -> Self {
        Self {
            event,
            name: Some(name.into()),
        }
    }
}

impl From<BattleEvent> for TriggerPoint {
    fn from(event: BattleEvent) -> Self {
        Self { event, name: None }
    }
}

// 声明、实际派发和回调重入保护共用一张表。公开的事件名及其序列化格式保持不变。
macro_rules! modifier_points {
    ($( $method:ident => $moment:ident, $event:ident, $guard:literal; )+) => {
        #[derive(Clone, Copy)]
        pub(crate) enum ModifierMoment { $( $moment, )+ }

        impl ModifierMoment {
            pub(crate) fn event(self) -> BattleEvent {
                match self {
                    $( Self::$moment => BattleEvent::$event, )+
                }
            }

            fn guards(event: BattleEvent) -> bool {
                match event {
                    $( BattleEvent::$event => $guard, )+
                    _ => false,
                }
            }
        }

        /// 按状态标识订阅实例变化。主体和 [Target::EventTarget] 是接收者，
        /// [Target::EventSource] 是状态施加者。触发次数作用于匹配标识的通知。
        ///
        /// ```
        /// use battle_core::model::*;
        /// let mark = ModifierKey::new("mark");
        /// let added = Trigger::new(UnitId(0), mark.on_add(), vec![]);
        /// assert_eq!(added.event, BattleEvent::ModifierAdded);
        /// assert_eq!(added.action.as_deref(), Some("mark"));
        /// ```
        impl ModifierKey {
            $(
                #[doc = concat!("订阅当前状态的 [BattleEvent::", stringify!($event), "]。")]
                pub fn $method(self) -> TriggerPoint {
                    TriggerPoint::named(ModifierMoment::$moment.event(), self.name())
                }
            )+
        }
    };
}

modifier_points! {
    on_add => Added, ModifierAdded, true;
    on_refresh => Refreshed, ModifierRefreshed, true;
    on_stack => Stacked, ModifierStacked, true;
    on_success => Succeeded, ModifierSucceeded, true;
    on_immune => Immune, ModifierImmune, true;
    on_resisted => Resisted, ModifierResisted, true;
    on_failure => Failed, ModifierFailed, true;
    on_dispel => Dispelled, ModifierDispelled, true;
    // 移除回调可重施并再次移除同名状态，每次都要通知。
    on_remove => Removed, ModifierRemoved, false;
}

/// 订阅动作或效果的开始和正常结束。用 [Trigger::subject] 进一步限制执行者。
///
/// [Action] 按动作标识匹配。[EffectKind] 和 [Effect] 都按变体匹配，
/// 例如一条三段 [Effect::Damage] 执行一次，三段各自通知 [BattleEvent::Hit]。
/// 已进入的条件、循环等外层任务要等子任务执行完再结束。没有进入的分支没有时点。
/// [Effect::DynamicEnergy] 和 [Effect::Energy] 各自派发本变体的起止。
/// 要观察两种效果引起的能量变化，订阅 [BattleEvent::EnergyChanged]。
///
/// ```
/// use battle_core::model::*;
/// let owner = UnitId(0);
/// let heal = Effect::Heal {
///     target: Target::SelfUnit, scale: Scale::MaxHp, ratio: 0.2, flat: 0.,
/// };
/// let before = Trigger::new(owner, heal.on_start(), vec![]);
/// let after = Trigger::new(owner, EffectKind::Heal.on_end(), vec![]);
/// assert_eq!(before.event, BattleEvent::EffectStart);
/// assert_eq!(after.event, BattleEvent::EffectEnd);
/// assert_eq!(before.action, after.action);
/// ```
pub trait Lifecycle {
    /// 进入本次执行时分派的事件。
    const START: BattleEvent;
    /// 本次执行正常返回时分派的事件。
    const END: BattleEvent;
    /// 动作标识或效果类型名称。
    fn lifecycle_name(&self) -> &str;

    /// 在执行本次动作或效果前响应。
    fn on_start(&self) -> TriggerPoint {
        TriggerPoint::named(Self::START, self.lifecycle_name())
    }

    /// 在本次动作或效果的同步子任务全部完成后响应。
    fn on_end(&self) -> TriggerPoint {
        TriggerPoint::named(Self::END, self.lifecycle_name())
    }
}

impl Lifecycle for Action {
    const START: BattleEvent = BattleEvent::ActionStart;
    const END: BattleEvent = BattleEvent::ActionEnd;

    fn lifecycle_name(&self) -> &str {
        &self.id
    }
}

impl Lifecycle for EffectKind {
    const START: BattleEvent = BattleEvent::EffectStart;
    const END: BattleEvent = BattleEvent::EffectEnd;

    fn lifecycle_name(&self) -> &str {
        self.name()
    }
}

impl Lifecycle for Effect {
    const START: BattleEvent = EffectKind::START;
    const END: BattleEvent = EffectKind::END;

    fn lifecycle_name(&self) -> &str {
        self.direct_operation().kind().name()
    }
}

impl Trigger {
    /// 创建无次数和期限限制的监听。可通过结构体更新语法指定筛选条件与寿命。
    pub fn new(owner: UnitId, point: impl Into<TriggerPoint>, effects: Vec<Effect>) -> Self {
        let TriggerPoint { event, name } = point.into();
        Self {
            owner: owner.into(),
            event,
            subject: None,
            action: name,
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
    /// 默认档，先于助战与连携。
    Normal = super::priority::InsertAction::Normal as u16,
    /// 助战档，排在普通行动之后、连携之前。
    Assist = super::priority::InsertAction::Assist as u16,
    /// 连携档，等待前两档中可执行的行动。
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
    /// 匹配该请求方式与动作的行动档位，同档按成功入队顺序执行。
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
    /// 纯效果在待死亡窗口内救援原队友，先于 [Self::HealAlly]。用 [Effect::AvertDeath] 恢复生命。
    ReviveAlly = super::priority::InsertAbility::ReviveAlly as u32,
    /// 队友治疗，包括群体治疗。
    HealAlly = super::priority::InsertAbility::HealAlly as u32,
    /// 敌人入场战吼。
    EnemyBattleCry = super::priority::InsertAbility::EnemyBattleCry as u32,
    /// 敌人阶段切换。
    EnemyChangeState = super::priority::InsertAbility::EnemyChangeState as u32,
    /// 自身增益。
    BuffSelf = super::priority::InsertAbility::BuffSelf as u32,
    /// 角色本人插入攻击。
    Attack = super::priority::InsertAbility::Attack as u32,
    /// 队友增益。
    BuffAlly = super::priority::InsertAbility::BuffAlly as u32,
    /// 使队友发动攻击。
    AllyAttack = super::priority::InsertAbility::AllyAttack as u32,
    /// 敌方自身状态变化。
    EnemyBuffSelf = super::priority::InsertAbility::EnemyBuffSelf as u32,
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
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct InsertAbilityRule {
    /// 该能力在队列内的档位。未登记时纯效果用未分类档，其余按我方或敌方攻击排序。
    pub priority: InsertAbilityPriority,
    /// 纯效果检查施放者的方式，默认要求可以行动。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub permission: InsertPermission,
    /// 追击在出队绑定实际中心后复查，纯效果在出队和开始通知后复查。持续监听还在申请时检查，届时可能尚未选人。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub condition: Option<Condition>,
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

    /// 按有符号优先级升序响应，默认值为零。到期先于响应，同档依次执行主体状态、目标状态和场景监听。
    /// 状态响应的优先级见 [`Self::priority_modifier_triggers`] 和 [`Self::priority_modifier_target_triggers`]。
    /// 同档场景监听按登记顺序执行。嵌套事件先结清，随后继续外层事件。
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

    /// 按优先级遍历所有场景监听声明。查看某个事件的顺序时按事件筛选。
    /// 建场时按事件建立链表，战斗中无需重排。
    ///
    /// 同级按登记顺序执行，负优先级先于默认组。
    ///
    /// ```
    /// use battle_core::model::{BattleEvent, Effect, Mechanics, Target, Trigger};
    ///
    /// let mut rules = Mechanics::default();
    /// let opening = |owner: battle_core::model::UnitId| Trigger::new(owner, BattleEvent::BattleStart, vec![
    ///     Effect::Energy { amount: 5.0, target: Target::SelfUnit },
    /// ]);
    /// rules.register_trigger(opening(battle_core::model::UnitId(0)));
    /// rules.register_trigger_at(-1, opening(battle_core::model::UnitId(1)));
    /// rules.register_trigger_at(0, opening(battle_core::model::UnitId(2)));
    /// let owners: Vec<_> = rules.triggers_by_priority().map(|t| t.owner.clone()).collect();
    /// assert_eq!(owners, [battle_core::model::UnitId(1), battle_core::model::UnitId(0), battle_core::model::UnitId(2)].map(battle_core::model::EventId::Unit));
    /// ```
    pub fn triggers_by_priority(&self) -> impl DoubleEndedIterator<Item = &Trigger> {
        self.ordered_triggers().map(|(_, trigger)| trigger)
    }

    /// 建场保留排序键，便于运行时按优先级穿插存活状态实例的响应。
    pub(crate) fn ordered_triggers(&self) -> impl DoubleEndedIterator<Item = (i32, &Trigger)> {
        let groups = &self.priority_triggers;
        groups
            .range(..0)
            .flat_map(|(&priority, rules)| rules.iter().map(move |rule| (priority, rule)))
            .chain(self.triggers.iter().map(|trigger| (0, trigger)))
            .chain(
                groups
                    .range(0..)
                    .flat_map(|(&priority, rules)| rules.iter().map(move |rule| (priority, rule))),
            )
    }

    /// 汇总所有状态响应，供声明检查和事件索引使用。
    pub(crate) fn modifier_listeners(&self) -> impl Iterator<Item = (&String, &ModifierTrigger)> {
        self.modifier_triggers
            .iter()
            .chain(&self.modifier_target_triggers)
            .flat_map(|(id, rules)| rules.iter().map(move |rule| (id, rule)))
            .chain(
                self.priority_modifier_triggers
                    .iter()
                    .chain(&self.priority_modifier_target_triggers)
                    .flat_map(|(id, rules)| rules.iter().map(move |(_, rule)| (id, rule))),
            )
    }

    /// 为执行者的纯效果、追击或战技设置能力优先级，返回可继续配置的规则。
    /// 建场时核对动作表。重复登记保留权限和已绑定目标的处理方式。
    ///
    /// ```
    /// use battle_core::model::{InsertAbilityPriority, InsertPermission, Mechanics};
    ///
    /// let mut rules = Mechanics::default();
    /// let rule = rules.set_insert_ability_priority(battle_core::model::UnitId(0), "自救", InsertAbilityPriority::HealSelf);
    /// assert_eq!(rule.permission, InsertPermission::CanAct);
    /// rule.permission = InsertPermission::Alive;
    /// let updated = rules.set_insert_ability_priority(battle_core::model::UnitId(0), "自救", InsertAbilityPriority::RecoverSelf);
    /// assert_eq!(updated.permission, InsertPermission::Alive);
    /// assert_eq!(updated.priority, InsertAbilityPriority::RecoverSelf);
    /// ```
    pub fn set_insert_ability_priority(
        &mut self,
        owner: UnitId,
        action: &str,
        priority: InsertAbilityPriority,
    ) -> &mut InsertAbilityRule {
        self.insert_abilities
            .entry(owner)
            .or_default()
            .entry(action.into())
            .and_modify(|rule| rule.priority = priority)
            .or_insert(InsertAbilityRule {
                priority,
                permission: InsertPermission::default(),
                condition: None,
                keep_unselectable_target: false,
            })
    }

    pub(crate) fn insert_ability(&self, owner: UnitId, action: &str) -> Option<&InsertAbilityRule> {
        self.insert_abilities.get(&owner)?.get(action)
    }

    /// 为指定执行者、请求方式和动作登记插入行动的次序。同一项再次登记时更新原值。
    ///
    /// 建场时，普通和免费终结技须对应终结技，预选额外回合须对应普攻或战技，
    /// 额外战技须对应战技。追击与纯效果请用 [Self::set_insert_ability_priority]。
    /// 此处登记的是排序规则，实际请求由效果或监听器发起。
    pub fn set_insert_action_priority(
        &mut self,
        owner: UnitId,
        kind: RequestKind,
        action: &str,
        priority: InsertActionPriority,
    ) {
        let rules = self.insert_action_priorities.entry(owner).or_default();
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
    /// 让持有者响应本人指定持久变量的变化。其他单位代写时，[Target::EventSource] 指向写入者。
    ///
    /// [Effect::SetDynamicValue]、[Effect::SetLocalVariable] 和同槽的终结技余额共用通知。
    /// 初值和空槽首次赋值建立比较基线。参演者绑定资源、计时条同步、变身归还和临时变量跳过通知。
    /// 回调可用 [EventValue::DynamicValueBefore] 和 [EventValue::DynamicValueAfter] 比较区间，
    /// 嵌套写入返回后仍读取外层快照。回调报错时已写入的值保留。
    ///
    /// ```
    /// use battle_core::{expression::Expression, model::*};
    /// let owner = UnitId(0);
    /// let save_delta = Effect::SetDynamicValue {
    ///     key: "last_change".into(),
    ///     target: Target::SelfUnit,
    ///     value: Expression::Event { field: EventValue::DynamicValueDelta },
    /// };
    /// let rule = Trigger::on_dynamic_value_change(owner, "charge", vec![save_delta]);
    /// assert_eq!(rule.subject, Some(owner.into()));
    /// assert_eq!(rule.action.as_deref(), Some("charge"));
    /// ```
    pub fn on_dynamic_value_change(
        owner: UnitId,
        key: impl Into<String>,
        effects: Vec<Effect>,
    ) -> Self {
        Self {
            subject: Some(owner.into()),
            action: Some(key.into()),
            ..Self::new(owner, BattleEvent::DynamicValueChanged, effects)
        }
    }

    /// 响应指定实例名下该键的自然到期。取消与重设均不产生到期事件。
    ///
    /// 装配时用同一个名称创建 [Effect::SetTimer] 的键和这里的筛选条件。
    /// 下例中三条计时条同时到期，每条都回 1 点能量。「冷却」额外回 10 点，
    /// 「预警」引发的回能再触发一次 3 点奖励。「巡逻」只触发通用监听。
    ///
    /// ```
    /// use battle_core::{engine::simulate, expression::Expression, model::*};
    /// # let unit = |id: battle_core::model::UnitId| Unit {
    /// #     id, initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
    /// #     stats: Stats {
    /// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed: 100., taunt: 1.,
    /// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
    /// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0.,
    /// #         vulnerability: 0., damage_reduction: 0., independent_multiplier: 1.,
    /// #         toughness_broken: true, healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
    /// #     },
    /// #     actions: vec![Action {
    /// #         id: "等待".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
    /// #         energy_cost: 0., energy_gain: 0., preselection: None,
    /// #         effects: vec![Effect::Energy { amount: 0., target: Target::SelfUnit }],
    /// #     }],
    /// # };
    /// # let mut scene = Scenario {
    /// #     mechanics: Mechanics::default(), max_av: 50., max_actions: 10,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![unit(battle_core::model::UnitId(0))], waves: vec![vec![unit(battle_core::model::UnitId(1))]],
    /// # };
    /// let timer = |key: &str| Effect::SetTimer {
    ///     key: key.into(), speed: 100., remaining_av: Expression::Constant { value: 10. },
    /// };
    /// let energy = |amount| Effect::Energy { amount, target: Target::SelfUnit };
    /// scene.mechanics.triggers.extend([
    ///     Trigger::new(battle_core::model::UnitId(0), BattleEvent::BattleStart, vec![
    ///         timer("冷却"), timer("预警"), timer("巡逻"),
    ///     ]),
    ///     Trigger::on_timer(battle_core::model::UnitId(0), "冷却", vec![energy(10.)]),
    ///     Trigger::new(battle_core::model::UnitId(0), BattleEvent::TimerExpired, vec![energy(1.)]),
    ///     Trigger {
    ///         action: Some("预警".into()), uses: 1,
    ///         ..Trigger::new(battle_core::model::UnitId(0), BattleEvent::EnergyGained, vec![energy(3.)])
    ///     },
    ///     // 未指定专属监听的「巡逻」仍有独立来源，空动作名的奖励应保持未触发。
    ///     Trigger {
    ///         action: Some(String::new()), uses: 1,
    ///         ..Trigger::new(battle_core::model::UnitId(0), BattleEvent::EnergyGained, vec![energy(50.)])
    ///     },
    /// ]);
    /// let result = simulate(&scene, 7).unwrap();
    /// let guard = result.units.iter().find(|u| u.id == battle_core::model::UnitId(0)).unwrap();
    /// assert_eq!(guard.energy, 16.);
    /// ```
    pub fn on_timer(owner: UnitId, key: impl Into<String>, effects: Vec<Effect>) -> Self {
        Self {
            subject: Some(owner.into()),
            action: Some(key.into()),
            ..Self::new(owner, BattleEvent::TimerExpired, effects)
        }
    }
}

/// 调度边界复查的局面条件。每次响应结算完毕后重新判断，直到条件失效。
/// 条件从当前局面读取，不依赖瞬时攻击、命中或事件目标。
///
/// 建场时按持有者的动作表解析请求。同一人同一动作只能登记一条持续请求，
/// 即使响应类型不同。直接效果按持有者和响应名称另行去重。
/// 未知持有者、动作类型不匹配或重复声明都会导致建场失败，修改场景后重新建场。
///
/// 持有者暂时受控或资源不足时，后续边界会重新检查施放资格。
/// 响应应改变条件或消耗资源，否则可以在同一时刻反复触发，超过结算上限时报错。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct PersistentListener {
    /// 初始参战队员实例 ID。
    pub owner: UnitId,
    /// 以持有者为求值单位检查资源、冷却和形态等要求。有序响应另用 `eligible` 筛选目标。
    pub condition: Condition,
    /// 条件成立时的响应。
    pub response: PersistentResponse,
}

/// 为 [PersistentResponse::Ordered] 指定候选来源和绑定时机。
///
/// 评估资格时，[Target::ContextTarget] 临时指向候选。执行效果时用
/// [Target::AbilityTarget] 读取选定的主目标。三种来源在申请时都要求有可选的合格目标。
///
/// [Self::State] 与 [Self::Events] 维护按实例去重的名单。暂不可选者保留位置，
/// 出队时跳过。死亡、离开指定排或失去资格会移出名单，重新登记时排到末尾。
/// 名单从有到无且没有合格补选时撤销等待请求。持有者死亡会清空自己的名单。
/// [Effect::CancelOrdered] 也会清空指定名单并撤销等待请求，后续仍可再次申请。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
pub enum OrderedSource {
    /// 按条件首次成立的先后登记，同次观察到的目标按阵位排序。
    State,
    /// [Effect::RequestOrdered] 先登记目标再申请。即使请求重复或持有者受控，
    /// 已登记的合格目标仍保留。名单没有可选者时才尝试补选。
    /// 省略 `fallback` 时等待名单中的目标。补选和排名均应采用确定顺序，建场拒绝
    /// 随机、加权评分、最高评分和最低护盾四种排序。
    Events { fallback: Option<TargetOrder> },
    /// 申请时按当前排序固定首个合格实例。执行时复查该实例，失效后下次申请才重选。
    /// 用于需要保留主目标及其邻位的救援。使用 [Effect::RequestOrdered] 时应省略目标。
    Ranked {
        /// 从可选目标中按此顺序找首个合格者。建议用阵位或生命比例等确定顺序。
        order: TargetOrder,
        /// 将候选限制为参战阵容，排除战斗中入场的忆灵和独立事件。
        #[cfg_attr(feature = "diagnostics", serde(default))]
        roster_only: bool,
    },
}

/// 直接效果先结清，随后按登记顺序申请插入动作。各响应共用同一时刻的结算次数上限。
///
/// # 示例
///
/// 医师在前台有人生命降至一半及以下时，给生命比例最低的阵容角色恢复 200 点。
/// 申请时绑定目标，治疗后重新检查阈值。纯效果不占用场景的一次动作额度。
///
/// ```
/// use battle_core::{engine::simulate, model::*};
/// # fn unit(id: battle_core::model::UnitId, speed: f64) -> Unit {
/// #     Unit {
/// #         id, initial_hp: 1000.0, initial_energy: 0.0, max_energy: 100.0, revival: None,
/// #         stats: Stats {
/// #             level: 1, max_hp: 1000.0, attack: 10.0, defense: 0.0, speed, taunt: 1.0,
/// #             crit_rate: 0.0, crit_damage: 1.0, damage_bonus: 0.0, defense_reduction: 0.0,
/// #             defense_ignore: 0.0, resistance: 0.0, resistance_penetration: 0.0,
/// #             vulnerability: 0.0, damage_reduction: 0.0, independent_multiplier: 1.0,
/// #             toughness_broken: true, healing_bonus: 0.0, incoming_healing_bonus: 0.0, shield_bonus: 0.0,
/// #         },
/// #         actions: vec![Action {
/// #             id: "等待".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
/// #             energy_cost: 0.0, energy_gain: 0.0, preselection: None,
/// #             effects: vec![Effect::Energy { amount: 0.0, target: Target::SelfUnit }],
/// #         }],
/// #     }
/// # }
/// # let mut scene = Scenario {
/// #     mechanics: Mechanics::default(), max_av: 1000.0, max_actions: 1,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![unit(battle_core::model::UnitId(0), 120.0), unit(battle_core::model::UnitId(1), 100.0)], waves: vec![vec![unit(battle_core::model::UnitId(2), 90.0)]],
/// # };
/// scene.allies[1].initial_hp = 500.0;
/// scene.allies[0].actions.push(Action::insert_effects("急救", vec![
///     Effect::Heal { scale: Scale::Attack, ratio: 0.0, flat: 200.0, target: Target::AbilityTarget },
/// ]));
/// scene.mechanics.persistent_listeners.push(PersistentListener {
///     owner: battle_core::model::UnitId(0),
///     condition: Condition::FrontHpAtMost { fraction: 0.5 },
///     response: PersistentResponse::Ordered {
///         action: "急救".into(),
///         kind: RequestKind::InsertEffects,
///         side: TargetSide::Friendly,
///         row: Some(BattleRow::Front),
///         eligible: Box::new(Condition::ContextTargetIsCharacter),
///         source: OrderedSource::Ranked { order: TargetOrder::LowestHpRatio, roster_only: true },
///     },
/// });
/// let result = simulate(&scene, 42).unwrap();
/// let guard = result.units.iter().find(|u| u.id == battle_core::model::UnitId(1)).unwrap();
/// assert_eq!(guard.hp, 700.0);
/// assert_eq!(result.actions, 1);
/// ```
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
    /// `action` 填本人动作表中的战技 ID。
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
    /// `action` 填本人动作表中唯一同名的纯效果能力 ID。
    InsertEffects { action: String },
    /// 施放条件由外层监听声明，目标资格独立维护。暂不可选时保留原顺序。
    /// 名单型响应执行后仍符合条件者保留原位。排名型响应在下次申请时重新排序。
    Ordered {
        /// 本人动作表中与请求方式匹配的能力或追击 ID。
        action: String,
        /// 允许 InsertEffects 或 FollowUp。
        kind: RequestKind,
        /// 以持有者为参照选择友方或敌方。
        side: TargetSide,
        /// 省略时检查该阵营全部在场单位。
        row: Option<BattleRow>,
        /// 仅依赖当前状态和 ContextTarget，不能依赖瞬时命中上下文。
        eligible: Box<Condition>,
        /// 选择持续观察、显式登记或申请时排名。
        source: OrderedSource,
    },
    /// 不占行动次数。每次执行后先结清战场变化，允许连续响应。
    Effects {
        /// 同一持有者下唯一的非空响应名称，也用于定位连续触发的规则。
        id: String,
        /// 按声明顺序应用的非空效果列表。每轮从第一条直接监听重新检查。
        effects: Vec<Effect>,
    },
}
