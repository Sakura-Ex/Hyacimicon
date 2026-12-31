//! S2 三个位面的节点顺序与入场选择。

mod advance;
mod battle_effects;
#[cfg(test)]
mod companion_tests;
mod fury;
pub use fury::NodeFury;
pub(crate) mod enemy_difficulty;
pub(crate) mod investment;
pub(crate) use battle_effects::BattleEffects;
pub use battle_effects::FrontDamage;

pub(crate) mod opening;

pub(crate) mod supply;

pub(crate) mod economy;

pub mod session;
use crate::environment::{
    InvestmentChoiceError, InvestmentQuality, InvestmentRequirements, QualityRule,
    TrotterEncounter, TrotterTheme,
};
use crate::event::{BattleOutcome, RunEvent};
use crate::{CompletedNode, NodeResult, NodeSettlement, OrdinaryTimedNodeHpRule, RunState};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Reward,
    Battle,
    Encounter,
    Boss,
    Supply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteNode {
    #[serde(skip)]
    pub(crate) key: NodeId,
    pub id: &'static str,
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

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteStage {
    NodeEntered,
    BattleStarted,
    BattlePaused,
    InvestmentChoice,
    /// 本轮由投资环境指定候选品质，确认前须核对三格。
    QualityInvestmentChoice,
    /// 策略大师三选一。决策会话展示普通候选，外部回放也可提交已知持有数。
    InvestmentGrant,
    /// 从三件进阶装备中确认独家代言。
    EndorsementChoice {
        #[serde(skip)]
        source: crate::InvestmentId,
        options: [u32; 3],
    },
    SupplyChoice,
    Finished,
    /// 只在 WrongRouteStage.actual 中出现，表示局面和路线不配对。
    Stale,
}

/// 路线推进结果。Entered 表示已完成选择和发牌，可以开始备战。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteChange {
    Entered(RouteNode),
    ChoiceRequired { node: RouteNode, stage: RouteStage },
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongRouteStage {
    pub expected: RouteStage,
    pub actual: RouteStage,
}

/// 调用方提供当前节点的结束方式；路线负责确定节点类型。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeOutcome {
    Combat {
        result: NodeResult,
        progress_percent: f64,
    },
    RewardClaimed {
        opening_coins: u32,
    },
    RewardBattle {
        result: NodeResult,
        opening_coins: u32,
        progress_percent: f64,
    },
    TeaBreakClaimed,
}

