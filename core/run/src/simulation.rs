//! 4.8 S2 整局模拟。调用方提交玩家操作和实际战果，局内随机结果由会话产生。
//!
//! ```
//! use run_core::simulation::{RunSession, Operation, View};
//! let mut game = RunSession::new(42);
//! let (step, View::Environments { options, .. }) = game.decision() else { unreachable!() };
//! let mut branch = game.fork().unwrap();
//! game.submit(step, Operation::Refresh).unwrap();
//! branch.submit(step, Operation::Choose(0)).unwrap();
//! assert_eq!(branch.game().unwrap().run().environment().unwrap().selected.portal_id, options[0].number());
//! ```
mod actions;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
mod legal;
pub mod observation;
mod opening;
mod random;
mod traits;

pub use crate::opponents::{EncounterPreview, EnemyPreview};
pub use crate::route::session::{AhaAction, GearAction, LineupAction, ShopAction};
pub use actions::{
    Operation,
    loot::{CrystalSnapshot, DropId, DropRule, DropTrigger, InvestmentDrop, SpawnOutcome},
};
pub use currency_wars_rules::RunAccount;
pub use legal::{LegalActions, ParameterizedAction};
pub use observation::{Observation, RunOutcome};

pub(crate) use actions::loot::{battle_loot, kill_loot, roll_console};
#[cfg(test)]
pub(crate) use opening::s2_fixture;

use crate::{
    environment::EnvironmentError,
    route::{
        WrongRouteStage,
        session::{
            ActionError, ActionResult, Decision, DecisionSession, InvestmentDrawError, MatchSession,
        },
    },
};
use random::{Draws, Stream, Streams};

/// 图鉴中的 S2 投资环境编号。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PortalId(u32);
impl PortalId {
    /// 读取游戏定义编号。
    pub fn number(self) -> u32 {
        self.0
    }
}

/// 一次决策的输入凭证。相同的步骤数可能对应不同的局面，提交时必须使用完整凭证。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StepId(u64, StepKey);

/// 仅用于身份校验。初始环境选择也用这份编号区分局面，随机流和诊断不读取它。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct StepKey(u64);
impl StepKey {
    fn next() -> Self {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        #[allow(deprecated, reason = "Rust 1.88 尚未提供 AtomicU64::try_update")]
        Self(
            NEXT.fetch_update(Ordering::Relaxed, Ordering::Relaxed, |n| n.checked_add(1))
                .expect("step IDs exhausted"),
        )
    }
}
impl StepId {
    /// 首屏从零开始。
    pub fn number(self) -> u64 {
        self.0
    }
}

/// 已展示的选择。未发生的抽取、种子和诊断记录均留在会话内。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View<'a> {
    Environments {
        options: [PortalId; 3],
        refresh_available: bool,
    },
    Playing(Decision<'a>),
}

/// 非法操作保留原决策和随机进度。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Error {
    Stale,
    Finished,
    Unexpected,
    InvalidDropReceipt,
    Action(ActionError),
    Environment(EnvironmentError),
    Route(WrongRouteStage),
    Investment(InvestmentDrawError),
    #[cfg(feature = "diagnostics")]
    ReplayMismatch {
        step: u64,
    },
    #[cfg(feature = "diagnostics")]
    InvalidTrace,
}

#[derive(Clone)]
enum State {
    Opening {
        options: [PortalId; 3],
        refresh_available: bool,
        account: RunAccount,
        stage: crate::shop::DifficultyStage,
        affixes: opening::AffixRoll,
        moon: crate::traits::MoonRoute,
        plan: std::sync::Arc<crate::opponents::Plan>,
    },
    Playing(Box<DecisionSession>),
}

/// 持有当前决策和独立随机流的整局模拟器。
pub struct RunSession {
    state: State,
    step: StepId,
    streams: Streams,
    #[cfg(feature = "diagnostics")]
    log: Option<diagnostics::Log>,
}

impl RunSession {
    /// 开局揭晓的伙伴与变体。整组刷新保留两项，切换难度按狂化是否开放显示泡泡狼的预抽结果。
    pub fn companion(&self) -> crate::companion::Companion {
        match &self.state {
            State::Opening { plan, stage, .. } => {
                plan.companion.select(stage.difficulty().has_fury())
            }
            State::Playing(game) => game.session().run().companion.active.expect("S2 companion"),
        }
    }

    /// 按固定 S2 试算规则生成首屏，关闭诊断记录。
    pub fn new(seed: u64) -> Self {
        Self::with_account(seed, RunAccount::STANDARD)
    }

    /// 按账号的运营进度开局。相同种子下解锁状态不改变环境首屏。
    ///
    /// ```
    /// use run_core::simulation::{RunSession,RunAccount,Operation};
    /// let game=RunSession::with_account(7,RunAccount::default());
    /// assert!(!game.legal_actions().operations.contains(&Operation::Refresh));
    /// ```
    pub fn with_account(seed: u64, account: RunAccount) -> Self {
        Self::create(
            seed,
            account,
            #[cfg(feature = "diagnostics")]
            false,
        )
    }
    /// 本局冻结的账号进度。保险是否已消耗等动态状态由 RunState 维护。
    pub fn account(&self) -> RunAccount {
        match &self.state {
            State::Opening { account, .. } => *account,
            State::Playing(game) => game.session().run().account,
        }
    }

