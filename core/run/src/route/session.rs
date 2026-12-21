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
use battle_core::model::{
    BattlePosition, BattleRow, CharacterBuild, LineupTrait, Mechanics, Scenario, TeamBuild,
    TwinDragonsBuild,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AttemptId {
    // 确认动作、所选环境和实际生效环境共同标识开局。
    opening: Option<(EnvironmentAction, EnvironmentId, EnvironmentId)>,
    number: u64,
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

impl BattleStart {
    /// allies 按 field 跳过空格后的顺序提供。沿用已有面板和战斗端试用技能等级。
    pub fn install_lineup(&self, run: &RunState, scene: &mut Scenario) -> Result<(), String> {
        self.install_lineup_with(run, scene, TeamBuild::default(), |_, _| {})
    }

    /// 传入签发本次尝试的会话局面，按运营实例补充已确认的培养配置。
    /// 显式站位须与跳过空格后的场格顺序一致。整队参数由战斗端解释。
    /// 阵容身份、星级和场格来自本次运营局面。失败时原场景保持不变。
    pub fn install_lineup_with(
        &self,
        run: &RunState,
        scene: &mut Scenario,
        team: TeamBuild,
        configure: impl FnMut(crate::UnitId, &mut CharacterBuild),
    ) -> Result<(), String> {
        // 常规入口沿用调用方提供的有效面板。需要从装备定义构造效果时用下方入口。
        self.install_lineup_with_equipment(run, scene, team, configure, |_, _, _| Ok(()))
    }

    /// 从未计装备的面板安装。每件装备按实际受益者调用一次，保留原实例及穿戴者。
    pub fn install_lineup_with_equipment(
        &self,
        run: &RunState,
        scene: &mut Scenario,
        mut team: TeamBuild,
        mut configure: impl FnMut(crate::UnitId, &mut CharacterBuild),
        mut equip: impl FnMut(&mut Scenario, usize, crate::Equipment) -> Result<(), String>,
    ) -> Result<(), String> {
        if self.id != run.last_attempt {
            return Err("stale battle attempt".into());
        }
        let mut fields = Vec::with_capacity(scene.allies.len());
        let mut lineup = Vec::with_capacity(scene.allies.len());
        let mut equipment = Vec::with_capacity(scene.allies.len());
        for (field, &occupant) in run.field().iter().enumerate() {
            let Some(id) = occupant else { continue };
            let index = lineup.len();
            let ally = scene
                .allies
                .get(index)
                .ok_or("missing ally for occupied field")?;
            let unit = run.unit(id);
            let role = run
                .catalog()
                .s2_role(unit.character)
                .ok_or_else(|| format!("missing S2 role for field {field}"))?;
            let mut build = CharacterBuild::new(&ally.id, role);
            build.stars = unit.stars;
            if let Some(panel) = scene.mechanics.currency_wars.get(index) {
                build.eidolons = panel.eidolons;
            }
            configure(id, &mut build);
            if let Some(height) =
                run.growth_bonus_micros(id, crate::environment::GrowthProperty::ExtraHeight)
            {
                if height % 1_000_000 != 0 {
                    return Err(format!("fractional height for field {field}"));
                }
                build.extra_height = build
                    .extra_height
                    .checked_add(u32::try_from(height / 1_000_000).map_err(|_| "height overflow")?)
                    .ok_or("height overflow")?;
            }
            let pieces = run.battle_equipment(id);
            build.equipment_ids = pieces.iter().map(|item| item.definition_id).collect();
            equipment.push(pieces);
            if build.owner != ally.id || build.id != role || build.stars != unit.stars {
                return Err(format!("cannot override field {field} identity or stars"));
            }
            fields.push(field);
            lineup.push(build);
        }
        if lineup.is_empty() || lineup.len() != scene.allies.len() {
            return Err("expected one ally per occupied field and a nonempty lineup".into());
        }

        run.merge_svarog(&mut team.svarog)?;
        team.trait_status = (0..run.catalog().trait_count())
            .map(|index| {
                let status = run.trait_status(crate::TraitId::from_index(index));
                LineupTrait {
                    id: None,
                    members: status.members,
                    active_threshold: status.active_threshold,
                }
            })
            .collect();
        for (local, id) in run.catalog().s2_trait_ids() {
            team.trait_status[local.index()].id = Some(id);
        }
        team.phainon_flame = run.phainon_flame();
        team.level_base_attack = f64::from(self.level_base_attack);
        // 旧目录可省略独立羁绊。保留其余羁绊的本地下标和转化前人数。
        if lineup.iter().any(|build| build.id == 140802)
            && !team.trait_status.iter().any(|s| s.id == Some(300202))
        {
            team.trait_status.push(LineupTrait {
                id: Some(300202),
                members: 1,
                active_threshold: 1,
            });
        }
        team.imbibitor_lunae = run.imbibitor_paths()?;
        let index_of = |id| {
            fields
                .iter()
                .position(|&field| run.field()[field] == Some(id))
        };
        let pair = run.twin_dragons();
        team.twin_dragons = if let Some((moon, companion)) = pair {
            let owner = |id| {
                index_of(id)
                    .map(|i| lineup[i].owner.clone())
                    .ok_or("missing Twin Dragons field member")
            };
            Some(TwinDragonsBuild {
                imbibitor: owner(moon)?,
                companion: owner(companion)?,
                level_base_attack: team.level_base_attack,
            })
        } else {
            None
        };

        let expected = fields.iter().copied().map(Self::position);
        let positions = &scene.mechanics.ally_positions;
        if !positions.is_empty() && positions.iter().copied().ne(expected) {
            return Err("ally positions must follow occupied field order".into());
        }
        // 站位、开场效果与装备一起回滚，失败时保留调用方的原始面板。
        let mut prepared = scene.clone();
        self.apply_to(&mut prepared.mechanics, &fields);
        prepared.install_lineup_with_equipment(&lineup, team, |battle, index, original| {
            for &item in &equipment[original] {
                equip(battle, index, item)?;
            }
            Ok(())
        })?;
        *scene = prepared;
        Ok(())
    }

    /// 按 allies 顺序传入场格下标。重用场景时覆盖上次的倍率与开场效果。
    pub fn apply_to(&self, mechanics: &mut Mechanics, fields: &[usize]) {
        mechanics.ally_positions.clear();
        mechanics
            .ally_positions
            .extend(fields.iter().copied().map(Self::position));
        for (panel, pos) in mechanics
            .currency_wars
            .iter_mut()
            .zip(&mechanics.ally_positions)
        {
            if let BattlePosition::Line { row, .. } = pos {
                panel.row = *row;
            }
        }
        self.apply_effects(mechanics, fields);
    }

    fn position(field: usize) -> BattlePosition {
        let (row, slot) = if field < crate::board::FRONT_SLOTS {
            (BattleRow::Front, field)
        } else {
            (BattleRow::Back, field - crate::board::FRONT_SLOTS)
        };
        BattlePosition::Line { row, slot }
    }

    fn apply_effects(&self, mechanics: &mut Mechanics, fields: &[usize]) {
        self.front_damage
            .apply_to(mechanics, fields.iter().copied());
        mechanics.opening_enemy_hp_loss_percent = self.opening_enemy_loss;
        let shields = &mut mechanics.opening_ally_shield_percent;
        shields.clear();
        if self.opening_front_shield > 0 {
            shields.extend(fields.iter().map(|&i| {
                if i < crate::board::FRONT_SLOTS {
                    self.opening_front_shield
                } else {
                    0
                }
            }));
        }
    }
}

#[derive(Clone, Debug)]
pub struct MatchSession {
    run: RunState,
    route: RouteProgress,
    last_seed: u64,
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
        // 尝试序号随局面保存，重新接管备战时不能再次签发旧编号。
        let id = &mut self.run.last_attempt;
        id.number = id.number.checked_add(1).expect("attempt IDs exhausted");
        let id = *id;
        self.route.sync_version(&self.run);
        self.last_seed = seed;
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

    pub fn reposition(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        if !matches!(
            self.route.stage(),
            RouteStage::NodeEntered | RouteStage::BattlePaused
        ) {
            return Err(PositionError::MovementLocked);
        }
        self.run.swap_positions(a, b)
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

    fn require_attempt(&self, id: AttemptId) -> Result<(), FinishNodeError> {
        if self.route.stage() != RouteStage::BattleStarted || id != self.run.last_attempt {
            return Err(FinishNodeError::StaleAttempt);
        }
        Ok(())
    }

    /// 只为当前尝试返回仍生效的敌人词缀 ID。
    pub fn battle_affixes(&self, id: AttemptId) -> Result<Option<&[u32]>, FinishNodeError> {
        self.require_attempt(id)?;
        Ok(self.run.enemy_affixes())
    }

    /// 回执编号只在本局有效。掉落由最终尝试提供，失败或过期时保留原列表。
    pub fn finish_battle(
        &mut self,
        id: AttemptId,
        result: NodeResult,
        progress: f64,
        drops: &mut Vec<CrystalDrop>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_attempt(id)?;
        self.route
            .finish_attempt(&mut self.run, result, progress, drops, below)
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
        game.reposition(Field(0), Bench(0)).unwrap();
        assert_eq!(
            game.reenter_battle(|| unreachable!()),
            Err(StartBattleError::EmptyFront)
        );
        game.reposition(Bench(0), Field(0)).unwrap();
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