struct CheckedOutcome {
    outcome: NodeOutcome,
    event: CompletedNode,
    opening_coins: u32,
    health_loss: Option<u32>,
    protected: bool,
    rescue: Option<(crate::EffectHandle, crate::UnitId)>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishNodeError {
    WrongStage(WrongRouteStage),
    InvalidOutcome,
    /// 直接领取奖励或茶歇前，仍有必须完成的备战操作。
    PendingPreparation(StartBattleError),
    InvalidProgress,
    StaleAttempt,
    /// 仍有规则需要本场统计。保留当前尝试、掉落和随机源，补齐统计后可重试。
    MissingBattleStats(session::ReportNeeds),
    /// 场上人数或后台占位超限，或备战溢出区仍有物品或角色。
    OverflowOccupied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartBattleError {
    WrongStage(WrongRouteStage),
    NotCombatNode,
    /// 在备战阶段用 RunState::resolve_shop_rewards 结算升级和购买奖励后可重试。
    PendingShopRewards,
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
/// Route position after the opening environment has been selected.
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
    version: (crate::session::AttemptId, u32),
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
            version: (crate::session::AttemptId::initial(None), 0),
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
        bonuses: crate::OpeningBonuses,
        mut below: impl FnMut(usize) -> usize,
    ) -> Self {
        let mut route = Self {
            environment: run.environment_route(),
            fury: fury::FuryPlan::draw(run, &mut below),
            has_encounters: run.difficulty().at_least(crate::Difficulty::A2),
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

    pub fn stage(&self) -> RouteStage {
        self.stage
    }

    // 先处理所有离开方式共有的必选事项。只有实际参战才检查阵容和饮月选路。
    fn check_preparation(&self, run: &RunState) -> Result<(), StartBattleError> {
        if run.has_pending_shop_rewards() {
            return Err(StartBattleError::PendingShopRewards);
        }
        if run.pending_spotlight_reselection().is_some() || run.needs_spotlight(self.current()) {
            return Err(StartBattleError::MissingSpotlight);
        }
        Ok(())
    }

    fn skip_due(&self, run: &RunState) -> bool {
        self.current().kind == NodeKind::Battle && run.remaining_battle_skips() > 0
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
        run.use_battle_skip();
        run.close_trailblaze_shop();
        self.enemy_base = None;
        if let Some(gift) = run.advance_environment_countdown(1) {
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
        if self.tea_due() || run.treasury().is_some() {
            return Err(StartBattleError::NotCombatNode);
        }
        if self.skip_due(run) {
            return Err(StartBattleError::SkipRequired);
        }
        if run.has_overflow_occupants() {
            return Err(StartBattleError::OverflowOccupied);
        }
        if run.front().iter().all(Option::is_none) {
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
        self.battle_opening_coins = run.coins();
        if self.reward_from.is_none()
            && run
                .effects
                .node()
                .route_threshold
                .is_some_and(|n| run.coins() >= u32::from(n))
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
        drops: &mut Vec<crate::CrystalDrop>,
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

    fn require_settlement_stage(&self) -> Result<(), WrongRouteStage> {
        self.require_stage(if self.current().is_combat() {
            RouteStage::BattleStarted
        } else {
            RouteStage::NodeEntered
        })
    }

    /// 校验结束方式后，一次性发放收益并推进当前路线。
    pub fn finish_node(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(run, outcome, &mut Vec::new(), below)
    }

    /// 在纯运营模拟中附上真实或模拟的战斗明细，计数沿用当前局面。
    pub fn finish_node_with_stats(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        stats: session::BattleStats,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_settlement_stage()
            .map_err(FinishNodeError::WrongStage)?;
        if !matches!(
            outcome,
            NodeOutcome::Combat { .. } | NodeOutcome::RewardBattle { .. }
        ) {
            return Err(FinishNodeError::InvalidOutcome);
        }
        let report = session::BattleReport {
            counters: run.battle_counters,
            stats: Some(stats),
        };
        self.settle_valid_stage(run, outcome, Some(report), None, &mut Vec::new(), below)
    }

    fn finish_with_drops(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_settlement_stage()
            .map_err(FinishNodeError::WrongStage)?;
        self.settle_valid_stage(run, outcome, None, None, drops, below)
    }

    // 提交和查询复用同一份战果检查。到此保留替罪羊、物品和所有战斗计数。
    fn required_stats(&self, run: &RunState) -> currency_wars_rules::investment::ReportNeeds {
        let mut needs = run.required_battle_stats();
        needs.meatball_hits = run.needs_meatball_hits();
        needs.assassin_attacks =
            self.current().kind == NodeKind::Battle && run.has_affix(crate::affix::SQUAD_ASSASSIN);
        if self.index + 1 == ROUTE.len() && run.account.great_victory {
            needs.remaining_av = true;
        }
        needs
    }

    fn check_outcome(
        &self,
        run: &RunState,
        outcome: NodeOutcome,
        report: Option<session::BattleReport>,
    ) -> Result<CheckedOutcome, FinishNodeError> {
        self.require_current(run)
            .map_err(FinishNodeError::WrongStage)?;
        let node = self.current();
        if self.stage == RouteStage::NodeEntered && node.kind == NodeKind::Reward {
            self.check_preparation(run)
                .map_err(FinishNodeError::PendingPreparation)?;
        }
        if (self.tea_due() || run.treasury().is_some()) && outcome != NodeOutcome::TeaBreakClaimed {
            return Err(FinishNodeError::InvalidOutcome);
        }
        if matches!(
            outcome,
            NodeOutcome::RewardClaimed { .. } | NodeOutcome::RewardBattle { .. }
        ) && run.has_overflow_occupants()
        {
            return Err(FinishNodeError::OverflowOccupied);
        }
        // 替罪羊保留原进度供战报校验。先试算胜利，所有可失败的检查通过后才出售。
        let mut outcome = outcome;
        let mut protected = false;
        let rescue = match &mut outcome {
            NodeOutcome::Combat {
                result,
                progress_percent,
            }
            | NodeOutcome::RewardBattle {
                result,
                progress_percent,
                ..
            } if *result == NodeResult::Loss
                && (0.0..=100.0).contains(progress_percent)
                && run.companion.protects() =>
            {
                *result = NodeResult::Win;
                *progress_percent = 100.;
                protected = true;
                None
            }
            NodeOutcome::Combat { result, .. } | NodeOutcome::RewardBattle { result, .. }
                if *result == NodeResult::Loss =>
            {
                run.scapegoat().inspect(|_| *result = NodeResult::Win)
            }
            _ => None,
        };
        let (event, opening_coins, health_loss) = match (node.kind, outcome) {
            (
                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss,
                NodeOutcome::Combat {
                    result,
                    progress_percent,
                },
            ) => {
                if !(0.0..=100.0).contains(&progress_percent) {
                    return Err(FinishNodeError::InvalidProgress);
                }
                (
                    if node.kind == NodeKind::Boss {
                        CompletedNode::Boss(result)
                    } else {
                        CompletedNode::Battle(result)
                    },
                    self.battle_opening_coins,
                    Some(node.hp_loss(progress_percent, run.difficulty())),
                )
            }
            (
                NodeKind::Reward,
                NodeOutcome::RewardBattle {
                    progress_percent, ..
                },
            ) if !(0.0..=100.0).contains(&progress_percent) => {
                return Err(FinishNodeError::InvalidProgress);
            }
            (
                NodeKind::Reward,
                NodeOutcome::RewardClaimed { opening_coins }
                | NodeOutcome::RewardBattle { opening_coins, .. },
            ) => (CompletedNode::Reward(node), opening_coins, Some(0)),
            (NodeKind::Reward, NodeOutcome::TeaBreakClaimed)
                if (self.tea_due()
                    || run.treasury().is_some()
                    || self.opponents.is_none() && !self.tea_break_claimed)
                    && matches!(node.key, NodeId(1, 8) | NodeId(2, 6) | NodeId(3, 6)) =>
            {
                (CompletedNode::TeaBreak, run.coins(), None)
            }
            _ => return Err(FinishNodeError::InvalidOutcome),
        };
        if outcome != NodeOutcome::TeaBreakClaimed {
            let required = self.required_stats(run);
            let stats = report.and_then(|r| r.stats);
            if stats.is_some_and(|s| {
                s.meatball_hits > 20
                    || !required.meatball_hits && s.meatball_hits != 0
                    || !required.assassin_attacks && s.assassin_attacks != 0
            }) {
                return Err(FinishNodeError::InvalidOutcome);
            }
            if stats.is_none() && !required.is_empty() {
                return Err(FinishNodeError::MissingBattleStats(required));
            }
        }
        Ok(CheckedOutcome {
            outcome,
            event,
            opening_coins,
            health_loss,
            protected,
            rescue,
        })
    }

    fn settle_valid_stage(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        report: Option<session::BattleReport>,
        kill_loot: Option<&crate::event::KillLoot>,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        let checked = self.check_outcome(run, outcome, report)?;
        Ok(self.settle_checked(run, checked, report, kill_loot, drops, below))
    }

    fn settle_checked(
        &mut self,
        run: &mut RunState,
        checked: CheckedOutcome,
        report: Option<session::BattleReport>,
        kill_loot: Option<&crate::event::KillLoot>,
        drops: &mut Vec<crate::CrystalDrop>,
        mut below: impl FnMut(usize) -> usize,
    ) -> (NodeSettlement, RouteChange) {
        let CheckedOutcome {
            event,
            opening_coins,
            health_loss,
            outcome,
            protected,
            rescue,
        } = checked;
        let node = self.current();
        let lost_battle = matches!(
            outcome,
            NodeOutcome::Combat {
                result: NodeResult::Loss,
                ..
            } | NodeOutcome::RewardBattle {
                result: NodeResult::Loss,
                ..
            }
        );
        if protected {
            run.companion.protected = true;
        }
        let health_loss = if protected || rescue.is_some() {
            Some(0)
        } else if lost_battle {
            health_loss.map(|amount| {
                amount.saturating_add(u32::from(run.effects.loss_penalty().unwrap_or(0)))
            })
        } else {
            health_loss
        };
        let perfect_battle = rescue.is_none()
            && match outcome {
                NodeOutcome::Combat {
                    result,
                    progress_percent,
                }
                | NodeOutcome::RewardBattle {
                    result,
                    progress_percent,
                    ..
                } => result == NodeResult::Win && progress_percent == 100.0,
                NodeOutcome::RewardClaimed { .. } | NodeOutcome::TeaBreakClaimed => false,
            };
        let steps = 1 + u8::from(perfect_battle);
        let perfect = perfect_battle || matches!(outcome, NodeOutcome::RewardClaimed { .. });
        let wish = (outcome != NodeOutcome::TeaBreakClaimed).then(|| run.wish_gain(perfect));
        let counters = report.map(|r| r.counters);
        let stats = report.and_then(|r| r.stats);
        let mut settlement = run.preview_with_perfect(event, opening_coins, perfect);
        let rewards = stats
            .map(|stats| run.effects.stats_rewards(stats))
            .unwrap_or_default();
        settlement.gold.investment_gold =
            settlement.gold.investment_gold.saturating_add(rewards.gold);
        let played = matches!(
            outcome,
            NodeOutcome::Combat { .. } | NodeOutcome::RewardBattle { .. }
        );
        if played && let Some(stats) = stats {
            if run.has_skill_ticket() {
                settlement.gold.ticket_gold = stats.ticket_gold;
            }
            settlement.trailblaze_power = settlement
                .trailblaze_power
                .saturating_add(run.train_fuel().saturating_mul(stats.train_strikes));
        }
        settlement.shop_xp = settlement.shop_xp.saturating_add(rewards.xp);
        let revival = rewards
            .healing
            .saturating_add(run.battle_healing(event))
            .saturating_add(
                if self.index + 1 == ROUTE.len() && node.kind == NodeKind::Boss {
                    // S2 试算：剩余至少 100 行动值视为一整轮。
                    let great_victory = run.account.great_victory
                        && event == CompletedNode::Boss(NodeResult::Win)
                        && stats.is_some_and(|s| s.remaining_av >= 100);
                    run.effects
                        .final_healing()
                        .saturating_add(40 * u32::from(great_victory))
                } else {
                    0
                },
            );
        let attacks = stats.map_or(0, |s| s.assassin_attacks);
        let health = health_loss.map(|loss| run.preview_combat_health(loss, revival, attacks));
        if let Some(change) = health {
            change.add_rewards(&mut settlement);
        }
        let remaining = health.map(|change| change.remaining);
        // 保险、招财狗和累计扣血读取同一次实际损失，战后回血不撤销扣血事件。
        let loss = health.map_or(0, |change| change.lost);
        if matches!(
            outcome,
            NodeOutcome::Combat {
                result: NodeResult::Win,
                ..
            } | NodeOutcome::RewardBattle {
                result: NodeResult::Win,
                ..
            }
        ) {
            settlement.gold.investment_gold = settlement
                .gold
                .investment_gold
                .saturating_add(run.victory_bonus(loss));
        }
        settlement.gold.investment_gold = settlement
            .gold
            .investment_gold
            .saturating_add(run.effects.loss_gold(loss));
        let finished =
            remaining == Some(0) && (matches!(outcome, NodeOutcome::Combat { .. }) || loss > 0);
        let gift = run.advance_environment_countdown(steps);
        if let Some(counters) = counters {
            run.battle_counters = counters;
        }
        if let Some(change) = health {
            settlement.gold.claims_gold = change.commit(run);
        }
        run.apply_loss_rewards(loss, &mut below);
        if played {
            let outcome = if perfect_battle {
                BattleOutcome::Perfect
            } else if lost_battle {
                BattleOutcome::Loss
            } else {
                BattleOutcome::Win
            };
            run.dispatch(RunEvent::BattleSettled {
                route: self,
                outcome,
                stats,
                kill_loot,
                draw: &mut below,
            });
        }
        run.apply_settlement(event, settlement, perfect);
        run.check_contract(false);
        let multiplier = run.battle_drop_multiplier(node.kind);
        if let Some((handle, unit)) = rescue {
            run.sacrifice_scapegoat(handle, unit);
        }
        run.grant_battle_drops(drops, multiplier);
        if run.account.basic_armament
            && node.plane() < 3
            && event == CompletedNode::Boss(NodeResult::Win)
        {
            run.grant_basic_items(1, &mut below);
        }
        if let Some(points) = wish {
            run.grant_wish(points);
        }
        if let Some(gift) = gift {
            run.grant_bundle(gift);
        }
        self.enemy_base = None;
        if outcome == NodeOutcome::TeaBreakClaimed {
            self.tea_break_claimed = true;
        }
        if !finished {
            run.resolve_shop_rewards(&mut below);
        }
        let next = if finished {
            self.record_step(run);
            self.stage = RouteStage::Finished;
            RouteChange::Finished
        } else {
            self.advance(run, below)
        };
        (settlement, next)
    }

    /// 结算普通战斗、遭遇或首领战，并将调用方传入的晶矿加入待开列表。
    pub fn finish_combat_node(
        &mut self,
        run: &mut RunState,
        result: NodeResult,
        progress_percent: f64,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::Combat {
                result,
                progress_percent,
            },
            drops,
            below,
        )
    }

    /// 领取一次茶歇奖励。拒绝时保留调用方的掉落列表。
    pub fn claim_tea_break(
        &mut self,
        run: &mut RunState,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if self.tea_due() {
            return self.take_tea(run, run.tea_options()[0], drops, below);
        }
        self.settle_valid_stage(run, NodeOutcome::TeaBreakClaimed, None, None, drops, below)
    }

    fn check_mimic(&self, run: &RunState) -> Result<(), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if !run.companion.waiting_for_mimic() || !self.tea_due() {
            return Err(FinishNodeError::InvalidOutcome);
        }
        self.check_outcome(run, NodeOutcome::TeaBreakClaimed, None)
            .map(|_| ())
    }

    fn check_tea(
        &self,
        run: &RunState,
        option: crate::companion::TeaOption,
    ) -> Result<CheckedOutcome, FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        if !self.tea_due()
            || !run.tea_options().contains(&option)
            || (run.companion.waiting_for_mimic() && option == crate::companion::TeaOption::Event)
        {
            return Err(FinishNodeError::InvalidOutcome);
        }
        self.check_outcome(run, NodeOutcome::TeaBreakClaimed, None)
    }

    fn take_tea(
        &mut self,
        run: &mut RunState,
        option: crate::companion::TeaOption,
        drops: &mut Vec<crate::CrystalDrop>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        let mut checked = self.check_tea(run, option)?;
        if matches!(run.companion.effect(), 111006 | 111007)
            && option == crate::companion::TeaOption::Event
        {
            use InvestmentQuality::*;
            self.scheduled_choices.push(ScheduledChoice {
                due: self.entered_nodes + 1,
                quality: [Silver, Gold, Prismatic][below(3)],
                refreshes: [crate::choice::RefreshBudget::new(1); 3],
            });
        }
        if option == crate::companion::TeaOption::Event
            && let Some(swap) = advance::Advance::for_event(run.companion.effect())
        {
            self.early_visit = Some(swap);
        }
        run.tea_event(option, &mut below);
        run.resolve_shop_rewards(&mut below);
        // 茶歇新触发的主角重选属于下一步。利息仍取领完茶歇奖励时的余额。
        checked.opening_coins = run.coins();
        Ok(self.settle_checked(run, checked, None, None, drops, below))
    }

    pub fn finish_reward_battle(
        &mut self,
        run: &mut RunState,
        opening_coins: u32,
        progress_percent: f64,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::RewardBattle {
                result: NodeResult::Win,
                opening_coins,
                progress_percent,
            },
            drops,
            below,
        )
    }

    /// 结算已打满的常规奖励关。成功后按顺序移走本关掉落，保留输入列表的容量。
    pub fn finish_reward_node(
        &mut self,
        run: &mut RunState,
        opening_coins: u32,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_with_drops(
            run,
            NodeOutcome::RewardClaimed { opening_coins },
            drops,
            below,
        )
    }

    /// Counts formal node entries, including the opening node and excluding supplies.
    pub fn entered_nodes(&self) -> usize {
        self.entered_nodes
    }

    /// 将普通投资的基础品质转换为本轮实际品质。固定要求已经包含这次提升。
    pub fn investment_quality(&self, base: InvestmentQuality) -> InvestmentQuality {
        if !self.upgrade_investment {
            return base;
        }
        base.promoted()
    }

    /// 仅在当前投资待选有固定品质要求时返回三格的要求。
    pub fn investment_requirements(&self) -> Option<InvestmentRequirements> {
        if self.stage != RouteStage::QualityInvestmentChoice {
            return None;
        }
        if let Some((_, choice)) = self.deferred_choice {
            return Some(InvestmentRequirements {
                qualities: [self.investment_quality(choice.quality); 3],
                extra_refreshes: 0,
            });
        }
        self.fixed_qualities(self.current().key).map(|mut rule| {
            rule.qualities = rule.qualities.map(|q| self.investment_quality(q));
            rule
        })
    }

    /// 当前追加投资各格的剩余次数。普通投资由菜单计次。
    pub fn fixed_investment_refreshes(&self) -> Option<[u8; 3]> {
        self.deferred_choice
            .map(|(_, rule)| rule.refreshes.map(|budget| budget.remaining() as u8))
    }

    /// 在展示追加投资时按本局解锁条件限制额度。重复调用不会补回次数。
    pub fn apply_investment_refresh_unlock(&mut self, unlocked: bool) {
        if !unlocked && let Some((_, choice)) = &mut self.deferred_choice {
            choice.refreshes = [crate::choice::RefreshBudget::new(0); 3];
        }
    }

    /// 投资策略额外提供的三选一是否用尽刷新次数。
    pub fn investment_refresh_locked(&self) -> bool {
        self.fixed_investment_refreshes() == Some([0; 3])
    }

    /// 校验新候选后扣除指定格的一次刷新。
    pub fn spend_investment_refresh(&mut self, index: usize) -> bool {
        self.deferred_choice
            .as_mut()
            .and_then(|(_, choice)| choice.refreshes.get_mut(index))
            .is_some_and(crate::choice::RefreshBudget::spend)
    }

    fn resolve_choices(
        &mut self,
        run: &mut RunState,
        stage: RouteStage,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        self.stage = stage;
        if stage != RouteStage::SupplyChoice
            && let Some(index) = self
                .scheduled_choices
                .iter()
                .position(|choice| choice.due <= self.entered_nodes)
        {
            let choice = self.scheduled_choices.remove(index);
            self.deferred_choice = Some((stage, choice));
            self.stage = RouteStage::QualityInvestmentChoice;
        }
        let choosing = matches!(
            self.stage,
            RouteStage::InvestmentChoice
                | RouteStage::QualityInvestmentChoice
                | RouteStage::InvestmentGrant
        );
        self.upgrade_investment = choosing && run.effects.upgrade_pending();
        if choosing
            && self.deferred_choice.is_none()
            && let Some(quality) = run.effects.node().auto_investment
        {
            self.grant_random_investment(run, self.investment_quality(quality), &mut below);
            return self.resume_after_investment(run, below);
        }
        if self.stage == RouteStage::NodeEntered {
            self.deal_shop(run, below);
            return RouteChange::Entered(self.current());
        }
        RouteChange::ChoiceRequired {
            node: self.current(),
            stage: self.stage,
        }
    }
    // 仅标准路线原有的三次投资计入，追加选择可能与常规选择发生在同一节点。
    fn regular_investment(&self) -> bool {
        let node = ROUTE[self.index];
        if self.companion().is_some_and(|pal| pal.early(node.plane())) {
            node.key.1 == 1
        } else {
            node.investment_on_entry
        }
    }

    fn record_quality(&self, run: &mut RunState, quality: InvestmentQuality) {
        if self.deferred_choice.is_some() || !self.regular_investment() {
            return;
        }
        let rate = run.difficulty().investment_difficulty_rate();
        let points = match quality {
            InvestmentQuality::Silver => 0,
            InvestmentQuality::Gold => 1,
            InvestmentQuality::Prismatic => 2,
        };
        run.battle_effects.quality_increase = run
            .battle_effects
            .quality_increase
            .saturating_add(points * rate);
    }
    fn reward_acquisition(&mut self, run: &mut RunState, owned_count: Option<u32>) {
        if self.environment == EnvironmentRoute::StrategyMaster {
            let count = owned_count.unwrap_or_else(|| {
                let known = u32::try_from(run.investments().len()).unwrap_or(u32::MAX);
                self.master_owned.saturating_add(1).max(known)
            });
            self.master_owned = count;
            run.credit(count.saturating_mul(2));
        }
    }

    fn resume_after_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        self.record_step(run);
        if std::mem::take(&mut self.upgrade_investment) {
            run.effects.spend_upgrade();
        }
        if matches!(self.stage, RouteStage::EndorsementChoice { .. }) {
            return RouteChange::ChoiceRequired {
                node: self.current(),
                stage: self.stage,
            };
        }
        let stage = self
            .deferred_choice
            .take()
            .map_or(RouteStage::NodeEntered, |(stage, _)| stage);
        self.resolve_choices(run, stage, below)
    }
    fn fixed_qualities(&self, node: NodeId) -> Option<InvestmentRequirements> {
        let node = if self.companion().is_some_and(|pal| pal.early(node.0)) && node.1 == 1 {
            NodeId(node.0, 2)
        } else {
            node
        };
        let base = match self.environment {
            EnvironmentRoute::Quality(rule) => rule.for_node(node),
            _ => None,
        };
        // 泡泡狼暂按一彩两金三选一。先覆盖常规品质，保留环境刷新额度和后续投资升档。
        if self.companion().is_some_and(|pal| pal.hacks_investments()) && self.regular_investment()
        {
            use InvestmentQuality::{Gold, Prismatic};
            return Some(InvestmentRequirements {
                qualities: [Prismatic, Gold, Gold],
                extra_refreshes: base.map_or(0, |rule| rule.extra_refreshes),
            });
        }
        base
    }

    /// 由策略服务传入本次已核对的三个可见选项的实际品质和所选格位。
    pub fn complete_quality_investment(
        &mut self,
        run: &mut RunState,
        qualities: [InvestmentQuality; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        use InvestmentChoiceError::*;
        let Some(required) = self.investment_requirements() else {
            return Err(WrongStage(WrongRouteStage {
                expected: RouteStage::QualityInvestmentChoice,
                actual: self.stage,
            }));
        };
        self.require_current(run).map_err(WrongStage)?;
        if choice >= qualities.len() {
            return Err(InvalidChoice);
        }
        for (index, (expected, actual)) in required.qualities.into_iter().zip(qualities).enumerate()
        {
            if actual != expected {
                return Err(WrongQuality {
                    index,
                    expected,
                    actual,
                });
            }
        }
        self.record_quality(run, qualities[choice]);
        self.reward_acquisition(run, None);
        Ok(self.resume_after_investment(run, below))
    }

    /// 外部已应用所选策略，继续本轮尚未完成的选择或发牌。
    pub fn complete_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentChoice)?;
        self.require_current(run)?;
        Ok(self.resume_after_investment(run, below))
    }

