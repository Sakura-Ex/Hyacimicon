//! 对局持有运营状态。每次尝试只将只读局面与战斗种子交给战斗端。
//! 用 [MatchSession::into_decisions] 开始决策，读取 [DecisionSession::decision] 后用 [DecisionSession::step] 提交一个动作。
mod attempt;
mod counters;
mod decision;
mod input;
mod roster;

pub use crate::traits::{
    BattleChimera, BattleGarden, ChimeraEffect, ChimeraTrigger, CounterKing, EnergyRules,
    UltimateTargets,
};
pub use attempt::{AttemptId, BattleCounters, BattlePromotion, BattleReport, BattleStart};
pub use counters::{CharacterGrowth, CounterFields};
pub use currency_wars_rules::investment::{
    BattleStats, DamageReduction, Dissolution, EntryRules, HitRules, ImplantTrigger,
    InvestmentBonuses, MemberBonuses, PowerRules, ReportNeeds, TrailblazeImplant, TrainRules,
    TraitRules, WaveTarget,
};
pub use decision::{
    Action, ActionError, ActionResult, AhaAction, Decision, DecisionId, DecisionSession,
    EncounterPool, GearAction, InvestmentDrawError, LineupAction, Offer, Reroll, ShopAction,
    SupplyGroup,
};
pub use input::{
    BattleInput, BattleInputError, BattleUnitInput, SilverWolfEffects, TraitRecipient,
};
pub use roster::{BattleMember, BattleRoster, EnvironmentBonus};

use crate::{
    Position, RunState,
    board::PositionError,
    environment::{InvestmentChoiceError, InvestmentQuality},
    event::{BattleRolls, RunEvent},
    generated_run_catalog::LEVEL_BASE_ATTACK,
    items::{CrystalDrop, CrystalId, GrantedCrystalReward},
    route::{
        FinishNodeError, NodeResult, NodeSettlement, RouteChange, RouteProgress, RouteStage,
        StartBattleError, SupplyOption, TakeSupplyError, WrongRouteStage,
    },
};
use std::sync::Arc;

/// 将配对的局面与路线作为一场对局推进，并持有当前战斗尝试。
///
/// 用 [`Self::new`] 接管已备战的开局。要逐步提交菜单和玩家动作，可调用
/// [`Self::into_decisions`]，由 [`DecisionSession`] 接管输入顺序。
///
/// 直接驱动一次战斗时，先用 [`Self::preparation`] 调整阵容，再用 [`Self::start_battle`] 取得编号。
/// 按编号读取 [`Self::battle_input`]，最后用 [`Self::finish_battle_with_report`] 提交战报。
#[derive(Clone, Debug)]
pub struct MatchSession {
    run: RunState,
    route: RouteProgress,
    // 开战和重开签发的原始参数。暂离保留遭遇分支，结算成功后清除。
    issued: Option<Arc<BattleStart>>,
    rolls: BattleRolls,
    trotter_drops_claimed: bool,
}

impl MatchSession {
    /// 接管来自同一次开局的局面和路线。通常将 [`crate::environment::EnvironmentSelection::choose`]
    /// 或 [`RunState::start_standard`] 的两个返回值一起传入。
    ///
    /// # 错误
    ///
    /// 路线未进入 [`RouteStage::NodeEntered`] 或与局面进度不符时返回 [`WrongRouteStage`]。
    /// 构造会取得两项输入的所有权。
    pub fn new(run: RunState, route: RouteProgress) -> Result<Self, WrongRouteStage> {
        route.require_stage(RouteStage::NodeEntered)?;
        route.require_current(&run)?;
        Ok(Self {
            run,
            route,
            issued: None,
            rolls: BattleRolls::default(),
            trotter_drops_claimed: false,
        })
    }

    /// 返回当前局面的只读视图，供核对站位、资源和跨场计数。
    pub fn run(&self) -> &RunState {
        &self.run
    }
    /// 返回配对的路线进度。结算后先检查当前阶段，再决定是处理选择还是继续备战。
    pub fn route(&self) -> &RouteProgress {
        &self.route
    }

