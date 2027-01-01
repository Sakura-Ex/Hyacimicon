//! S2 三个位面的节点顺序与入场选择。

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
        source: crate::route::InvestmentId,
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

    /// Counts formal node entries, including the opening node and excluding supplies.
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
mod settlement_tests {
    use super::*;

    #[test]
    fn only_front_presence_is_required_within_the_shared_population_limit() {
        use crate::{Layout, Position::*, Unit, board::PositionError};
        let mut run = RunState::empty(
            Layout {
                field: 13,
                bench: 9,
                offers: 0,
            },
            crate::tests::fixtures(),
        );
        run.set_shop_progress(3, 0);
        assert_eq!((run.board.front().len(), run.board.back().len()), (4, 6));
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
        assert_eq!((run.population_limit(), run.board.back().len()), (5, 7));
        run.swap_positions(Field(4), Field(10)).unwrap();
        assert!(run.set_extra_population(0));
        assert_eq!(run.board.back().len(), 6);
        assert_eq!(run.board.field().iter().flatten().count(), 4);
        route.start_battle(&run).unwrap();
    }

    #[test]
    fn blessing_follows_final_drops_on_every_plane_and_pays_only_on_open() {
        use crate::{
            Health,
            items::{CrystalDrop, CrystalQuality},
            route::OpeningBonuses,
        };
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
                        let (id, quality) = run.crystals.pending().next().unwrap();
                        assert_eq!(quality, CrystalQuality::Gold);
                        run.open_crystal(id).unwrap();
                    }
                    assert_eq!(route.current(), ROUTE[index]);
                    assert_eq!(
                        run.crystals.pending().len(),
                        usize::from(unlocked && cleared)
                    );
                    if unlocked && cleared {
                        let before = run.economy.coins();
                        let (id, quality) = run.crystals.pending().next().unwrap();
                        assert_eq!(quality, CrystalQuality::White);
                        run.open_crystal(id).unwrap();
                        assert_eq!(run.economy.coins(), before + 2);
                    }
                    if route.current().is_combat() {
                        route.start_battle(&run).unwrap();
                    }
                    route.complete_node(&mut run, |_| 0).unwrap();
                    assert_eq!(run.crystals.pending().len(), 0);
                }
            }
        }
    }

    #[test]
    fn combat_requires_empty_overflow_and_allows_a_full_bench() {
        use crate::{
            Position,
            board::BenchOccupant,
            items::{CrystalQuality, CrystalReward, EquipmentBoxKind},
        };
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
            match run.board.overflow()[0].unwrap() {
                BenchOccupant::Unit(id) => {
                    run.sell_unit(id);
                }
                BenchOccupant::Box(_) => {
                    let id = run.board.bench()[0].unwrap().unit().unwrap();
                    run.swap_positions(Position::Overflow(0), Position::Bench(0))
                        .unwrap();
                    run.sell_unit(id);
                }
            }
            assert!(run.board.bench().iter().all(Option::is_some));
            assert_eq!(route.start_battle(&run), Ok(()));
            assert_eq!(route.stage(), RouteStage::BattleStarted);
        }
    }

    #[test]
    fn combat_drops_wait_for_success_and_remain_unopened() {
        use crate::{
            Health,
            items::{CrystalDrop, CrystalQuality, CrystalReward},
        };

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
            assert_eq!(run.crystals.pending().len(), 1);
            let (paid, change) = route
                .finish_combat_node(&mut run, result, progress, &mut drops, |_| 0)
                .unwrap();
            assert_eq!(change == RouteChange::Finished, index == 8);
            assert!(drops.is_empty());
            assert_eq!(run.economy.coins(), paid.gold.total());
            assert!(run.items.equipment().is_empty());
            let pending: Vec<_> = run.crystals.pending().collect();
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
            assert_eq!(run.economy.coins(), paid.gold.total() + 12);
        }
    }

    #[test]
    fn reward_crystals_survive_rejected_settlement_and_wait_for_bench_space() {
        use crate::{
            Position, Unit,
            items::{CrystalDrop, CrystalQuality, CrystalReward},
        };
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
        assert_eq!(run.crystals.pending().len(), 0);
        assert_eq!(route.current().id, "1-1");
        run.sell_unit(extra);
        let coins = run.economy.coins();
        let (_, next) = route
            .finish_reward_node(&mut run, coins, &mut drops, |_| 0)
            .unwrap();
        assert_eq!(next, RouteChange::Entered(ROUTE[1]));
        assert!(drops.is_empty());
        assert_eq!(run.economy.coins(), coins + 3);
        let minerals: Vec<_> = run.crystals.pending().collect();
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
        assert_eq!(run.crystals.pending().len(), 2);
        run.sell_unit(bench[0]);
        let before_open = run.economy.coins();
        run.open_crystal(minerals[0].0).unwrap();
        assert_eq!(run.economy.coins(), before_open + 9);
        assert!(run.open_crystal(minerals[0].0).is_none());
        assert!(run.items.equipment().is_empty());
        run.open_crystal(minerals[1].0).unwrap();
        assert_eq!(run.items.equipment()[0].definition_id, 3);
    }

    #[test]
    fn locked_partial_shop_keeps_empty_slots_across_supply() {
        use crate::{Health, Layout, Position, Unit, route::SupplyOption, shop::CardPool};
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
        assert_eq!(run.shop.offers(), expected);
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
        assert!(run.shop.locked());
        assert_eq!(run.shop.offers(), expected);
        let options = [SupplyOption {
            character: other,
            equipment: &[],
        }];
        route
            .take_supply(&mut run, &options, 0, |_| unreachable!())
            .unwrap();
        assert_eq!(route.current().id, "1-6");
        assert!(!run.shop.locked());
        assert_eq!(run.shop.offers(), expected);
        assert_eq!(run.card_pool().unwrap().remaining(offered), 25);
        assert_eq!(run.card_pool().unwrap().remaining(other), 28);
    }

    #[test]
    fn shop_draws_once_on_entry_after_investment_or_supply() {
        use crate::{Layout, route::SupplyOption, shop::CardPool};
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
            assert_eq!((route.current().id, run.shop.locked()), ("1-5", locked));
            assert_eq!(run.shop.offers(), &[Some(first)]);
            let coins = run.economy.coins();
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
                (route.current().id, run.economy.coins(), run.shop.locked()),
                ("1-6", coins, false)
            );
            let (expected_draws, offer, last_stock) = if locked {
                (6, first, 30)
            } else {
                (8, last, 29)
            };
            assert_eq!(draws, expected_draws);
            assert_eq!(run.shop.offers(), &[Some(offer)]);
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
        assert_eq!(
            crate::effect::CombatHealth::preview(&run, 5, 0, 0).commit(&mut run),
            0
        );
        assert_eq!(
            crate::effect::CombatHealth::preview(&run, 1, 5, 0).commit(&mut run),
            5
        );
        assert_eq!(run.health().current, 54);
        assert_eq!(
            crate::effect::CombatHealth::preview(&run, 6, 0, 0).commit(&mut run),
            0
        );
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
        crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
        assert_eq!((run.health().current, run.insurance_available()), (1, true));
        crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
        assert_eq!(
            (run.health().current, run.insurance_available()),
            (1, false)
        );
        crate::effect::CombatHealth::preview(&run, 3, 0, 0).commit(&mut run);
        assert_eq!(run.health().current, 0);
    }

    #[test]
    fn assassin_loss_is_flat_even_with_an_investment_and_precedes_healing_and_insurance() {
        let mut run = crate::simulation::s2_fixture();
        run.set_investment_loss_multiplier(2);
        run.set_health_bonuses(true, true);
        let _ = crate::effect::CombatHealth::preview(&run, 5, 0, 3).commit(&mut run);
        assert_eq!(run.health().current, 86);
        let _ = crate::effect::CombatHealth::preview(&run, 0, 0, 43).commit(&mut run);
        assert_eq!(run.health().current, 2);
        assert!(run.insurance_available());
        let _ = crate::effect::CombatHealth::preview(&run, 0, 0, 2).commit(&mut run);
        assert_eq!(run.health().current, 1);
        assert!(!run.insurance_available());
        let _ = crate::effect::CombatHealth::preview(&run, 0, 0, u32::MAX).commit(&mut run);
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
            items::{
                CrystalDrop,
                CrystalQuality::{Blue, Gold},
            },
            route::session::MatchSession,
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
        let base = game.run().shop.stage().enemy_difficulty();
        game.set_base_enemy_difficulty(Some(base + 55));
        let (paid, _) = game.claim_tea_break(&mut drops, |_| 0).unwrap();
        assert_eq!(paid.shop_xp, 0);
        assert_eq!(game.route().current().id, "1-9");
        assert_eq!(
            game.run()
                .crystals
                .pending()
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
        assert_eq!(later.run().crystals.pending().len(), 2);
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
        assert_eq!(run.economy.coins(), 39 + paid.gold.total());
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
                run.economy.coins(),
                run.economy.level(),
                run.economy.experience(),
                run.win_streak(),
            );
            if node.kind == NodeKind::Supply {
                assert_eq!(route.stage(), RouteStage::SupplyChoice);
                route.complete_supply(&mut run, |_| 0).unwrap();
                assert_eq!(
                    (
                        run.economy.coins(),
                        run.economy.level(),
                        run.economy.experience(),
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
                        opening_coins: run.economy.coins(),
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
                    opening_coins: run.economy.coins(),
                }
            };
            assert_eq!(
                route.finish_node(&mut run, wrong, |_| 0),
                Err(FinishNodeError::InvalidOutcome)
            );
            assert_eq!(route, original_route);
            assert_eq!(
                (
                    run.economy.coins(),
                    run.economy.level(),
                    run.economy.experience(),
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
            assert_eq!(run.economy.coins(), paid.gold.total());
            assert_eq!(
                run.win_streak(),
                before.3 + u32::from(node.kind != NodeKind::Reward)
            );
        }
        assert_eq!(route.stage(), RouteStage::Finished);
        assert_eq!((run.economy.level(), run.economy.experience()), (6, 34));
    }
}
