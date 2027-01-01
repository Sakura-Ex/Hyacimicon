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
    /// 接管标准开局或已进入备战的局面。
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

    pub fn run(&self) -> &RunState {
        &self.run
    }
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

    pub fn restart_battle(&mut self) -> Result<BattleStart, WrongRouteStage> {
        self.route.require_stage(RouteStage::BattleStarted)?;
        let last = self.issued.as_deref().expect("战斗中已有签发参数");
        Ok(self.issue(last.seed, last.encounter_difficulty))
    }

    pub fn leave_battle(&mut self) -> Result<(), WrongRouteStage> {
        self.route.pause_attempt()
    }

    /// 暂离仅允许场内换位，沿用开战时的阵容与羁绊选择。
    pub fn reposition(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        match (self.route.stage(), a, b) {
            (RouteStage::NodeEntered, _, _) => self.run.swap_positions(a, b),
            (RouteStage::BattlePaused, Position::Field(i), Position::Field(j)) => {
                self.run.reposition_field(i, j)
            }
            _ => Err(PositionError::MovementLocked),
        }
    }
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
mod tests {
    use super::*;
    use crate::{
        Health,
        items::{CrystalQuality, CrystalReward},
    };
    use Position::*;

    #[test]
    fn temporary_reduction_selects_the_table_before_battle() {
        for (progress, reduction, expected) in [(181, 0, 301), (181, 1, 300), (1, 80, 0)] {
            let mut run = crate::tests::state();
            crate::tests::place_front(&mut run);
            run.set_health(Health {
                current: 100,
                maximum: 100,
            });
            assert!(run.set_difficulty_stage(crate::Difficulty::A8.stage(progress).unwrap()));
            run.battle_effects.reduction = reduction;
            let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
            let first = game.start_battle(|| 42).unwrap();
            assert_eq!(first.enemy_difficulty, expected);
            assert_eq!(
                first.enemy_stats,
                crate::route::EnemyDifficultyStats::for_plane(1, expected)
            );
            assert_eq!(
                game.restart_battle().unwrap().enemy_stats,
                first.enemy_stats
            );
        }
    }