    /// 147 的计奖策略数由策略服务按实际获得结果提供。不能按第几次选择推算。
    pub fn complete_counted_investment(
        &mut self,
        run: &mut RunState,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentGrant)?;
        self.require_current(run)?;
        self.reward_acquisition(run, Some(owned_count));
        Ok(self.resume_after_investment(run, below))
    }

    /// 传入已扣除投资减项的可见候选。发放所选组及投资追加的组后进入正式节点。
    pub fn take_supply(
        &mut self,
        run: &mut RunState,
        options: &[crate::SupplyOption<'_>],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, crate::TakeSupplyError> {
        use crate::TakeSupplyError;
        self.require_stage(RouteStage::SupplyChoice)
            .map_err(TakeSupplyError::WrongStage)?;
        self.require_current(run)
            .map_err(TakeSupplyError::WrongStage)?;
        if choice >= options.len() {
            return Err(TakeSupplyError::InvalidChoice);
        }
        self.check_supply_options(run, options, Some(choice))?;
        Ok(self.grant_supply(run, choice, options.len(), |i| options[i], below))
    }

    // 完整呈现候选时检查全部角色和装备。外部回放可沿用自有的装备目录。
    fn check_supply_options(
        &self,
        run: &RunState,
        options: &[crate::SupplyOption<'_>],
        choice: Option<usize>,
    ) -> Result<(), crate::TakeSupplyError> {
        use crate::TakeSupplyError;
        // 回放可以少于满解锁组数，不能把本屏隐藏的选项一并发放。
        if options.is_empty() || options.len() > run.supply_group_count(run.account.extra_supply) {
            return Err(TakeSupplyError::InvalidChoice);
        }
        let required = self.required_supply_equipment();
        let extra = run.effects.extra_supply() || run.remaining_full_supplies() > 0;
        for (index, group) in options.iter().enumerate() {
            if (choice.is_none_or(|i| i == index) || extra)
                && group.character.index() >= run.catalog().tier_range(4).end
            {
                return Err(TakeSupplyError::UnknownCharacter(group.character));
            }
            if let Some(expected) = required
                && group.equipment.len() != expected
            {
                return Err(TakeSupplyError::InvalidEquipmentCount {
                    index,
                    expected,
                    actual: group.equipment.len(),
                });
            }
            if choice.is_none()
                && let Some(&id) = group.equipment.iter().find(|&&id| {
                    !(run.items.knows_equipment(id)
                        || (run.account.diamond_supply
                            && self.plane() == 3
                            && id == crate::items::WEALTH_DIAMOND))
                })
            {
                return Err(TakeSupplyError::UnknownEquipment(id));
            }
        }
        Ok(())
    }

    fn grant_supply<'a>(
        &mut self,
        run: &mut RunState,
        choice: usize,
        count: usize,
        at: impl Fn(usize) -> crate::SupplyOption<'a>,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        at(choice).grant(run);
        if run.remaining_full_supplies() > 0 {
            for index in 0..count {
                if index != choice {
                    at(index).grant(run);
                }
            }
        } else if run.effects.extra_supply() && count > 1 {
            let index = below(count - 1);
            at(index + usize::from(index >= choice)).grant(run);
        }
        self.advance(run, below)
    }

    /// 外部已校验补给候选并发放本轮奖励后，只推进路线。由本模块发放时使用 take_supply。
    pub fn complete_supply(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::SupplyChoice)?;
        self.require_current(run)?;
        Ok(self.advance(run, below))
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

    fn version_for(run: &RunState) -> (crate::session::AttemptId, u32) {
        (run.last_attempt, run.route_step)
    }

    fn record_step(&mut self, run: &mut RunState) {
        run.route_step += 1;
        self.sync_version(run);
    }

    /// 到期付款、赛飞儿与投资的入场金币。招募返金在实际获得角色时结算。
    fn entry_gold(&self, run: &RunState) -> u32 {
        let node = self.next_entry();
        // 额外的首领前补给也算补给阶段，在最后一次打开选择界面时发放。
        let final_kind = if self.environment == EnvironmentRoute::SupplyBeforeBoss {
            NodeKind::Boss
        } else {
            NodeKind::Supply
        };
        let final_supply = self
            .future_nodes()
            .next()
            .is_some_and(|next| next.plane() == 3 && next.kind == final_kind);
        let boss = node.filter(|n| n.kind == NodeKind::Boss);
        let mut direct = run.effects.entry_gold(
            boss.is_some(),
            final_supply,
            self.stage != RouteStage::SupplyChoice,
        );
        if boss.is_some() {
            direct = direct.saturating_add(run.cipher_gold(run.cipher_coins()));
        }
        direct
    }

    /// 补给与首领共用下标。投资在入场之后选择，补给仍在入场之前领取。
    fn next_entry(&self) -> Option<RouteNode> {
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return Some(ROUTE[self.index]);
        }
        let node = self.future_nodes().next()?;
        if node.kind == NodeKind::Supply
            || (node.kind == NodeKind::Boss
                && self.environment == EnvironmentRoute::SupplyBeforeBoss)
        {
            return None;
        }
        Some(node)
    }

    fn advance(
        &mut self,
        run: &mut RunState,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        let entry_gold = self.entry_gold(run);
        if self.stage != RouteStage::SupplyChoice {
            run.dispatch(RunEvent::NodeCompleted {
                kind: self.current().kind,
                draw: &mut below,
            });
        } else {
            run.dispatch(RunEvent::SupplyTaken);
        }
        self.enter_next(run, entry_gold, below)
    }

    fn enter_next(
        &mut self,
        run: &mut RunState,
        entry_gold: u32,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        run.credit(entry_gold);
        self.record_step(run);
        // 额外补给和首领共用一个位置。末关也要先进入首领战，再判断路线结束。
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return self.enter(run, RouteStage::NodeEntered, below);
        }
        if self.index + 1 == ROUTE.len() {
            self.stage = RouteStage::Finished;
            return RouteChange::Finished;
        }

        self.index += 1;
        let node = self.current();
        run.companion.set_plane(node.plane());
        let stage = match node.kind {
            NodeKind::Boss if self.environment == EnvironmentRoute::SupplyBeforeBoss => {
                RouteStage::SupplyChoice
            }
            NodeKind::Supply => RouteStage::SupplyChoice,
            _ if node.investment_on_entry && self.fixed_qualities(node.key).is_some() => {
                RouteStage::QualityInvestmentChoice
            }
            _ if node.investment_on_entry
                && self.environment == EnvironmentRoute::StrategyMaster =>
            {
                RouteStage::InvestmentGrant
            }
            _ if node.investment_on_entry => RouteStage::InvestmentChoice,
            _ => RouteStage::NodeEntered,
        };
        self.enter(run, stage, below)
    }

    fn enter(
        &mut self,
        run: &mut RunState,
        stage: RouteStage,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        if self.at_early_supply() {
            // 提前补给允许回到备战，先重置本位面合成机会和资源。正式入场留给下一格。
            run.prepare_first_craft(&mut below);
            run.enter_plane(self.plane(), self.coin_blessing, &mut below);
            run.resolve_shop_rewards(&mut below);
        }
        if stage != RouteStage::SupplyChoice {
            self.stage = stage;
            self.entered_nodes += 1;
            self.apply_entry(run, &mut below);
        }
        self.resolve_choices(run, stage, below)
    }

    fn apply_entry(&self, run: &mut RunState, mut below: impl FnMut(usize) -> usize) {
        if self.current().key.1 == 1 {
            run.prepare_first_craft(&mut below);
        }
        run.begin_contract(&mut below);
        run.enter_companion(self.current(), &mut below);
        let draw = &mut below;
        run.dispatch(RunEvent::NodeEntered {
            node: self.current(),
            number: self.entered_nodes,
            coin_blessing: self.coin_blessing,
            draw,
        });
    }

    // 所有追加选择完成后再发牌，刚选的商店规则参与本次刷新。
    fn deal_shop(&self, run: &mut RunState, mut below: impl FnMut(usize) -> usize) {
        run.roll_dice_gear(&mut below);
        if let Some(rule) = run.effects.take_curated_shop(self.first_shop()) {
            run.open_curated_shop(rule, below);
        } else {
            run.shop_for_march(&mut below);
            run.automatic_deal(true, below);
        }
    }
}

