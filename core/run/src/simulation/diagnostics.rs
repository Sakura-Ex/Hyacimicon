//! 按种子重跑并逐步核验抽取记录。名称仅随 diagnostics 编译。
//!
//! 用 [`RunSession::with_trace`] 或 [`RunSession::with_account_trace`] 开始记录，从 [`RunSession::trace`]
//! 取得 [`Trace`]。记录含种子、非公开预抽和完整指令，供离线核对。策略读取 [`crate::simulation::Observation`]。
//!
//! # 逐条重放并核对全部事件
//!
//! ```
//! use run_core::simulation::{Operation, RunSession};
//!
//! let mut game = RunSession::with_trace(42, true);
//! game.submit(game.decision().0, Operation::Choose(0))?;
//! let trace = game.trace().unwrap().clone();
//! let mut replay = RunSession::replay(trace)?;
//! assert!(replay.replay_next()?.is_some());
//! assert!(replay.replay_next()?.is_none());
//! replay.verify_complete()?;
//! assert_eq!(game.trace(), replay.trace());
//! # Ok::<(), run_core::simulation::Error>(())
//! ```
pub use super::random::Stream;
use super::{ActionResult, Decision, Error, PortalId, RunSession, State};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
/// 每个事件中按调用顺序记录的抽取。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Draw {
    /// 从零起算的有界抽取，保留上界供回放核对候选池大小。
    Below {
        /// 本次抽取的开区间上界，必须为正。
        upper: usize,
        /// 实际命中的下标，范围为 `0..upper`。
        value: usize,
    },
    /// 为新一次开战或重入生成的战斗种子。
    BattleSeed(u64),
}
mod operation;
mod snapshot;
#[cfg(test)]
mod tests;
pub use operation::*;
pub use snapshot::*;
/// 可见候选按格位排列，使用游戏定义编号。节点按正式入场次数计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    /// 轨迹中的提交步号，零为环境首屏。
    pub step: u64,
    /// 生成该事件的完整指令，实例引用改用存档编号。
    pub operation: OperationKind,
    /// 操作完成后的运营状态摘要。确认开局环境前为 `None`。
    pub snapshot: Option<Snapshot>,
    /// 本次操作使用的随机流，未发生抽取时仍记录对应流。
    pub stream: Stream,
    /// 本次操作及连锁奖励消耗的有序抽取记录，空列表表示没有抽取。
    pub draws: Vec<Draw>,
    /// 本次展示的选项定义编号或遭遇难度。开箱与聘用书优先记录当次揭示结果。
    pub visible: Vec<u32>,
    /// 生效环境（蓝海转入后记录目标）。
    pub environment: Option<u32>,
    /// 商店角色编号与星级，空位或特殊商品为 None。
    pub shop: Vec<Option<(u32, u8)>>,
    /// 含开局在内的正式入场累计次数，跳过补给。环境确认前为零。
    pub node: usize,
    /// 操作完成后的金币余额，环境确认前为零。
    pub coins: u32,
}
impl Event {
    pub(super) fn opening(options: [PortalId; 3], draws: Vec<Draw>) -> Self {
        Self {
            step: 0,
            operation: OperationKind::Opening,
            snapshot: None,
            stream: Stream::Environment,
            draws,
            visible: options.map(PortalId::number).to_vec(),
            environment: None,
            shop: vec![],
            node: 0,
            coins: 0,
        }
    }
    pub(super) fn after(
        step: u64,
        operation: OperationKind,
        stream: Stream,
        draws: Vec<Draw>,
        state: &State,
        result: &ActionResult,
    ) -> Self {
        let (visible, node, coins) = match state {
            State::Opening { options, .. } => (options.map(PortalId::number).to_vec(), 0, 0),
            State::Playing(game) => {
                let session = game.session();
                let run = session.run();
                let visible = match result {
                    ActionResult::Equipment(ids) => ids.to_vec(),
                    ActionResult::Hiring(ids) => ids
                        .iter()
                        .filter_map(|id| run.catalog().s2_role(*id))
                        .collect(),
                    _ => match game.decision().1 {
                        Decision::Encounters { options, .. } => options.map(u32::from).to_vec(),
                        Decision::Spotlights { options, .. } => options.map(|o| o.id).to_vec(),
                        Decision::InvestmentSlots { options, .. }
                        | Decision::Investments { options, .. } => options.map(|o| o.id()).to_vec(),
                        Decision::LuckyToken { options, .. } => options.to_vec(),
                        Decision::Endorsement { options } => options.to_vec(),
                        Decision::SilverWolf { options, .. } => {
                            options.map(crate::traits::ConsoleId::number).to_vec()
                        }
                        Decision::Svarog(options) => options.iter().map(|id| id.number()).collect(),
                        Decision::AhaTemplates(options) => options.to_vec(),
                        Decision::Chimeras(r) => r
                            .choices
                            .map(crate::traits::RecruitmentChoice::pool_id)
                            .to_vec(),
                        Decision::Supply(groups) | Decision::RefreshableSupply(groups) => groups
                            .iter()
                            .filter_map(|g| run.catalog().s2_role(g.character))
                            .collect(),
                        _ => vec![],
                    },
                };
                (
                    visible,
                    session.route().entered_nodes(),
                    run.economy.coins(),
                )
            }
        };
        Self {
            step,
            operation,
            snapshot: state.game().map(Snapshot::capture),
            stream,
            draws,
            visible,
            environment: state
                .game()
                .and_then(|g| g.run().environment())
                .map(|env| env.id.portal_id),
            shop: state
                .game()
                .map(|game| {
                    let run = game.run();
                    (0..run.shop.offers().len())
                        .map(|i| {
                            let u = run.shop.unit(i)?;
                            Some((run.battle_role(u.character)?, u.stars))
                        })
                        .collect()
                })
                .unwrap_or_default(),
            node,
            coins,
        }
    }
}
/// 同版本模拟器的种子和随机结果，可使用 serde 保存。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Trace {
    /// 首屏生成时冻结的账号解锁与上局进度，回放按同一份输入重建。
    pub account: super::RunAccount,
    /// 诊断存档格式版本。回放前先核对版本，当前为 33。
    pub version: u32,
    /// 开局预抽得到的伙伴形象编号与效果编号。
    pub companion: (u8, u32),
    /// 用于重建操作随机流的整局种子。该值供诊断回放使用。
    pub seed: u64,
    /// 整局预抽，含敌方、伙伴和幻月规则。
    pub opponent_draws: Vec<Draw>,
    /// 切换难度和生成可见词缀时共用的四项预抽记录。
    pub affix_roll: [u32; 4],
    /// 三个位面各自的阵营和实际首领配置编号。
    pub rivals: [(u16, u32); 3],
    /// 从环境首屏开始、按成功提交顺序排列的事件。允许保存尚未结束的对局。
    pub events: Vec<Event>,
}
#[derive(Clone)]
pub(super) struct Log {
    pub trace: Trace,
    pub expected: Option<Arc<[Event]>>,
}
impl Log {
    /// 保存首屏前已确定的账号和抽取。首次记录操作前，先登记首屏事件。
    pub fn new(
        seed: u64,
        account: super::RunAccount,
        opponent_draws: Vec<Draw>,
        affix_roll: [u32; 4],
        rivals: [crate::opponents::Rival; 3],
        companion: crate::companion::Companion,
    ) -> Self {
        Self {
            trace: Trace {
                version: 33,
                account,
                companion: (companion.id.0, companion.effect.0),
                opponent_draws,
                affix_roll,
                rivals: rivals.map(|r| (r.id.0, r.boss.0)),
                seed,
                events: vec![],
            },
            expected: None,
        }
    }
    /// 回放时先比对同一位置的预期事件，匹配后追加到轨迹。失败保留已验证的前缀。
    pub fn check(&mut self, event: Event) -> Result<(), Error> {
        if let Some(expected) = &self.expected
            && expected.get(self.trace.events.len()) != Some(&event)
        {
            return Err(Error::ReplayMismatch { step: event.step });
        }
        self.trace.events.push(event);
        Ok(())
    }
}
impl RunSession {
    /// 开局时按需开启诊断。
    pub fn with_trace(seed: u64, trace: bool) -> Self {
        Self::with_account_trace(seed, super::RunAccount::STANDARD, trace)
    }
    /// 记录指定账号解锁下的操作和抽取。
    pub fn with_account_trace(seed: u64, account: super::RunAccount, trace: bool) -> Self {
        Self::create(seed, account, trace)
    }
    /// 读取已经提交的记录。
    pub fn trace(&self) -> Option<&Trace> {
        self.log.as_ref().map(|l| &l.trace)
    }
    /// 重建首屏。用 [Self::replay_next] 或手动提交操作，逐步核验参数、随机流、候选和局面。
    pub fn replay(trace: Trace) -> Result<Self, Error> {
        let mut session = Self::with_account_trace(trace.seed, trace.account, true);
        let log = session.log.as_mut().expect("回放创建时已启用记录");
        if trace.version != log.trace.version
            || trace.companion != log.trace.companion
            || trace.opponent_draws != log.trace.opponent_draws
            || trace.affix_roll != log.trace.affix_roll
            || trace.rivals != log.trace.rivals
            || trace.events.first() != log.trace.events.first()
        {
            return Err(Error::InvalidTrace);
        }
        log.expected = Some(trace.events.into());
        Ok(session)
    }
    /// 按轨迹还原下一条操作并核对结果。消费完毕时返回 `Ok(None)`。
    /// 每次重建时绑定本局的角色、光环和当前战斗尝试。错误保留原决策及随机进度。
    pub fn replay_next(&mut self) -> Result<Option<ActionResult>, Error> {
        let log = self.log.as_ref().ok_or(Error::InvalidTrace)?;
        let expected = log.expected.as_ref().ok_or(Error::InvalidTrace)?;
        let Some(event) = expected.get(log.trace.events.len()) else {
            return Ok(None);
        };
        let mismatch = Error::ReplayMismatch {
            step: self.step.number() + 1,
        };
        let op = event.operation.bind(&self.state).ok_or(mismatch)?;
        self.submit(self.step, op).map(Some).map_err(|_| mismatch)
    }

