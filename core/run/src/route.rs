//! S2 三个位面的节点顺序与入场选择。

//! [`ROUTE`] 列出基础地图。用 [`RouteProgress::current`] 查看本局实际玩法，以 [`RouteProgress::stage`]
//! 决定当前入口。正式入场在商店发牌前可能停在投资或补给选择。
//!
//! [`crate::RunState::start_standard`] 返回的局面与路线要配对使用。
//! 交给 [`session::MatchSession`] 后，由会话签发战斗、接收战报并返回 [`RouteChange`]。
mod advance;
mod battle_effects;
mod choices;
#[cfg(test)]
mod companion_tests;
pub(crate) mod economy;
pub(crate) mod enemy_difficulty;
mod entry;
mod fury;
pub mod health;
pub(crate) mod investment;
pub(crate) mod opening;
pub mod session;
mod settlement;
pub(crate) mod supply;

pub use battle_effects::FrontDamage;
pub use economy::{CompletedNode, NodeGold, NodeResult, NodeSettlement, StreakBonuses};
pub use enemy_difficulty::EnemyDifficultyStats;
pub use fury::NodeFury;
pub use investment::InvestmentId;
pub use opening::{OpeningBonuses, OpeningError, StandardOpening};
pub use supply::{SupplyOption, TakeSupplyError};

pub(crate) use battle_effects::BattleEffects;

use crate::{
    RunState,
    environment::{
        InvestmentChoiceError, InvestmentQuality, InvestmentRequirements, QualityRule,
        TrotterEncounter, TrotterTheme,
    },
    event::{BattleOutcome, RunEvent},
};
use health::OrdinaryTimedNodeHpRule;
use serde::Serialize;

/// 节点承担的玩法，含本局环境或伙伴对基础路线的替换。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    /// 结算奖励战进度和掉落，保留连胜数。
    Reward,
    /// 按胜负、进度和开战余额结算的普通战斗。
    Battle,
    /// 可选择难度和奖励档位的遭遇战。
    Encounter,
    /// 每个位面的首领战，另有首领经验奖励。
    Boss,
    /// 选择补给后推进路线，跳过正式入场计数。
    Supply,
}

/// 路线上的一格。位置取实际地图编号，玩法由 [`RouteProgress::current`] 按局面解析。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteNode {
    #[serde(skip)]
    pub(crate) key: NodeId,
    /// 形如 `1-3` 的位面与节点编号，两段均从 1 起算。
    pub id: &'static str,
    /// 该位置使用的玩法。
    pub kind: NodeKind,
    /// 按原始地图位置保留的狂化或弱化标记。
    pub fury: NodeFury,
    /// 入场事件结算后、自动刷新商店前提供一次投资选择。
    pub investment_on_entry: bool,
}

/// 正式路线位面和节点，编译时从兼容接口的固定编号生成。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct NodeId(pub u8, pub u8);
impl NodeId {
    const fn parse(id: &str) -> Self {
        let [plane, b'-', step] = id.as_bytes() else {
            panic!("invalid route id")
        };
        Self(*plane - b'0', *step - b'0')
    }
}
impl RouteNode {
    fn is_combat(self) -> bool {
        matches!(
            self.kind,
            NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss
        )
    }

    pub(crate) fn plane(self) -> u8 {
        self.key.0
    }

    fn hp_loss(self, progress: f64, difficulty: crate::Difficulty) -> u32 {
        // 标准路线的编号首位为位面；前两个位面的首领提前进入下一档基础失血。
        let plane = u32::from(self.plane());
        let rule = OrdinaryTimedNodeHpRule {
            base_loss: 5 * (plane + u32::from(self.kind == NodeKind::Boss)).min(3),
            progress_loss_coefficient: 5 * (plane + 1),
        };
        let (base, variable) = rule.losses(progress);
        let double = progress < f64::from(difficulty.minimum_progress(self.kind));
        base.saturating_add(variable)
            .saturating_mul(if double { 2 } else { 1 })
    }
}