#[cfg(test)]
mod settlement_tests {
    use super::*;

    #[test]
    fn only_front_presence_is_required_within_the_shared_population_limit() {
        use crate::{Layout, Position::*, PositionError, Unit};
        let mut run = RunState::empty(
            Layout {
                field: 13,
                bench: 9,
                offers: 0,
            },
            crate::tests::fixtures(),
        );
        run.set_shop_progress(3, 0);
        assert_eq!((run.front().len(), run.back().len()), (4, 6));
        for i in 0..4 {
            let id = run.insert_unit(Unit {
                character: crate::tests::character(i),
                stars: 1,
            });
            run.set_position(if i < 3 { Field(i + 4) } else { Bench(0) }, Some(id))
                .unwrap();
        }
        let mut route = RouteProgress {
            index: 2,
            ..Default::default()
        };
        assert_eq!(route.start_battle(&run), Err(StartBattleError::EmptyFront));
        assert_eq!(
            run.swap_positions(Bench(0), Field(0)),
            Err(PositionError::PopulationFull)
        );
        run.swap_positions(Field(4), Bench(0)).unwrap();
        run.swap_positions(Field(4), Field(0)).unwrap();
        assert_eq!(
            run.swap_positions(Field(0), Field(10)),
            Err(PositionError::LockedFieldSlot)
        );
        run.add_shop_xp(4);
        run.swap_positions(Bench(0), Field(4)).unwrap();
        assert!(run.set_extra_population(1));
        assert_eq!((run.population_limit(), run.back().len()), (5, 7));
        run.swap_positions(Field(4), Field(10)).unwrap();
        assert!(run.set_extra_population(0));
        assert_eq!(run.back().len(), 6);
        assert_eq!(run.field().iter().flatten().count(), 4);
        route.start_battle(&run).unwrap();
    }