    fn create(seed: u64, account: RunAccount, #[cfg(feature = "diagnostics")] trace: bool) -> Self {
        let mut streams = Streams::new(seed);
        let mut rng = streams.begin(
            Stream::Environment,
            #[cfg(feature = "diagnostics")]
            trace,
        );
        let options = opening::offer(&[], &mut rng);
        let mut opponents = streams.begin(
            Stream::Opponents,
            #[cfg(feature = "diagnostics")]
            trace,
        );
        let affixes = opening::roll_affixes(&mut opponents);
        let mut plan = crate::opponents::Plan::generate(seed, account.fantastic_animals, |n| {
            opponents.below(n)
        });
        // 随整局预先抽定，确认环境后公开，刷新环境和切换难度都不重抽。
        let moon = opponents.pick(&[
            crate::traits::MoonRoute::Wish,
            crate::traits::MoonRoute::Experience,
            crate::traits::MoonRoute::Calling,
        ]);
        // 4032 追加判定放在其余预抽之后，保留同种子的对手、额外扑满和幻月路线。
        if account.lucky_escapade {
            plan.companion.try_lucky(|n| opponents.below(n));
        }
        let plan = std::sync::Arc::new(plan);
        #[cfg(feature = "diagnostics")]
        let log = trace.then(|| {
            let mut log = diagnostics::Log::new(
                seed,
                account,
                opponents.values.take().unwrap(),
                affixes.all,
                plan.rivals,
                plan.companion.select(false),
            );
            log.trace.events.push(diagnostics::Event::opening(
                options,
                rng.values.take().unwrap(),
            ));
            log
        });
        streams.commit(rng);
        streams.commit(opponents);
        Self {
            state: State::Opening {
                options,
                refresh_available: account.group_refresh,
                account,
                affixes,
                moon,
                plan,
                stage: crate::Difficulty::A5.first_stage(),
            },
            step: StepId(0, StepKey::next()),
            streams,
            #[cfg(feature = "diagnostics")]
            log,
        }
    }

    /// 查询已揭示的本关敌人，包含神奇动物的额外扑满。查询不消耗操作或随机数。
    ///
    /// ```
    /// use run_core::simulation::{RunSession,Operation,EnemyPreview};
    /// let mut game=RunSession::new(42);
    /// assert!(game.enemy_preview().is_none());
    /// game.submit(game.decision().0,Operation::Choose(0)).unwrap();
    /// assert!(matches!(game.enemy_preview(),Some(EnemyPreview::Current(_))));
    /// ```
    pub fn enemy_preview(&self) -> Option<EnemyPreview> {
        match &self.state {
            State::Opening { .. } => None,
            State::Playing(game) => game.enemy_preview(),
        }
    }

    /// 当前大难度和小难度。开局确认前可用 [Operation::SetDifficulty] 更改。
    pub fn difficulty_stage(&self) -> crate::shop::DifficultyStage {
        match &self.state {
            State::Opening { stage, .. } => *stage,
            State::Playing(game) => game.session().run().shop.stage(),
        }
    }
    /// 按位面返回本局三个竞争对手及首领与怪物候选。刷新环境、切换难度和重开都保留名单。
    pub fn rivals(&self) -> &[crate::opponents::Rival; 3] {
        match &self.state {
            State::Opening { plan, .. } => &plan.rivals,
            State::Playing(game) => {
                &game
                    .session()
                    .route()
                    .opponents
                    .as_ref()
                    .expect("fixed simulation has a rival plan")
                    .rivals
            }
        }
    }
    /// 当前难度下开局展示的词缀。确认环境后保留原顺序，生效项见 [crate::RunState::enemy_affixes]。
    pub fn opening_affixes(&self) -> &[u32] {
        match &self.state {
            State::Opening { stage, affixes, .. } => affixes.visible(stage.difficulty()),
            State::Playing(game) => game
                .session()
                .run()
                .environment()
                .and_then(|env| env.original_enemy_affixes())
                .unwrap_or_default(),
        }
    }

    /// 当前可见决策，重复读取不抽取。
    pub fn decision(&self) -> (StepId, View<'_>) {
        (
            self.step,
            match &self.state {
                State::Opening {
                    options,
                    refresh_available,
                    ..
                } => View::Environments {
                    options: *options,
                    refresh_available: *refresh_available,
                },
                State::Playing(game) => View::Playing(game.decision().1),
            },
        )
    }