const fn node(id: &'static str, kind: NodeKind) -> RouteNode {
    RouteNode {
        key: NodeId::parse(id),
        id,
        kind,
        fury: NodeFury::Normal,
        investment_on_entry: false,
    }
}

const fn investment_battle(id: &'static str) -> RouteNode {
    RouteNode {
        key: NodeId::parse(id),
        id,
        kind: NodeKind::Battle,
        fury: NodeFury::Normal,
        investment_on_entry: true,
    }
}

/// S2 三个位面的基础路线，按推进顺序排列。读取对局中的实际节点请用 [`RouteProgress::current`]。
pub const ROUTE: [RouteNode; 23] = {
    use NodeKind::*;
    [
        node("1-1", Reward),
        node("1-2", Reward),
        investment_battle("1-3"),
        node("1-4", Battle),
        node("1-5", Supply),
        node("1-6", Battle),
        node("1-7", Encounter),
        node("1-8", Reward),
        node("1-9", Boss),
        node("2-1", Battle),
        investment_battle("2-2"),
        node("2-3", Supply),
        node("2-4", Battle),
        node("2-5", Encounter),
        node("2-6", Reward),
        node("2-7", Boss),
        node("3-1", Battle),
        investment_battle("3-2"),
        node("3-3", Supply),
        node("3-4", Battle),
        node("3-5", Encounter),
        node("3-6", Reward),
        node("3-7", Boss),
    ]
};

/// 路线当前允许的操作阶段。选择、开战或结算后需要重新读取。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteStage {
    /// 已进入节点，可进行备战。开战前还需完成当前必选项。
    NodeEntered,
    /// 已开始本场尝试，等待战果、重开或暂离。
    BattleStarted,
    /// 战斗暂离，可在场内换位后重新进入。
    BattlePaused,
    /// 待完成普通投资选择，确认后继续入场流程。
    InvestmentChoice,
    /// 本轮由投资环境指定候选品质，确认前须核对三格。
    QualityInvestmentChoice,
    /// 策略大师三选一。决策会话展示普通候选，外部回放也可提交已知持有数。
    InvestmentGrant,
    /// 从三件进阶装备中确认独家代言。
    EndorsementChoice {
        /// 触发本次代言的投资编号。
        #[serde(skip)]
        source: crate::route::InvestmentId,
        /// 当前三件候选的装备定义编号。
        options: [u32; 3],
    },
    /// 待从已展示的补给组中确认一组。
    SupplyChoice,
    /// 路线已终止，当前位置保留最后到达的节点。
    Finished,
    /// 只在 WrongRouteStage.actual 中出现，表示局面和路线不配对。
    Stale,
}

/// 路线推进结果。Entered 表示已完成选择和发牌，可以开始备战。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteChange {
    /// 已进入返回的节点，下一步读取备战决策。
    Entered(RouteNode),
    /// 进入该节点时暂停推进，需先完成指定阶段的选择。
    ChoiceRequired {
        /// 触发本次选择的节点。
        node: RouteNode,
        /// 等待处理的选择阶段。
        stage: RouteStage,
    },
    /// 已到达终局，无后续节点。
    Finished,
}

/// 当前阶段与操作前提不符。查看 [`Self::actual`] 后按当前阶段重新选择。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongRouteStage {
    /// 该入口要求的路线阶段。
    pub expected: RouteStage,
    /// 当前阶段。局面与路线不配对时返回 [`RouteStage::Stale`]。
    pub actual: RouteStage,
}

/// 调用方提供当前节点的结束方式，路线负责确定节点类型。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeOutcome {
    /// 提交普通战斗、遭遇或首领战的实际结果。
    Combat {
        /// 本次尝试的原始胜负，保护效果由结算阶段处理。
        result: NodeResult,
        /// 本次实际进度，取 `0.0..=100.0` 的百分数。
        progress_percent: f64,
    },
    /// 直接按打满奖励关领取，适合已在外部确认完胜的记录。
    RewardClaimed {
        /// 奖励战开战时的金币，用于计息。
        opening_coins: u32,
    },
    /// 按实际胜负和进度结算奖励战。
    RewardBattle {
        /// 本次奖励战的实际胜负，参与完胜判定。
        result: NodeResult,
        /// 奖励战开战时的金币，用于计息。
        opening_coins: u32,
        /// 实际奖励战进度，以 `0.0..=100.0` 的百分数表示。
        progress_percent: f64,
    },
    /// 按茶歇替代节点的规则领取收益。
    TeaBreakClaimed,
}

