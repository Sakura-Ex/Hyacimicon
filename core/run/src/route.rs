//! 4.7 S2 route positions and mandatory entry choices.

mod battle_effects;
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
    pub id: &'static str,
    pub kind: NodeKind,
    pub investment_before_entry: bool,
}

impl RouteNode {
    fn is_combat(self) -> bool {
        matches!(
            self.kind,
            NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss
        )
    }

    fn hp_loss(self, progress: f64) -> u32 {
        // 标准路线的编号首位为位面；前两个位面的首领提前进入下一档基础失血。
        let plane = u32::from(self.id.as_bytes()[0] - b'0');
        let rule = OrdinaryTimedNodeHpRule {
            base_loss: 5 * (plane + u32::from(self.kind == NodeKind::Boss)).min(3),
            progress_loss_coefficient: 5 * (plane + 1),
        };
        let (base, variable) = rule.losses(progress);
        let double = match self.kind {
            NodeKind::Encounter => progress < 25.0,
            NodeKind::Boss => progress < 33.0,
            _ => false,
        };
        (base + variable) * if double { 2 } else { 1 }
    }
}

const fn node(id: &'static str, kind: NodeKind) -> RouteNode {
    RouteNode {
        id,
        kind,
        investment_before_entry: false,
    }
}

const fn investment_battle(id: &'static str) -> RouteNode {
    RouteNode {
        id,
        kind: NodeKind::Battle,
        investment_before_entry: true,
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
    /// 等待策略服务提供 147 本次发放的计奖持有数。
    InvestmentGrant,
    SupplyChoice,
    Finished,
    /// 只在 WrongRouteStage.actual 中出现，表示局面和路线不配对。
    Stale,
    /// 外部结算后推进路线时，余额无法容纳首领入场金币。仅用于 WrongRouteStage.actual。
    BalanceOverflow,
}

/// Notifications for applying node-entry effects and updating the visible route.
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

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CountedInvestmentError {
    WrongStage(WrongRouteStage),
    BalanceOverflow,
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
    BalanceOverflow,
    GiftBalanceOverflow,
    WrongStage(WrongRouteStage),
    InvalidOutcome,
    InvalidProgress,
    StaleAttempt,
    OverflowOccupied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StartBattleError {
    WrongStage(WrongRouteStage),
    NotCombatNode,
    EmptyFront,
    OverflowOccupied,
    /// 饮月上场后需要先在备战阶段确定百相共吟。
    MissingImbibitorChoice,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum EnvironmentRoute {
    Standard,
    Trotters(TrotterTheme),
    SupplyBeforeBoss,
    ThirdPlaneEncounters,
    TwoSupplyItems,
    ExtraInvestment(&'static str),
    Quality(QualityRule),
    StrategyMaster,
}

/// Route position after the opening environment has been selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteProgress {
    index: usize,
    stage: RouteStage,
    entered_nodes: usize,
    tea_break_claimed: bool,
    coin_blessing: bool,
    environment: EnvironmentRoute,
    // 三个位面的路线固定。每次推进或完成投资都改变步数，重开则改变尝试编号。
    version: Option<(crate::session::AttemptId, u8)>,
    battle_opening_coins: u32,
}

impl Default for RouteProgress {
    fn default() -> Self {
        Self {
            index: 0,
            stage: RouteStage::NodeEntered,
            entered_nodes: 1,
            tea_break_claimed: false,
            coin_blessing: false,
            environment: EnvironmentRoute::Standard,
            version: None,
            battle_opening_coins: 0,
        }
    }
}

impl RunState {
    /// 垄断亮相按购买顺序记录角色，后续入场沿用同一 ID。
    pub fn recurring_recruits(&self) -> &[crate::CharacterId] {
        &self.recurring_recruits
    }

    fn grant_entry_recruits(&mut self) {
        for i in 0..self.recurring_recruits.len() {
            self.grant_reward_character(self.recurring_recruits[i]);
        }
    }
}

impl RouteProgress {
    pub(crate) fn opening(
        run: &mut RunState,
        bonuses: crate::OpeningBonuses,
        below: impl FnMut(usize) -> usize,
    ) -> Self {
        let mut route = Self {
            environment: run.environment_route(),
            coin_blessing: bonuses.coin_blessing_unlocked && bonuses.cleared_first_plane_last_run,
            ..Self::default()
        };
        route.sync_version(run);
        route.apply_entry(run, below);
        route
    }

    pub fn current(&self) -> RouteNode {
        let mut node = ROUTE[self.index];
        match self.environment {
            EnvironmentRoute::SupplyBeforeBoss
                if node.kind == NodeKind::Boss && self.stage == RouteStage::SupplyChoice =>
            {
                node.kind = NodeKind::Supply;
            }
            EnvironmentRoute::ExtraInvestment(id) if node.id == id => {
                node.investment_before_entry = true;
            }
            EnvironmentRoute::StrategyMaster if node.id == "3-5" => {
                node.investment_before_entry = true;
            }
            EnvironmentRoute::ThirdPlaneEncounters
                if node.kind == NodeKind::Battle && node.id.starts_with("3-") =>
            {
                node.kind = NodeKind::Encounter;
            }
            _ => {}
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
        let parameter = match (node.kind, node.id) {
            (NodeKind::Reward, "1-1") => 900,
            (NodeKind::Reward, "1-2") => 901,
            (NodeKind::Reward, "1-8") => 902,
            (NodeKind::Reward, "2-6") => 903,
            (NodeKind::Reward, "3-6") => 904,
            _ => return None,
        };
        Some(TrotterEncounter { theme, parameter })
    }

    /// 有指定件数时，补给候选生成方与领取入口使用同一约束。
    pub fn required_supply_equipment(&self) -> Option<usize> {
        (self.environment == EnvironmentRoute::TwoSupplyItems).then_some(2)
    }

    pub fn stage(&self) -> RouteStage {
        self.stage
    }

    /// 开始普通战斗、遭遇或首领战，记录用于计息的开战金币。
    pub fn start_battle(&mut self, run: &RunState) -> Result<(), StartBattleError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        if !self.current().is_combat() {
            return Err(StartBattleError::NotCombatNode);
        }
        self.begin_attempt(run)
    }

    pub(crate) fn begin_attempt(&mut self, run: &RunState) -> Result<(), StartBattleError> {
        self.require_current(run)
            .map_err(StartBattleError::WrongStage)?;
        if run.has_overflow_occupants() {
            return Err(StartBattleError::OverflowOccupied);
        }
        if run.front().iter().all(Option::is_none) {
            return Err(StartBattleError::EmptyFront);
        }
        if run.fielded_imbibitor().is_some() && run.imbibitor_traits().is_empty() {
            return Err(StartBattleError::MissingImbibitorChoice);
        }
        self.stage = RouteStage::BattleStarted;
        self.battle_opening_coins = run.coins();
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
        result: NodeResult,
        progress: f64,
        counters: session::BattleCounters,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_stage(RouteStage::BattleStarted)
            .map_err(FinishNodeError::WrongStage)?;
        let outcome = if self.current().kind == NodeKind::Reward {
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
        };
        self.settle_valid_stage(run, outcome, Some(counters), drops, below)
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

    fn finish_with_drops(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        drops: &mut Vec<crate::CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_settlement_stage()
            .map_err(FinishNodeError::WrongStage)?;
        self.settle_valid_stage(run, outcome, None, drops, below)
    }

    fn settle_valid_stage(
        &mut self,
        run: &mut RunState,
        outcome: NodeOutcome,
        counters: Option<session::BattleCounters>,
        drops: &mut Vec<crate::CrystalDrop>,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_current(run)
            .map_err(FinishNodeError::WrongStage)?;
        let node = self.current();
        if matches!(
            outcome,
            NodeOutcome::RewardClaimed { .. } | NodeOutcome::RewardBattle { .. }
        ) && run.has_overflow_occupants()
        {
            return Err(FinishNodeError::OverflowOccupied);
        }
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
                    CompletedNode::Battle(result),
                    self.battle_opening_coins,
                    Some(node.hp_loss(progress_percent)),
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
                if !self.tea_break_claimed && matches!(node.id, "1-8" | "2-6" | "3-6") =>
            {
                (CompletedNode::TeaBreak, run.coins(), None)
            }
            _ => return Err(FinishNodeError::InvalidOutcome),
        };
        let perfect_battle = match outcome {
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
        let settlement = run.preview_with_perfect(event, opening_coins, perfect);
        let charge = counters.unwrap_or(run.battle_counters).cipher_coins;
        let finished = matches!(outcome, NodeOutcome::Combat { .. })
            && health_loss.is_some_and(|loss| run.preview_combat_health(loss).0 == 0);
        let recruits = crate::items::crystal::reward_characters(run.due_gift(steps));
        let (entry_gold, reserved) = if finished {
            run.checked_recruit_gold(0, recruits)
                .map(|total| (0, total))
        } else {
            self.entry_gold(run, charge, recruits)
        }
        .ok_or(FinishNodeError::BalanceOverflow)?;
        let gift = run.advance_environment_countdown(steps, settlement.gold.total(), reserved)?;
        // 所有可拒绝本次结算的检查均已完成。下一节点入场时须读到本场累计值。
        if let Some(counters) = counters {
            run.battle_counters = counters;
        }
        if let Some(loss) = health_loss {
            run.settle_combat_health(loss);
        }
        if matches!(
            outcome,
            NodeOutcome::Combat { .. } | NodeOutcome::RewardBattle { .. }
        ) {
            run.settle_console(self.index, &mut below);
        }
        run.apply_settlement(event, settlement, perfect);
        for drop in drops.drain(..) {
            run.add_crystal(drop.quality, drop.contents);
        }
        if outcome != NodeOutcome::TeaBreakClaimed {
            run.settle_wish(perfect);
        }
        if let Some(gift) = gift {
            run.grant_checked_rewards(gift.contents, gift.balance);
        }
        if outcome == NodeOutcome::TeaBreakClaimed {
            self.tea_break_claimed = true;
        }
        let next = if finished {
            self.record_step(run);
            self.stage = RouteStage::Finished;
            RouteChange::Finished
        } else {
            self.advance(run, entry_gold, below)
        };
        Ok((settlement, next))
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
        self.settle_valid_stage(run, NodeOutcome::TeaBreakClaimed, None, drops, below)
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

    /// 仅在当前投资待选有固定品质要求时返回三格的要求。
    pub fn investment_requirements(&self) -> Option<InvestmentRequirements> {
        if self.stage != RouteStage::QualityInvestmentChoice {
            return None;
        }
        self.fixed_qualities(self.current().id)
    }

    fn fixed_qualities(&self, node: &str) -> Option<InvestmentRequirements> {
        match self.environment {
            EnvironmentRoute::Quality(rule) => rule.for_node(node),
            _ => None,
        }
    }

    fn check_investment_entry(&self, run: &RunState, balance: u32) -> Result<(), WrongRouteStage> {
        run.checked_recruit_gold(balance, run.recurring_recruits().iter().copied())
            .map(|_| ())
            .ok_or(WrongRouteStage {
                expected: self.stage,
                actual: RouteStage::BalanceOverflow,
            })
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
        self.check_investment_entry(run, run.coins())
            .map_err(WrongStage)?;
        self.record_step(run);
        Ok(self.enter(run, below))
    }

    /// Called after the selected strategy is applied. The result signals node entry.
    pub fn complete_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentChoice)?;
        self.require_current(run)?;
        self.check_investment_entry(run, run.coins())?;
        self.record_step(run);
        Ok(self.enter(run, below))
    }

    /// 147 的计奖策略数由策略服务按实际获得结果提供。不能按第几次选择推算。
    pub fn complete_counted_investment(
        &mut self,
        run: &mut RunState,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, CountedInvestmentError> {
        use CountedInvestmentError::*;
        self.require_stage(RouteStage::InvestmentGrant)
            .map_err(WrongStage)?;
        self.require_current(run).map_err(WrongStage)?;
        let balance = owned_count
            .checked_mul(2)
            .and_then(|reward| run.coins().checked_add(reward))
            .ok_or(BalanceOverflow)?;
        self.check_investment_entry(run, balance)
            .map_err(|_| BalanceOverflow)?;
        run.set_coins(balance);
        self.record_step(run);
        Ok(self.enter(run, below))
    }

    /// 选择可见候选中的一组，发放后进入正式节点。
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
        let option = options.get(choice).ok_or(TakeSupplyError::InvalidChoice)?;
        if option.character.index() >= run.catalog().tier_range(4).end {
            return Err(TakeSupplyError::UnknownCharacter(option.character));
        }
        if let Some(expected) = self.required_supply_equipment()
            && let Some(index) = options
                .iter()
                .position(|group| group.equipment.len() != expected)
        {
            return Err(TakeSupplyError::InvalidEquipmentCount {
                index,
                expected,
                actual: options[index].equipment.len(),
            });
        }
        let (entry_gold, reserved) = self
            .entry_gold(run, run.cipher_coins(), [option.character])
            .ok_or(TakeSupplyError::BalanceOverflow)?;
        run.coins()
            .checked_add(reserved)
            .ok_or(TakeSupplyError::BalanceOverflow)?;
        option.grant(run);
        Ok(self.advance(run, entry_gold, below))
    }

    /// 外部已校验补给候选并发放一组奖励后，只推进路线。由本模块发放时使用 take_supply。
    pub fn complete_supply(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::SupplyChoice)?;
        self.require_current(run)?;
        self.advance_after_external_grant(run, below)
    }

    /// 仅推进已由外层结算的节点，不含胜负和进度。环境倒计时须使用 finish_node。
    pub fn complete_node(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_settlement_stage()?;
        self.require_current(run)?;
        self.advance_after_external_grant(run, below)
    }

    fn advance_after_external_grant(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        let (entry_gold, _) = self
            .entry_gold(run, run.cipher_coins(), [])
            .filter(|(_, reserved)| run.coins().checked_add(*reserved).is_some())
            .ok_or(WrongRouteStage {
                expected: self.stage,
                actual: RouteStage::BalanceOverflow,
            })?;
        Ok(self.advance(run, entry_gold, below))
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

    fn version_for(run: &RunState) -> Option<(crate::session::AttemptId, u8)> {
        run.environment
            .as_ref()
            .map(|env| (run.last_attempt, env.route_step))
    }

    fn record_step(&mut self, run: &mut RunState) {
        if let Some(env) = &mut run.environment {
            env.route_step += 1;
            self.sync_version(run);
        }
    }

    /// 返回直接发放的赛飞儿金币、包含招募返金的总额。返金仍由招募流程发放。
    fn entry_gold(
        &self,
        run: &RunState,
        charge: u32,
        before: impl IntoIterator<Item = crate::CharacterId>,
    ) -> Option<(u32, u32)> {
        let node = self.next_entry();
        let mut direct = 0;
        let mut contract = None;
        if let Some(node) = node
            && node.kind == NodeKind::Boss
        {
            direct = run.cipher_gold(charge);
            contract = run.boss_recruit(usize::from(node.id.as_bytes()[0] - b'1'));
        }
        let recurring = if node.is_some() {
            run.recurring_recruits()
        } else {
            &[]
        };
        let total = run.checked_recruit_gold(
            direct,
            before
                .into_iter()
                .chain(recurring.iter().copied())
                .chain(contract),
        )?;
        Some((direct, total))
    }

    /// 补给与首领共用下标。若下一步停在选择界面，常驻招募要等实际入场。
    fn next_entry(&self) -> Option<RouteNode> {
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return Some(ROUTE[self.index]);
        }
        ROUTE.get(self.index + 1)?;
        let mut next = self.clone();
        next.index += 1;
        let node = next.current();
        if node.investment_before_entry
            || node.kind == NodeKind::Supply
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
        entry_gold: u32,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        run.coins += entry_gold;
        self.record_step(run);
        // 额外补给和首领共用一个位置。末关也要先进入首领战，再判断路线结束。
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return self.enter(run, below);
        }
        if self.index + 1 == ROUTE.len() {
            self.stage = RouteStage::Finished;
            return RouteChange::Finished;
        }

        self.index += 1;
        let node = self.current();
        self.stage = match node.kind {
            NodeKind::Boss if self.environment == EnvironmentRoute::SupplyBeforeBoss => {
                RouteStage::SupplyChoice
            }
            NodeKind::Supply => RouteStage::SupplyChoice,
            _ if node.investment_before_entry
                && self.environment == EnvironmentRoute::StrategyMaster =>
            {
                RouteStage::InvestmentGrant
            }
            _ if node.investment_before_entry && self.fixed_qualities(node.id).is_some() => {
                RouteStage::QualityInvestmentChoice
            }
            _ if node.investment_before_entry => RouteStage::InvestmentChoice,
            _ => return self.enter(run, below),
        };
        RouteChange::ChoiceRequired {
            node: self.current(),
            stage: self.stage,
        }
    }

    fn enter(&mut self, run: &mut RunState, below: impl FnMut(usize) -> usize) -> RouteChange {
        self.stage = RouteStage::NodeEntered;
        self.entered_nodes += 1;
        run.enter_svarog_node();
        run.enter_phainon_node();
        self.apply_entry(run, below);
        RouteChange::Entered(self.current())
    }

    fn apply_entry(&self, run: &mut RunState, below: impl FnMut(usize) -> usize) {
        let node = self.current();
        let plane = match node.id {
            "1-1" => Some(0),
            "2-1" => Some(1),
            "3-1" => Some(2),
            _ => None,
        };
        if let Some(plane) = plane {
            if self.coin_blessing {
                run.add_crystal(
                    crate::CrystalQuality::White,
                    [crate::CrystalReward::Coins(2)],
                );
            }
            run.enter_environment_plane(plane);
        }
        run.enter_trailblaze_node();
        run.enter_garden_node();
        run.grant_entry_recruits();
        if node.kind == NodeKind::Boss {
            run.enter_environment_boss(usize::from(node.id.as_bytes()[0] - b'1'));
        }
        // 先结算入场经验或更新轮岗费用，锁店只跳过发牌。
        run.apply_environment_entry(self.entered_nodes);
        run.auto_refresh_shop(below);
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
    fn insurance_is_spent_only_after_healing_and_only_once() {
        let mut run = crate::tests::state();
        run.set_health(crate::Health {
            current: 5,
            maximum: 10,
        });
        run.set_health_bonuses(true, true);
        run.set_investment_loss_multiplier(2);
        run.settle_combat_health(3);
        assert_eq!((run.health().current, run.insurance_available()), (1, true));
        run.settle_combat_health(3);
        assert_eq!(
            (run.health().current, run.insurance_available()),
            (1, false)
        );
        run.settle_combat_health(3);
        assert_eq!(run.health().current, 0);
    }

    #[test]
    fn plane_rates_and_special_node_thresholds_use_actual_progress() {
        assert_eq!(ROUTE[6].hp_loss(24.99), 26);
        assert_eq!(ROUTE[6].hp_loss(25.0), 13);
        assert_eq!(ROUTE[8].hp_loss(32.99), 34);
        assert_eq!(ROUTE[8].hp_loss(33.0), 17);
        assert_eq!(ROUTE[9].hp_loss(50.0), 18);
        assert_eq!(ROUTE[15].hp_loss(50.0), 23);
        assert_eq!(ROUTE[16].hp_loss(50.0), 25);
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
        game.start_battle(|| 17).unwrap();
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
            if node.investment_before_entry {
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
            assert_eq!(paid.shop_xp, if node.id == "1-8" { 0 } else { 2 });
            assert_eq!(run.coins(), paid.gold.total());
            assert_eq!(
                run.win_streak(),
                before.3 + u32::from(node.kind != NodeKind::Reward)
            );
        }
        assert_eq!(route.stage(), RouteStage::Finished);
        assert_eq!((run.shop_level(), run.shop_experience()), (6, 8));
    }
}