    #[test]
    fn extended_a8_level_reaches_battle_and_restart() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let stage = crate::Difficulty::A8
            .stage(21)
            .expect("valid extended stage");
        assert!(run.set_difficulty_stage(stage));
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let first = game.start_battle(|| 42).unwrap();
        assert_eq!(first.base_enemy_difficulty, 93);
        assert_eq!(first.enemy_difficulty_delta, 0);
        let restart = game.restart_battle().unwrap();
        assert_eq!(restart.base_enemy_difficulty, 93);
        game.set_base_enemy_difficulty(Some(301));
        assert_eq!(game.restart_battle().unwrap().enemy_difficulty, 301);
        game.leave_battle().unwrap();
        game.set_base_enemy_difficulty(Some(300));
        let retry = game.reenter_battle(|| 43).unwrap();
        assert_eq!(
            retry.enemy_stats,
            crate::route::EnemyDifficultyStats::for_plane(1, 300)
        );
        game.finish_battle(retry.id, NodeResult::Win, 1.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.start_battle(|| 44).unwrap().base_enemy_difficulty, 93);
    }

    #[test]
    fn restart_and_reentry_only_settle_the_final_attempt() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        run.set_coins(29);
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let old = game.start_battle(|| 42).unwrap();
        assert!(game.preparation().is_err());
        assert_eq!(
            game.reposition(Field(0), Bench(0)),
            Err(PositionError::MovementLocked)
        );
        let restart = game.restart_battle().unwrap();
        assert_eq!(old.seed, restart.seed);
        assert_ne!(old.id, restart.id);
        let mut drops = vec![CrystalDrop {
            quality: CrystalQuality::Blue,
            contents: [CrystalReward::Coins(3)].into(),
        }];
        let stale = |game: &mut MatchSession, id, drops: &mut Vec<CrystalDrop>| {
            assert_eq!(
                game.finish_battle(id, NodeResult::Loss, 0.0, drops, |_| unreachable!()),
                Err(FinishNodeError::StaleAttempt)
            );
            assert_eq!(drops.len(), 1);
        };
        stale(&mut game, old.id, &mut drops);
        game.leave_battle().unwrap();
        stale(&mut game, restart.id, &mut drops);
        assert!(game.preparation().is_err());
        assert_eq!(
            game.reposition(Field(0), Bench(0)),
            Err(PositionError::MovementLocked)
        );
        let current = game.reenter_battle(|| 88).unwrap();
        assert_eq!(current.seed, 88);
        stale(&mut game, restart.id, &mut drops);
        assert_eq!(
            game.finish_battle(current.id, NodeResult::Win, 101.0, &mut drops, |_| 0),
            Err(FinishNodeError::InvalidProgress)
        );
        assert_eq!(game.route().stage(), RouteStage::BattleStarted);
        assert_eq!(game.run().economy.coins(), 29);
        assert_eq!(game.run().crystals.pending().len(), 0);
        let mut final_drops = vec![CrystalDrop {
            quality: CrystalQuality::Gold,
            contents: [CrystalReward::Coins(7)].into(),
        }];
        let (paid, _) = game
            .finish_battle(current.id, NodeResult::Win, 100.0, &mut final_drops, |_| 0)
            .unwrap();
        assert_eq!(paid.gold.interest, 2);
        assert!(final_drops.is_empty());
        stale(&mut game, current.id, &mut drops);
        let (id, quality) = game.run().crystals.pending().next().unwrap();
        assert_eq!(quality, CrystalQuality::Gold);
        let second = game.start_battle(|| 3).unwrap();
        assert!(game.open_crystal(id).is_none());
        game.finish_battle(second.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
        let before = game.run().economy.coins();
        game.open_crystal(id).unwrap();
        assert_eq!(game.run().economy.coins(), before + 7);
        game.complete_investment(|_| 0).unwrap();
        let first = game.start_battle(|| 5).unwrap();
        let retry = game.restart_battle().unwrap();
        stale(&mut game, first.id, &mut drops);
        assert_eq!(game.run().health().current, 100);
        game.finish_battle(retry.id, NodeResult::Loss, 50.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().health().current, 90);
        assert_eq!(game.route().current().id, "1-4");
        game.preparation().unwrap().set_shop_locked(true);
        let battle = game.start_battle(|| 9).unwrap();
        game.finish_battle(
            battle.id,
            NodeResult::Win,
            100.0,
            &mut vec![],
            |_| unreachable!(),
        )
        .unwrap();
        assert_eq!(game.route().stage(), RouteStage::SupplyChoice);
        assert!(game.run().shop.locked());
        assert!(game.preparation().is_err());
        let supply = SupplyOption {
            character: crate::tests::character(0),
            equipment: &[10],
        };
        game.take_supply(&[supply], 0, |_| unreachable!()).unwrap();
        assert_eq!(game.route().current().id, "1-6");
        assert!(!game.run().shop.locked());
        assert_eq!(game.run().items.equipment()[0].definition_id, 10);
        assert!(game.preparation().is_ok());
    }

    #[test]
    fn restarting_every_battle_grants_one_drop_per_battle_across_three_planes() {
        let mut run = crate::tests::state();
        crate::tests::place_front(&mut run);
        run.set_health(Health {
            current: 100,
            maximum: 100,
        });
        let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
        let supply = [SupplyOption {
            character: crate::tests::character(0),
            equipment: &[10],
        }];
        for node in crate::route::ROUTE {
            assert_eq!(game.route().current(), node);
            match game.route().stage() {
                RouteStage::SupplyChoice => {
                    game.take_supply(&supply, 0, |_| 0).unwrap();
                    continue;
                }
                RouteStage::InvestmentChoice => {
                    game.complete_investment(|_| 0).unwrap();
                }
                stage => assert_eq!(stage, RouteStage::NodeEntered),
            }
            let first = game.start_battle(|| 42).unwrap();
            let retry = game.restart_battle().unwrap();
            let mut drops = vec![CrystalDrop {
                quality: CrystalQuality::Blue,
                contents: [CrystalReward::Coins(1)].into(),
            }];
            assert_eq!(
                game.finish_battle(
                    first.id,
                    NodeResult::Loss,
                    0.0,
                    &mut drops,
                    |_| unreachable!()
                ),
                Err(FinishNodeError::StaleAttempt)
            );
            game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut drops, |_| 0)
                .unwrap();
        }
        assert_eq!(game.route().stage(), RouteStage::Finished);
        assert_eq!(game.run().health().current, 100);
        assert_eq!(game.run().crystals.pending().len(), 20);
    }
}