/// 节点结算未通过的检查。核对当前尝试、节点玩法和战报后再提交。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishNodeError {
    /// 战报与当前路线阶段或局面不匹配。
    WrongStage(WrongRouteStage),
    /// 节点类型、结束方式或提交的战斗明细不符合当前规则。
    InvalidOutcome,
    /// 直接领取奖励或茶歇前，仍有必须完成的备战操作。
    PendingPreparation(StartBattleError),
    /// 进度超出 `0.0..=100.0` 或为非有限值。
    InvalidProgress,
    /// 本次尝试已失效，或编号来自其他签发。应使用当前战斗参数重新取得结果。
    StaleAttempt,
    /// 仍有规则需要本场统计。保留当前尝试、掉落和随机源，补齐统计后可重试。
    MissingBattleStats(session::ReportNeeds),
    /// 场上人数或后台占位超限，或备战溢出区仍有物品或角色。
    OverflowOccupied,
}

/// 开战或跳过节点前需要处理的路线、阵容和待选项问题。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartBattleError {
    /// 当前阶段无法执行本次开战、重入或跳过请求。
    WrongStage(WrongRouteStage),
    /// 当前玩法没有可从此入口开始的战斗。
    NotCombatNode,
    /// 在备战阶段用 RunState::resolve_shop_rewards 结算升级和购买奖励后可重试。
    PendingShopRewards,
    /// 前台没有可参战角色，调整站位后重试。
    EmptyFront,
    /// 场上人数或后台占位超限，或备战溢出区仍有物品或角色。
    OverflowOccupied,
    /// 饮月上场后需要先在备战阶段确定百相共吟。
    MissingImbibitorChoice,
    /// 上场的银狼 LV.999 还有控制台改件待选，或克拉拉还有史瓦罗改装次数。
    MissingCharacterChoice,
    /// 已启用光环的对局需要先确认当前节点的光环。
    MissingSpotlight,
    /// 二极管要求先在两个固定的遭遇难度中选择一个。
    MissingEncounter,
    /// 当前普通战斗由免战牌替换，改用 [RouteProgress::skip_battle]。
    SkipRequired,
    /// 当前节点或免战牌剩余次数不满足跳过条件。
    NotSkippable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnvironmentRoute {
    Standard,
    Trotters(TrotterTheme),
    SupplyBeforeBoss,
    ThirdPlaneEncounters,
    TwoSupplyItems,
    ExtraInvestment(NodeId),
    Quality(QualityRule),
    StrategyMaster,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ScheduledChoice {
    due: usize,
    quality: InvestmentQuality,
    refreshes: [crate::choice::RefreshBudget; 3],
}
/// 选定开局环境后的路线进度。请和同次开局返回的局面一起交给 [`crate::MatchSession::new`]。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteProgress {
    pub(crate) opponents: Option<std::sync::Arc<crate::opponents::Plan>>,
    index: usize,
    stage: RouteStage,
    entered_nodes: usize,
    scheduled_choices: Vec<ScheduledChoice>,
    deferred_choice: Option<(RouteStage, ScheduledChoice)>,
    // 在进入选择时固定本轮品质变化，试抽和刷新共用。
    upgrade_investment: bool,
    // 包含外部回放已发放但没有具体编号的策略。
    master_owned: u32,
    tea_break_claimed: bool,
    early_visit: Option<advance::Advance>,
    coin_blessing: bool,
    environment: EnvironmentRoute,
    // 三个位面的路线固定。每次推进或完成投资都改变步数，重开则改变尝试编号。
    version: (crate::route::session::AttemptId, u32),
    enemy_base: Option<u64>,
    battle_opening_coins: u32,
    reward_from: Option<usize>,
    fury: fury::FuryPlan,
    has_encounters: bool,
}