    /// 自动重放全部记录，包括只推进了一部分的对局。
    ///
    /// ```
    /// use run_core::simulation::{Operation, RunSession, ShopAction};
    /// let mut game = RunSession::with_trace(42, true);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// game.submit(game.decision().0, Operation::Shop(ShopAction::Lock(true))).unwrap();
    /// let replay = RunSession::replay_all(game.trace().unwrap().clone()).unwrap();
    /// assert!(replay.game().unwrap().run().shop().locked());
    /// replay.verify_complete().unwrap();
    /// ```
    pub fn replay_all(trace: Trace) -> Result<Self, Error> {
        let mut session = Self::replay(trace)?;
        while session.replay_next()?.is_some() {}
        session.verify_complete()?;
        Ok(session)
    }

    /// 从当前回放位置改为自由操作，保留已核对的前缀。可先分叉，另一路继续核对原记录。
    pub fn resume_recording(&mut self) -> Result<(), Error> {
        let log = self.log.as_mut().ok_or(Error::InvalidTrace)?;
        log.expected.take().ok_or(Error::InvalidTrace)?;
        Ok(())
    }

    /// 确认回放已消费完整记录。
    pub fn verify_complete(&self) -> Result<(), Error> {
        let log = self.log.as_ref().ok_or(Error::InvalidTrace)?;
        if log.expected.as_ref().ok_or(Error::InvalidTrace)?.len() != log.trace.events.len() {
            return Err(Error::ReplayMismatch {
                step: self.step.number() + 1,
            });
        }
        Ok(())
    }
}
/// 4.8 奇遇伙伴名。
pub fn companion_name(id: crate::companion::CompanionId) -> Option<&'static str> {
    [
        "小浣熊",
        "汪汪丹",
        "三月兔",
        "姬奇猫",
        "杨叔",
        "周天鸽",
        "菇菇兔",
        "不死狼",
        "绯绯狐",
        "绷带猫",
        "泡泡狼",
        "珠珠鱼",
    ]
    .get(usize::from(id.0.checked_sub(1)?))
    .copied()
}
pub use super::opening::portal_name;
/// 幻月游戏三条子规则的图鉴名称。
pub fn moon_name(route: crate::traits::MoonRoute) -> &'static str {
    match route {
        crate::traits::MoonRoute::Wish => "愿力",
        crate::traits::MoonRoute::Experience => "经验",
        crate::traits::MoonRoute::Calling => "唱名",
    }
}
/// 4.8 主角光环名。
pub fn spotlight_name(id: u32) -> Option<&'static str> {
    crate::spotlight::name(id)
}
