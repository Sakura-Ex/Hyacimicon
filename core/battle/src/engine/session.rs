//! 可暂停的战斗推进：引擎产生决策，调用方选招，再单独提交执行。
mod natural;
#[cfg(all(test, feature = "diagnostics"))]
mod pending_links;
mod requests;

use super::*;
use observation::DecisionBuffers;
use operations::ManualWindow;
use result::BattleSummary;
use state::NaturalTurn;
use std::sync::Arc;

/// 推进到的外部可见边界。借用结束后可以向同一会话提交选择。
#[derive(Debug)]
pub enum BattleStep<'session> {
    /// 等待调用方回答的决策引用。
    Decision(&'session Decision),
    /// 已经完成的战斗结果。
    Finished(&'session BattleResult),
}

/// 本次全灭检查的结果。下一次行动或监听器执行后重新判定。
#[derive(PartialEq, Eq)]
enum FieldStatus {
    Active,
    WaveCleared,
    Finished,
}

/// 额外回合的结束监听会改变战场。复查边界时沿用本次插入窗口的选择。
#[derive(Clone, Copy, PartialEq, Eq)]
enum InsertWindow {
    Open,
    Answered,
}

/// 本场推进阶段。决策、完成结果与失败互斥。
enum Phase {
    /// 公共调度边界。
    Boundary(InsertWindow),
    /// 插入选择提交后恢复排队请求或普通行动。
    AfterInsert(InsertWindow),
    /// 只允许当前执行者继续本次施放。
    Segment,
    /// 仅改变选档，同一回合继续选择，不重入调度边界。
    Selecting(DecisionPoint, UnitId),
    /// 插入动作触发了亡语，结算后再结束这个回合。
    EndInsertedTurn(UnitId),
    /// 合法操作已写入 buffers.legal，可直接选招或补齐观测。
    Options(u64, DecisionPoint),
    /// 等待分步调用方提交，当前只读决策可由分支共享。
    Awaiting(Arc<Decision>),
    /// 统计只取摘要。分步调用首次取得完整结果后，重复读取共用同一份快照。
    Finished(BattleSummary, Option<Box<BattleResult>>),
    /// 执行失败的原始原因，后续调用继续返回错误。
    Failed(String),
}

impl Phase {
    fn checked_options<'a>(
        &'a self,
        id: u64,
        buffers: &'a DecisionBuffers,
    ) -> Result<(DecisionPoint, &'a [Operation]), String> {
        let (current, point, legal) = self
            .options(buffers)
            .ok_or("battle is not awaiting a decision")?;
        if id != current {
            return Err("stale decision id".into());
        }
        Ok((point, legal))
    }

    fn options<'a>(
        &'a self,
        buffers: &'a DecisionBuffers,
    ) -> Option<(u64, DecisionPoint, &'a [Operation])> {
        match self {
            Self::Options(id, point) => Some((*id, *point, &buffers.legal)),
            Self::Awaiting(d) => Some((d.id, d.point, &d.legal)),
            _ => None,
        }
    }
}

/// 同一场景的可复用初始布阵，适合多次模拟或分步选招。
///
/// 预先校验场景并绑定动作、状态和监听器。每次 [`Self::start`] 从开战前的布阵出发，
/// 各自按种子抽取入场延迟并执行开战事件。保留已经发生的行动时用 [`BattleSession::fork`]。
/// 用法见 [`BattleSession`] 的示例。
pub struct PreparedBattle<'input> {
    inner: PreparedMode<'input>,
}

#[derive(Clone)]
enum PreparedMode<'a> {
    Standard(state::Opening<'a, StandardDamage>),
    CurrencyWars(state::Opening<'a, CurrencyWarsDamage<'a>>),
}

impl<'input> PreparedBattle<'input> {
    /// 校验和绑定失败时返回具体场景错误。修正场景后重新准备。
    pub fn new(input: &'input Scenario) -> Result<Self, String> {
        let inner = if input.mechanics.currency_wars.is_empty() {
            PreparedMode::Standard(State::prepare(input, StandardDamage)?)
        } else {
            PreparedMode::CurrencyWars(State::prepare(input, CurrencyWarsDamage::new(input)?)?)
        };
        Ok(Self { inner })
    }

    /// 用指定种子启动独立会话。入场或开战事件失败时，其他会话和初始布阵保持原样。
    pub fn start(&self, seed: u64) -> Result<BattleSession<'input>, String> {
        BattleSession::start(
            self.inner.clone(),
            seed,
            false,
            #[cfg(feature = "diagnostics")]
            Capture::Off,
            #[cfg(feature = "diagnostics")]
            None,
        )
    }

    /// 复用已校验的布阵，启动敌方自动选招的玩家会话。
    /// 登记时机与提交方式见 [BattleSession::new_player]。开战失败后可以复用当前布阵重试。
    pub fn start_player(&self, seed: u64) -> Result<BattleSession<'input>, String> {
        BattleSession::start(
            self.inner.clone(),
            seed,
            true,
            #[cfg(feature = "diagnostics")]
            Capture::Interval,
            #[cfg(feature = "diagnostics")]
            None,
        )
    }

    /// 启动双方手动选招的会话，按决策分段记录事件。
    #[cfg(feature = "diagnostics")]
    pub fn start_with_interval_events(&self, seed: u64) -> Result<BattleSession<'input>, String> {
        BattleSession::start(self.inner.clone(), seed, false, Capture::Interval, None)
    }

    /// 按内置自动策略运行一场，返回完整战果或本场执行错误。
    pub fn simulate(&self, seed: u64) -> Result<BattleResult, String> {
        self.start(seed)?.run_automatic(&mut || false)
    }
}

/// 保存随机流与运行状态的单场会话，供推理和训练逐步驱动。
///
/// 会话借用已组装的场景，持有独立的运行状态。用 [`Self::advance`] 取得决策，
/// 从 `legal` 中取出选择并保留决策编号，结束借用后用 [`Self::submit`] 提交。
/// 等待期间重复读取同一决策，行动值、资源和随机流都保持不变。
/// 想比较不同动作时，在提交前用 [`Self::fork`] 保存另一个可独立推进的分支。
///
/// # 从场景创建会话并试选动作
///
/// 示例使用两名只会等待的单位，方便观察决策编号。示例中的第一项合法操作
/// 用于演示提交协议，实际策略可以分别评估候选。插入窗口允许用 `None` 跳过。
///
/// ```
/// use battle_core::{engine::BattleStep, model::*};
/// # fn unit(id: battle_core::model::UnitId, speed: f64) -> Unit {
/// #     let stats = Stats {
/// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
/// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
/// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0.,
/// #         vulnerability: 0., damage_reduction: 0., independent_multiplier: 1.,
/// #         toughness_broken: true, healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// #     };
/// #     let wait = Action {
/// #         id: "wait".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
/// #         energy_cost: 0., energy_gain: 0.,
/// #         effects: vec![Effect::Energy { amount: 0., target: Target::SelfUnit }],
/// #     };
/// #     Unit { id, stats, initial_hp: 1000., initial_energy: 0.,
/// #            max_energy: 100., revival: None, actions: vec![wait] }
/// # }
/// let scene = Scenario {
///     allies: vec![unit(battle_core::model::UnitId(0), 100.)],
///     waves: vec![vec![unit(battle_core::model::UnitId(1), 50.)]],
///     mechanics: Mechanics::default(),
///     ally_skill_points: SkillPoints { initial: 1, maximum: 5 },
///     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
///     max_av: 300.,
///     max_actions: 4,
/// };
/// let prepared = battle_core::engine::PreparedBattle::new(&scene)?;
/// let mut root = prepared.start(42)?;
/// // 100 AV 时我方行动，200 AV 时双方行动，300 AV 时预算耗尽。
/// assert_eq!(prepared.simulate(42)?.actions, 3);
/// assert!(root.fork().is_err()); // 还没有待提交的决策
/// let BattleStep::Decision(d) = root.advance()? else { panic!("expected decision") };
/// let (id, choice) = (d.id, d.legal.first().cloned());
/// let mut trial = root.fork()?;
/// trial.submit(id, choice)?;
/// assert!(matches!(root.advance()?, BattleStep::Decision(d) if d.id == id));
/// let result = root.run_with_choices(&mut || false, &mut |_, legal| legal.first().cloned())?;
/// assert!(result.actions > 0);
/// # Ok::<(), String>(())
/// ```
pub struct BattleSession<'input> {
    inner: Mode<'input>,
}

enum Mode<'a> {
    Standard(SessionCore<'a, StandardDamage>),
    CurrencyWars(SessionCore<'a, CurrencyWarsDamage<'a>>),
}

// 只在会话入口选择具体实现，自动战斗在一次分派中完成整场。
macro_rules! dispatch {
    ($inner:expr, $method:ident($($arg:expr),*)) => {
        match $inner {
            Mode::Standard(core) => core.$method($($arg),*),
            Mode::CurrencyWars(core) => core.$method($($arg),*),
        }
    };
}

impl<'input> BattleSession<'input> {
    /// 创建独立状态，执行开战与首波事件，暂不调用任何选招策略。
    pub fn new(input: &'input Scenario, seed: u64) -> Result<Self, String> {
        Self::create(
            input,
            seed,
            false,
            #[cfg(feature = "diagnostics")]
            Capture::Off,
            #[cfg(feature = "diagnostics")]
            None,
        )
    }