    #[test]
    fn blessing_follows_final_drops_on_every_plane_and_pays_only_on_open() {
        use crate::{CrystalDrop, CrystalQuality, Health, OpeningBonuses};
        for unlocked in [false, true] {
            for cleared in [false, true] {
                let mut run = crate::tests::state();
                run.set_health(Health {
                    current: 100,
                    maximum: 100,
                });
                let front = run.insert_unit(crate::Unit {
                    character: crate::tests::character(0),
                    stars: 1,
                });
                run.set_position(crate::Position::Field(0), Some(front))
                    .unwrap();
                let mut route = RouteProgress::opening(
                    &mut run,
                    OpeningBonuses {
                        coin_blessing_unlocked: unlocked,
                        cleared_first_plane_last_run: cleared,
                    },
                    |_| 0,
                );
                for index in [0, 9, 16] {
                    if index > 0 {
                        route.index = index - 1;
                        route.stage = RouteStage::BattleStarted;
                        let mut drops = vec![CrystalDrop {
                            quality: CrystalQuality::Gold,
                            contents: Box::default(),
                        }];
                        route
                            .finish_combat_node(&mut run, NodeResult::Win, 100.0, &mut drops, |_| 0)
                            .unwrap();
                        let (id, quality) = run.pending_crystals().next().unwrap();
                        assert_eq!(quality, CrystalQuality::Gold);
                        run.open_crystal(id).unwrap();
                    }
                    assert_eq!(route.current(), ROUTE[index]);
                    assert_eq!(
                        run.pending_crystals().len(),
                        usize::from(unlocked && cleared)
                    );
                    if unlocked && cleared {
                        let before = run.coins();
                        let (id, quality) = run.pending_crystals().next().unwrap();
                        assert_eq!(quality, CrystalQuality::White);
                        run.open_crystal(id).unwrap();
                        assert_eq!(run.coins(), before + 2);
                    }
                    if route.current().is_combat() {
                        route.start_battle(&run).unwrap();
                    }
                    route.complete_node(&mut run, |_| 0).unwrap();
                    assert_eq!(run.pending_crystals().len(), 0);
                }
            }
        }
    }

    #[test]
    fn combat_requires_empty_overflow_and_allows_a_full_bench() {
        use crate::{BenchOccupant, CrystalQuality, CrystalReward, EquipmentBoxKind, Position};
        let character = crate::tests::character(0);
        for excess in [
            CrystalReward::Character(character),
            CrystalReward::Box(EquipmentBoxKind::Basic),
        ] {
            let mut run = crate::tests::state();
            crate::tests::place_front(&mut run);
            let mut route = RouteProgress::default();
            assert_eq!(
                route.start_battle(&run),
                Err(StartBattleError::NotCombatNode)
            );
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_investment(&mut run, |_| 0).unwrap();
            let box_reward = CrystalReward::Box(EquipmentBoxKind::Basic);
            let crystal = run.add_crystal(
                CrystalQuality::Gold,
                [
                    CrystalReward::Character(crate::tests::character(1)),
                    box_reward,
                    excess,
                ],
            );
            run.open_crystal(crystal).unwrap();
            assert_eq!(
                route.start_battle(&run),
                Err(StartBattleError::OverflowOccupied)
            );
            assert_eq!(route.stage(), RouteStage::NodeEntered);
            assert!(route.complete_node(&mut run, |_| 0).is_err());
            assert!(matches!(
                route.finish_node(
                    &mut run,
                    NodeOutcome::Combat {
                        result: NodeResult::Win,
                        progress_percent: 100.0,
                    },
                    |_| 0
                ),
                Err(FinishNodeError::WrongStage(_))
            ));
            match run.overflow()[0].unwrap() {
                BenchOccupant::Unit(id) => {
                    run.sell_unit(id);
                }
                BenchOccupant::Box(_) => {
                    let id = run.bench()[0].unwrap().unit().unwrap();
                    run.swap_positions(Position::Overflow(0), Position::Bench(0))
                        .unwrap();
                    run.sell_unit(id);
                }
            }
            assert!(run.bench().iter().all(Option::is_some));
            assert_eq!(route.start_battle(&run), Ok(()));
            assert_eq!(route.stage(), RouteStage::BattleStarted);
        }
    }

