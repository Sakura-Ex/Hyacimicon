//! 可暂停的战斗推进：引擎产生决策，调用方选招，再单独提交执行。
mod field;
mod natural;
#[cfg(all(test, feature = "diagnostics"))]
mod pending_links;
mod requests;

use super::*;
use field::TurnStart;
use observation::DecisionBuffers;
use operations::{ControlledAction, Delivery, ManualWindow, NoPrimary, PlannedAction, TurnChoice};
use result::BattleSummary;
use std::sync::Arc;
use timeline::{NaturalTurn, TurnSelection};

/// 推进到的外部可见边界。借用结束后可以向同一会话提交选择。
#[derive(Debug)]
pub enum BattleStep<'session> {
    /// 等待调用方回答的决策引用。
    Decision(&'session Decision),
    /// 已经完成的战斗结果。
    Finished(&'session BattleResult),
}

/// 收尾可能解锁新操作。只有新窗口可以清空本次已经放弃的操作。
#[derive(Clone, Copy, PartialEq, Eq)]
enum InsertWindow {
    Open,
    /// 自然回合结束的观测点。双方手动会话可以看到空列表，仍沿用原窗口的回答。
    Observe,
    Answered,
}

/// 本场推进阶段。决策、完成结果与失败互斥。
#[derive(Clone)]
enum Phase {
    /// 公共调度边界。
    Boundary(InsertWindow),
    /// 插入选择提交后恢复排队请求或普通行动。
    AfterInsert(InsertWindow),
    /// 只允许当前执行者继续本次施放。
    Segment,
    /// 仅改变选档，同一回合继续选择，不重入调度边界。
    Selecting(TurnSelection),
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

/// 仅由本次决策的合法列表产生，不能把外部下标直接作为动作槽。
pub(super) struct CheckedOperation<'a>(&'a Operation);

impl<'a> CheckedOperation<'a> {
    pub(super) fn operation(self) -> &'a Operation {
        self.0
    }
}

struct CheckedOptions<'a> {
    point: DecisionPoint,
    legal: &'a [Operation],
    choice: Option<CheckedOperation<'a>>,
}

impl Phase {
    fn checked_options<'a>(
        &'a self,
        id: u64,
        buffers: &'a DecisionBuffers,
        choice: Option<&Operation>,
    ) -> Result<CheckedOptions<'a>, String> {
        let (current, point, legal) = self
            .options(buffers)
            .ok_or("battle is not awaiting a decision")?;
        if id != current {
            return Err("stale decision id".into());
        }
        let choice = choice
            .map(|submitted| {
                legal
                    .iter()
                    .find(|op| *op == submitted)
                    .map(CheckedOperation)
                    .ok_or("policy returned an illegal operation")
            })
            .transpose()?;
        Ok(CheckedOptions {
            point,
            legal,
            choice,
        })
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

impl<'input> PreparedMode<'input> {
    // 单场直接移交初始布阵，批次和多会话调用才复制。
    fn start(self, seed: u64, setup: SessionSetup) -> Result<BattleSession<'input>, String> {
        let inner = match self {
            Self::Standard(initial) => Mode::Standard(SessionCore::create(initial, seed, setup)?),
            Self::CurrencyWars(initial) => {
                Mode::CurrencyWars(SessionCore::create(initial, seed, setup)?)
            }
        };
        Ok(BattleSession { inner })
    }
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
        self.inner.clone().start(seed, SessionSetup::Manual)
    }

    /// 复用已校验的布阵，启动敌方自动选招的玩家会话。
    /// 登记时机与提交方式见 [BattleSession::new_player]。开战失败后可以复用当前布阵重试。
    pub fn start_player(&self, seed: u64) -> Result<BattleSession<'input>, String> {
        self.inner.clone().start(seed, SessionSetup::Player)
    }

    /// 启动双方手动选招的会话，按决策分段记录事件。
    #[cfg(feature = "diagnostics")]
    pub fn start_with_interval_events(&self, seed: u64) -> Result<BattleSession<'input>, String> {
        self.inner.clone().start(seed, SessionSetup::Interval)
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
        PreparedBattle::new(input)?
            .inner
            .start(seed, SessionSetup::Manual)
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
    /// 没有可登记操作时跳过纯登记窗口。登记权限见 [`Mechanics::action_input_permissions`]。
    /// 启用 `diagnostics` 后可用 `interval_events` 读取本段事件。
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
        PreparedBattle::new(input)?
            .inner
            .start(seed, SessionSetup::Player)
    }
}

#[cfg(feature = "diagnostics")]
impl<'input> BattleSession<'input> {
    /// 创建双方手动选招、按决策分段记录事件的会话。读取方式见 [Self::interval_events]。
    pub fn with_interval_events(input: &'input Scenario, seed: u64) -> Result<Self, String> {
        PreparedBattle::new(input)?
            .inner
            .start(seed, SessionSetup::Interval)
    }