    /// 从当前等待提交的决策创建一个可独立推进的战斗分支。
    ///
    /// 在 [`advance`](Self::advance) 返回 [`BattleStep::Decision`] 后、成功提交前调用。
    /// 两个会话共享只读 [`Scenario`] 和当前决策，各自持有行动队列、隐藏状态、
    /// 伤害计算缓存和随机流的副本。启用诊断时还会复制已记录的事件和回放时的随机数读取进度。
    ///
    /// 决策编号只在各自会话内有效。分支保留当前决策编号和下一个编号，
    /// 可用当前编号分别向两个会话[提交](Self::submit)不同的选择。
    /// 创建分支不会推进原会话或消耗随机数。两个会话从相同位置独立抽取随机数。
    ///
    /// # Errors
    ///
    /// 会话尚未到达决策、已提交并离开等待阶段、已结束或执行失败时返回错误。
    pub fn fork(&self) -> Result<Self, String> {
        let inner = match &self.inner {
            Mode::Standard(core) => Mode::Standard(core.fork()?),
            Mode::CurrencyWars(core) => Mode::CurrencyWars(core.fork()?),
        };
        Ok(Self { inner })
    }

    /// 创建玩家会话。敌方自动选招，己方可在选招、动作执行前和结算后逐次登记终结技。
    /// 纯登记窗口没有可选操作时自动推进。启用 `diagnostics` 后可用 `interval_events` 读取本段事件。
    ///
    /// 每次登记后调用 [Self::advance] 获取新的决策。选定的动作和主目标在登记期间保持不变。
    /// 纯登记窗口提交 `None` 可结束本次登记。换波时撤销未执行的请求，已消耗的资源保留。
    /// 初始配置或开战效果无效时返回错误，修正场景后重新创建会话。
    /// 反复使用同一布阵时可调用 [PreparedBattle::start_player]。
    ///
    /// # 示例
    ///
    /// 以下示例用 `diagnostics` 读取场景。直接传入 [Scenario] 时可以使用默认配置。
    ///
    /// ```
    /// # #[cfg(feature = "diagnostics")]
    /// # {
    /// use battle_core::{
    ///     decision::DecisionPoint,
    ///     diagnostics::ScenarioFile,
    ///     engine::{BattleSession, BattleStep},
    /// };
    /// let scene = ScenarioFile::from_slice(include_bytes!(concat!(
    ///     env!("CARGO_MANIFEST_DIR"), "/examples/team-waves.json"
    /// )))?;
    /// let mut session = BattleSession::new_player(&scene.battle, 42)?;
    /// while let BattleStep::Decision(d) = session.advance()? {
    ///     let id = d.id;
    ///     let choice = match d.point {
    ///         DecisionPoint::Insert => None,
    ///         _ => d.legal.first().cloned(),
    ///     };
    ///     session.submit(id, choice)?;
    /// }
    /// assert!(session.into_result()?.actions > 0);
    /// # }
    /// # Ok::<(), String>(())
    /// ```
    pub fn new_player(input: &'input Scenario, seed: u64) -> Result<Self, String> {
        Self::create(
            input,
            seed,
            true,
            #[cfg(feature = "diagnostics")]
            Capture::Interval,
            #[cfg(feature = "diagnostics")]
            None,
        )
    }

    /// 创建双方手动选招、按决策分段记录事件的会话。读取方式见 [Self::interval_events]。
    #[cfg(feature = "diagnostics")]
    pub fn with_interval_events(input: &'input Scenario, seed: u64) -> Result<Self, String> {
        Self::create(input, seed, false, Capture::Interval, None)
    }

    /// 读取开局或上次成功提交以来的事件。仅分段会话在等待决策或终局时可读。
    /// 每段从零编号，重复读取不消费事件，超过诊断容量返回错误。
    ///
    /// ```
    /// use battle_core::{diagnostics::ScenarioFile, engine::{BattleSession, BattleStep}};
    /// let file = ScenarioFile::from_slice(include_bytes!(concat!(
    ///     env!("CARGO_MANIFEST_DIR"), "/examples/team-waves.json"
    /// )))?;
    /// let mut session = BattleSession::with_interval_events(&file.battle, 42)?;
    /// session.advance()?;
    /// assert!(session.interval_events()?.iter().any(|event| event.kind == "enemy_enter"));
    /// # Ok::<(), String>(())
    /// ```
    #[cfg(feature = "diagnostics")]
    pub fn interval_events(&self) -> Result<&[crate::diagnostics::Event], String> {
        dispatch!(&self.inner, interval_events())
    }

    /// 创建开发会话；trace 指定是否收集回放，规则执行与正式入口共用。
    #[cfg(feature = "diagnostics")]
    pub fn with_trace(input: &'input Scenario, seed: u64, trace: bool) -> Result<Self, String> {
        Self::create(
            input,
            seed,
            false,
            if trace { Capture::Trace } else { Capture::Off },
            None,
        )
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn with_recorded_random(
        input: &'input Scenario,
        seed: u64,
        draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        Self::create(input, seed, false, Capture::Trace, draws)
    }

    fn create(
        input: &'input Scenario,
        seed: u64,
        player_control: bool,
        #[cfg(feature = "diagnostics")] capture: Capture,
        #[cfg(feature = "diagnostics")] draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        // 单场直接移交初始布阵，批次和多会话调用才复制。
        Self::start(
            PreparedBattle::new(input)?.inner,
            seed,
            player_control,
            #[cfg(feature = "diagnostics")]
            capture,
            #[cfg(feature = "diagnostics")]
            draws,
        )
    }

    fn start(
        opening: PreparedMode<'input>,
        seed: u64,
        player_control: bool,
        #[cfg(feature = "diagnostics")] capture: Capture,
        #[cfg(feature = "diagnostics")] draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        let inner = match opening {
            PreparedMode::Standard(initial) => Mode::Standard(SessionCore::create(
                initial,
                seed,
                player_control,
                #[cfg(feature = "diagnostics")]
                capture,
                #[cfg(feature = "diagnostics")]
                draws,
            )?),
            PreparedMode::CurrencyWars(initial) => Mode::CurrencyWars(SessionCore::create(
                initial,
                seed,
                player_control,
                #[cfg(feature = "diagnostics")]
                capture,
                #[cfg(feature = "diagnostics")]
                draws,
            )?),
        };
        Ok(Self { inner })
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn set_random_step(&mut self, step: usize) {
        dispatch!(&mut self.inner, set_random_step(step))
    }

    #[cfg(feature = "diagnostics")]
    pub(crate) fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        dispatch!(&self.inner, check_random_interval(terminal))
    }