    #[test]
    fn combat_drops_wait_for_success_and_remain_unopened() {
        use crate::{CrystalDrop, CrystalQuality, CrystalReward, Health};

        for (index, result, progress) in [
            (2, NodeResult::Win, 100.0),
            (6, NodeResult::Loss, 50.0),
            (8, NodeResult::Loss, 0.0),
        ] {
            let mut run = crate::tests::state();
            run.set_health(Health {
                current: 20,
                maximum: 100,
            });
            crate::tests::place_front(&mut run);
            let mut route = RouteProgress {
                index,
                ..Default::default()
            };
            let prior = run.add_crystal(CrystalQuality::White, []);
            let mut drops = vec![
                CrystalDrop {
                    quality: CrystalQuality::Gold,
                    contents: [CrystalReward::Coins(12)].into(),
                },
                CrystalDrop {
                    quality: CrystalQuality::Blue,
                    contents: [CrystalReward::Equipment(7)].into(),
                },
            ];
            let expected = drops.clone();
            assert!(matches!(
                route.finish_combat_node(&mut run, result, progress, &mut drops, |_| 0),
                Err(FinishNodeError::WrongStage(_))
            ));
            route.start_battle(&run).unwrap();
            assert_eq!(
                route.finish_combat_node(&mut run, result, 101.0, &mut drops, |_| 0),
                Err(FinishNodeError::InvalidProgress)
            );
            assert_eq!(drops, expected);
            assert_eq!(run.pending_crystals().len(), 1);
            let (paid, change) = route
                .finish_combat_node(&mut run, result, progress, &mut drops, |_| 0)
                .unwrap();
            assert_eq!(change == RouteChange::Finished, index == 8);
            assert!(drops.is_empty());
            assert_eq!(run.coins(), paid.gold.total());
            assert!(run.equipment().is_empty());
            let pending: Vec<_> = run.pending_crystals().collect();
            assert_eq!(pending[0], (prior, CrystalQuality::White));
            assert_eq!(
                pending.iter().map(|entry| entry.1).collect::<Vec<_>>(),
                [
                    CrystalQuality::White,
                    CrystalQuality::Gold,
                    CrystalQuality::Blue
                ]
            );
            run.open_crystal(pending[1].0).unwrap();
            assert_eq!(run.coins(), paid.gold.total() + 12);
        }
    }