    /// 读取开局或上次成功提交以来的事件。仅分段会话在等待决策或终局时可读。
    /// 每段从零编号，重复读取保留事件，超过诊断容量返回错误。
    /// 最后一段仍由会话保存，请在 [`Self::into_result`] 前读取。分段会话的 [`BattleResult::events`] 为空。
    /// 每次攻击中，同一目标首次实际命中时保留一条 `hit_target`。它排在本击的受击前响应之后、
    /// 幸运判定和分摊伤害之前。撤销的命中不占位置，付款回调中的有效命中保留自己的位置。
    /// [整场回放](Self::with_trace)和严格回放脚本沿用原有事件序列，不含这个分段标记。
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
    pub fn interval_events(&self) -> Result<&[crate::diagnostics::Event], String> {
        dispatch!(&self.inner, interval_events())
    }

    /// 创建开发会话；trace 指定是否收集回放，规则执行与正式入口共用。
    pub fn with_trace(input: &'input Scenario, seed: u64, trace: bool) -> Result<Self, String> {
        if trace {
            Self::with_recorded_random(input, seed, None)
        } else {
            Self::new(input, seed)
        }
    }

    pub(crate) fn with_recorded_random(
        input: &'input Scenario,
        seed: u64,
        draws: Option<Vec<RecordedDraw>>,
    ) -> Result<Self, String> {
        PreparedBattle::new(input)?
            .inner
            .start(seed, SessionSetup::Trace(draws))
    }

    pub(crate) fn set_random_step(&mut self, step: usize) {
        dispatch!(&mut self.inner, set_random_step(step))
    }

    pub(crate) fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        dispatch!(&self.inner, check_random_interval(terminal))
    }

    /// 读取当前波次编号，首波为 1。
    pub(crate) fn replay_wave(&self) -> usize {
        dispatch!(&self.inner, replay_wave())
    }

    /// Read the finished snapshot without advancing or copying the event trace.
    pub(crate) fn replay_result(&self) -> Option<&BattleResult> {
        dispatch!(&self.inner, replay_result())
    }

    /// 读取已记录的诊断事件。终局时事件已经移入结果。
    pub(crate) fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        dispatch!(&self.inner, replay_trace())
    }
}