impl Default for RouteProgress {
    fn default() -> Self {
        Self {
            opponents: None,
            index: 0,
            stage: RouteStage::NodeEntered,
            entered_nodes: 1,
            scheduled_choices: Vec::new(),
            deferred_choice: None,
            upgrade_investment: false,
            master_owned: 0,
            tea_break_claimed: false,
            early_visit: None,
            coin_blessing: false,
            environment: EnvironmentRoute::Standard,
            version: (crate::route::session::AttemptId::initial(None), 0),
            enemy_base: None,
            battle_opening_coins: 0,
            reward_from: None,
            fury: fury::FuryPlan::default(),
            has_encounters: true,
        }
    }
}

impl RouteProgress {
    pub(crate) fn opening(
        run: &mut RunState,
        bonuses: crate::route::OpeningBonuses,
        mut below: impl FnMut(usize) -> usize,
    ) -> Self {
        let mut route = Self {
            environment: run
                .environment()
                .map_or(EnvironmentRoute::Standard, |env| env.route()),
            fury: fury::FuryPlan::draw(run, &mut below),
            has_encounters: run.shop.difficulty().at_least(crate::Difficulty::A2),
            coin_blessing: bonuses.coin_blessing_unlocked && bonuses.cleared_first_plane_last_run,
            ..Self::default()
        };
        route.sync_version(run);
        route.apply_entry(run, &mut below);
        route.deal_shop(run, below);
        route
    }

    /// 本节点由已揭晓的伙伴替换为茶歇。
    pub fn tea_due(&self) -> bool {
        self.companion()
            .is_some_and(|pal| pal.tea(self.current().key))
    }

    /// 返回实际小地图位置及应用本局规则后的节点类型。路线结束后仍可查询最后一格。
    pub fn current(&self) -> RouteNode {
        self.resolve_node(self.index, ROUTE[self.index])
    }

    fn resolve_node(&self, index: usize, mut node: RouteNode) -> RouteNode {
        node.kind = ROUTE[self.template_index(index)].kind;
        // 先决定基础节点，再应用战争边疆等显式改写路线的规则。
        if !self.has_encounters && node.kind == NodeKind::Encounter {
            node.kind = NodeKind::Battle;
        }
        if self.companion().is_some_and(|pal| pal.early(node.plane())) && node.key.1 <= 2 {
            node.investment_on_entry = node.key.1 == 1;
        }
        match self.environment {
            EnvironmentRoute::SupplyBeforeBoss
                if index == self.index
                    && node.kind == NodeKind::Boss
                    && self.stage == RouteStage::SupplyChoice =>
            {
                node.kind = NodeKind::Supply;
            }
            EnvironmentRoute::ExtraInvestment(id) if node.key == id => {
                node.investment_on_entry = true;
            }
            EnvironmentRoute::StrategyMaster if node.key == NodeId(3, 5) => {
                node.investment_on_entry = true;
            }
            EnvironmentRoute::ThirdPlaneEncounters
                if node.kind == NodeKind::Battle && node.plane() == 3 =>
            {
                node.kind = NodeKind::Encounter;
            }
            _ => {}
        }
        if self.reward_from.is_some_and(|start| index >= start)
            && matches!(node.kind, NodeKind::Battle | NodeKind::Encounter)
        {
            node.kind = NodeKind::Reward;
        }
        // 首领前临时补给和首领共用下标。狂化只在进入首领战时生效。
        if node.kind != NodeKind::Supply {
            node.fury = self.marked_state(index);
        }
        node
    }