    /// 由调用方传入本次新增的备战毫秒数，返回触发的强制刷新次数。
    /// 限时免费刷新在各节点备战时倒计时。强制刷新仅在奖励节点计时，重开沿用剩余次数。
    pub fn advance_preparation_time(
        &mut self,
        milliseconds: u32,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<u8, WrongRouteStage> {
        self.route.require_stage(RouteStage::NodeEntered)?;
        if self.route.current().kind != super::NodeKind::Reward {
            self.run.elapse_free_refreshes(milliseconds);
            return Ok(0);
        }
        // 一次推进跨过到期点时，先清空到期前累积的次数，再保留后续刷新返还。
        let before = self
            .run
            .effects
            .refresh_time_left()
            .map_or(milliseconds, |left| left.min(milliseconds));
        let count = self
            .run
            .advance_refresh_timer(before, &mut below)
            .saturating_add(self.run.market_timer(before, &mut below));
        self.run.elapse_free_refreshes(before);
        if milliseconds == before {
            return Ok(count);
        }
        let rest = milliseconds - before;
        Ok(count
            .saturating_add(self.run.advance_refresh_timer(rest, &mut below))
            .saturating_add(self.run.market_timer(rest, &mut below)))
    }
    /// 仅在 [`RouteStage::NodeEntered`] 阶段借出可变局面。其他阶段返回实际阶段，待路线恢复备战后再调整。
    pub fn preparation(&mut self) -> Result<&mut RunState, WrongRouteStage> {
        self.route.require_stage(RouteStage::NodeEntered)?;
        Ok(&mut self.run)
    }

    fn between_battles(&mut self) -> Option<&mut RunState> {
        match self.route.stage() {
            RouteStage::NodeEntered
            | RouteStage::InvestmentChoice
            | RouteStage::InvestmentGrant
            | RouteStage::QualityInvestmentChoice
            | RouteStage::SupplyChoice => Some(&mut self.run),
            _ => None,
        }
    }
    /// 在备战、普通或指定品质投资、策略大师发放及补给待选时开启一枚晶矿。成功后移除原矿，依次发放并返回实际到账内容。阶段或编号无效时返回 `None`。
    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[GrantedCrystalReward]>> {
        self.between_battles()?.open_crystal(id)
    }
    /// 用本次掉落提供的品质和内容兑现一次击杀战利品。与开矿使用相同的阶段限制。
    pub fn resolve_loot(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        self.between_battles()?.resolve_loot(drop)
    }
    /// 在可以开矿的阶段补充投资晶矿内容。
    pub fn resolve_investment_crystal(&mut self, drop: CrystalDrop) -> Option<CrystalId> {
        self.between_battles()?.resolve_investment_crystal(drop)
    }
    /// 为一次已成功的开矿提供黄晶矿工稀有结果和常规抽取源。
    pub fn resolve_mining(
        &mut self,
        rare: bool,
        below: impl FnMut(usize) -> usize,
    ) -> Option<crate::items::CrystalQuality> {
        self.between_battles()?.resolve_mining(rare, below)
    }

    /// 备战时用茶歇替代本关奖励战。
    pub fn claim_tea_break(
        &mut self,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.route.claim_tea_break(&mut self.run, drops, below)
    }

    /// 回放追加三选一，校验新候选后扣除指定格的一次刷新。
    pub fn spend_investment_refresh(&mut self, index: usize) -> bool {
        self.route.spend_investment_refresh(index)
    }
    /// 选择可见策略，领取奖励后进入当前节点或继续额外选择。
    pub fn take_investment(
        &mut self,
        options: [crate::route::InvestmentId; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .take_investment(&mut self.run, options, choice, below)
    }

    /// 选择独家代言的一件进阶装备，下标对应 [RouteProgress::endorsement_options]。
    pub fn take_endorsement(
        &mut self,
        index: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route.take_endorsement(&mut self.run, index, below)
    }

    /// 外部已经应用普通投资时继续本轮选择或自动发牌。仅接受普通投资待选阶段，需由会话发放时使用 [`Self::take_investment`]。
    pub fn complete_investment(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.route.complete_investment(&mut self.run, below)
    }

    /// 确认有固定品质要求的投资。候选身份、刷新与策略生效由调用方处理。
    pub fn complete_quality_investment(
        &mut self,
        qualities: [InvestmentQuality; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .complete_quality_investment(&mut self.run, qualities, choice, below)
    }

    /// 按已知策略和实际计奖持有数完成环境 147 的发放。选择出错时保留待发阶段。
    pub fn take_counted_investment(
        &mut self,
        id: crate::route::InvestmentId,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.route
            .take_counted_investment(&mut self.run, id, owned_count, below)
    }

    /// 外部已发放 147 的策略时，按服务确认的本轮持有数计奖。
    pub fn complete_counted_investment(
        &mut self,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.route
            .complete_counted_investment(&mut self.run, owned_count, below)
    }

    /// 用零基下标确认一组补给。先检查阶段和全部候选，成功后发放并推进路线。校验失败时保留待选阶段，可以修正输入后重试。
    pub fn take_supply(
        &mut self,
        options: &[SupplyOption<'_>],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, TakeSupplyError> {
        self.route
            .take_supply(&mut self.run, options, choice, below)
    }

    /// 为本节点下一次开战、重开或重进指定基础敌人难度。传 None 恢复关卡值。
    /// 本场增减仍照常生效。成功结算后清除覆盖值。
    pub fn set_base_enemy_difficulty(&mut self, difficulty: Option<u64>) {
        self.route.enemy_base = difficulty;
    }

    pub(crate) fn visible_enemy_difficulty(&self) -> u64 {
        self.issued.as_ref().map_or_else(
            || self.enemy_difficulty_for(None).2,
            |issued| issued.enemy_difficulty,
        )
    }

    // 预览和签发都按实际选择的档位计算。奖励升档只改变掉落。
    fn enemy_difficulty_for(&self, encounter: Option<u8>) -> (u64, i16, u64) {
        let node = self.route.current();
        let base_enemy_difficulty = self
            .route
            .enemy_base
            .unwrap_or_else(|| self.run.shop.stage().enemy_difficulty());
        let branch = encounter.map_or(0, |grade| self.run.shop.difficulty().encounter_bonus(grade));
        let enemy_difficulty_delta = self
            .run
            .enemy_difficulty_delta(node.kind)
            .saturating_add(branch);
        let enemy_difficulty =
            base_enemy_difficulty.saturating_add_signed(i64::from(enemy_difficulty_delta));
        (
            base_enemy_difficulty,
            enemy_difficulty_delta,
            enemy_difficulty,
        )
    }

    fn enter_battle(&mut self, seed: u64, encounter: Option<u8>) -> BattleStart {
        use rand_chacha::{ChaCha8Rng, rand_core::SeedableRng};
        let mut rng = None;
        let mut below = |n| {
            crate::sampling::below(
                rng.get_or_insert_with(|| ChaCha8Rng::seed_from_u64(seed)),
                n,
            )
        };
        self.run.dispatch(RunEvent::BattleStarted {
            rolls: &mut self.rolls,
            draw: &mut below,
        });
        let start = self.issue(seed, encounter);
        // 暂离后随新种子重抽，直接重开复用本次已签发的掉落。
        self.rolls.kill_loot = crate::simulation::kill_loot(self, &start).map(Arc::new);
        start
    }

    fn issue(&mut self, seed: u64, encounter: Option<u8>) -> BattleStart {
        let id = self.run.last_attempt.issue();
        self.route.sync_version(&self.run);
        self.trotter_drops_claimed = false;
        let node = self.route.current();
        let (base_enemy_difficulty, enemy_difficulty_delta, enemy_difficulty) =
            self.enemy_difficulty_for(encounter);
        let start = BattleStart {
            id,
            seed,
            fury: node.fury,
            encounter_difficulty: encounter,
            encounter_reward_level: encounter
                .map(|level| level.saturating_add(self.run.effects.node().encounter_upgrade)),
            front_damage: self.run.front_damage(),
            first_slot_hp_bonus: self.run.effects.modifiers().slot_hp,
            investment: self
                .run
                .investment_bonuses_with(&self.rolls.stars, &self.rolls.gear),
            required_stats: self.route.required_stats(&self.run),
            temporary_stars: Arc::clone(&self.rolls.stars),
            level_base_attack: LEVEL_BASE_ATTACK[self.route.index],
            opening_enemy_loss: self.run.battle_effects.opening_enemy_loss,
            opening_front_shield: self.run.battle_effects.opening_front_shield,
            base_enemy_difficulty,
            enemy_difficulty_delta,
            enemy_difficulty,
            enemy_stats: crate::route::EnemyDifficultyStats::lookup(node.plane(), enemy_difficulty),
        };
        self.run.contract_attempt(encounter, &self.rolls.stars);
        self.issued = Some(Arc::new(start.clone()));
        start
    }

    /// 当前普通战斗已完成必选操作且可以消耗免战牌时返回真。
    pub fn can_skip_battle(&self) -> bool {
        self.route.can_skip_battle(&self.run)
    }

    /// 备战完成后用免战牌进入下一节点。
    pub fn skip_battle(
        &mut self,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, StartBattleError> {
        self.route.skip_battle(&mut self.run, below)
    }

    /// 奖励战、普通战、遭遇与首领战共用开战入口。校验通过后才取种子。
    ///
    /// 先完成强制选择，整理溢出区并安排前台。成功时关闭开拓商店、生成本次临时效果，
    /// 将阶段置为 [`RouteStage::BattleStarted`]。检查失败保留备战状态和种子来源。
    /// 需要按分支指定难度的遭遇，可从 [`DecisionSession`] 提交 [`Action::ChooseEncounter`]。
    pub fn start_battle(
        &mut self,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.start_branch(None, seed)
    }

    fn start_branch(
        &mut self,
        encounter: Option<u8>,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.route
            .require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        if encounter.is_none()
            && self.route.current().kind == super::NodeKind::Encounter
            && self.run.effects.node().extreme_encounters
        {
            return Err(StartBattleError::MissingEncounter);
        }
        self.route.begin_attempt(&self.run)?;
        self.run.traits.close_trailblaze_shop();
        Ok(self.enter_battle(seed(), encounter))
    }

    /// 在战斗中用原种子和已抽取的临时效果重新签发。返回的新编号立即替代旧编号，旧战报随之失效。其他阶段返回错误。
    pub fn restart_battle(&mut self) -> Result<BattleStart, WrongRouteStage> {
        self.route.require_stage(RouteStage::BattleStarted)?;
        let last = self.issued.as_deref().expect("战斗中已有签发参数");
        Ok(self.issue(last.seed, last.encounter_difficulty))
    }

    /// 暂离当前战斗，使该次签发失效。随后可用 [`Self::reposition`] 场内换位，再用 [`Self::reenter_battle`] 重入。阶段不符时保留原状。
    pub fn leave_battle(&mut self) -> Result<(), WrongRouteStage> {
        self.route.pause_attempt()
    }

    /// 在备战或暂离阶段调整位置。备战允许与备战席互换，暂离时限两个场格，沿用参战阵容和羁绊选择。
    /// 其他阶段或暂离时触及场外位置返回 [`PositionError::MovementLocked`]。
    pub fn reposition(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        match (self.route.stage(), a, b) {
            (RouteStage::NodeEntered, _, _) => self.run.swap_positions(a, b),
            (RouteStage::BattlePaused, Position::Field(i), Position::Field(j)) => {
                self.run.reposition_field(i, j)
            }
            _ => Err(PositionError::MovementLocked),
        }
    }
    /// 暂离后核对阵容，通过后调用一次 `seed`。保留已选遭遇分支，用新种子重抽本次战斗效果并签发新编号。检查失败时保留原阶段。
    pub fn reenter_battle(
        &mut self,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.route
            .require_stage(RouteStage::BattlePaused)
            .map_err(StartBattleError::WrongStage)?;
        self.route.begin_attempt(&self.run)?;
        let encounter = self
            .issued
            .as_deref()
            .expect("暂离保留签发参数")
            .encounter_difficulty;
        Ok(self.enter_battle(seed(), encounter))
    }

    /// 组装前、读取词缀与结算前统一检查当前会话阶段和回执编号。
    pub fn require_attempt(&self, id: AttemptId) -> Result<(), FinishNodeError> {
        self.active_attempt(id).map(|_| ())
    }

    pub(crate) fn active_attempt(&self, id: AttemptId) -> Result<&BattleStart, FinishNodeError> {
        self.issued
            .as_deref()
            .filter(|start| {
                self.route.stage() == RouteStage::BattleStarted
                    && start.id == id
                    && self.run.last_attempt == id
            })
            .ok_or(FinishNodeError::StaleAttempt)
    }

    /// 在生成奖励前核销本次尝试的整批扑满掉落。
    pub fn claim_trotter_drops(&mut self, id: AttemptId) -> Result<(), &'static str> {
        self.require_attempt(id)
            .map_err(|_| "stale battle attempt")?;
        if self.trotter_drops_claimed {
            return Err("trotter drops already claimed");
        }
        self.trotter_drops_claimed = true;
        Ok(())
    }

    /// 只为当前尝试返回仍生效的敌人词缀 ID。
    pub fn battle_affixes(&self, id: AttemptId) -> Result<Option<&[u32]>, FinishNodeError> {
        self.require_attempt(id)?;
        Ok(self.run.enemy_affixes())
    }

    /// 录入飞霄战勋总数，其他计数沿用此前记录。完整战果使用 [Self::finish_battle_with_counters]。
    pub fn finish_battle_with_merit(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        merit: u32,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        let counters = BattleCounters {
            feixiao_merit: merit,
            ..self.run.battle_counters
        };
        self.finish_battle_with_counters(id, result, progress, counters, drops, below)
    }

    /// 结算最终尝试的战果和角色累计值。仅当对应的玩法形态参战时允许增加。
    /// 校验通过后在推进路线前写回，奖励战获得的充能计入紧接着的首领奖励。
    pub fn finish_battle_with_counters(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        counters: BattleCounters,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_battle_with_report(
            id,
            result,
            progress,
            BattleReport {
                counters,
                stats: None,
            },
            drops,
            below,
        )
    }

    fn check_report(
        &self,
        id: AttemptId,
        result: NodeResult,
        report: BattleReport,
    ) -> Result<(), FinishNodeError> {
        self.active_attempt(id)?;
        if let (Some(plan), Some(stats)) = (&self.rolls.kill_loot, report.stats)
            && stats.kills > plan.enemies
        {
            return Err(FinishNodeError::InvalidOutcome);
        }
        report.counters.check(&self.run, result)
    }

    /// 同一次提交核对尝试编号、跨战斗计数及本场统计，通过后才发奖。
    ///
    /// `progress` 使用实际百分数，范围为 `0.0..=100.0`。`report` 包含截至本场的累计值
    /// 和本次尝试所需的统计。成功时按提供顺序接收晶矿、结算节点并返回收益和路线变化。
    /// 后续发牌从 `below(n)` 取得 `0..n` 的下标。
    ///
    /// # 错误
    ///
    /// 过期战报返回 [`FinishNodeError::StaleAttempt`]。进度、计数或统计错误时保留当前尝试和传入的掉落，
    /// 修正后可再次提交。成功后原编号失效。
    pub fn finish_battle_with_report(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.check_report(id, result, report)?;
        let settled = self.route.finish_attempt(
            &mut self.run,
            (result, progress),
            report,
            self.rolls.kill_loot.as_deref(),
            drops,
            below,
        )?;
        self.issued = None;
        self.rolls = BattleRolls::default();
        self.run.refresh_companion();
        Ok(settled)
    }

    /// 沿用上次累计值。投资要求本场统计时返回 [FinishNodeError::MissingBattleStats]。
    /// 保留当前尝试和掉落，可用 [Self::finish_battle_with_report] 补交。
    pub fn finish_battle(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.finish_battle_with_counters(
            id,
            result,
            progress,
            self.run.battle_counters,
            drops,
            below,
        )
    }
}

#[cfg(test)]
mod tests;