    #[test]
    fn reward_crystals_survive_rejected_settlement_and_wait_for_bench_space() {
        use crate::{CrystalDrop, CrystalQuality, CrystalReward, Position, Unit};
        let mut run = crate::tests::state();
        let mut route = RouteProgress::default();
        let unit = Unit {
            character: crate::tests::character(0),
            stars: 1,
        };
        let bench = [0, 1].map(|slot| {
            let id = run.insert_unit(unit);
            run.set_position(Position::Bench(slot), Some(id)).unwrap();
            id
        });
        let extra = run.insert_unit(unit);
        let pos = run.board.reward_position();
        run.set_position(pos, Some(extra)).unwrap();
        let mut drops = vec![
            CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: [CrystalReward::Coins(9)].into(),
            },
            CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: [CrystalReward::Equipment(3)].into(),
            },
        ];
        let expected = drops.clone();
        assert_eq!(
            route.finish_reward_node(&mut run, 0, &mut drops, |_| 0),
            Err(FinishNodeError::OverflowOccupied)
        );
        assert_eq!(drops, expected);
        assert_eq!(run.pending_crystals().len(), 0);
        assert_eq!(route.current().id, "1-1");
        run.sell_unit(extra);
        let coins = run.coins();
        let (_, next) = route
            .finish_reward_node(&mut run, coins, &mut drops, |_| 0)
            .unwrap();
        assert_eq!(next, RouteChange::Entered(ROUTE[1]));
        assert!(drops.is_empty());
        assert_eq!(run.coins(), coins + 3);
        let minerals: Vec<_> = run.pending_crystals().collect();
        assert_eq!(
            minerals
                .iter()
                .map(|&(_, quality)| quality)
                .collect::<Vec<_>>(),
            [CrystalQuality::Blue, CrystalQuality::Gold]
        );
        assert!(run.open_crystal(minerals[0].0).is_none());
        route
            .finish_reward_node(&mut run, coins + 3, &mut drops, |_| 0)
            .unwrap();
        assert_eq!(run.pending_crystals().len(), 2);
        run.sell_unit(bench[0]);
        let before_open = run.coins();
        run.open_crystal(minerals[0].0).unwrap();
        assert_eq!(run.coins(), before_open + 9);
        assert!(run.open_crystal(minerals[0].0).is_none());
        assert!(run.equipment().is_empty());
        run.open_crystal(minerals[1].0).unwrap();
        assert_eq!(run.equipment()[0].definition_id, 3);
    }

    #[test]
    fn locked_partial_shop_keeps_empty_slots_across_supply() {
        use crate::{CardPool, Health, Layout, Position, SupplyOption, Unit};
        let pool = CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
        let offered = pool.character_id(1, 0);
        let other = pool.character_id(1, 1);
        let mut run = RunState::with_card_pool(
            Layout {
                field: 10,
                bench: 9,
                offers: 5,
            },
            pool,
        );
        run.set_shop_progress(3, 0);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        run.set_coins(20);
        let front = run.insert_unit(Unit {
            character: other,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(front)).unwrap();
        let mut route = RouteProgress {
            index: 3,
            ..Default::default()
        };
        run.refresh_shop(|_| 0);
        run.buy_shop_offer(0).unwrap();
        run.buy_shop_offer(3).unwrap();
        run.set_shop_locked(true);
        let expected = [None, Some(offered), Some(offered), None, Some(offered)];
        assert_eq!(run.offers(), expected);
        route.start_battle(&run).unwrap();
        route
            .finish_combat_node(
                &mut run,
                NodeResult::Win,
                100.0,
                &mut vec![],
                |_| unreachable!(),
            )
            .unwrap();
        assert_eq!(route.current().id, "1-5");
        assert!(run.shop_locked());
        assert_eq!(run.offers(), expected);
        let options = [SupplyOption {
            character: other,
            equipment: &[],
        }];
        route
            .take_supply(&mut run, &options, 0, |_| unreachable!())
            .unwrap();
        assert_eq!(route.current().id, "1-6");
        assert!(!run.shop_locked());
        assert_eq!(run.offers(), expected);
        assert_eq!(run.card_pool().unwrap().remaining(offered), 25);
        assert_eq!(run.card_pool().unwrap().remaining(other), 28);
    }

    #[test]
    fn shop_draws_once_on_entry_after_investment_or_supply() {
        use crate::{CardPool, Layout, SupplyOption};
        for locked in [false, true] {
            let pool = CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
            let first = pool.character_id(1, 0);
            let last = pool.character_id(1, 1);
            let mut run = RunState::with_card_pool(
                Layout {
                    field: 1,
                    bench: 1,
                    offers: 1,
                },
                pool,
            );
            run.set_health(crate::Health {
                current: 100,
                maximum: 100,
            });
            let front = run.insert_unit(crate::Unit {
                character: first,
                stars: 1,
            });
            run.set_position(crate::Position::Field(0), Some(front))
                .unwrap();
            let mut route = RouteProgress::default();
            let mut draws = 0;
            route
                .finish_node(
                    &mut run,
                    NodeOutcome::RewardClaimed { opening_coins: 0 },
                    |_| {
                        draws += 1;
                        0
                    },
                )
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-2", 2));
            route
                .finish_node(
                    &mut run,
                    NodeOutcome::RewardClaimed { opening_coins: 0 },
                    |_| panic!("investment pending"),
                )
                .unwrap();
            route
                .complete_investment(&mut run, |_| {
                    draws += 1;
                    0
                })
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-3", 4));
            let win = NodeOutcome::Combat {
                result: NodeResult::Win,
                progress_percent: 100.0,
            };
            route.start_battle(&run).unwrap();
            route
                .finish_node(&mut run, win, |_| {
                    draws += 1;
                    0
                })
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-4", 6));
            run.set_shop_locked(locked);
            route.start_battle(&run).unwrap();
            route
                .finish_node(&mut run, win, |_| panic!("supply pending"))
                .unwrap();
            assert_eq!((route.current().id, run.shop_locked()), ("1-5", locked));
            assert_eq!(run.offers(), &[Some(first)]);
            let coins = run.coins();
            let option = SupplyOption {
                character: first,
                equipment: &[],
            };
            route
                .take_supply(&mut run, &[option], 0, |n| {
                    draws += 1;
                    n - 1
                })
                .unwrap();
            assert_eq!(
                (route.current().id, run.coins(), run.shop_locked()),
                ("1-6", coins, false)
            );
            let (expected_draws, offer, last_stock) = if locked {
                (6, first, 30)
            } else {
                (8, last, 29)
            };
            assert_eq!(draws, expected_draws);
            assert_eq!(run.offers(), &[Some(offer)]);
            assert_eq!(run.card_pool().unwrap().remaining(last), last_stock);
        }
    }

    #[test]
    fn combat_writes_hp_and_ends_the_route_at_zero() {
        for (hp, progress, after) in [(12, 85.0, 5), (7, 85.01, 1), (7, 85.0, 0), (7, 100.0, 7)] {
            let mut run = crate::tests::state();
            run.set_health(crate::Health {
                current: hp,
                maximum: 100,
            });
            crate::tests::place_front(&mut run);
            let mut route = RouteProgress::default();
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_investment(&mut run, |_| 0).unwrap();
            route.start_battle(&run).unwrap();
            let (_, change) = route
                .finish_node(
                    &mut run,
                    NodeOutcome::Combat {
                        result: if progress == 100.0 {
                            NodeResult::Win
                        } else {
                            NodeResult::Loss
                        },
                        progress_percent: progress,
                    },
                    |_| 0,
                )
                .unwrap();
            assert_eq!(run.health().current, after);
            if after == 0 {
                assert_eq!(
                    (change, route.stage()),
                    (RouteChange::Finished, RouteStage::Finished)
                );
            } else {
                assert_eq!(change, RouteChange::Entered(ROUTE[3]));
            }
        }
    }

    #[test]
    fn final_boss_recovery_needs_a_full_round_and_victory() {
        for (unlocked, av, result, expected) in [
            (true, 99, NodeResult::Win, 35),
            (true, 100, NodeResult::Win, 75),
            (true, 100, NodeResult::Loss, 35),
            (false, 100, NodeResult::Win, 35),
        ] {
            let mut run = crate::tests::state();
            run.account.great_victory = unlocked;
            run.set_health(crate::Health {
                current: 35,
                maximum: 100,
            });
            crate::tests::place_front(&mut run);
            let mut route = RouteProgress {
                index: ROUTE.len() - 1,
                ..Default::default()
            };
            assert_eq!(route.required_stats(&run).remaining_av, unlocked);
            route.start_battle(&run).unwrap();
            route
                .finish_node_with_stats(
                    &mut run,
                    NodeOutcome::Combat {
                        result,
                        progress_percent: 100.0,
                    },
                    session::BattleStats {
                        remaining_av: av,
                        ..Default::default()
                    },
                    |_| 0,
                )
                .unwrap();
            assert_eq!(run.health().current, expected);
        }
    }

    #[test]
    fn claims_pay_once_on_crossing_before_healing() {
        let mut run = crate::tests::state();
        run.account.claims_business = true;
        run.set_health(crate::Health {
            current: 55,
            maximum: 100,
        });
        assert_eq!(run.preview_combat_health(5, 0, 0).commit(&mut run), 0);
        assert_eq!(run.preview_combat_health(1, 5, 0).commit(&mut run), 5);
        assert_eq!(run.health().current, 54);
        assert_eq!(run.preview_combat_health(6, 0, 0).commit(&mut run), 0);
    }

    fn first_silver(run: &mut RunState, selected: u32) -> RouteProgress {
        let mut route = RouteProgress {
            index: 2,
            stage: RouteStage::InvestmentChoice,
            ..Default::default()
        };
        route.sync_version(run);
        let options =
            [selected, 100101, 100201].map(|id| crate::InvestmentId::from_id(id).unwrap());
        route.take_investment(run, options, 0, |_| 0).unwrap();
        route
    }

    fn insurance_run() -> RunState {
        use crate::{EquipmentCatalog, Health, ReforgePool};

        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [],
                ReforgePool::new(vec![1, 2, 3, 4], vec![], vec![], vec![], [10, 11]),
                Default::default(),
            )
            .into(),
        );
        run.set_health(Health {
            current: 60,
            maximum: 80,
        });
        run.set_health_bonuses(true, false);
        crate::tests::place_front(&mut run);
        run
    }

    #[test]
    fn insurance_uses_actual_damage_capped_at_pre_hit_health_before_lethal_protection() {
        use crate::{Health, NodeResult};
        for (hp, gold) in [(19, 0), (20, 5)] {
            let mut lethal = insurance_run();
            lethal.set_health(Health {
                current: hp,
                maximum: 80,
            });
            lethal.set_health_bonuses(false, true);
            lethal.set_investment_loss_multiplier(2);
            let mut route = first_silver(&mut lethal, 130501);
            route.start_battle(&lethal).unwrap();
            let (settled, _) = route
                .finish_combat_node(&mut lethal, NodeResult::Loss, 0., &mut vec![], |_| 0)
                .unwrap();
            assert_eq!(
                (lethal.health().current, lethal.insurance_available()),
                (1, false)
            );
            assert_eq!(lethal.cumulative_health_loss, hp);
            assert_eq!(settled.gold.investment_gold, gold);
            assert_eq!(lethal.equipment().len(), usize::from(gold != 0));
        }
    }

    #[test]
    fn insurance_counts_damage_before_long_campaign_and_does_not_pay_on_rejection() {
        use crate::NodeResult;
        let mut run = insurance_run();
        let mut route = first_silver(&mut run, 130501);
        for (hp, lost, gold) in [(52, 10, 0), (44, 20, 5)] {
            route.start_battle(&run).unwrap();
            let before = (run.health(), run.coins(), run.cumulative_health_loss);
            assert!(
                route
                    .finish_combat_node(
                        &mut run,
                        NodeResult::Loss,
                        101.,
                        &mut vec![],
                        |_| unreachable!()
                    )
                    .is_err()
            );
            assert_eq!(
                (run.health(), run.coins(), run.cumulative_health_loss),
                before
            );
            assert!(run.equipment().is_empty());
            let (settled, _) = route
                .finish_combat_node(&mut run, NodeResult::Loss, 50., &mut vec![], |_| 0)
                .unwrap();
            assert_eq!(run.health().current, hp);
            assert_eq!(run.cumulative_health_loss, lost);
            assert_eq!(settled.gold.investment_gold, gold);
        }
        assert_eq!(run.equipment().len(), 1);
        assert_eq!(run.effects.loss_gold(19), 0);
        assert_eq!(run.effects.loss_gold(20), 5);
    }

    #[test]
    fn lucky_dog_requires_no_health_loss_even_if_a_victory_recovered_every_point() {
        use crate::{Health, Layout, NodeResult, route::NodeOutcome, session::BattleStats};
        for (progress_percent, lost, gold) in [(100., 0, 1), (50., 25, 0)] {
            let mut run = RunState::empty(
                Layout {
                    field: 6,
                    bench: 3,
                    offers: 0,
                },
                crate::tests::fixtures(),
            );
            run.account.great_victory = true;
            run.set_health(Health {
                current: 80,
                maximum: 80,
            });
            crate::tests::place_front(&mut run);
            let mut route = first_silver(&mut run, 103501);
            assert_eq!(run.peppy_count(), 1);
            route.index = crate::route::ROUTE.len() - 1;
            route.start_battle(&run).unwrap();
            let (settled, _) = route
                .finish_node_with_stats(
                    &mut run,
                    NodeOutcome::Combat {
                        result: NodeResult::Win,
                        progress_percent,
                    },
                    BattleStats {
                        remaining_av: 100,
                        ..Default::default()
                    },
                    |_| 0,
                )
                .unwrap();
            assert_eq!(run.health().current, 80);
            assert_eq!(run.cumulative_health_loss, lost);
            assert_eq!(settled.gold.investment_gold, gold);
        }
    }

    #[test]
    fn insurance_is_spent_only_after_healing_and_only_once() {
        let mut run = crate::tests::state();
        run.set_health(crate::Health {
            current: 5,
            maximum: 10,
        });
        run.set_health_bonuses(true, true);
        run.set_investment_loss_multiplier(2);
        run.preview_combat_health(3, 0, 0).commit(&mut run);
        assert_eq!((run.health().current, run.insurance_available()), (1, true));
        run.preview_combat_health(3, 0, 0).commit(&mut run);
        assert_eq!(
            (run.health().current, run.insurance_available()),
            (1, false)
        );
        run.preview_combat_health(3, 0, 0).commit(&mut run);
        assert_eq!(run.health().current, 0);
    }

    #[test]
    fn assassin_loss_is_flat_even_with_an_investment_and_precedes_healing_and_insurance() {
        let mut run = crate::simulation::s2_fixture();
        run.set_investment_loss_multiplier(2);
        run.set_health_bonuses(true, true);
        let _ = run.preview_combat_health(5, 0, 3).commit(&mut run);
        assert_eq!(run.health().current, 86);
        let _ = run.preview_combat_health(0, 0, 43).commit(&mut run);
        assert_eq!(run.health().current, 2);
        assert!(run.insurance_available());
        let _ = run.preview_combat_health(0, 0, 2).commit(&mut run);
        assert_eq!(run.health().current, 1);
        assert!(!run.insurance_available());
        let _ = run.preview_combat_health(0, 0, u32::MAX).commit(&mut run);
        assert_eq!(run.health().current, 0);
    }

    #[test]
    fn plane_rates_and_special_node_thresholds_use_actual_progress() {
        use crate::Difficulty as D;
        assert_eq!(ROUTE[6].hp_loss(24.99, D::A3), 13);
        assert_eq!(ROUTE[6].hp_loss(24.99, D::A4), 26);
        assert_eq!(ROUTE[6].hp_loss(25.0, D::A4), 13);
        assert_eq!(ROUTE[8].hp_loss(32.99, D::A2), 17);
        assert_eq!(ROUTE[8].hp_loss(32.99, D::A3), 34);
        assert_eq!(ROUTE[8].hp_loss(33.0, D::A3), 17);
        assert_eq!(ROUTE[9].hp_loss(50.0, D::A5), 18);
        assert_eq!(ROUTE[15].hp_loss(50.0, D::A5), 23);
        assert_eq!(ROUTE[16].hp_loss(50.0, D::A5), 25);
    }

    #[test]
    fn tea_break_drops_are_granted_once_in_order_before_advancing() {
        use crate::{
            CrystalDrop,
            CrystalQuality::{Blue, Gold},
            session::MatchSession,
        };
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(crate::Health {
            current: 80,
            maximum: 100,
        });
        let mut drops = vec![
            CrystalDrop {
                quality: Blue,
                contents: Box::default(),
            },
            CrystalDrop {
                quality: Gold,
                contents: Box::default(),
            },
        ];
        let mut route = RouteProgress::default();
        assert_eq!(
            route.claim_tea_break(&mut run, &mut drops, |_| unreachable!()),
            Err(FinishNodeError::InvalidOutcome)
        );
        assert_eq!(drops.len(), 2);
        route.index = 7;
        let mut game = MatchSession::new(run, route).unwrap();
        let base = game.run().difficulty_stage().enemy_difficulty();
        game.set_base_enemy_difficulty(Some(base + 55));
        let (paid, _) = game.claim_tea_break(&mut drops, |_| 0).unwrap();
        assert_eq!(paid.shop_xp, 0);
        assert_eq!(game.route().current().id, "1-9");
        assert_eq!(
            game.run()
                .pending_crystals()
                .map(|(_, q)| q)
                .collect::<Vec<_>>(),
            [Blue, Gold]
        );
        assert!(drops.is_empty());
        drops.push(CrystalDrop {
            quality: Blue,
            contents: Box::default(),
        });
        assert_eq!(
            game.start_battle(|| 17).unwrap().base_enemy_difficulty,
            base
        );
        assert!(matches!(
            game.claim_tea_break(&mut drops, |_| unreachable!()),
            Err(FinishNodeError::WrongStage(_))
        ));
        let mut later = game.route().clone();
        later.index = ROUTE.iter().position(|node| node.id == "2-6").unwrap();
        later.stage = RouteStage::NodeEntered;
        let mut later = MatchSession::new(game.run().clone(), later).unwrap();
        assert_eq!(
            later.claim_tea_break(&mut drops, |_| unreachable!()),
            Err(FinishNodeError::InvalidOutcome)
        );
        assert_eq!(drops.len(), 1);
        assert_eq!(later.run().pending_crystals().len(), 2);
    }

    #[test]
    fn tea_break_pays_interest_on_current_balance_without_shop_xp() {
        let mut route = RouteProgress {
            index: 7,
            ..RouteProgress::default()
        };
        assert_eq!(route.current().id, "1-8");
        let mut run = crate::tests::state();
        run.set_coins(39);
        run.set_health(crate::Health {
            current: 100,
            maximum: 100,
        });
        let (paid, _) = route
            .finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0)
            .unwrap();
        assert_eq!(paid.gold.interest, 3);
        assert_eq!(paid.shop_xp, 0);
        assert_eq!(run.coins(), 39 + paid.gold.total());
    }

    #[test]
    fn standard_route_settles_in_order() {
        let mut route = RouteProgress::default();
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_coins(40);
        run.set_health(crate::Health {
            current: 100,
            maximum: 100,
        });
        for node in ROUTE {
            assert_eq!(route.current(), node);
            let before = (
                run.coins(),
                run.shop_level(),
                run.shop_experience(),
                run.win_streak(),
            );
            if node.kind == NodeKind::Supply {
                assert_eq!(route.stage(), RouteStage::SupplyChoice);
                route.complete_supply(&mut run, |_| 0).unwrap();
                assert_eq!(
                    (
                        run.coins(),
                        run.shop_level(),
                        run.shop_experience(),
                        run.win_streak()
                    ),
                    before
                );
                continue;
            }
            if node.investment_on_entry {
                assert_eq!(route.stage(), RouteStage::InvestmentChoice);
                route.complete_investment(&mut run, |_| 0).unwrap();
            }
            if node.is_combat() {
                route.start_battle(&run).unwrap();
            }
            let original_route = route.clone();
            let outcome = match node.kind {
                NodeKind::Reward if node.id == "1-8" => NodeOutcome::TeaBreakClaimed,
                NodeKind::Reward => {
                    assert_eq!(
                        route.finish_node(&mut run, NodeOutcome::TeaBreakClaimed, |_| 0),
                        Err(FinishNodeError::InvalidOutcome)
                    );
                    NodeOutcome::RewardClaimed {
                        opening_coins: run.coins(),
                    }
                }
                _ => NodeOutcome::Combat {
                    result: NodeResult::Win,
                    progress_percent: 100.0,
                },
            };
            let wrong = if node.kind == NodeKind::Reward {
                NodeOutcome::Combat {
                    result: NodeResult::Loss,
                    progress_percent: 0.0,
                }
            } else {
                NodeOutcome::RewardClaimed {
                    opening_coins: run.coins(),
                }
            };
            assert_eq!(
                route.finish_node(&mut run, wrong, |_| 0),
                Err(FinishNodeError::InvalidOutcome)
            );
            assert_eq!(route, original_route);
            assert_eq!(
                (
                    run.coins(),
                    run.shop_level(),
                    run.shop_experience(),
                    run.win_streak()
                ),
                before
            );
            run.set_coins(0);
            let (paid, _) = route.finish_node(&mut run, outcome, |_| 0).unwrap();
            assert_eq!(paid.gold.interest, (before.0 / 10).min(5));
            assert_eq!(
                paid.shop_xp,
                if node.id == "1-8" {
                    0
                } else if node.kind == NodeKind::Boss {
                    12
                } else {
                    2
                }
            );
            assert_eq!(run.coins(), paid.gold.total());
            assert_eq!(
                run.win_streak(),
                before.3 + u32::from(node.kind != NodeKind::Reward)
            );
        }
        assert_eq!(route.stage(), RouteStage::Finished);
        assert_eq!((run.shop_level(), run.shop_experience()), (6, 34));
    }
}