    /// 105、119 替换当前奖励战的主题，保留奖励节点结算。重开和暂离再入沿用本关主题。
    pub fn trotter_encounter(&self) -> Option<TrotterEncounter> {
        let EnvironmentRoute::Trotters(theme) = self.environment else {
            return None;
        };
        let node = self.current();
        // 4.7 S2 固定路线中 GridFightNodeTemplate 的 ParamList 首项。
        let parameter = match (node.kind, self.current_template()) {
            (NodeKind::Reward, NodeId(1, 1)) => 900,
            (NodeKind::Reward, NodeId(1, 2)) => 901,
            (NodeKind::Reward, NodeId(1, 8)) => 902,
            (NodeKind::Reward, NodeId(2, 6)) => 903,
            (NodeKind::Reward, NodeId(3, 6)) => 904,
            _ => return None,
        };
        Some(TrotterEncounter { theme, parameter })
    }

    /// 有指定件数时，补给候选生成方与领取入口使用同一约束。
    pub fn required_supply_equipment(&self) -> Option<usize> {
        if self.companion().is_some_and(|pal| pal.effect.0 == 109002) && self.plane() == 1 {
            return Some(2);
        }
        (self.environment == EnvironmentRoute::TwoSupplyItems).then_some(2)
    }

    /// 当前节点所在的位面，从 1 开始。结局保留最终节点。
    /// 可用来确定投资、补给和 [session::EncounterPool::pairs] 所用的位面。
    ///
    /// ```
    /// use run_core::route::RouteProgress;
    /// let route = RouteProgress::default();
    /// assert_eq!(route.plane(), 1);
    /// ```
    pub fn plane(&self) -> u8 {
        self.current().plane()
    }

    /// 返回本次操作前应核对的路线阶段。
    pub fn stage(&self) -> RouteStage {
        self.stage
    }

    // 先处理所有离开方式共有的必选事项。只有实际参战才检查阵容和饮月选路。
    fn check_preparation(&self, run: &RunState) -> Result<(), StartBattleError> {
        if run.effects.has_pending_shop_rewards() {
            return Err(StartBattleError::PendingShopRewards);
        }
        if run.pending_spotlight_reselection().is_some() || run.needs_spotlight(self.current()) {
            return Err(StartBattleError::MissingSpotlight);
        }
        Ok(())
    }

    fn skip_due(&self, run: &RunState) -> bool {
        self.current().kind == NodeKind::Battle && run.effects.remaining_battle_skips() > 0
    }