    /// 从当前合法操作读取单位和动作标识，供诊断脚本比对。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn operation_names(&self, op: &Operation) -> (UnitId, &str) {
        dispatch!(&self.inner, operation_names(op))
    }

    /// 读取当前波次编号，首波为 1。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_wave(&self) -> usize {
        dispatch!(&self.inner, replay_wave())
    }

    /// Read the finished snapshot without advancing or copying the event trace.
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_result(&self) -> Option<&BattleResult> {
        dispatch!(&self.inner, replay_result())
    }

    /// 读取已记录的诊断事件。终局时事件已经移入结果。
    #[cfg(feature = "diagnostics")]
    pub(crate) fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        dispatch!(&self.inner, replay_trace())
    }

    /// 推进到决策或结果。等待中的决策重复读取时保持状态不变。
    pub fn advance(&mut self) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance())
    }

    /// 在动作边界检查取消；等待决策及提交插入后恢复推进时也检查取消。
    ///
    /// 已完成的结果优先返回。取消产生`Incomplete/Cancelled`快照，
    /// 完整Action执行期间保持原子性。运行错误结束会话并保留错误原因。
    pub fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance_cancellable(cancel))
    }

    /// 从当前位置连续选招，完成后返回完整战果。用法见 [`BattleSession`] 示例。
    ///
    /// 回调按 [`DecisionPoint`] 和公开操作顺序选择一项。插入窗口允许返回
    /// `None` 放弃本次插入。每次提交沿用 [`Self::submit`] 的校验和默认选敌。
    /// 适用于按操作顺序回放或仅依赖可选动作的策略，跳过中间面板及行动轴快照。
    /// 需要逐步观测时可用 [`Self::advance`] 或 [`super::simulate_with_policy`]。
    ///
    /// 在调度边界和每次提交后恢复推进时检查取消，包括连续两次登记之间。
    /// 非法选择或执行错误会结束会话并返回原因。
    pub fn run_with_choices(
        self,
        cancel: &mut impl FnMut() -> bool,
        choose: &mut impl FnMut(DecisionPoint, &[Operation]) -> Option<Operation>,
    ) -> Result<BattleResult, String> {
        dispatch!(self.inner, run_with_choices(cancel, choose))
    }

    /// 默认策略持续推进到结算或取消，沿用分步执行的调度与动作结算。
    pub(crate) fn run_automatic(
        self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleResult, String> {
        dispatch!(self.inner, run_automatic(cancel))
    }

    /// 批量评估使用相同的自动战斗，省去逐场结果快照。
    pub(crate) fn run_trial(
        self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleSummary, String> {
        dispatch!(self.inner, run_trial(cancel))
    }

    /// 连续策略只借用观测，不需要创建可供分支共享的决策对象。
    pub(crate) fn run_with_policy(
        self,
        cancel: &mut impl FnMut() -> bool,
        policy: &mut impl Policy,
    ) -> Result<BattleResult, String> {
        dispatch!(self.inner, run_with_policy(cancel, policy))
    }

    /// 提交当前决策的选择。非法、过期和重复提交在修改状态前返回错误。
    ///
    /// 提交当前选择。玩家会话会在动作执行前检查是否开放登记窗口。
    /// 终结技在实际开始时支付费用。`None` 仅用于结束本次插入选择。
    /// 逐段选敌的终结技在启动后才选择目标，每段可用 `submit_targeted` 指定敌人。
    /// 锁定目标的连击在启动时选敌，后续每段从合法子动作中选招。执行错误会终止会话。
    pub fn submit(&mut self, decision_id: u64, choice: Option<Operation>) -> Result<(), String> {
        dispatch!(&mut self.inner, submit(decision_id, choice))
    }

    /// 在等待提交时查询公开施放者实例号和当前技能标识，供外部策略标注候选。
    ///
    /// 传入同一决策的编号与合法操作。过期或非法输入保留原决策，调用者可重新查询。
    /// 转化或换表后请使用新决策查询。
    #[cfg(feature = "diagnostics")]
    pub fn legal_operation_names(
        &self,
        decision_id: u64,
        op: &Operation,
    ) -> Result<(UnitId, &str), String> {
        let decision = dispatch!(&self.inner, awaiting_decision(decision_id))?;
        if !decision.legal.contains(op) {
            return Err("policy returned an illegal operation".into());
        }
        Ok(self.operation_names(op))
    }

    /// 按在场顺序返回当前操作可指定的主目标实例。
    pub fn legal_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
    ) -> Result<Vec<UnitId>, String> {
        dispatch!(
            &self.inner,
            legal_primary_targets(decision_id, choice, false)
        )
    }

    /// 查询候选的可选主目标。无需选敌或启动后才选敌时返回空列表。
    #[cfg(feature = "diagnostics")]
    pub fn optional_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
    ) -> Result<Vec<UnitId>, String> {
        dispatch!(
            &self.inner,
            legal_primary_targets(decision_id, choice, true)
        )
    }

    /// Submit a legal operation with a primary target identified by its unit ID.
    /// Validation leaves the current decision intact on error. An inserted
    /// ultimate retains the selected instance until it reaches the queue head.
    pub fn submit_targeted(
        &mut self,
        decision_id: u64,
        choice: Operation,
        target: UnitId,
    ) -> Result<(), String> {
        dispatch!(
            &mut self.inner,
            submit_targeted(decision_id, choice, target)
        )
    }

    /// 取出完成结果。尚在运行或等待决策时返回错误；失败返回原始原因。
    pub fn into_result(self) -> Result<BattleResult, String> {
        dispatch!(self.inner, into_result())
    }
}

/// 两次调度之间既没执行动作，也没有推进时间、轮次或波次时累计。
/// 插入效果、同刻空回合与同一动作的连续分段都可能跨越选招暂停。
#[derive(Clone, Copy, Default)]
struct BoundaryBudget {
    last: (u32, f64, usize, usize, u32),
    repeated: u32,
}

impl BoundaryBudget {
    fn check<F>(&mut self, state: &State<'_, F>) -> Result<(), String> {
        let current = (
            state.actions,
            state.timeline.now(),
            state.timeline.cycle,
            state.wave,
            state.resolutions.count,
        );
        if self.last != current {
            self.last = current;
            self.repeated = 0;
        } else {
            self.repeated += 1;
            if self.repeated > 10_000 {
                return Err("runtime scheduling budget exceeded without progress".into());
            }
        }
        Ok(())
    }
}

#[cfg(feature = "diagnostics")]
#[derive(Clone, Copy)]
enum Capture {
    Off,
    Trace,
    Interval,
}

