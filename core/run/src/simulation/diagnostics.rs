//! 按种子重跑并逐步核验抽取记录。名称仅随 diagnostics 编译。
pub use super::random::Stream;
use super::{ActionResult, Decision, Error, PortalId, RunSession, State};
use serde::{Deserialize, Serialize};
use std::sync::Arc;
/// 每个事件中按调用顺序记录的抽取。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Draw {
    Below { upper: usize, value: usize },
    BattleSeed(u64),
}
mod operation;
mod snapshot;
pub use operation::*;
pub use snapshot::*;
/// 可见候选按格位排列，使用游戏定义编号。节点按正式入场次数计。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Event {
    pub step: u64,
    pub operation: OperationKind,
    pub snapshot: Option<Snapshot>,
    pub stream: Stream,
    pub draws: Vec<Draw>,
    pub visible: Vec<u32>,
    /// 生效环境（蓝海转入后记录目标）。
    pub environment: Option<u32>,
    /// 商店角色编号与星级，空位或特殊商品为 None。
    pub shop: Vec<Option<(u32, u8)>>,
    pub node: usize,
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
    pub account: super::RunAccount,
    pub version: u32,
    pub companion: (u8, u32),
    pub seed: u64,
    /// 整局预抽，含敌方、伙伴和幻月规则。
    pub opponent_draws: Vec<Draw>,
    pub affix_roll: [u32; 4],
    /// 三个位面各自的阵营和实际首领配置编号。
    pub rivals: [(u16, u32); 3],
    pub events: Vec<Event>,
}
#[derive(Clone)]
pub(super) struct Log {
    pub trace: Trace,
    pub expected: Option<Arc<[Event]>>,
}
impl Log {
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
        let log = session.log.as_mut().unwrap();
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
    /// use run_core::simulation::{Operation, RunSession};
    /// let mut game = RunSession::with_trace(42, true);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// game.submit(game.decision().0, Operation::LockShop(true)).unwrap();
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
/// 4.8 图鉴环境名。
pub fn portal_name(id: PortalId) -> &'static str {
    match id.number() {
        101 => "火药味",
        102 => "特权阶级",
        103 => "增发货币",
        104 => "深井角斗场",
        105 => "经济过热",
        106 => "二手市场",
        107 => "人身意外险",
        108 => "过剩经费",
        109 => "人才引进",
        110 => "彩虹时代",
        111 => "黄金时代",
        112 => "白银时代",
        113 => "蓝海",
        114 => "轮岗",
        115 => "三星佩佩",
        116 => "粗星佩佩",
        117 => "战争边疆",
        118 => "劳务派遣合同",
        119 => "经济严重过热",
        120 => "长线利好",
        121 => "人才下沉",
        122 => "联席决策",
        123 => "头彩",
        124 => "尾彩",
        131 => "红钻贵族",
        132 => "蓝钻贵族",
        133 => "英雄登场",
        134 => "命运礼物",
        135 => "银•金•彩",
        136 => "战力提升",
        137 => "战力飙升",
        138 => "成功经验",
        144 => "人才储备",
        145 => "进化算法",
        146 => "敌后破坏",
        147 => "策略大师",
        149 => "提前登场",
        150 => "刷刷刷",
        151 => "光环采购",
        152 => "青梅牛马",
        2101 => "仙舟舰队邀请",
        2102 => "奇兽花园邀请",
        2103 => "幻月游戏邀请",
        2104 => "星间旅人邀请",
        2105 => "开拓银轨邀请",
        2107 => "星核猎手邀请",
        2108 => "小小巨人邀请",
        2109 => "梦境交织邀请",
        2110 => "黄金大饭店邀请",
        2111 => "追击邀请",
        2112 => "持续伤害邀请",
        2113 => "群攻邀请",
        2114 => "连击邀请",
        2115 => "击破邀请",
        2116 => "召唤邀请",
        2117 => "欢愉邀请",
        2118 => "反击邀请",
        2119 => "能量邀请",
        2201 => "仙舟舰队概念股",
        2202 => "奇兽花园概念股",
        2203 => "幻月游戏概念股",
        2204 => "开拓银轨概念股",
        2205 => "千星商会概念股",
        2206 => "追击概念股",
        2207 => "持续伤害概念股",
        2208 => "群攻概念股",
        2209 => "连击概念股",
        2210 => "击破概念股",
        2211 => "召唤概念股",
        2212 => "欢愉概念股",
        2213 => "反击概念股",
        2214 => "能量概念股",
        _ => unreachable!(),
    }
}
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