    /// 按当前尝试编号给战斗驱动提供组装参数和掉落规则。
    /// 策略读取 [Self::observe]。只有战斗驱动需要本场种子和掉落触发条件。
    ///
    /// ```
    /// use run_core::{
    ///     route::session::{ActionResult, BattleInputError},
    ///     simulation::{Operation, RunSession},
    /// };
    /// let mut game = RunSession::new(42);
    /// game.submit(game.observe().actions.step, Operation::Choose(0)).unwrap();
    /// let before = game.observe();
    /// let ActionResult::Battle(start) = game.submit(before.actions.step, Operation::Start).unwrap()
    ///     else { unreachable!() };
    /// let input = game.battle_input(start.id).unwrap();
    /// assert_eq!(input.silver_wolf, before.run.unwrap().silver_wolf);
    /// game.submit(game.observe().actions.step, Operation::Pause).unwrap();
    /// assert_eq!(game.battle_input(start.id).unwrap_err(), BattleInputError::StaleAttempt);
    /// ```
    pub fn battle_input(
        &self,
        id: crate::route::session::AttemptId,
    ) -> Result<crate::route::session::BattleInput, crate::route::session::BattleInputError> {
        self.game()
            .ok_or(crate::route::session::BattleInputError::StaleAttempt)?
            .battle_input(id)
    }

    /// 给战斗端和观测构造器读取当前对局。首屏选择前返回 None。
    pub fn game(&self) -> Option<&MatchSession> {
        self.state.game()
    }

    /// 复制可继续推进的局面，包括已展示候选、当前战斗、随机流及诊断进度。
    /// 两个分支均可使用当前 [StepId]。创建分支不消耗随机数。首次推进后各自签发新凭证，
    /// 即使执行了相同操作也应分别读取 [Self::decision]。
    pub fn fork(&self) -> Result<Self, Error> {
        if self.state.finished() {
            return Err(Error::Finished);
        }
        Ok(Self {
            state: self.state.clone(),
            step: self.step,
            streams: self.streams.clone(),
            #[cfg(feature = "diagnostics")]
            log: self.log.clone(),
        })
    }

    fn check_step(&self, id: StepId) -> Result<(), Error> {
        if id != self.step {
            return Err(Error::Stale);
        }
        if self.state.finished() {
            return Err(Error::Finished);
        }
        Ok(())
    }

    /// 提交一次操作。只有成功后才提交该流的新位置并更新输入序号。
    pub fn submit(&mut self, id: StepId, op: Operation) -> Result<ActionResult, Error> {
        self.check_step(id)?;
        let stream = op.stream(&self.state);
        let mut draws = self.streams.begin(
            stream,
            #[cfg(feature = "diagnostics")]
            self.log.is_some(),
        );
        #[cfg(feature = "diagnostics")]
        let signature = self
            .log
            .as_ref()
            .and_then(|_| diagnostics::OperationKind::capture(&op, &self.state));
        #[cfg(feature = "diagnostics")]
        let mut staged = self
            .log
            .as_ref()
            .is_some_and(|log| log.expected.is_some())
            .then(|| self.state.clone());
        #[cfg(feature = "diagnostics")]
        let state = staged.as_mut().unwrap_or(&mut self.state);
        #[cfg(not(feature = "diagnostics"))]
        let state = &mut self.state;
        let result = state.apply(id.1, op, &mut draws)?;
        #[cfg(feature = "diagnostics")]
        if let Some(log) = &mut self.log {
            log.check(diagnostics::Event::after(
                id.0 + 1,
                signature.expect("accepted operation references valid local IDs"),
                stream,
                draws.values.take().unwrap(),
                state,
                &result,
            ))?;
            if let Some(next) = staged {
                self.state = next;
            }
        }
        self.streams.commit(draws);
        self.step = StepId(self.step.0 + 1, StepKey::next());
        Ok(result)
    }
}

impl State {
    fn game(&self) -> Option<&MatchSession> {
        match self {
            Self::Opening { .. } => None,
            Self::Playing(game) => Some(game.session()),
        }
    }
    fn finished(&self) -> bool {
        matches!(self,Self::Playing(game) if game.decision().1==Decision::Finished)
    }
    fn apply(
        &mut self,
        owner: StepKey,
        op: Operation,
        rng: &mut Draws,
    ) -> Result<ActionResult, Error> {
        match self {
            Self::Playing(game) => actions::apply(game, op, rng),
            Self::Opening {
                options,
                refresh_available,
                account,
                stage,
                affixes,
                moon,
                plan,
            } => {
                match op {
                    Operation::SetDifficulty(next) => *stage = next,
                    Operation::Refresh if *refresh_available => {
                        *options = opening::offer(options, rng);
                        *refresh_available = false;
                    }
                    Operation::Choose(index) => {
                        *self = Self::Playing(Box::new(opening::start(
                            owner,
                            *stage,
                            (*options, index),
                            *account,
                            (plan.clone(), *moon),
                            affixes.visible(stage.difficulty()),
                            rng,
                        )?));
                    }
                    _ => return Err(Error::Unexpected),
                }
                Ok(ActionResult::Applied)
            }
        }
    }
}