/// 受控者先确定动作，恢复施放时才按原有规则抽取目标。
#[derive(Clone, Copy)]
pub(super) enum ControlledAction<'a> {
    Basic(ActionId, CastMode),
    Fixed(UnitId, &'a Action),
    Mutual(UnitId, &'a Action),
}

#[derive(Clone)]
enum ResumeAction<'a> {
    Turn(DecisionPoint, BoundOperation, Option<UnitId>),
    Summon(SummonId),
    Independent(usize),
    Moment(elation::PausedMoment),
    Request(Pending, ActionId, CastMode, Option<UnitId>, Option<usize>),
    Controlled(DecisionPoint, UnitId, ControlledAction<'a>),
}

struct SessionCore<'input, F> {
    budget: BoundaryBudget,
    /// 所属对象的当前运行状态。
    state: State<'input, F>,
    /// 下一个会话内递增决策编号。
    next_decision_id: u64,
    /// 助战操作以施放者为索引，回合收尾仍归选择操作的队员。
    selecting_unit: Option<UnitId>,
    assist_turn: bool,
    pending_assist: Option<assist::AssistCast<'input>>,
    selected_action: Option<ResumeAction<'input>>,
    /// 本次插入窗口已放弃的具体操作。收尾监听仍可解锁其他终结技。
    declined_inserts: Vec<(UnitId, &'input Action)>,
    /// 当前互斥推进阶段。
    phase: Phase,
    buffers: DecisionBuffers,
}

impl<'input, F: DamageFormula> SessionCore<'input, F> {
    /// 复制等待点的会话状态，保留分段动作和插入窗口的恢复位置。
    ///
    /// 等待时共享同一份只读决策，最后提交的分支可以回收容器。
    ///
    /// # Errors
    ///
    /// 当前阶段没有待提交的决策时返回错误。
    fn fork(&self) -> Result<Self, String>
    where
        F: Clone,
    {
        let Phase::Awaiting(decision) = &self.phase else {
            return Err("cannot fork: battle is not awaiting a decision".into());
        };
        Ok(Self {
            state: self.state.clone(),
            budget: self.budget,
            next_decision_id: self.next_decision_id,
            selecting_unit: self.selecting_unit,
            assist_turn: self.assist_turn,
            pending_assist: self.pending_assist,
            selected_action: self.selected_action.clone(),
            declined_inserts: self.declined_inserts.clone(),
            phase: Phase::Awaiting(decision.clone()),
            buffers: DecisionBuffers::default(),
        })
    }

    #[cfg(feature = "diagnostics")]
    fn set_random_step(&mut self, step: usize) {
        if let Some(recorded) = &mut self.state.recorded_random {
            recorded.set_step(step);
        }
    }

    #[cfg(feature = "diagnostics")]
    fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        self.state
            .recorded_random
            .as_ref()
            .map_or(Ok(()), |recorded| recorded.check_remaining(terminal))
    }

    #[cfg(feature = "diagnostics")]
    fn operation_names(&self, op: &Operation) -> (UnitId, &str) {
        let actor = self.state.runtime_actor_index(op.actor);
        let action = self.state.units[actor.index()]
            .spec
            .actions
            .get(ActionId(op.action));
        (self.state.public_ids.unit(actor), &action.id)
    }

    #[cfg(feature = "diagnostics")]
    fn replay_wave(&self) -> usize {
        self.state.wave + 1
    }

    #[cfg(feature = "diagnostics")]
    fn replay_result(&self) -> Option<&BattleResult> {
        match &self.phase {
            Phase::Finished(_, Some(result)) => Some(result),
            _ => None,
        }
    }

    #[cfg(feature = "diagnostics")]
    fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        let (events, truncated) = match &self.phase {
            Phase::Finished(_, Some(result)) => (&result.events, result.trace_truncated),
            _ => (&self.state.events, self.state.trace_truncated),
        };
        if truncated {
            return Err("battle trace was truncated".into());
        }
        Ok(events)
    }

    /// 初始化本场状态和开战事件，诊断选项在正式构建中被排除。
    fn create(
        initial: state::Opening<'input, F>,
        seed: u64,
        player_control: bool,
        #[cfg(feature = "diagnostics")] capture: Capture,
        #[cfg(feature = "diagnostics")] draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        let mut state = State::new(
            initial,
            seed,
            #[cfg(feature = "diagnostics")]
            !matches!(capture, Capture::Off),
        );
        state.player_control = player_control;
        let input = state.input;
        #[cfg(feature = "diagnostics")]
        {
            state.interval_trace = matches!(capture, Capture::Interval);
            if let Some(draws) = draws {
                state.recorded_random = Some(super::recorded_rng::RecordedRandom::new(
                    draws,
                    state.public_ids.clone(),
                )?);
            }
        }
        let regular = input.regular_wave(0);
        let initial_enemies = input
            .mechanics
            .queue_capacity
            .unwrap_or(regular.len())
            .min(regular.len());
        let first_wave = &regular[..initial_enemies];
        for enemy in first_wave {
            state.initialize_enemy_distance(enemy.id)?;
            #[cfg(feature = "diagnostics")]
            state.record_enemy_entry(enemy.id);
        }
        state.install_revival_countdown()?;
        state.prepare_scheduled_events()?;
        state.apply_opening_effects()?;
        state.settle_enemy_phases()?;
        state.spawn_opening_summons()?;
        state.spawn_independents()?;
        state.settle_enemy_phases()?;
        state.dispatch(BattleEvent::BattleStart, None, None)?;
        state.settle_enemy_phases()?;
        state.dispatch(BattleEvent::CycleStart, None, None)?;
        state.settle_enemy_phases()?;
        state.notify_enemy_entries(first_wave)?;
        state.dispatch(BattleEvent::WaveStart, None, None)?;
        state.settle_enemy_phases()?;
        state.queue_opening_battle_event()?;
        Ok(Self {
            state,
            budget: BoundaryBudget::default(),
            next_decision_id: 0,
            selecting_unit: None,
            assist_turn: false,
            pending_assist: None,
            selected_action: None,
            declined_inserts: Vec::new(),
            phase: Phase::Boundary(InsertWindow::Open),
            buffers: DecisionBuffers::default(),
        })
    }

    fn advance(&mut self) -> Result<BattleStep<'_>, String> {
        self.advance_cancellable(&mut || false)
    }

    fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        self.advance_continuous(cancel)
    }

    fn check_resume(&mut self, cancel: &mut impl FnMut() -> bool) {
        // 已放弃插入且仅剩到期回合收尾时，先完成TurnEnd/CycleEnd。
        // 其他恢复点仍在推进时间或执行新Action前观察暂停期间的取消。
        let finishing_turn = matches!(self.phase, Phase::AfterInsert(_))
            && self.state.cycle_av() == 0.0
            && (matches!(self.state.turn, Some(NaturalTurn::Resolving(_)))
                || self.state.closing_extra_turn.is_some())
            && self.state.continuations.is_empty()
            && !self.state.has_ready_request();
        if !finishing_turn
            && matches!(
                self.phase,
                Phase::Awaiting(_) | Phase::Options(..) | Phase::AfterInsert(_)
            )
            && cancel()
        {
            self.interrupt(Termination::Cancelled);
        }
    }

    fn run_with_choices(
        mut self,
        cancel: &mut impl FnMut() -> bool,
        choose: &mut impl FnMut(DecisionPoint, &[Operation]) -> Option<Operation>,
    ) -> Result<BattleResult, String> {
        self.drive_options(cancel, |_, point, legal| Ok(choose(point, legal)))?;
        self.into_result()
    }

    fn run_with_policy(
        mut self,
        cancel: &mut impl FnMut() -> bool,
        policy: &mut impl Policy,
    ) -> Result<BattleResult, String> {
        let mut previous = None;
        self.drive_options(cancel, |state, point, legal| {
            let view = state.observation(previous.as_mut())?;
            let choice = policy.decide(point, &view, legal);
            previous = Some(view);
            Ok(choice)
        })?;
        if let Phase::Finished(summary, None) = self.phase {
            return self
                .state
                .finish(summary, previous.map_or_else(Vec::new, |v| v.units));
        }
        self.into_result()
    }

    fn drive_options(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        mut choose: impl FnMut(
            &State<'input, F>,
            DecisionPoint,
            &[Operation],
        ) -> Result<Option<Operation>, String>,
    ) -> Result<(), String> {
        loop {
            self.advance_inner(cancel, false)?;
            let Some((id, point, legal)) = self.phase.options(&self.buffers) else {
                return Ok(());
            };
            let choice = choose(&self.state, point, legal)?;
            self.submit(id, choice)?;
        }
    }

    fn run_trial(mut self, cancel: &mut impl FnMut() -> bool) -> Result<BattleSummary, String> {
        self.advance_inner(cancel, true)?;
        match self.phase {
            Phase::Finished(summary, _) => Ok(summary),
            Phase::Failed(error) => Err(error),
            _ => Err("battle has not finished".into()),
        }
    }

    fn run_automatic(mut self, cancel: &mut impl FnMut() -> bool) -> Result<BattleResult, String> {
        self.advance_inner(cancel, true)?;
        self.into_result()
    }

    fn advance_continuous(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        if let Err(error) = self.advance_inner(cancel, false).and_then(|_| {
            if let Phase::Options(id, point) = self.phase {
                let decision = self
                    .state
                    .decision(point, id, std::mem::take(&mut self.buffers))?;
                self.phase = Phase::Awaiting(decision);
            }
            Ok(())
        }) {
            self.discard_extra_turns();
            self.phase = Phase::Failed(error.clone());
            return Err(error);
        }
        match &mut self.phase {
            Phase::Awaiting(decision) => Ok(BattleStep::Decision(decision)),
            Phase::Finished(summary, result) => {
                if let Some(result) = result {
                    return Ok(BattleStep::Finished(result));
                }
                let units = std::mem::take(&mut self.buffers).into_units();
                let finished = self.state.finish(*summary, units)?;
                Ok(BattleStep::Finished(result.insert(Box::new(finished))))
            }
            Phase::Failed(error) => Err(error.clone()),
            Phase::Options(..)
            | Phase::Boundary(_)
            | Phase::AfterInsert(_)
            | Phase::Segment
            | Phase::Selecting(..)
            | Phase::EndInsertedTurn(_) => {
                unreachable!("advance_inner returns only at a decision or result")
            }
        }
    }

    fn submit(&mut self, decision_id: u64, choice: Option<Operation>) -> Result<(), String> {
        self.submit_choice(decision_id, choice, None)
    }

    fn legal_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
        optional: bool,
    ) -> Result<Vec<UnitId>, String> {
        let (_, legal) = self.phase.checked_options(decision_id, &self.buffers)?;
        if !legal.contains(choice) {
            return Err("policy returned an illegal operation".into());
        }
        let actor = self.state.runtime_actor_index(choice.actor);
        if self.state.choosing_sequence() {
            return Ok(Vec::new());
        }
        let targets = match self
            .state
            .primary_candidates(actor, ActionId(choice.action))
        {
            Ok(it) => it,
            Err(_) if optional => return Ok(Vec::new()),
            Err(reason) => return Err(reason.into()),
        };
        Ok(targets.map(|id| self.state.public_ids.unit(id)).collect())
    }

    fn submit_targeted(
        &mut self,
        decision_id: u64,
        choice: Operation,
        target: UnitId,
    ) -> Result<(), String> {
        self.submit_choice(decision_id, Some(choice), Some(target))
    }

    #[cfg(feature = "diagnostics")]
    fn interval_events(&self) -> Result<&[crate::diagnostics::Event], String> {
        if !self.state.interval_trace {
            return Err("requires interval event capture".into());
        }
        if !matches!(self.phase, Phase::Awaiting(_) | Phase::Finished(..)) {
            return Err("advance to a decision or finish before reading events".into());
        }
        if self.state.trace_truncated {
            return Err("battle trace was truncated".into());
        }
        Ok(&self.state.events)
    }

    #[cfg(feature = "diagnostics")]
    fn awaiting_decision(&self, decision_id: u64) -> Result<&Decision, String> {
        let Phase::Awaiting(decision) = &self.phase else {
            return Err("battle is not awaiting a decision".into());
        };
        if decision.id != decision_id {
            return Err("stale decision id".into());
        }
        Ok(decision)
    }

    fn submit_choice(
        &mut self,
        decision_id: u64,
        choice: Option<Operation>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let (point, legal) = self.phase.checked_options(decision_id, &self.buffers)?;
        if choice.as_ref().is_some_and(|op| !legal.contains(op)) {
            return Err("policy returned an illegal operation".into());
        }
        if choice.is_none() && point != DecisionPoint::Insert {
            return Err("turn policy declined all legal actions".into());
        }
        if target.is_some() && self.state.choosing_sequence() {
            return Err("sequence choices do not accept a primary target".into());
        }
        let primary_target = if let Some(target) = target {
            let op = choice.as_ref().ok_or("target requires an operation")?;
            let actor = self.state.runtime_actor_index(op.actor);
            let selected = self
                .state
                .primary_candidates(actor, ActionId(op.action))?
                .find(|&id| self.state.public_ids.unit(id) == target);
            let Some(selected) = selected else {
                let side = if self.state.choosing_party_member() {
                    "party member"
                } else if point != DecisionPoint::SegmentTarget
                    && self.state.targets_allies(actor, ActionId(op.action))
                {
                    "ally"
                } else {
                    "enemy"
                };
                return Err(format!(
                    "primary target {target} is not an active living {side}"
                ));
            };
            Some(selected)
        } else {
            None
        };
        // 在选择和主目标都通过校验后回收，失败重试仍能读取原决策。
        if choice.is_none() {
            self.declined_inserts
                .extend(legal.iter().map(|op| self.state.insert_definition(op)));
        }
        if let Phase::Awaiting(decision) = &mut self.phase {
            self.buffers.reclaim(decision);
        }
        #[cfg(feature = "diagnostics")]
        if self.state.interval_trace {
            self.state.events.clear();
            self.state.trace_truncated = false;
        }
        // 手动放弃插入时，仍执行同一窗口中已就绪的自动终结技。
        let choice = choice.map(|op| self.state.bound_operation(op));
        let result = if self.state.player_control() && point != DecisionPoint::SegmentTarget {
            self.submit_player(point, choice, primary_target)
        } else {
            let choice = choice.or_else(|| self.state.forced_insert());
            self.execute_choice(point, choice, primary_target)
        };
        if let Err(error) = result {
            self.discard_extra_turns();
            self.phase = Phase::Failed(error.clone());
            return Err(error);
        }
        Ok(())
    }

    /// 暂存已选行动，在执行前接受终结技登记。等待期间保留原目标和行动顺序。
    fn pause_before_action(
        &mut self,
        resume: ResumeAction<'input>,
        automatic: bool,
    ) -> Result<bool, String> {
        if automatic || !self.state.player_control() {
            return Ok(false);
        }
        self.selected_action = Some(resume);
        if self.registration_window()? {
            return Ok(true);
        }
        self.selected_action = None;
        Ok(false)
    }

    /// 准备动作锁定面板时，先检查原回合能否继续选招。
    fn protected_continuation(&self) -> bool {
        self.state.player_control()
            && self.state.closing_extra_turn.is_none()
            && self
                .state
                .continuations
                .last()
                .is_some_and(|&(_, actor, ..)| {
                    self.state.preparation_permission(actor) != InputPermission::Open
                })
    }

    fn registration_window(&mut self) -> Result<bool, String> {
        self.buffers.legal.clear();
        let mut permission = InputPermission::Open;
        let mut preparation = self.state.selection_permission();
        let selected = match &self.selected_action {
            Some(ResumeAction::Turn(_, op, _)) => Some((op.actor, op.action)),
            Some(ResumeAction::Request(p, action, ..)) => Some((p.actor, *action)),
            Some(ResumeAction::Controlled(_, actor, action)) => {
                // 受控者选定动作时，自然回合已转入结算阶段。
                preparation = self.state.preparation_permission(*actor);
                match action {
                    ControlledAction::Basic(id, _) => Some((*actor, *id)),
                    ControlledAction::Fixed(_, skill) | ControlledAction::Mutual(_, skill) => {
                        permission = self.state.action_permission(*actor, skill);
                        None
                    }
                }
            }
            Some(ResumeAction::Summon(i)) => {
                let (owner, action) = self.state.summon_action(*i);
                permission = self.state.action_permission(owner, action);
                None
            }
            Some(ResumeAction::Moment(_) | ResumeAction::Independent(_)) | None => None,
        };
        let mut reserved = None;
        if let Some((actor, id)) = selected {
            let spec = &self.state.units[actor.index()].spec;
            let kind = spec.actions.get(id).kind;
            let selection = self.state.selection(actor, id);
            permission = selection.input_permission;
            // 新的准备输入可切换面板。最终施放时，助战也须遵守交出行动者的准备权限。
            if selection.preparation.is_some() && permission != InputPermission::Open {
                preparation = InputPermission::Open;
            }
            if kind == ActionKind::Ultimate {
                reserved = Some(actor);
            }
        }
        self.buffers
            .legal
            .extend(self.state.player_ultimates(preparation).filter(|op| {
                let actor = self.state.runtime_actor_index(op.actor);
                let registrant = self.state.units[actor.index()].spec.rule_id;
                reserved != Some(actor) && permission.allows_registration(registrant)
            }));
        if self.buffers.legal.is_empty() {
            return Ok(false);
        }
        self.phase = self.new_decision(DecisionPoint::Insert)?;
        Ok(true)
    }

    fn resume_action(&mut self, resume: ResumeAction<'input>) -> Result<(), String> {
        self.phase = Phase::Boundary(InsertWindow::Open);
        match resume {
            ResumeAction::Turn(point, op, target) => self.execute_choice(point, Some(op), target),
            ResumeAction::Moment(paused) => self.state.resume_moment(paused),
            ResumeAction::Summon(i) => self.state.act_summon(i),
            ResumeAction::Independent(axis) => {
                let AxisKind::Independent(id) = self.state.axes[axis].kind else {
                    return Err("missing independent axis".into());
                };
                self.state.act_independent(id, axis)
            }
            ResumeAction::Request(request, action, mode, primary, watched) => {
                self.cast_request(request, action, mode, primary, watched)
            }
            ResumeAction::Controlled(point, actor, action) => {
                self.state.force_control_action(actor, action)?;
                self.finish_turn_action(point, actor);
                // 即使首段解除控制，余下的分段也属于同一次强制施放。
                while self.state.segment.is_some() {
                    self.budget.check(&self.state)?;
                    self.continue_segment(None, None)?;
                }
                Ok(())
            }
        }
    }

    fn submit_player(
        &mut self,
        point: DecisionPoint,
        choice: Option<BoundOperation>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        if let Some(op) = choice {
            if self.state.units[op.actor.index()]
                .spec
                .actions
                .get(op.action)
                .kind
                != ActionKind::Ultimate
            {
                return self.choose_turn_action(point, op, target, false);
            }
            self.enqueue_ultimate(op, target)?;
            if point == DecisionPoint::ExtraTurn
                || (point == DecisionPoint::NormalTurn
                    && self.state.selection_permission() != InputPermission::Open)
            {
                return self.decide_or_pause(point, self.selecting_unit, false);
            }
            if self.selected_action.is_none() {
                self.selecting_unit = None;
            }
            if self.registration_window()? {
                return Ok(());
            }
            if self.selected_action.is_none() {
                self.phase = Phase::AfterInsert(InsertWindow::Answered);
                return Ok(());
            }
        }
        if let Some(resume) = self.selected_action.take() {
            return self.resume_action(resume);
        }
        let forced = self.state.forced_insert();
        self.execute_choice(point, forced, None)
    }

    fn choose_turn_action(
        &mut self,
        point: DecisionPoint,
        op: BoundOperation,
        target: Option<UnitId>,
        automatic: bool,
    ) -> Result<(), String> {
        if point != DecisionPoint::Insert
            && !self
                .state
                .basic_enhancement(op.actor)
                .is_some_and(|r| r.contains(&op.action))
            && self.pause_before_action(ResumeAction::Turn(point, op, target), automatic)?
        {
            return Ok(());
        }
        self.execute_choice(point, Some(op), target)
    }

    fn enqueue_ultimate(
        &mut self,
        op: BoundOperation,
        primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        self.state.enqueue(Pending {
            summon: None,
            actor: op.actor,
            kind: RequestKind::Ultimate,
            action: Some(op.action),
            primary_target,
            target_policy: state::TargetPolicy::Normal,
        })?;
        Ok(())
    }

    fn into_result(mut self) -> Result<BattleResult, String> {
        match self.phase {
            Phase::Finished(_, Some(result)) => Ok(*result),
            Phase::Finished(summary, None) => self.state.finish(summary, self.buffers.into_units()),
            Phase::Failed(error) => Err(error),
            _ => Err("battle has not finished".into()),
        }
    }

    /// 自然回合选招时登记终结技会保留原选招进度。
    fn execute_choice(
        &mut self,
        point: DecisionPoint,
        choice: Option<BoundOperation>,
        primary_target: Option<UnitId>,
    ) -> Result<(), String> {
        if point == DecisionPoint::SegmentTarget {
            return self.continue_segment(choice, primary_target);
        }
        let interrupt = point == DecisionPoint::NormalTurn
            && choice.as_ref().is_some_and(|op| {
                self.state.units[op.actor.index()]
                    .spec
                    .actions
                    .get(op.action)
                    .kind
                    == ActionKind::Ultimate
            });
        if point == DecisionPoint::Insert || interrupt {
            if let Some(op) = choice {
                self.enqueue_ultimate(op, primary_target)?;
            } else if let Some(actor) = self.selecting_unit {
                // 普通回合只剩可选的终结技。放弃后本次选招结束，施放后仍可回来重查资源。
                self.state.turn = Some(NaturalTurn::Resolving(self.state.primary(actor)));
            }
            self.phase = Phase::AfterInsert(InsertWindow::Answered);
        } else if let Some(op) = choice {
            if let Some([next, _]) = self
                .state
                .basic_enhancement(op.actor)
                .filter(|r| r.contains(&op.action))
            {
                let enhance = op.action == next;
                let tier = if point == DecisionPoint::ExtraTurn {
                    &mut self.state.extra_tier
                } else {
                    &mut self.state.normal_tier
                };
                *tier = if enhance { *tier + 1 } else { 0 };
                self.phase = Phase::Selecting(point, op.actor);
                return Ok(());
            }
            let user = self
                .selecting_unit
                .ok_or("turn choice without a turn owner")?;
            if point == DecisionPoint::NormalTurn {
                let axis = self.state.primary(user);
                debug_assert!(
                    matches!(self.state.turn, Some(NaturalTurn::Selecting(i)) if i == axis)
                );
                self.state.turn = Some(NaturalTurn::Resolving(axis));
            }
            if let Some(rule) = self.state.assist_rule(op.actor, op.action) {
                let repeat = point == DecisionPoint::ExtraTurn && self.assist_turn;
                let cast =
                    self.state
                        .cast_assist(user, &op, rule, primary_target, point, repeat)?;
                if self.state.segment.is_some() {
                    self.pending_assist = Some(cast);
                } else {
                    self.state.finish_assist(cast)?;
                }
            } else {
                let mode = if point == DecisionPoint::ExtraTurn {
                    CastMode::ExtraTurn(None)
                } else {
                    CastMode::Normal
                };
                self.state
                    .act_turn(op.actor, op.action, mode, primary_target)?;
            }
            self.finish_turn_action(point, user);
        }
        Ok(())
    }

    fn new_decision(&mut self, point: DecisionPoint) -> Result<Phase, String> {
        let id = self.next_decision_id;
        self.next_decision_id = id.checked_add(1).ok_or("decision sequence exhausted")?;
        let point = self.state.prepare_options(point, &mut self.buffers.legal)?;
        Ok(Phase::Options(id, point))
    }

    fn continue_segment(
        &mut self,
        choice: Option<BoundOperation>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let segment = self.state.segment.ok_or("missing target segment")?;
        let actor = segment.actor;
        if self.state.choosing_sequence() {
            self.state.resume_sequence(choice.map(|op| op.action))?;
        } else {
            self.state.resume_segment(target)?;
        }
        if self.state.segment.is_some() {
            self.phase = Phase::Segment;
        } else if let Some(point) = segment.turn {
            let user = if let Some(cast) = self.pending_assist.take() {
                self.state.finish_assist(cast)?;
                cast.user
            } else {
                actor
            };
            self.finish_turn_action(point, user);
        } else {
            self.finish_or_defer_inserted_turn(actor);
        }
        Ok(())
    }

    fn finish_turn_action(&mut self, point: DecisionPoint, actor: UnitId) {
        if self.state.segment.is_some() {
            self.phase = Phase::Segment;
        } else if std::mem::take(&mut self.state.continue_turn) {
            let tier = if point == DecisionPoint::ExtraTurn {
                self.state.extra_tier
            } else {
                self.state.normal_tier
            };
            self.state
                .continuations
                .push((point, actor, tier, self.assist_turn));
            self.phase = Phase::Boundary(InsertWindow::Open);
        } else if point == DecisionPoint::ExtraTurn {
            self.close_extra_turn(actor);
        } else {
            self.phase = Phase::Boundary(InsertWindow::Open);
        }
    }

    /// 完成动作和跳过选招都在此登记收尾。等插入的终结技和结束监听结清后，
    /// 再弹出本层回合，恢复外层持有人和累计耗点。
    fn close_extra_turn(&mut self, actor: UnitId) {
        // 即使没有结束监听，也要保留最后一刻的终结技插入机会。
        debug_assert!(self.state.closing_extra_turn.is_none());
        self.state.closing_extra_turn = Some(actor);
        self.finish_or_defer_inserted_turn(actor);
    }

    /// 插入窗口放弃后继续处理队列，回合无招可用时直接收尾。
    fn skip_window(&mut self, point: DecisionPoint, actor: Option<UnitId>) {
        match actor {
            None => self.phase = Phase::AfterInsert(InsertWindow::Answered),
            Some(i) if point == DecisionPoint::ExtraTurn => self.close_extra_turn(i),
            Some(i) => {
                self.state.turn = Some(NaturalTurn::Resolving(self.state.primary(i)));
                self.phase = Phase::Boundary(InsertWindow::Open);
            }
        }
    }

    /// 自动选招只读取合法操作。外部调用者在同一位置取得完整观测。
    fn decide_or_pause(
        &mut self,
        point: DecisionPoint,
        actor: Option<UnitId>,
        automatic: bool,
    ) -> Result<(), String> {
        self.selecting_unit = actor;
        if point == DecisionPoint::NormalTurn {
            self.assist_turn = false;
        }
        if let Some(i) = actor {
            // 自然回合开始、插入后恢复和额外回合出队时都已检查行动权限。
            debug_assert!(self.state.can_act(i));
            if self.state.mutual_controlled(i) {
                if point == DecisionPoint::NormalTurn {
                    self.state.turn = Some(NaturalTurn::Resolving(self.state.primary(i)));
                }
                let Some(action) = self.state.select_control_action(i, point) else {
                    self.finish_turn_action(point, i);
                    return Ok(());
                };
                let resume = ResumeAction::Controlled(point, i, action);
                if !self.pause_before_action(resume.clone(), automatic)? {
                    return self.resume_action(resume);
                }
                return Ok(());
            }
            if self.state.units[i.index()]
                .modifiers
                .restricted(Permission::Skill)
                && self.state.turn_actions(i, point).next().is_none()
            {
                self.skip_window(point, actor);
                return Ok(());
            }
        }
        let automatic_turn = actor.is_some_and(|i| {
            self.state.is_automatic_actor(i)
                || self.state.units[i.index()].modifiers.automatic_turn()
        });
        let (point, actor) = if automatic || automatic_turn {
            if let Some(choice) = self.state.automatic_operation(point, actor, automatic)? {
                return self.choose_turn_action(point, choice, None, automatic);
            }
            if automatic || point != DecisionPoint::NormalTurn || !self.has_unanswered_insert(false)
            {
                // 全部回合招式被策略跳过时，先给就绪的终结技一次机会。
                if actor.is_some_and(|i| {
                    !self.state.transformed(i) && self.state.turn_actions(i, point).next().is_some()
                }) {
                    return Err("turn policy declined all legal actions".into());
                }
                self.skip_window(point, actor);
                return Ok(());
            }
            // 自动队员没有可用回合动作时，终结技仍按全队的控制权分配。
            // 保留 selecting_unit，插入回点后可以回来选招，放弃时结束当前回合。
            (DecisionPoint::Insert, None)
        } else {
            (point, actor)
        };
        match self.state.prepare_manual_operations(
            point,
            actor,
            &self.declined_inserts,
            &mut self.buffers,
        ) {
            ManualWindow::Forced(op) => return self.execute_choice(point, Some(op), None),
            ManualWindow::Pass => self.skip_window(point, actor),
            ManualWindow::Await => {
                self.phase = self.new_decision(point)?;
            }
        }
        Ok(())
    }

    /// 取消与动作上限可在全灭检查之前触发，现场统计已清波数。
    fn interrupt(&mut self, termination: Termination) {
        let cleared = self.state.wave + usize::from(!self.state.enemies_present());
        self.conclude(Outcome::Incomplete, termination, cleared);
    }

    /// 终局或执行失败时丢弃所有未完成的额外回合，保留中断时的战果，跳过结束监听。
    fn discard_extra_turns(&mut self) {
        self.state.closing_extra_turn = None;
        self.state.extra_turns.clear();
    }

    /// 保存本次结算的结果。终局可能打断尚未触发 TurnEnd 的自然回合。
    fn conclude(&mut self, outcome: Outcome, termination: Termination, cleared: usize) {
        self.discard_extra_turns();
        #[cfg(feature = "diagnostics")]
        if let Some(actor) = self
            .state
            .turn
            .map(NaturalTurn::axis)
            .filter(|&actor| self.state.axes[actor].summon().is_some())
        {
            trace!(
                self.state,
                "normal_turn_interrupted",
                TraceAxis(actor),
                None,
                None,
                None,
                None
            );
        }
        self.phase = Phase::Finished(self.state.summary(outcome, termination, cleared), None);
    }

    // 复活、转阶段和死亡回调结算后才统计击败。分母包含后备与未入场波次。
    fn challenge_reached(&self) -> bool {
        let input = self.state.input;
        let Some((owner, key)) = &input.mechanics.challenge_reduction else {
            return false;
        };
        let Some(reduction) = self.state.ally_value(*owner, key) else {
            return false;
        };
        if !(0. < reduction && reduction <= 100.) {
            return false;
        }
        let weights = &input.mechanics.challenge_weights;
        let weight = |id: UnitId| {
            if weights.is_empty() {
                1
            } else {
                u64::from(weights[&id])
            }
        };
        let total: u64 = input
            .waves
            .iter()
            .flatten()
            .map(|enemy| weight(enemy.id))
            .sum();
        let defeated: u64 = self
            .state
            .entrants()
            // 总权重按声明计算。首次入场沿用声明编号，重召实例不重复计分。
            .filter(|(id, unit)| !unit.ally && !unit.alive() && *id == unit.spec.rule_id)
            .map(|(id, _)| weight(id))
            .sum();
        total > 0 && 100. * defeated as f64 >= (100. - reduction) * total as f64
    }

    /// 队列中的后备敌人也参与本波判定。
    fn settle_elimination(&mut self) -> FieldStatus {
        let enemies = self.state.enemies_present();
        let (outcome, termination) = match (self.state.allies_present(), enemies) {
            (true, _)
                if (enemies || self.state.wave + 1 < self.state.input.waves.len())
                    && self.challenge_reached() =>
            {
                (Outcome::Victory, Termination::ChallengeProgressReached)
            }
            (true, true) => return FieldStatus::Active,
            (true, false) if self.state.wave + 1 < self.state.input.waves.len() => {
                return FieldStatus::WaveCleared;
            }
            (true, false) => (Outcome::Victory, Termination::EnemiesDefeated),
            (false, true) => (Outcome::Defeat, Termination::AlliesDefeated),
            (false, false) => (Outcome::Draw, Termination::BothDefeated),
        };
        self.conclude(
            outcome,
            termination,
            self.state.wave + usize::from(!enemies),
        );
        FieldStatus::Finished
    }

    /// 进入下一个完整动作前检查取消与动作上限。
    fn stop_before_action(&mut self, cancel: &mut impl FnMut() -> bool) -> bool {
        if cancel() {
            self.interrupt(Termination::Cancelled);
        } else if self.state.actions >= self.state.input.max_actions {
            self.interrupt(Termination::ActionLimit);
        } else {
            return false;
        }
        true
    }

    fn end_cycle(&mut self, cancel: &mut impl FnMut() -> bool) -> Result<(), String> {
        trace!(
            self.state,
            "cycle_end",
            TraceAxis(COUNTDOWN),
            None,
            None,
            Some((self.state.timeline.cycle + 1) as f64),
            None,
        );
        self.state.dispatch(BattleEvent::CycleEnd, None, None)?;
        self.state.settle_enemy_phases()?;
        if self.drain_death_rattles(cancel)? || self.settle_elimination() == FieldStatus::Finished {
            return Ok(());
        }
        if self.state.timeline.next_cycle()? {
            self.phase = Phase::Boundary(InsertWindow::Open);
            self.state.axes[COUNTDOWN].remaining = self.state.timeline.budget();
            self.state.dispatch(BattleEvent::CycleStart, None, None)?;
        } else {
            self.state.exhausted = true;
        }
        Ok(())
    }

    /// 同一窗口只补问尚未回答的操作。自动队员也在这里检查刚就绪的终结技。
    fn has_unanswered_insert(&self, automatic: bool) -> bool {
        self.state
            .has_insert_choice(automatic, &self.declined_inserts)
    }

    /// 只在倒计时归零时查找同刻行动。已开始的自然回合优先完成收尾。
    fn zero_time_due(&self) -> bool {
        self.state.can_start_action()
            && (self.state.closing_extra_turn.is_some()
                || self.state.turn.is_some()
                || self
                    .state
                    .form
                    .as_ref()
                    .is_some_and(|f| f.distance == 0. || f.selecting)
                || self.state.has_ready_request()
                || self.state.active_axes().any(|(_, u)| {
                    u.remaining == 0.0
                        && !(self.state.enemy_timeline_suspension.active()
                            && u.is_enemy(&self.state.units))
                }))
    }

    /// 亡语也能打空下一条血，开始选招前先结清这一批变动。
    fn settle_field(&mut self, cancel: &mut impl FnMut() -> bool) -> Result<FieldStatus, String> {
        self.state.settle_enemy_phases()?;
        while !self.state.death_rattles.is_empty() {
            if self.drain_death_rattles(cancel)? {
                return Ok(FieldStatus::Finished);
            }
            self.state.settle_enemy_phases()?;
        }
        self.state.refresh_control()?;
        Ok(self.settle_elimination())
    }

    /// 开始事件和补位都可能击倒单位。轮到普通或额外回合选招时，先把目标和费用结清。
    fn settle_turn_start(
        &mut self,
        actor: UnitId,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<bool, String> {
        let initial_actions = self.state.actions;
        loop {
            if self.settle_field(cancel)? != FieldStatus::Active
                || !self.state.units[actor.index()].alive()
            {
                return Ok(false);
            }
            // 开始监听触发的亡语用完额度时，先让已开始的回合收尾。
            if self.state.actions != initial_actions
                && (self.state.actions >= self.state.input.max_actions
                    || self.stop_before_action(cancel))
            {
                return Ok(false);
            }
            if self.state.refill_queue()? {
                continue;
            }
            if self.state.apply_ready_effects()? {
                self.budget.check(&self.state)?;
                continue;
            }
            if self.notify_follow_up_recovery()? || self.state.check_persistent_requests()? {
                self.budget.check(&self.state)?;
                continue;
            }
            // 开始监听也可能触发复活罚时。在首次施放前重查同刻优先级。
            return Ok(self.state.can_start_action());
        }
    }

    /// 处理一名解除限制的实体。返回 true 时重新结算战场，避免跳过新产生的请求。
    fn notify_follow_up_recovery(&mut self) -> Result<bool, String> {
        // 一次派发一名主体，允许监听改变战场后先收尾，再复查下一名。
        // 待执行追击仍在队列中，角色可以按动作去重。没有订阅时跳过扫描。
        let restored = BattleEvent::FollowUpReadyAfterControl;
        if self.state.listeners.observes(restored) {
            for index in 0..self.state.public_order.len() {
                let actor = self.state.public_order[index];
                let unit = &self.state.units[actor.index()];
                if !unit.modifiers.follow_up_recovered() {
                    continue;
                }
                let alive = unit.alive();
                if alive
                    && (!self.state.can_act(actor)
                        || self.state.mutual_controlled(actor)
                        || !self.state.has_selectable_enemy(actor))
                {
                    continue;
                }
                self.state.units[actor.index()]
                    .modifiers
                    .acknowledge_follow_up_recovery();
                if alive {
                    self.state.dispatch(restored, Some(actor), None)?;
                    return Ok(true);
                }
            }
        }
        Ok(false)
    }

    /// 施放成功后允许登记。续放沿用已经消耗的时刻额度。
    fn continue_moment(
        &mut self,
        paused: elation::PausedMoment,
        automatic: bool,
    ) -> Result<(), String> {
        if paused.registration_pending
            && self.state.can_start_action()
            && self.pause_before_action(ResumeAction::Moment(paused.clone()), automatic)?
        {
            return Ok(());
        }
        self.state.resume_moment(paused)
    }

    /// 行动后的公共边界。亡语、全灭检查、换波、回合收尾和插入按此顺序衔接。
    fn advance_boundary(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        // 纯登记仍在同一次时刻内，亡语和空槽补位留到下一次战场结算。
        if let Some(paused) = self
            .state
            .independents
            .paused_moment
            .take_if(|paused| !paused.field_update)
        {
            return self.continue_moment(paused, automatic);
        }
        let before = self.state.actions;
        let status = self.settle_field(cancel)?;
        if status == FieldStatus::Finished {
            return Ok(());
        }
        if let Phase::EndInsertedTurn(actor) = self.phase {
            self.end_inserted_turn(actor);
        }
        // 补位等内部结算保留已回答的插入窗口。亡语动作和换波会产生新窗口。
        let window = match self.phase {
            Phase::Boundary(window)
                if self.state.actions == before && status == FieldStatus::Active =>
            {
                window
            }
            _ => InsertWindow::Open,
        };
        if window == InsertWindow::Open {
            self.declined_inserts.clear();
        }
        self.phase = Phase::Boundary(window);
        let input = self.state.input;
        if status == FieldStatus::WaveCleared {
            self.state.retire_enemies();
            self.state.clear_wave_requests();
            self.state.wave += 1;
            let wave = input.regular_wave(self.state.wave);
            for (slot, u) in wave.iter().enumerate() {
                self.state.spawn_enemy(u, slot)?;
            }
            self.state.notify_enemy_entries(wave)?;
            return self.state.dispatch(BattleEvent::WaveStart, None, None);
        }
        // 补位属于刚刚完成的结算。即便没有下一次行动，也先处理入场监听和连锁击杀。
        if self.state.refill_queue()? {
            return Ok(());
        }
        // 转阶段、换波和补位已经完成。续放属于已开始的行动，即使只剩最后一次额度也要结清。
        if let Some(paused) = self.state.independents.paused_moment.take() {
            return self.continue_moment(paused, automatic);
        }
        if self.state.apply_ready_effects()?
            || self.notify_follow_up_recovery()?
            || self.state.check_persistent_requests()?
        {
            return Ok(());
        }
        if self.state.exhausted {
            self.conclude(
                Outcome::Defeat,
                Termination::AvBudgetExhausted,
                self.state.wave,
            );
            return Ok(());
        }
        let expired = self.state.cycle_av() == 0.;
        let closing = self.state.closing_extra_turn.is_some();
        let can_start = self.state.can_start_action();
        if closing
            && (!can_start
                || (expired
                    && !self.state.has_ready_request()
                    && !self.has_unanswered_insert(automatic)))
        {
            self.phase = Phase::AfterInsert(window);
            return Ok(());
        }

        // 变身最后一个回合在开始阶段耗尽本轮额度时，结束监听照常执行。
        // 最后一击单独计数，有下一轮可用时才补上。
        if let Some(form) =
            self.state.form.as_ref().filter(|f| {
                can_start && !closing && (f.lethal || (f.remaining == 0 && !f.selecting))
            })
        {
            let closing = form.selecting.then_some(form.entity);
            if self.stop_before_action(cancel) {
                return Ok(());
            }
            self.phase = Phase::Boundary(InsertWindow::Open);
            self.state.finish_form()?;
            if let Some(actor) = closing {
                self.close_extra_turn(actor);
            }
            return Ok(());
        }
        if can_start {
            if self.state.independents.paused_finale.is_some()
                || !self.state.independents.requested_elation.is_empty()
            {
                if self.stop_before_action(cancel) {
                    return Ok(());
                }
                self.phase = Phase::Boundary(InsertWindow::Open);
                return self.state.act_requested_elation();
            }
            if !self.state.independents.extra_moments.is_empty() {
                if self.stop_before_action(cancel) {
                    return Ok(());
                }
                self.phase = Phase::Boundary(InsertWindow::Open);
                return self.state.act_extra_moment();
            }
            if let Some((actor, index)) = self.state.pending_performance()? {
                if self.stop_before_action(cancel) {
                    return Ok(());
                }
                self.phase = Phase::Boundary(InsertWindow::Open);
                return self.state.act(actor, index, CastMode::Moment, None);
            }
        }
        // 换波和补位已结清。续射在目标出现时入队，执行时再检查动作额度。
        self.state.resume_unit_actions()?;
        // 续选要启动另一个动作。没有执行额度时，从内到外完成已打开的额外回合。
        if !can_start {
            if self.state.cycle_allows_insert() {
                if let Some(request) = self.state.pop_finishing_effect() {
                    if cancel() {
                        self.interrupt(Termination::Cancelled);
                        return Ok(());
                    }
                    return self.execute_request(request, automatic, cancel);
                }
            }
            if let Some((point, actor, ..)) = self.state.continuations.pop() {
                if point == DecisionPoint::ExtraTurn {
                    self.close_extra_turn(actor);
                }
                return Ok(());
            }
            if let Some(form) = self.state.form.as_mut().filter(|f| f.selecting) {
                form.selecting = false;
                let actor = form.entity;
                self.close_extra_turn(actor);
                return Ok(());
            }
            if expired {
                if let Some(turn) = self.state.turn {
                    return self.end_normal_turn(turn.axis());
                }
                return self.end_cycle(cancel);
            }
            self.stop_before_action(cancel);
            return Ok(());
        }

        if self.protected_continuation() || self.state.uninterrupted_turn().is_some() {
            if self.stop_before_action(cancel) {
                return Ok(());
            }
            self.phase = Phase::AfterInsert(window);
            return Ok(());
        }
        // 额外回合打断普通选招时，先开放它自己的终结技窗口，再恢复被打断的选招。
        let interrupted = closing && matches!(self.state.turn, Some(NaturalTurn::Selecting(_)));
        if interrupted || !self.state.continuations.is_empty() {
            if self.stop_before_action(cancel) {
                return Ok(());
            }
            if self.has_unanswered_insert(automatic) {
                return self.decide_or_pause(DecisionPoint::Insert, None, automatic);
            }
            self.phase = Phase::AfterInsert(window);
            return Ok(());
        }
        // 插入动作可能改变存活单位、资源和队列。恢复选招时保留已完成的开始阶段。
        if let Some(NaturalTurn::Selecting(axis)) = self.state.turn {
            if self.state.can_act(self.state.axes[axis].unit()) {
                if self.stop_before_action(cancel) {
                    return Ok(());
                }
                self.phase = Phase::AfterInsert(window);
                return Ok(());
            }
            self.state.turn = Some(NaturalTurn::Resolving(axis));
        }

        if expired {
            if let Some(NaturalTurn::Resolving(axis)) = self.state.turn {
                let insert_first = closing
                    || self.state.has_ready_request()
                    || self.has_unanswered_insert(automatic);
                if !insert_first {
                    return self.end_normal_turn(axis);
                }
            }
        }
        if expired && !self.zero_time_due() && !self.has_unanswered_insert(automatic) {
            return self.end_cycle(cancel);
        }
        if self.stop_before_action(cancel) {
            return Ok(());
        }
        if window == InsertWindow::Answered && !self.has_unanswered_insert(automatic) {
            self.phase = Phase::AfterInsert(window);
            return Ok(());
        }
        self.decide_or_pause(DecisionPoint::Insert, None, automatic)
    }

    /// 结束监听可能使当前选招失效。先复查战场，再处理请求、恢复选招或推进时间。
    fn advance_after_insert(
        &mut self,
        window: InsertWindow,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        self.phase = Phase::Boundary(InsertWindow::Open);
        // 能继续行动时，已插入的终结技可以补回回合资源。
        let can_insert = self.state.can_start_action();
        let ending = if can_insert {
            self.state.take_ending_extra_turn()
        } else {
            self.state.closing_extra_turn.take()
        };
        if let Some(actor) = ending {
            self.state
                .dispatch(BattleEvent::ExtraTurnEnd, Some(actor), None)?;
            let turn = self.state.extra_turns.pop().ok_or("missing extra turn")?;
            debug_assert_eq!(turn.owner, actor);
            if let Some(credit) = turn.elation {
                self.state.finish_elation_turn(turn.owner, credit);
            }
            // 监听可能致死、触发亡语、扣除行动值或改变行动权限。
            self.phase = Phase::Boundary(window);
            return Ok(());
        }
        // 优先额外回合可以打断选招，收尾后再恢复原回合的准备记录。
        let protected = can_insert && self.protected_continuation();
        if can_insert && (!protected || self.state.uninterrupted_turn().is_some()) {
            if let Some(request) = self.state.pop_ready_request() {
                // 作废和纯效果沿用已回答的窗口。执行请求真正取得行动权时再开新窗口。
                self.phase = Phase::Boundary(window);
                self.execute_request(request, automatic, cancel)?;
                return Ok(());
            }
        }
        if let Some((point, actor, tier, assist)) = self.state.continuations.last().copied() {
            self.assist_turn = assist;
            if !self.state.can_act(actor) {
                self.state.continuations.pop();
                if point == DecisionPoint::ExtraTurn {
                    self.close_extra_turn(actor);
                }
                return Ok(());
            }
            if point == DecisionPoint::NormalTurn {
                self.state.turn = Some(NaturalTurn::Selecting(self.state.primary(actor)));
                self.state.normal_tier = tier;
            } else {
                self.state.extra_tier = tier;
            }
            if protected && !self.state.mutual_controlled(actor) {
                // 自动登记同样只占队列位置。原回合仍有可选操作时，先完成选招和施放。
                if let Some(op) = self.state.forced_insert() {
                    self.enqueue_ultimate(op, None)?;
                }
                if self.state.turn_actions(actor, point).next().is_none() {
                    // 保留本层续选和面板，插入结算后再按实际资源判断能否继续。
                    if let Some(request) = self.state.pop_ready_request() {
                        self.phase = Phase::Boundary(window);
                        return self.execute_request(request, automatic, cancel);
                    }
                    if self.has_unanswered_insert(automatic) {
                        return self.decide_or_pause(DecisionPoint::Insert, None, automatic);
                    }
                    self.state.continuations.pop();
                    self.skip_window(point, Some(actor));
                    // 放弃最后一个插入选项后，收尾时沿用已回答的窗口。
                    self.phase = Phase::Boundary(window);
                    return Ok(());
                }
            }
            self.state.continuations.pop();
            self.decide_or_pause(point, Some(actor), automatic)?;
        } else if let Some(turn) = self.state.turn {
            match turn {
                NaturalTurn::Selecting(axis) => self.decide_or_pause(
                    DecisionPoint::NormalTurn,
                    Some(self.state.axes[axis].unit()),
                    automatic,
                )?,
                NaturalTurn::Resolving(axis) => {
                    if self.state.cycle_av() == 0. {
                        // 放弃最后一次插入后，回合结束本身不重复询问。
                        self.phase = Phase::Boundary(window);
                    }
                    self.end_normal_turn(axis)?;
                }
            }
        } else if self.state.form.as_ref().is_some_and(|f| f.selecting) {
            self.resume_form_turn(automatic)?;
        } else if self.state.form.as_ref().is_some_and(|f| f.distance == 0.) {
            self.start_form_turn(automatic)?;
        } else if self.state.cycle_av() == 0. && !self.zero_time_due() {
            // 放弃由结束监听新解锁的终结技后，直接结束本轮，避免零时间推进再次询问。
            self.end_cycle(cancel)?;
        } else {
            match self.state.advance_to_next_axis()? {
                axis::Next::Act(axis) => self.start_axis(axis, automatic, cancel)?,
                axis::Next::Boundary => {}
                axis::Next::Continue => self.phase = Phase::Boundary(InsertWindow::Answered),
            }
        }
        Ok(())
    }

    /// 会话在外部决策或终局处暂停。已提交插入后，先处理就绪请求，再恢复或开启自然回合。
    fn advance_inner(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
        automatic: bool,
    ) -> Result<(), String> {
        // 提交可直接产生下一次登记窗口。分步和连续推进都在进入循环前检查这次恢复。
        self.check_resume(cancel);
        loop {
            match self.phase {
                Phase::Boundary(_) | Phase::EndInsertedTurn(_) => {
                    self.budget.check(&self.state)?;
                    self.advance_boundary(cancel, automatic)?;
                }
                Phase::Selecting(point, actor) => {
                    // 强化、取消都停留在选招阶段。连续策略与分步会话共用同一处取消检查。
                    if self.stop_before_action(cancel) {
                        return Ok(());
                    }
                    self.budget.check(&self.state)?;
                    self.decide_or_pause(point, Some(actor), automatic)?;
                }
                Phase::Segment => {
                    // 分段共用已经计数的外层动作。约束零进展循环，避免再次扣除动作额度。
                    self.budget.check(&self.state)?;
                    let segment = self.state.segment.ok_or("missing target segment")?;
                    // 每段的控制权跟随最初选招的队员。助战的施放者仍负责伤害和支付。
                    let user = self.pending_assist.map_or(segment.actor, |cast| cast.user);
                    if automatic
                        || (!self.state.choosing_party_member()
                            && (self.state.is_automatic_actor(user)
                                || !self.state.units[user.index()].ally))
                    {
                        self.continue_segment(None, None)?;
                    } else {
                        self.phase = self.new_decision(DecisionPoint::SegmentTarget)?;
                    }
                }
                Phase::AfterInsert(window) => {
                    self.advance_after_insert(window, cancel, automatic)?
                }
                Phase::Options(..)
                | Phase::Awaiting(_)
                | Phase::Finished(..)
                | Phase::Failed(_) => return Ok(()),
            }
        }
    }
}
