//! 对局持有运营状态。每次尝试只将只读局面与战斗种子交给战斗端。
use crate::route::{
    CountedInvestmentError, FinishNodeError, RouteChange, RouteProgress, RouteStage,
    StartBattleError, WrongRouteStage,
};
use crate::{
    CrystalDrop, CrystalId, GrantedCrystalReward, NodeResult, NodeSettlement, Position,
    PositionError, RunState, SupplyOption, TakeSupplyError,
    environment::{EnvironmentAction, EnvironmentId, InvestmentChoiceError, InvestmentQuality},
};
use currency_wars_rules::{ImbibitorLunaePath, LineupTrait};
use std::sync::atomic::{AtomicU64, Ordering};

#[derive(Clone, Copy, PartialEq, Eq)]
pub struct AttemptId {
    // 确认动作、所选环境和实际生效环境共同标识开局。
    opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    number: u64,
}

impl std::fmt::Debug for AttemptId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // 隐藏进程内签发顺序，让相同局面的调试输出保持一致。
        f.debug_struct("AttemptId")
            .field("opening", &self.opening)
            .finish_non_exhaustive()
    }
}

impl AttemptId {
    pub(crate) fn initial(
        opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    ) -> Self {
        Self { opening, number: 0 }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BattleStart {
    /// GridFightLevelBaseValue 的关卡基础攻击，按实际路线节点签发。
    pub level_base_attack: u32,
    pub id: AttemptId,
    pub seed: u64,
    /// 本次尝试使用的敌人难度增减值。
    pub enemy_difficulty_delta: i16,
    pub front_damage: super::FrontDamage,
    pub opening_enemy_loss: u16,
    pub opening_front_shield: u16,
}

// 4.7 TurnBasedGameData dfdfe3337，GridFightLevelBaseValue 按 ROUTE 的三个位面顺序。
const LEVEL_BASE_ATTACK: [u32; super::ROUTE.len()] = [
    5600, 5600, 5600, 7000, 8400, 8400, 9800, 9800, 11200, 17920, 22400, 26880, 26880, 31360,
    31360, 35840, 56000, 70000, 84000, 84000, 98000, 98000, 112000,
];

impl RunState {
    /// 备战时可读的装备效果来源。复制不生成库存实例，卸装后立即消失。
    pub fn battle_equipment(&self, recipient: crate::UnitId) -> Vec<crate::Equipment> {
        let copied = self
            .twin_dragons()
            .and_then(|(moon, companion)| (moon == recipient).then_some(companion));
        let mut items: Vec<_> = self
            .equipment()
            .iter()
            .filter_map(|&item| {
                let crate::EquipmentLocation::Equipped { unit, slot } = item.location else {
                    return None;
                };
                (unit == recipient || Some(unit) == copied).then_some((
                    unit != recipient,
                    slot,
                    item,
                ))
            })
            .collect();
        items.sort_by_key(|&(copy, slot, _)| (copy, slot));
        let mut ordered: Vec<_> = items.into_iter().map(|(_, _, item)| item).collect();
        self.apply_pam_privilege(&mut ordered);
        ordered
    }
}

/// 按实际场格顺序导出的参战成员，装备保留实例及原穿戴者。
#[derive(Debug)]
pub struct BattleMember {
    pub unit: crate::UnitId,
    pub field: usize,
    pub role: u32,
    pub stars: u8,
    /// 本局贡献的羁绊 S2 编号，按固有、额外、个人选择的顺序保留首次出现的编号，包含未激活项。
    pub trait_ids: Vec<u32>,
    pub equipment: Vec<crate::Equipment>,
    pub extra_height: u32,
    pub silver_wolf_console: Vec<u32>,
}

/// 本局跨战斗保留的累计值。每项都包含进入本场前已结算的部分。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BattleCounters {
    /// 飞霄实际获得的战勋，星级赠送由战斗另算。
    pub feixiao_merit: u32,
    /// 后台赛飞儿通过消灭敌人积攒的翻飞之币充能。
    pub cipher_coins: u32,
}

#[derive(Debug)]
pub struct BattleRoster {
    pub members: Vec<BattleMember>,
    pub traits: Vec<LineupTrait>,
    pub phainon_flame: u32,
    /// 本次尝试开始前已结算的飞霄战勋。
    pub feixiao_merit: u32,
    /// 本次尝试开始前已结算的赛飞儿翻飞之币充能。
    pub cipher_coins: u32,
    /// 当前花园为后台赛飞儿提供的基础点数。暂离后换位重进时重新计算。
    pub cipher_bonus_coins: u32,
    pub imbibitor_paths: Vec<ImbibitorLunaePath>,
    pub twin_dragons: Option<(crate::UnitId, crate::UnitId)>,
    pub svarog: Vec<u32>,
}

impl MatchSession {
    /// 只允许正在战斗的当前尝试读取本局名单。
    pub fn battle_roster(&self, id: AttemptId) -> Result<BattleRoster, String> {
        self.require_attempt(id)
            .map_err(|_| "stale battle attempt")?;
        let run = &self.run;
        let mut members = Vec::new();
        for (field, &occupant) in run.field().iter().enumerate() {
            let Some(id) = occupant else { continue };
            let unit = run.unit(id);
            let role = run
                .battle_role(unit.character)
                .ok_or_else(|| format!("missing S2 role for field {field}"))?;
            let height = run
                .growth_bonus_micros(id, crate::environment::GrowthProperty::ExtraHeight)
                .unwrap_or(0);
            if height % 1_000_000 != 0 {
                return Err(format!("fractional height for field {field}"));
            }
            members.push(BattleMember {
                unit: id,
                field,
                role,
                stars: unit.stars,
                trait_ids: run.battle_trait_ids(unit.character),
                equipment: run.battle_equipment(id),
                silver_wolf_console: run.console_for(id).to_vec(),
                extra_height: u32::try_from(height / 1_000_000).map_err(|_| "height overflow")?,
            });
        }
        let traits = (0..run.catalog().trait_count())
            .map(|index| {
                let local = crate::TraitId::from_index(index);
                let status = run.trait_status(local);
                LineupTrait {
                    id: run.catalog().trait_definition(local).s2_id,
                    members: status.members,
                    active_threshold: status.active_threshold,
                }
            })
            .collect();

        let upgrades = run.svarog_progress();
        Ok(BattleRoster {
            members,
            traits,
            phainon_flame: run.phainon_flame(),
            feixiao_merit: run.feixiao_merit(),
            cipher_coins: run.cipher_coins(),
            cipher_bonus_coins: run.cipher_bonus_coins(),
            imbibitor_paths: run.imbibitor_paths()?,
            twin_dragons: run.twin_dragons(),
            svarog: if upgrades.active {
                upgrades.enhancements.clone()
            } else {
                Vec::new()
            },
        })
    }
}
#[derive(Clone, Debug)]
pub struct MatchSession {
    run: RunState,
    route: RouteProgress,
    last_seed: u64,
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
            last_seed: 0,
            trotter_drops_claimed: false,
        })
    }

    pub fn run(&self) -> &RunState {
        &self.run
    }
    pub fn route(&self) -> &RouteProgress {
        &self.route
    }

    pub fn preparation(&mut self) -> Result<&mut RunState, WrongRouteStage> {
        self.route.require_stage(RouteStage::NodeEntered)?;
        Ok(&mut self.run)
    }

    pub fn open_crystal(&mut self, id: CrystalId) -> Option<Box<[GrantedCrystalReward]>> {
        match self.route.stage() {
            RouteStage::NodeEntered
            | RouteStage::InvestmentChoice
            | RouteStage::InvestmentGrant
            | RouteStage::QualityInvestmentChoice
            | RouteStage::SupplyChoice => self.run.open_crystal(id),
            _ => None,
        }
    }

    /// 备战时用茶歇替代本关奖励战。
    pub fn claim_tea_break(
        &mut self,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.route.claim_tea_break(&mut self.run, drops, below)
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

    /// 由策略服务确认 147 本轮实际计奖的持有数，发放金币并正式入场。
    pub fn complete_counted_investment(
        &mut self,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, CountedInvestmentError> {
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

    fn issue(&mut self, seed: u64) -> BattleStart {
        // 克隆的局面共享上次编号。每次签发从进程内取唯一序号，0 留给开局。
        // 序号仅用于身份校验，无需同步其他内存，也不参与战斗随机过程。
        static NEXT_ATTEMPT: AtomicU64 = AtomicU64::new(1);
        let id = &mut self.run.last_attempt;
        let mut current = NEXT_ATTEMPT.load(Ordering::Relaxed);
        id.number = loop {
            let next = current.checked_add(1).expect("attempt IDs exhausted");
            match NEXT_ATTEMPT.compare_exchange_weak(
                current,
                next,
                Ordering::Relaxed,
                Ordering::Relaxed,
            ) {
                Ok(number) => break number,
                Err(observed) => current = observed,
            }
        };
        let id = *id;
        self.route.sync_version(&self.run);
        self.last_seed = seed;
        self.trotter_drops_claimed = false;
        BattleStart {
            id,
            seed,
            front_damage: self.run.front_damage(),
            level_base_attack: LEVEL_BASE_ATTACK[self.route.index],
            opening_enemy_loss: self.run.battle_effects.opening_enemy_loss,
            opening_front_shield: self.run.battle_effects.opening_front_shield,
            enemy_difficulty_delta: self.run.enemy_difficulty_delta(self.route.current().kind),
        }
    }

    /// 奖励战、普通战、遭遇与首领战共用开战入口。校验通过后才取种子。
    pub fn start_battle(
        &mut self,
        seed: impl FnOnce() -> u64,
    ) -> Result<BattleStart, StartBattleError> {
        self.route
            .require_stage(RouteStage::NodeEntered)
            .map_err(StartBattleError::WrongStage)?;
        self.route.begin_attempt(&self.run)?;
        self.run.close_trailblaze_shop();
        Ok(self.issue(seed()))
    }

    pub fn restart_battle(&mut self) -> Result<BattleStart, WrongRouteStage> {
        self.route.require_stage(RouteStage::BattleStarted)?;
        Ok(self.issue(self.last_seed))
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
        Ok(self.issue(seed()))
    }

    /// 组装前、读取词缀与结算前统一检查当前会话阶段和回执编号。
    pub fn require_attempt(&self, id: AttemptId) -> Result<(), FinishNodeError> {
        if self.route.stage() != RouteStage::BattleStarted || id != self.run.last_attempt {
            return Err(FinishNodeError::StaleAttempt);
        }
        Ok(())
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
        self.require_attempt(id)?;
        let previous = self.run.battle_counters;
        if counters.feixiao_merit < previous.feixiao_merit
            || counters.cipher_coins < previous.cipher_coins
            || (counters.feixiao_merit > previous.feixiao_merit
                && self.run.feixiao_field().is_none())
            || (counters.cipher_coins > previous.cipher_coins && self.run.cipher_field().is_none())
        {
            return Err(FinishNodeError::InvalidOutcome);
        }
        let settled =
            self.route
                .finish_attempt(&mut self.run, result, progress, counters, drops, below)?;
        self.run.refresh_companion();
        Ok(settled)
    }

    /// 纯运营模拟按胜负和进度结算，沿用本局已记录的战勋和翻飞之币充能。
    /// 录入实际战果时使用 `match_core::BattleStartExt::finish_battle` 核对并写回累计值。
    /// 掉落由最终尝试提供，失败或过期时保留原列表。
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
    use crate::{CrystalQuality, CrystalReward, Health};
    use Position::*;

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
        assert_eq!(game.run().coins(), 29);
        assert_eq!(game.run().pending_crystals().len(), 0);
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
        let (id, quality) = game.run().pending_crystals().next().unwrap();
        assert_eq!(quality, CrystalQuality::Gold);
        let second = game.start_battle(|| 3).unwrap();
        assert!(game.open_crystal(id).is_none());
        game.finish_battle(second.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.route().stage(), RouteStage::InvestmentChoice);
        let before = game.run().coins();
        game.open_crystal(id).unwrap();
        assert_eq!(game.run().coins(), before + 7);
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
        assert!(game.run().shop_locked());
        assert!(game.preparation().is_err());
        let supply = SupplyOption {
            character: crate::tests::character(0),
            equipment: &[10],
        };
        game.take_supply(&[supply], 0, |_| unreachable!()).unwrap();
        assert_eq!(game.route().current().id, "1-6");
        assert!(!game.run().shop_locked());
        assert_eq!(game.run().equipment()[0].definition_id, 10);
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
        assert_eq!(game.run().pending_crystals().len(), 20);
    }
}