    pub(crate) fn check_skip(&self, run: &RunState) -> Result<(), StartBattleError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        self.require_current(run)
            .map_err(StartBattleError::WrongStage)?;
        if !self.skip_due(run) {
            return Err(StartBattleError::NotSkippable);
        }
        self.check_preparation(run)
    }

    /// 当前普通战斗可立即使用免战牌时返回真。必选光环和待结算商店奖励优先。
    pub fn can_skip_battle(&self, run: &RunState) -> bool {
        self.check_skip(run).is_ok()
    }

    /// 消耗一次免战牌。推进节点计时，不触发参战、胜负、利息、经验、连胜或掉落。
    pub fn skip_battle(
        &mut self,
        run: &mut RunState,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, StartBattleError> {
        self.check_skip(run)?;
        run.effects.use_battle_skip();
        run.traits.close_trailblaze_shop();
        self.enemy_base = None;
        if let Some(gift) = run
            .environment
            .as_mut()
            .and_then(|env| env.advance_countdown(1))
        {
            run.grant_bundle(gift);
        }
        let gold = self.entry_gold(run);
        run.dispatch(RunEvent::NodeSkipped { draw: &mut below });
        Ok(self.enter_next(run, gold, below))
    }

    /// 开始普通战斗、遭遇或首领战，记录用于计息的开战金币。
    pub fn start_battle(&mut self, run: &RunState) -> Result<(), StartBattleError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        if !self.current().is_combat() {
            return Err(StartBattleError::NotCombatNode);
        }
        if self.current().kind == NodeKind::Encounter && run.effects.node().extreme_encounters {
            return Err(StartBattleError::MissingEncounter);
        }
        self.begin_attempt(run)
    }

    /// 打开会直接进入战斗的候选时先检查阵容，保留原始备战状态供修正。
    pub(crate) fn check_attempt(&self, run: &RunState) -> Result<(), StartBattleError> {
        self.require_current(run)
            .map_err(StartBattleError::WrongStage)?;
        self.check_preparation(run)?;
        if self.tea_due() || run.companion.treasury().is_some() {
            return Err(StartBattleError::NotCombatNode);
        }
        if self.skip_due(run) {
            return Err(StartBattleError::SkipRequired);
        }
        if run.has_overflow_occupants() {
            return Err(StartBattleError::OverflowOccupied);
        }
        if run.board.front().iter().all(Option::is_none) {
            return Err(StartBattleError::EmptyFront);
        }
        if run.missing_character_choice() {
            return Err(StartBattleError::MissingCharacterChoice);
        }
        if run.fielded_imbibitor().is_some()
            && !run.imbibitor_is_savior()
            && run.imbibitor_traits().is_empty()
        {
            return Err(StartBattleError::MissingImbibitorChoice);
        }
        Ok(())
    }

    pub(crate) fn begin_attempt(&mut self, run: &RunState) -> Result<(), StartBattleError> {
        self.check_attempt(run)?;
        self.stage = RouteStage::BattleStarted;
        self.battle_opening_coins = run.economy.coins();
        if self.reward_from.is_none()
            && run
                .effects
                .node()
                .route_threshold
                .is_some_and(|n| run.economy.coins() >= u32::from(n))
        {
            self.reward_from = Some(self.index + 1);
        }
        Ok(())
    }

    pub(crate) fn pause_attempt(&mut self) -> Result<(), WrongRouteStage> {
        self.require_stage(RouteStage::BattleStarted)?;
        self.stage = RouteStage::BattlePaused;
        Ok(())
    }

    pub(crate) fn finish_attempt(
        &mut self,
        run: &mut RunState,
        (result, progress): (NodeResult, f64),
        report: session::BattleReport,
        kill_loot: Option<&crate::event::KillLoot>,
        drops: &mut Vec<crate::items::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_stage(RouteStage::BattleStarted)
            .map_err(FinishNodeError::WrongStage)?;
        let outcome = self.battle_outcome(result, progress);
        self.settle_valid_stage(run, outcome, Some(report), kill_loot, drops, below)
    }

    fn battle_outcome(&self, result: NodeResult, progress: f64) -> NodeOutcome {
        if self.current().kind == NodeKind::Reward {
            NodeOutcome::RewardBattle {
                result,
                opening_coins: self.battle_opening_coins,
                progress_percent: progress,
            }
        } else {
            NodeOutcome::Combat {
                result,
                progress_percent: progress,
            }
        }
    }

    /// 已正式进入的节点数，含开局节点，补给不计入。
    pub fn entered_nodes(&self) -> usize {
        self.entered_nodes
    }

    /// 仅推进已由外层结算的节点，不含胜负和进度。环境倒计时须使用 finish_node。
    pub fn complete_node(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_settlement_stage()?;
        self.require_current(run)?;
        Ok(self.advance(run, below))
    }

    pub(crate) fn require_stage(&self, expected: RouteStage) -> Result<(), WrongRouteStage> {
        if self.stage == expected {
            return Ok(());
        }
        Err(WrongRouteStage {
            expected,
            actual: self.stage,
        })
    }

    pub(crate) fn require_current(&self, run: &RunState) -> Result<(), WrongRouteStage> {
        if self.version == Self::version_for(run) {
            return Ok(());
        }
        Err(WrongRouteStage {
            expected: self.stage,
            actual: RouteStage::Stale,
        })
    }

    pub(crate) fn sync_version(&mut self, run: &RunState) {
        self.version = Self::version_for(run);
    }

    fn version_for(run: &RunState) -> (crate::route::session::AttemptId, u32) {
        (run.last_attempt, run.route_step)
    }

    fn record_step(&mut self, run: &mut RunState) {
        run.route_step += 1;
        self.sync_version(run);
    }
}

#[cfg(test)]
mod tests;