impl BattleSession<'_> {
    /// 推进到决策或结果。等待中的决策重复读取时保持状态不变。
    ///
    /// 回合开场和动作收尾后先结算转阶段与亡语。需要继续行动时，按当前场上状态处理补位、
    /// 插入和选招。分段选人保留当前施放的费用与攻击记录，提交后从该段继续。
    pub fn advance(&mut self) -> Result<BattleStep<'_>, String> {
        self.advance_cancellable(&mut || false)
    }

    /// 在调度边界检查取消，包括等待决策和提交插入后恢复推进时。
    ///
    /// 已有终局时返回原战果。取消时返回 [`Outcome::Incomplete`] 和 [`Termination::Cancelled`]，
    /// 保留已结算的费用和效果。运行错误结束会话并保留错误原因。
    pub fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        dispatch!(&mut self.inner, advance_cancellable(cancel))
    }

    /// 从当前位置连续选招，完成后返回完整战果。用法见 [`BattleSession`] 示例。
    ///
    /// 回调按 [`DecisionPoint`] 和公开操作顺序选择一项。插入窗口允许返回
    /// `None` 放弃本次插入。每次提交沿用 [`Self::submit`] 的校验和默认选人。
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
    /// 单体和扩散默认按动作规则选择主目标，点名时用 [Self::submit_targeted]。群体直接按范围执行。
    /// 玩家会话会在动作执行前检查是否开放登记窗口。
    /// 终结技在实际开始时支付费用。`None` 仅用于结束本次插入选择。
    /// 逐段选敌的终结技在启动后才选择目标，每段可用 [`Self::submit_targeted`] 指定敌人。
    /// [分段窗口](DecisionPoint::SegmentTarget)要求选招时，提交当前子动作。执行错误会终止会话。
    pub fn submit(&mut self, decision_id: u64, choice: Option<Operation>) -> Result<(), String> {
        dispatch!(&mut self.inner, submit_choice(decision_id, choice, None))
    }

    /// 从当前决策中的合法操作读取执行者实例号、动作名和技能类别。
    ///
    /// 记录[回放脚本](crate::diagnostics::replay::ReplayScript)时，把返回值依次写入
    /// `actor`、`action` 和 `action_kind`。同名普攻与战技可用类别区分。
    /// 传入过期决策或菜单外的操作时返回错误，等待中的决策保持不变。
    ///
    /// ```
    /// use battle_core::{diagnostics::ScenarioFile, engine::{BattleSession, BattleStep}, model::*};
    /// # let file = ScenarioFile::from_slice(include_bytes!(concat!(
    /// #     env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"
    /// # )))?;
    /// let mut session = BattleSession::new_player(&file.battle, 42)?;
    /// let BattleStep::Decision(d) = session.advance()? else { panic!("应出现选招窗口") };
    /// let (id, op) = (d.id, d.legal[0].clone());
    /// let (actor, action, kind) = session.legal_operation_identity(id, &op)?;
    /// assert_eq!((actor, action, kind), (UnitId(0), "basic", ActionKind::Basic));
    /// session.submit(id, Some(op))?;
    /// # Ok::<(), String>(())
    /// ```
    #[cfg(feature = "diagnostics")]
    pub fn legal_operation_identity(
        &self,
        decision_id: u64,
        op: &Operation,
    ) -> Result<(UnitId, &str, ActionKind), String> {
        dispatch!(&self.inner, legal_operation_identity(decision_id, op))
    }

    /// 读取当前决策中的执行者实例号和动作名。需要区分同名技能时用 [Self::legal_operation_identity]。
    /// 过期或非法输入保留原决策，调用者可重新查询。转化或换表后请使用新决策。
    /// 转化或换表后请使用新决策查询。
    #[cfg(feature = "diagnostics")]
    pub fn legal_operation_names(
        &self,
        decision_id: u64,
        op: &Operation,
    ) -> Result<(UnitId, &str), String> {
        self.legal_operation_identity(decision_id, op)
            .map(|(actor, name, _)| (actor, name))
    }

    /// 按在场顺序返回当前操作可指定的主目标实例号。
    ///
    /// 传入当前决策编号和其中一项合法操作。单体返回候选对象，扩散返回可选中心，
    /// 邻位在执行效果时确定。[分段窗口](DecisionPoint::SegmentTarget)要求选择子动作时返回空列表。
    ///
    /// # 错误
    ///
    /// 决策过期、操作非法、动作不接受主目标或终结技须在启动后选敌时返回错误。
    /// 查询保留当前决策和随机流。无需点名的操作直接用 [`Self::submit`] 提交。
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

    /// 为当前决策中的一项合法操作列出可点选的主目标，适合逐项生成操作菜单。
    ///
    /// 与 [`Self::legal_primary_targets`] 使用相同的候选和顺序。动作不接受主目标或
    /// 启动后才选敌时返回空列表。决策过期或操作非法仍返回错误，当前决策保持不变。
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

    /// 提交当前决策的一项合法操作，并用 [`UnitId`] 指定主目标。
    ///
    /// 从 [`Self::legal_primary_targets`] 中选一个实例。插入终结技保留所选实例，
    /// 到达队首时复查。希望按动作规则自动选人时使用 [`Self::submit`]。
    ///
    /// # 示例
    ///
    /// 三名队友同排，0 号先手，场景限一次行动。将扩散中心放在最右的 2 号，
    /// 中心获得 5 点能量，唯一的邻位获得 4 点。敌方 3 号无法作为友方中心。
    ///
    /// ```
    /// use battle_core::{
    ///     engine::{BattleSession, BattleStep},
    ///     expression::{Expression, TargetContextField},
    ///     model::*,
    /// };
    /// # let unit = |id, speed| Unit {
    /// #     id: UnitId(id), initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
    /// #     stats: Stats {
    /// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
    /// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
    /// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
    /// #         damage_reduction: 0., independent_multiplier: 1., toughness_broken: true,
    /// #         healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
    /// #     },
    /// #     actions: vec![Action {
    /// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
    /// #         energy_cost: 0., energy_gain: 0., effects: vec![],
    /// #     }],
    /// # };
    /// # let mut scene = Scenario {
    /// #     mechanics: Mechanics::default(), max_av: 500., max_actions: 1,
    /// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
    /// #     allies: vec![unit(0, 100.), unit(1, 50.), unit(2, 50.)],
    /// #     waves: vec![vec![unit(3, 50.)]],
    /// # };
    /// let restore = Effect::DynamicEnergy {
    ///     target: Target::ContextTarget,
    ///     amount: Expression::Add {
    ///         left: Expression::Constant { value: 4. }.into(),
    ///         right: Expression::TargetContext { field: TargetContextField::IsPrimary }.into(),
    ///     },
    /// };
    /// scene.allies[0].actions[0].effects = vec![
    ///     TargetPattern::Blast.with_effects(TargetSide::Friendly, vec![restore]),
    /// ];
    ///
    /// let mut session = BattleSession::new_player(&scene, 42)?;
    /// let BattleStep::Decision(d) = session.advance()? else { panic!("应由 0 号选招") };
    /// let (id, op) = (d.id, d.legal[0].clone());
    /// assert!(session.submit_targeted(id, op.clone(), UnitId(3)).is_err());
    /// let centers = session.legal_primary_targets(id, &op)?;
    /// assert_eq!(centers, [UnitId(0), UnitId(1), UnitId(2)]);
    /// session.submit_targeted(id, op, centers[2])?;
    ///
    /// let BattleStep::Finished(result) = session.advance()? else { panic!("应已结算") };
    /// let energy = |id| result.units.iter().find(|u| u.id == UnitId(id)).unwrap().energy;
    /// assert_eq!([energy(0), energy(1), energy(2)], [0., 4., 5.]);
    /// # Ok::<(), String>(())
    /// ```
    ///
    /// # 错误
    ///
    /// 决策、操作或主目标校验失败时，可在同一决策中重新选择。
    /// 通过校验后若结算出错，会话终止，修正场景后重新建场。
    pub fn submit_targeted(
        &mut self,
        decision_id: u64,
        choice: Operation,
        target: UnitId,
    ) -> Result<(), String> {
        dispatch!(
            &mut self.inner,
            submit_choice(decision_id, Some(choice), Some(target))
        )
    }

    /// 取出完成结果。尚在运行或等待决策时返回错误；失败返回原始原因。
    pub fn into_result(self) -> Result<BattleResult, String> {
        dispatch!(self.inner, into_result(None))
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

/// 开局时确定控制权和记录方式。玩家会话在启用诊断时按决策分段。
enum SessionSetup {
    Manual,
    Player,
    #[cfg(feature = "diagnostics")]
    Interval,
    #[cfg(feature = "diagnostics")]
    Trace(Option<Vec<RecordedDraw>>),
}

#[derive(Clone)]
enum ResumeAction<'a> {
    Planned(PlannedAction<'a>),
    Summon(timeline::SummonCast),
    Independent(timeline::IndependentTurn),
    Moment(elation::PausedMoment),

    Controlled(TurnSelection, ControlledAction<'a>),
}

#[derive(Clone)]
struct SessionCore<'input, F> {
    budget: BoundaryBudget,
    /// 所属对象的当前运行状态。
    state: State<'input, F>,
    /// 下一个会话内递增决策编号。
    next_decision_id: u64,
    /// 助战操作以施放者为索引，回合收尾仍归选择操作的队员。
    selecting: Option<TurnSelection>,
    pending_assist: Option<assist::AssistCast<'input>>,
    selected_action: Option<ResumeAction<'input>>,
    /// 本次插入窗口已放弃的具体操作。收尾监听仍可解锁其他终结技。
    declined_inserts: Vec<(UnitId, &'input Action)>,
    /// 当前互斥推进阶段。
    phase: Phase,
    buffers: DecisionBuffers,
}

#[cfg(feature = "diagnostics")]
impl<F: DamageFormula> SessionCore<'_, F> {
    fn set_random_step(&mut self, step: usize) {
        if let Some(recorded) = &mut self.state.recorded_random {
            recorded.set_step(step);
        }
    }

    fn check_random_interval(&self, terminal: bool) -> Result<(), String> {
        self.state
            .recorded_random
            .as_ref()
            .map_or(Ok(()), |recorded| recorded.check_remaining(terminal))
    }

    fn replay_wave(&self) -> usize {
        self.state.wave + 1
    }

    fn replay_result(&self) -> Option<&BattleResult> {
        match &self.phase {
            Phase::Finished(_, Some(result)) => Some(result),
            _ => None,
        }
    }

    fn replay_trace(&self) -> Result<&[crate::diagnostics::Event], String> {
        let (events, truncated) = match self.replay_result() {
            Some(result) => (&result.events, result.trace_truncated),
            None => (&self.state.events, self.state.trace_truncated),
        };
        if truncated {
            return Err("battle trace was truncated".into());
        }
        Ok(events)
    }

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

    fn legal_operation_identity(
        &self,
        id: u64,
        op: &Operation,
    ) -> Result<(UnitId, &str, ActionKind), String> {
        // 连续登记可直接生成下一组操作，调用方通过 advance 取得决策后才可查询名称。
        if matches!(self.phase, Phase::Options(..)) {
            return Err("battle is not awaiting a decision".into());
        }
        let checked = self.phase.checked_options(id, &self.buffers, Some(op))?;
        let op = checked.choice.ok_or("missing operation")?;
        let (actor, action) = self.state.insert_definition(op.operation());
        Ok((self.state.public_ids.unit(actor), &action.id, action.kind))
    }

    fn record_axis(&mut self, kind: &str, axis: usize, amount: Option<f64>) {
        trace!(self.state, kind, TraceAxis(axis), None, None, amount);
    }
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
        if !matches!(self.phase, Phase::Awaiting(_)) {
            return Err("cannot fork: battle is not awaiting a decision".into());
        }
        // 生成待提交决策时已移走 buffers，分支只克隆运行状态并共享决策。
        Ok(self.clone())
    }

    /// 初始化本场状态和开战事件，诊断选项在正式构建中被排除。
    fn create(
        initial: state::Opening<'input, F>,
        seed: u64,
        setup: SessionSetup,
    ) -> Result<Self, String> {
        let mut state = State::new(
            initial,
            seed,
            #[cfg(feature = "diagnostics")]
            !matches!(setup, SessionSetup::Manual),
        );
        state.player_control = matches!(setup, SessionSetup::Player);
        let input = state.input;
        #[cfg(feature = "diagnostics")]
        {
            state.interval_trace = matches!(setup, SessionSetup::Player | SessionSetup::Interval);
            if let SessionSetup::Trace(Some(draws)) = setup {
                state.recorded_random = Some(super::recorded_rng::RecordedRandom::new(
                    draws,
                    state.public_ids.clone(),
                )?);
            }
        }
        let regular = input.regular_wave(0);
        let capacity = input.mechanics.queue_capacity.unwrap_or(regular.len());
        let first_wave = &regular[..regular.len().min(capacity)];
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
        for event in [BattleEvent::BattleStart, BattleEvent::CycleStart] {
            state.dispatch(event, None, None)?;
            state.settle_enemy_phases()?;
        }
        state.notify_enemy_entries(first_wave)?;
        state.dispatch(BattleEvent::WaveStart, None, None)?;
        state.settle_enemy_phases()?;
        state.queue_opening_battle_event()?;
        Ok(Self {
            state,
            budget: BoundaryBudget::default(),
            next_decision_id: 0,
            selecting: None,
            pending_assist: None,
            selected_action: None,
            declined_inserts: Vec::new(),
            phase: Phase::Boundary(InsertWindow::Open),
            buffers: DecisionBuffers::default(),
        })
    }

    fn check_resume(&mut self, cancel: &mut impl FnMut() -> bool) {
        // 已放弃插入且仅剩到期回合收尾时，先完成TurnEnd/CycleEnd。
        // 其他恢复点仍在推进时间或执行新Action前观察暂停期间的取消。
        let finishing_turn = matches!(self.phase, Phase::AfterInsert(_))
            && self.state.cycle_av() == 0.0
            && (self
                .state
                .turns
                .natural_turn()
                .is_some_and(NaturalTurn::resolving)
                || self.state.turns.closing())
            && !self.state.turns.has_continuation()
            && !self.state.request_window().ready();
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
        self.into_result(None)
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
        self.into_result(previous)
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
            self.submit_choice(id, choice, None)?;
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
        self.into_result(None)
    }

    fn advance_cancellable(
        &mut self,
        cancel: &mut impl FnMut() -> bool,
    ) -> Result<BattleStep<'_>, String> {
        self.advance_inner(cancel, false)
            .and_then(|_| {
                if let Phase::Options(id, point) = self.phase {
                    let decision =
                        self.state
                            .decision(point, id, std::mem::take(&mut self.buffers))?;
                    self.phase = Phase::Awaiting(decision);
                }
                Ok(())
            })
            .inspect_err(|error| self.fail(error))?;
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
            _ => unreachable!("advance_inner returns only at a decision or result"),
        }
    }

    /// 共用动作槽上的友方选人规则属于助战，切换普攻档位时没有施放目标。
    fn choice_targets(
        &self,
        op: BoundOperation,
    ) -> Result<impl Iterator<Item = UnitId> + '_, NoPrimary> {
        if self.state.segment.is_none()
            && self
                .state
                .turn_choice(self.selecting.map(TurnSelection::actor), op)
                .is_control()
        {
            return Err(NoPrimary::Unbound);
        }
        self.state.primary_candidates(op.actor(), op.action())
    }

    fn legal_primary_targets(
        &self,
        decision_id: u64,
        choice: &Operation,
        optional: bool,
    ) -> Result<Vec<UnitId>, String> {
        let checked = self
            .phase
            .checked_options(decision_id, &self.buffers, Some(choice))?;
        if self.state.choosing_sequence() {
            return Ok(Vec::new());
        }
        let op = self
            .state
            .bound_operation(checked.choice.ok_or("missing operation")?);
        let targets = match self.choice_targets(op) {
            Ok(it) => it,
            Err(_) if optional => return Ok(Vec::new()),
            Err(reason) => return Err(reason.into()),
        };
        Ok(targets.map(|id| self.state.public_ids.unit(id)).collect())
    }

    fn submit_choice(
        &mut self,
        decision_id: u64,
        choice: Option<Operation>,
        target: Option<UnitId>,
    ) -> Result<(), String> {
        let CheckedOptions {
            point,
            legal,
            choice,
        } = self
            .phase
            .checked_options(decision_id, &self.buffers, choice.as_ref())?;
        if choice.is_none() && point != DecisionPoint::Insert {
            return Err("turn policy declined all legal actions".into());
        }
        let choice = choice.map(|op| self.state.bound_operation(op));
        let primary_target = if let Some(target) = target {
            if self.state.choosing_sequence() {
                return Err("sequence choices do not accept a primary target".into());
            }
            let op = choice.ok_or("target requires an operation")?;
            let mut targets = self.choice_targets(op)?;
            let Some(selected) = targets.find(|&id| self.state.public_ids.unit(id) == target)
            else {
                let side = if self.state.choosing_party_member() {
                    "party member"
                } else if point != DecisionPoint::SegmentTarget
                    && self.state.targets_allies(op.actor(), op.action())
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
        let result = match (point, choice) {
            (DecisionPoint::SegmentTarget, _) => {
                self.advance_segment(choice, primary_target, false)
            }
            (_, Some(op)) => self.execute_choice(point, op, primary_target, false),
            (_, None) => self.decline_insert(),
        };
        result.inspect_err(|error| self.fail(error))
    }

    fn fail(&mut self, error: &str) {
        self.discard_extra_turns();
        self.phase = Phase::Failed(error.to_owned());
    }

    /// 暂存已选行动，在执行前接受终结技登记。等待期间保留原目标和行动顺序。
    fn start_action(
        &mut self,
        action: ResumeAction<'input>,
        automatic: bool,
    ) -> Result<(), String> {
        if automatic || !self.state.player_control() {
            self.resume_action(action)
        } else {
            self.selected_action = Some(action);
            self.register_or_resume()
        }
    }

    /// 施放前的登记窗口属于已选动作。普通插入的连续登记仍走原窗口的候选筛选。
    fn register_or_resume(&mut self) -> Result<(), String> {
        let action = self
            .selected_action
            .take()
            .ok_or("missing selected action")?;
        let mut preparation = self.state.selection_permission();
        let mut reserved = None;
        let permission = match &action {
            ResumeAction::Planned(plan) => {
                let op = plan.operation();
                let selection = self.state.selection(op.actor(), op.action());
                let permission = selection.input_permission;
                // 准备输入可以切换面板。最终施放和助战仍遵守交出行动者的准备权限。
                if selection.preparation.is_some() && permission != InputPermission::Open {
                    preparation = InputPermission::Open;
                }
                reserved = self.is_ultimate(op).then_some(op.actor());
                permission
            }
            ResumeAction::Controlled(turn, action) => {
                preparation = self.state.preparation_permission(turn.actor());
                self.state.control_permission(turn.actor(), action)
            }
            ResumeAction::Summon(cast) => {
                let Some((owner, action)) = self.state.eligible_summon(*cast)? else {
                    return Ok(());
                };
                self.state.action_permission(owner, action)
            }
            ResumeAction::Independent(turn) if !turn.has_cast(&self.state) => {
                return self.resume_action(action);
            }
            ResumeAction::Moment(_) | ResumeAction::Independent(_) => InputPermission::Open,
        };
        self.buffers.legal.clear();
        self.buffers
            .legal
            .extend(self.state.player_ultimates(preparation).filter(|op| {
                let actor = self.state.runtime_actor_index(op.actor);
                let registrant = self.state.rule_id(actor);
                reserved != Some(actor) && permission.allows_registration(registrant)
            }));
        if self.buffers.legal.is_empty() {
            return self.resume_action(action);
        }
        self.selected_action = Some(action);
        self.new_decision(DecisionPoint::Insert)
    }

    fn resume_action(&mut self, resume: ResumeAction<'input>) -> Result<(), String> {
        let before = self.state.actions;
        match resume {
            ResumeAction::Planned(plan) => self.deliver_action(plan),
            ResumeAction::Moment(paused) => self.state.resume_moment(paused),
            ResumeAction::Summon(cast) => self.state.act_summon(cast),
            ResumeAction::Independent(turn) => self.state.act_independent(turn),
            ResumeAction::Controlled(turn, action) => {
                self.state.force_control_action(turn.actor(), action)?;
                self.finish_turn_action(turn.point(), turn.actor())?;
                // 即使首段解除控制，余下的分段也属于同一次强制施放。
                while self.state.segment.is_some() {
                    self.advance_segment(None, None, true)?;
                }
                Ok(())
            }
        }?;
        // 失效的命令和单纯的排期变动保留当前回答。已开始的分段继续独占施放。
        if before != self.state.actions && matches!(self.phase, Phase::Boundary(_)) {
            self.phase = Phase::Boundary(InsertWindow::Open);
        }
        Ok(())
    }

    fn is_ultimate(&self, op: BoundOperation) -> bool {
        self.state.action_table(op.actor()).get(op.action()).kind == ActionKind::Ultimate
    }

    fn into_result(mut self, previous: Option<Observation>) -> Result<BattleResult, String> {
        match self.phase {
            Phase::Finished(_, Some(result)) => Ok(*result),
            Phase::Finished(summary, None) => {
                let units = previous.map_or_else(|| self.buffers.into_units(), |view| view.units);
                self.state.finish(summary, units)
            }
            Phase::Failed(error) => Err(error),
            _ => Err("battle has not finished".into()),
        }
    }

    /// 放弃登记时先恢复已选动作。普通插入窗口仍执行已就绪的自动终结技。
    fn decline_insert(&mut self) -> Result<(), String> {
        if self.state.player_control() {
            self.phase = Phase::Boundary(InsertWindow::Open);
            if let Some(action) = self.selected_action.take() {
                return self.resume_action(action);
            }
        }
        if let Some(forced) = self.state.forced_insert() {
            self.state.register_ultimate(forced, None)?;
        } else if self.selecting.is_some() {
            // 普通回合只剩可选的终结技。放弃后本次选招结束，施放后仍可回来重查资源。
            self.state.turns.resolve_natural_turn();
        }
        self.phase = Phase::AfterInsert(InsertWindow::Answered);
        Ok(())
    }

    /// 自然回合选招时登记终结技会保留原选招进度。
    fn execute_choice(
        &mut self,
        point: DecisionPoint,
        op: BoundOperation,
        primary_target: Option<UnitId>,
        automatic: bool,
    ) -> Result<(), String> {
        // 玩家会话按面板连续登记。强制插入和整场自动选招直接交回调度。
        let player = !automatic && self.state.player_control();
        if point == DecisionPoint::Insert
            || ((point == DecisionPoint::NormalTurn || player) && self.is_ultimate(op))
        {
            self.state.register_ultimate(op, primary_target)?;
            if !player {
                self.phase = Phase::AfterInsert(InsertWindow::Answered);
                return Ok(());
            }
            if point == DecisionPoint::ExtraTurn
                || (point == DecisionPoint::NormalTurn
                    && self.state.selection_permission() != InputPermission::Open)
            {
                return self.decide_or_pause(self.selecting, false);
            }
            if self.selected_action.is_none() {
                return self.decide_or_pause(None, false);
            }
            self.phase = Phase::Boundary(InsertWindow::Open);
            return self.register_or_resume();
        }
        let turn = self.selecting.ok_or("turn choice without a turn owner")?;
        let user = turn.actor();
        let choice = self.state.turn_choice(Some(user), op);
        if choice.is_control() {
            self.state.turns.change_tier(choice == TurnChoice::Enhance);
            self.phase = Phase::Selecting(turn);
            return Ok(());
        }
        let plan = self.state.plan_turn(op, user, point, primary_target);
        self.start_action(ResumeAction::Planned(plan), automatic)
    }

    fn new_decision(&mut self, point: DecisionPoint) -> Result<(), String> {
        let id = self.next_decision_id;
        self.next_decision_id = id.checked_add(1).ok_or("decision sequence exhausted")?;
        let point = self.state.prepare_options(point, &mut self.buffers.legal)?;
        self.phase = Phase::Options(id, point);
        Ok(())
    }

    /// 分段由最初选招的队员控制。手动提交和强制续放直接执行，首次到达时才判断是否暂停。
    fn advance_segment(
        &mut self,
        choice: Option<BoundOperation>,
        target: Option<UnitId>,
        automatic: bool,
    ) -> Result<(), String> {
        // 自动和强制续放、首次选人都检查零进展预算。提交已展示的选择时沿用本段额度。
        let entering = choice.is_none();
        if entering {
            self.budget.check(&self.state)?;
        }
        let segment = self.state.segment.ok_or("missing target segment")?;
        if entering && !automatic {
            // 已付款的助战继续施放。原队员失去控制权时由默认选人完成剩余段。
            let user = self
                .pending_assist
                .map_or(Some(segment.actor), |cast| cast.controller(&self.state));
            if self.state.choosing_party_member()
                || user.is_some_and(|id| {
                    !self.state.is_automatic_actor(id) && self.state.units[id].ally
                })
            {
                return self.new_decision(DecisionPoint::SegmentTarget);
            }
        }
        if self.state.choosing_sequence() {
            self.state
                .resume_sequence(choice.map(BoundOperation::action))?;
        } else {
            self.state.resume_segment(target)?;
        }
        self.finish_turn_action(segment.turn.unwrap_or(DecisionPoint::Insert), segment.actor)
    }

    /// 首段与续放共用收尾。助战的收益在最后一段结算，续选仍归交出行动的队员。
    fn finish_turn_action(&mut self, point: DecisionPoint, actor: UnitId) -> Result<(), String> {
        if self.state.segment.is_some() {
            self.phase = Phase::Segment;
            return Ok(());
        }
        if point == DecisionPoint::Insert {
            self.finish_or_defer_inserted_turn(actor);
            return Ok(());
        }
        let turn = self.selecting.take().ok_or("missing turn selection")?;
        if let Some(cast) = self.pending_assist.take() {
            self.state
                .finish_assist(cast, self.state.turns.assist_turn())?;
        }
        self.phase = Phase::Boundary(InsertWindow::Open);
        if !self.state.turns.finish_cast(turn) && turn.point() == DecisionPoint::ExtraTurn {
            self.close_extra_turn()?;
        }
        Ok(())
    }

    /// 完成动作和跳过选招都在此登记收尾。等插入的终结技和结束监听结清后，
    /// 再弹出本层回合，恢复外层持有人和累计耗点。
    fn close_extra_turn(&mut self) -> Result<(), String> {
        let actor = self.state.turns.request_close()?;
        self.finish_or_defer_inserted_turn(actor);
        Ok(())
    }

    /// 失去行动资格或用完行动额度时，撤掉最内层续选，额外回合仍需收尾。
    fn discard_continuation(&mut self) -> Result<bool, String> {
        match self.state.turns.take_continuation() {
            Some(DecisionPoint::ExtraTurn) => self.close_extra_turn()?,
            Some(_) => self.state.turns.resolve_natural_turn(),
            None => return Ok(false),
        }
        Ok(true)
    }

    /// 插入窗口放弃后继续处理队列，回合无招可用时直接收尾。
    fn skip_window(&mut self, point: DecisionPoint, actor: Option<UnitId>) -> Result<(), String> {
        match actor {
            None => self.phase = Phase::AfterInsert(InsertWindow::Answered),
            Some(_) if point == DecisionPoint::ExtraTurn => self.close_extra_turn()?,
            Some(_) => {
                self.state.turns.resolve_natural_turn();
                self.phase = Phase::Boundary(InsertWindow::Open);
            }
        }
        Ok(())
    }

    /// 正常、强制和自动选招都用当前层签发的资格。没有持有人时询问全队插入。
    fn decide_or_pause(
        &mut self,
        turn: Option<TurnSelection>,
        automatic: bool,
    ) -> Result<(), String> {
        self.selecting = turn;
        let mut actor = turn.map(TurnSelection::actor);
        let mut point = turn.map_or(DecisionPoint::Insert, TurnSelection::point);
        let mut auto_select = automatic;
        if let Some(turn) = turn {
            let i = turn.actor();
            if self.state.mutual_controlled(i) {
                if point == DecisionPoint::NormalTurn {
                    self.state.turns.resolve_natural_turn();
                }
                let Some(action) = self.state.select_control_action(i, point) else {
                    return self.finish_turn_action(point, i);
                };
                return self.start_action(ResumeAction::Controlled(turn, action), automatic);
            }
            let modifiers = &self.state.units[i].modifiers;
            if modifiers.restricted(Permission::Skill)
                && self.state.turn_actions(i, point).next().is_none()
            {
                self.skip_window(point, actor)?;
                return Ok(());
            }
            auto_select |= self.state.is_automatic_actor(i) || modifiers.automatic_turn();
        }
        if auto_select {
            if let Some(choice) = self.state.automatic_operation(point, actor, automatic)? {
                return self.execute_choice(point, choice, None, automatic);
            }
            if !automatic && point == DecisionPoint::NormalTurn && self.has_unanswered_insert(false)
            {
                // 切到全队插入窗口，保留选招者，插入回点后仍可继续原回合选招。
                point = DecisionPoint::Insert;
                actor = None;
            } else {
                if actor.is_some_and(|i| {
                    !self.state.transformed(i) && self.state.turn_actions(i, point).next().is_some()
                }) {
                    return Err("turn policy declined all legal actions".into());
                }
                self.skip_window(point, actor)?;
                return Ok(());
            }
        }
        match self.state.prepare_manual_operations(
            point,
            actor,
            &self.declined_inserts,
            &mut self.buffers,
        ) {
            ManualWindow::Forced(op) => return self.execute_choice(point, op, None, true),
            ManualWindow::Pass => self.skip_window(point, actor)?,
            ManualWindow::Await => return self.new_decision(point),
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
        self.state.turns.interrupt();
    }

    /// 保存本次结算的结果。终局可能打断尚未触发 TurnEnd 的自然回合。
    fn conclude(&mut self, outcome: Outcome, termination: Termination, cleared: usize) {
        self.discard_extra_turns();
        #[cfg(feature = "diagnostics")]
        if let Some(actor) = self
            .state
            .turns
            .natural_turn()
            .filter(|turn| turn.summon().is_some())
            .map(NaturalTurn::axis)
        {
            self.record_axis("normal_turn_interrupted", actor, None);
        }
        self.phase = Phase::Finished(self.state.summary(outcome, termination, cleared), None);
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
                Phase::Selecting(turn) => {
                    // 强化、取消都停留在选招阶段。连续策略与分步会话共用同一处取消检查。
                    if self.stop_before_action(cancel) {
                        return Ok(());
                    }
                    self.budget.check(&self.state)?;
                    self.decide_or_pause(Some(turn), automatic)?;
                }
                Phase::Segment => self.advance_segment(None, None, automatic)?,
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

#[cfg(all(test, feature = "diagnostics"))]
#[test]
fn a_truncated_interval_is_reset_only_after_a_successful_submission() {
    let file =
        crate::diagnostics::ScenarioFile::from_slice(include_bytes!("../../examples/duel.json"))
            .unwrap();
    let mut session = BattleSession::new_player(&file.battle, 42).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected a decision")
    };
    let (id, op) = (d.id, d.legal[0].clone());
    let Mode::Standard(core) = &mut session.inner else {
        panic!("expected standard damage")
    };
    for _ in core.state.events.len()..=TRACE_LIMIT {
        trace!(core.state, "turn", UnitId(0), None);
    }
    assert_eq!(
        session.interval_events().unwrap_err(),
        "battle trace was truncated"
    );
    assert!(session.submit(id + 1, Some(op.clone())).is_err());
    assert_eq!(
        session.interval_events().unwrap_err(),
        "battle trace was truncated"
    );
    session.submit(id, Some(op)).unwrap();
    session.advance().unwrap();
    let next = session.interval_events().unwrap();
    assert!(next.iter().any(|event| event.kind == "hit_target"));
    assert!(next.iter().enumerate().all(|(i, e)| e.index as usize == i));
}
