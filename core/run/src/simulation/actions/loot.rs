//! S2 训练用晶矿。按奖励组合和实测样本推算，已知掉落由 Finish 直接传入。
use super::{BattleReport, CrystalDrop, Draws, Error, NodeKind, NodeResult, Operation, Stream};
use crate::{
    RunState,
    items::{
        Consumable as Item, CrystalQuality as Q, CrystalReward as R, DICE,
        EquipmentBoxKind as GearBox, WEALTH_DIAMOND,
    },
    opponents::{EnemyLineup, SpawnId},
    route::{
        NodeId,
        session::{AttemptId, BattleStart, MatchSession},
    },
    simulation::{
        RunSession,
        opening::{BASIC, GEAR},
    },
};

mod receipt;
pub use receipt::SpawnOutcome;

fn single(quality: Q, reward: R) -> CrystalDrop {
    CrystalDrop {
        quality,
        contents: Box::new([reward]),
    }
}

fn basic(rng: &mut Draws) -> CrystalDrop {
    single(Q::Blue, R::Equipment(rng.pick(&BASIC)))
}

fn advanced(rng: &mut Draws) -> CrystalDrop {
    single(Q::Gold, R::Equipment(rng.pick(&GEAR.advanced)))
}

fn recruit(run: &RunState, cost: u8, copies: usize, quality: Q, rng: &mut Draws) -> CrystalDrop {
    let candidates: Vec<_> = run
        .recruitable(cost, if copies == 3 { 2 } else { 1 })
        .collect();
    if candidates.is_empty() {
        return single(quality, R::Coins(u32::from(cost) * copies as u32));
    }
    let id = rng.pick(&candidates);
    CrystalDrop {
        quality,
        contents: vec![R::Character(id); copies].into_boxed_slice(),
    }
}

const WRENCH: R = R::Item(Item::RemovalWrench);
const FURNACE: R = R::Item(Item::Furnace);

// GridFightCombinationBonus 4.8.0 以万分位记录数量。服务端未公开小数处理，
// 训练时每个配置行独立试算余数，保留 90206 两行 203 的区别。
fn quantity(units: usize, mut draw: impl FnMut(usize) -> usize) -> usize {
    let remainder = units % 10000;
    units / 10000 + usize::from(remainder != 0 && draw(10000) < remainder)
}

fn standard(run: &RunState, key: NodeId, rng: &mut Draws) -> Vec<CrystalDrop> {
    // 结合工作簿补足未公开的矿内奖励。20019/20020 是奖励号，按同节点样本代入。
    let mut drops = Vec::new();
    let mut line = |id: u32, units| {
        for _ in 0..quantity(units, |n| rng.below(n)) {
            drops.push(match id {
                199 => single(Q::White, R::Coins(2)),
                102 => single(Q::White, FURNACE),
                103 => single(Q::White, WRENCH),
                203 | 204 => basic(rng),
                205 => single(Q::Blue, R::Box(GearBox::Basic)),
                206 => recruit(run, 3, 1, Q::Blue, rng),
                207 => recruit(run, 4, 1, Q::Blue, rng),
                208 => recruit(run, 4, if rng.below(2) == 0 { 1 } else { 2 }, Q::Blue, rng),
                303..=305 => crystal(run, Q::Gold, rng),
                120031 => single(Q::Gold, R::Box(GearBox::Advanced)),
                _ => unreachable!("standard reward table"),
            });
        }
    };
    match key {
        // 90303、90304
        NodeId(1, n @ (1 | 2)) => {
            line(199, 10000);
            line(if n == 1 { 102 } else { 103 }, 10000);
            line(203, 11000);
            line(204, 10000);
            if n == 2 {
                line(303, 1200);
            }
        }
        // 90204
        NodeId(1, 8) => {
            line(103, 10000);
            line(102, 6600);
            line(206, 10000);
            line(203, 11000);
            line(205, 10000);
            line(304, 1000);
            drops.push(recruit(run, 1, 2, Q::Blue, rng));
            drops.push(recruit(run, 2, 1, Q::Blue, rng));
        }
        // 90205
        NodeId(2, 6) => {
            line(103, 10000);
            line(102, 6700);
            line(205, 10000);
            line(207, 13000);
            line(203, 12000);
            line(304, 1000);
            drops.push(recruit(run, 3, 3, Q::Blue, rng));
        }
        // 90206
        NodeId(3, 6) => {
            line(103, 10000);
            line(102, 6700);
            line(120031, 10000);
            line(203, 6000);
            line(208, 20000);
            line(203, 5000);
            line(305, 1500);
        }
        _ => unreachable!("standard reward node"),
    }
    drops
}

/// 同一次签发内唯一，配合 AttemptId 回传。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropId(pub u16);

/// 战斗端每条规则最多触发一次。血量取该实例的剩余生命百分比。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropTrigger {
    /// 进战替换时原单位已发放的奖励。击杀替换后的小扑满另计。
    Replaced(SpawnId),
    /// 指定敌人永久退场时触发，含击败与逃跑。
    Exit(SpawnId),
    /// 仅击败时触发，逃跑或其他退场不发放。
    Defeat(SpawnId),
    /// 指定敌人生命首次降至给定百分数或更低时触发。
    HpAtMost(SpawnId, u8),
    /// 遭遇奖励所需的结算进度百分比，0 表示无门槛。
    ProgressAtLeast(u8),
}

/// 奖励内容留在运营端，战斗端按编号回报。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropRule {
    /// 本次战斗内的掉落规则编号，回执中每个编号至多出现一次。
    pub id: DropId,
    /// 与出场实例或遭遇进度绑定的领取条件。
    pub trigger: DropTrigger,
    /// 触发后发放的晶矿品质，具体内容由运营端保留。
    pub quality: Q,
}

// 神奇动物击败后的整组奖励。各位面白蓝金可双掉，彩矿只出单枚，权重见 loot.md。
fn bonus_trotter_reward(plane: u8, roll: usize) -> (Q, u8) {
    match (plane, roll) {
        (1, 0..35) | (2, 0..8) => (Q::White, 1),
        (1, 35..45) | (2, 8..10) => (Q::White, 2),
        (1, 45..80) | (2, 10..52) | (3, 0..10) => (Q::Blue, 1),
        (1, 80..90) | (2, 52..65) | (3, 10..15) => (Q::Blue, 2),
        (1, 98..100) | (2, 90..100) | (3, 65..90) => (Q::Gold, 2),
        (3, 90..100) => (Q::Rainbow, 1),
        _ => (Q::Gold, 1),
    }
}

// 战斗种子单独派生敌人流，与本局预抽和掉落内容分开。
pub(crate) fn roll_console(lineup: &mut EnemyLineup, seed: u64, percent: u8, final_reward: bool) {
    let mut draws = Draws::attempt(seed, Stream::Opponents);
    lineup.apply_console(percent, final_reward, |upper| draws.below(upper));
}

/// 已命中「爆晶矿」的击败序号和矿色。同次击败可以分别触发多项投资。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvestmentDrop {
    /// 本次尝试累计永久击败的原始敌人数量，从一开始。
    pub kill: u16,
    /// 指定击败序号已触发的投资晶矿品质。
    pub quality: Q,
}

/// 当前战斗内已经发生的掉落。两类矿分别按规则编号和击败顺序排列。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CrystalSnapshot {
    /// 预定敌人已经触发的矿。遭遇进度奖励在结算时另发。
    pub fixed: Vec<DropRule>,
    /// 由本次战斗的种子和实际击败数触发的矿。
    pub investment: Vec<InvestmentDrop>,
}

/// 触发判定和矿内奖励使用不同子流。击败前缀在任何观察时刻都与结算一致。
pub(crate) fn kill_loot(
    game: &MatchSession,
    start: &BattleStart,
) -> Option<crate::event::KillLoot> {
    use rand_chacha::{ChaCha8Rng, rand_core::SeedableRng};
    if !start.required_stats.kills {
        return None;
    }
    let enemies =
        u16::try_from(game.lineup(start)?.members.len()).expect("enemy count fits SpawnId");
    let mut rng = ChaCha8Rng::seed_from_u64(start.seed);
    rng.set_stream(1 << 62);
    let mut contents = Draws::attempt(start.seed, Stream::KillLoot);
    let mut crystals = Vec::new();
    let run = game.run();
    run.effects.each_kill_drop(
        enemies,
        &mut |n| crate::sampling::below(&mut rng, n),
        |kill| {
            let quality = contents.pick(&[Q::White, Q::Blue, Q::Gold]);
            crystals.push((kill, crystal(run, quality, &mut contents)));
        },
    );
    Some(crate::event::KillLoot { enemies, crystals })
}

pub(crate) fn battle_loot(
    game: &MatchSession,
    start: &BattleStart,
    lineup: Option<&EnemyLineup>,
) -> Vec<(DropRule, CrystalDrop)> {
    let mut plan = Vec::new();
    let mut add = |trigger, drop: CrystalDrop| {
        let rule = DropRule {
            id: DropId(plan.len() as u16),
            trigger,
            quality: drop.quality,
        };
        plan.push((rule, drop));
    };
    let run = game.run();
    let node = game.route().current();
    // 只使用整局预定的敌人、原模板和所选难度。暂离后同一只怪保留矿的品质和分配。
    let seed = game
        .route()
        .opponents
        .as_ref()
        .map_or(start.seed, |plan| plan.loot_seed);
    let mut rng = Draws::fixed_loot(
        seed,
        game.route().current_template(),
        start.encounter_difficulty,
    );
    if node.kind == NodeKind::Encounter {
        if let Some(level) = start.encounter_reward_level {
            add(
                DropTrigger::ProgressAtLeast(run.shop.difficulty().minimum_progress(node.kind)),
                encounter(run, node.plane(), level, &mut rng),
            );
        }
    } else if node.kind == NodeKind::Reward
        && let Some(lineup) = lineup
    {
        let regular: Vec<_> = lineup
            .members
            .iter()
            .filter(|m| Some(m.id) != lineup.giant_trotter && Some(m.id) != lineup.bonus_trotter)
            .map(|m| m.id)
            .collect();
        let drops = reward_node(run, game.route().current_template(), false, &mut rng);
        // 逐怪权重未知，普通矿独立等概率分给小扑满。
        for drop in drops {
            add(DropTrigger::Exit(rng.pick(&regular)), drop);
        }
        if let Some(id) = lineup.giant_trotter {
            // 先按原有顺序分配全部内容。病毒只改变触发条件，不改变抽取或小扑满的份额。
            let original = |trigger| {
                if lineup.console_trotters.contains(&id) {
                    DropTrigger::Replaced(id)
                } else {
                    trigger
                }
            };
            for (hp, q) in [(90, Q::Blue), (75, Q::Blue), (55, Q::Gold), (30, Q::Gold)] {
                let trigger = original(DropTrigger::HpAtMost(id, hp));
                add(trigger, crystal(run, q, &mut rng));
                if matches!(hp, 75 | 55) {
                    for _ in 0..2 {
                        add(trigger, single(Q::White, R::Coins(2)));
                    }
                } else if hp == 30 {
                    add(trigger, recruit(run, 4, 1, Q::Blue, &mut rng));
                    add(trigger, basic(&mut rng));
                }
            }
            add(
                original(DropTrigger::Exit(id)),
                crystal(run, Q::Rainbow, &mut rng),
            );
        }
    }
    if let Some(id) = lineup.and_then(|group| group.bonus_trotter) {
        // 追加到原计划末尾。双矿共用击败条件，每枚矿独立抽取内容。
        let (quality, count) = bonus_trotter_reward(node.plane(), rng.below(100));
        for _ in 0..count {
            add(DropTrigger::Defeat(id), crystal(run, quality, &mut rng));
        }
    }
    // 独立追加、泡泡狼、控制台依次抽取。两种替换暂按击败每只给一枚金矿。
    if let Some(group) = lineup {
        for &id in group.hacked_trotters.iter().chain(&group.console_trotters) {
            add(DropTrigger::Defeat(id), crystal(run, Q::Gold, &mut rng));
        }
    }
    plan
}

pub(super) fn reward_node(
    run: &RunState,
    key: NodeId,
    tea: bool,
    rng: &mut Draws,
) -> Vec<CrystalDrop> {
    let white = |r| single(Q::White, r);
    let blue_box = || single(Q::Blue, R::Box(GearBox::Basic));
    let gold_box = || single(Q::Gold, R::Box(GearBox::Advanced));
    let role = |cost, count, rng: &mut Draws| recruit(run, cost, count, Q::Blue, rng);
    // 投资将战斗和遭遇改为奖励时，暂借用本位面的首领前奖励组。
    let key = match key {
        NodeId(1, 3..=7) if !tea => NodeId(1, 8),
        NodeId(plane @ (2 | 3), 1..=5) if !tea => NodeId(plane, 6),
        other => other,
    };
    if !tea || matches!(key, NodeId(1, 1 | 2)) {
        return standard(run, key, rng);
    }
    match key {
        NodeId(1, 8) if rng.below(2) == 0 => vec![
            white(WRENCH),
            blue_box(),
            role(2, 1, rng),
            role(3, 1, rng),
            basic(rng),
            basic(rng),
            basic(rng),
            single(Q::Gold, R::Equipment(DICE)),
        ],
        NodeId(1, 8) => vec![
            white(WRENCH),
            white(FURNACE),
            basic(rng),
            blue_box(),
            role(1, 2, rng),
            role(2, 1, rng),
            role(3, 1, rng),
        ],
        NodeId(2, 6) => vec![
            white(R::Coins(1)),
            white(FURNACE),
            role(3, 3, rng),
            role(4, 1, rng),
            role(4, 1, rng),
            blue_box(),
            basic(rng),
        ],
        NodeId(3, 6) => vec![
            white(FURNACE),
            white(WRENCH),
            role(4, 1, rng),
            role(4, 1, rng),
            basic(rng),
            basic(rng),
            gold_box(),
        ],
        // 非法茶歇仍交给正式路线校验，保持错误类型。
        _ => Vec::new(),
    }
}

// 16 枚白矿、33 枚蓝矿、3 枚金矿。彩矿无开矿记录，先给进阶装备和金币。
pub(super) fn crystal(run: &RunState, quality: Q, rng: &mut Draws) -> CrystalDrop {
    match quality {
        Q::White => single(
            quality,
            match rng.below(16) {
                0..=3 => R::Coins(2),
                4..=5 => R::Coins(1),
                6..=10 => FURNACE,
                _ => WRENCH,
            },
        ),
        Q::Blue => match rng.below(33) {
            0..=17 => basic(rng),
            18..=20 => single(quality, R::Box(GearBox::Basic)),
            21 => recruit(run, 1, 2, quality, rng),
            22..=23 => recruit(run, 2, 1, quality, rng),
            24..=25 => recruit(run, 3, 1, quality, rng),
            26 => recruit(run, 3, 3, quality, rng),
            27 => recruit(run, 4, 2, quality, rng),
            _ => recruit(run, 4, 1, quality, rng),
        },
        Q::Gold => single(
            quality,
            if rng.below(3) == 0 {
                R::Equipment(DICE)
            } else {
                R::Box(GearBox::Advanced)
            },
        ),
        Q::Rainbow => CrystalDrop {
            quality,
            contents: Box::new([R::Equipment(rng.pick(&GEAR.advanced)), R::Coins(8)]),
        },
    }
}

fn encounter(run: &RunState, plane: u8, level: u8, rng: &mut Draws) -> CrystalDrop {
    match (plane, level) {
        (1, 1) => single(Q::White, R::Coins(2)),
        (_, 1) => single(Q::White, R::Coins(3)),
        (1, 2) => single(Q::Blue, R::ShopRefreshes(4)),
        (_, 2) => recruit(run, 5, 1, Q::Gold, rng),
        (_, 3) => advanced(rng),
        (3, 4) => single(Q::Gold, R::Equipment(WEALTH_DIAMOND)),
        (_, 4) => single(Q::Gold, R::Item(Item::PerfectProjector)),
        _ => crystal(run, Q::Rainbow, rng),
    }
}

// 伙伴的首次保护把战果和进度一并改为完胜。真实退场与击败仍按原战报。
fn settlement_progress(game: &MatchSession, result: NodeResult, progress: f64) -> f64 {
    if result == NodeResult::Loss && game.run().companion.protects() {
        100.
    } else {
        progress
    }
}

impl RunSession {
    /// 只有整场进度时，估算本次战斗的掉落并生成 [`Operation::Finish`]。
    ///
    /// 传入实际进度百分数。遇到首次失败保护时，遭遇门槛使用保护后的进度，逐怪掉落仍据原始进度估算。
    /// 有逐怪记录时优先使用 [`Self::finish_with_spawns`]，已知触发编号时使用 [`Self::finish_with_receipt`]。
    ///
    /// # 错误
    ///
    /// 尚未开局或尝试已失效时返回错误。重复估算保留会话进度。
    /// [`Self::submit`] 再核对战果、进度和统计，成功后发放奖励。
    ///
    /// ```
    /// use run_core::route::{NodeResult, session::{ActionResult, BattleReport}};
    /// use run_core::simulation::{Operation, RunSession};
    ///
    /// let mut game = RunSession::new(42);
    /// game.submit(game.decision().0, Operation::Choose(0))?;
    /// let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start)?
    ///     else { unreachable!() };
    /// let report = BattleReport::default();
    /// let op = game.finish_with_loot(start.id, NodeResult::Win, 100.0, report)?;
    /// assert!(matches!(game.submit(game.decision().0, op)?, ActionResult::Settlement(_)));
    /// # Ok::<(), run_core::simulation::Error>(())
    /// ```
    pub fn finish_with_loot(
        &self,
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
    ) -> Result<Operation, Error> {
        self.finish_plan(attempt, result, progress, report, |_, plan, settled| {
            let regular = plan
                .iter()
                .take_while(|(r, _)| matches!(r.trigger, DropTrigger::Exit(_)))
                .count();
            let count = (progress.clamp(0., 100.) * regular as f64 / 100.).round() as usize;
            let drops = plan
                .into_iter()
                .enumerate()
                .filter_map(|(i, (rule, drop))| {
                    let earned = match rule.trigger {
                        DropTrigger::Replaced(_) => true,
                        DropTrigger::Exit(_) if i < regular => i < count,
                        DropTrigger::Exit(_) | DropTrigger::Defeat(_) => progress >= 100.,
                        DropTrigger::HpAtMost(_, hp) => progress >= f64::from(100 - hp),
                        DropTrigger::ProgressAtLeast(min) => settled >= f64::from(min),
                    };
                    earned.then_some(drop)
                })
                .collect();
            Ok(drops)
        })
    }

    /// 按战斗回执组装结算。空回执保留进战时已触发的替换奖励，重复或越界编号整份拒收。
    /// 编号来自 [crate::route::session::BattleInput::drop_rules]，始终使用签发时的顺序发奖。
    ///
    /// 这里只生成待提交的操作。用 [`Self::submit`] 交回本步凭证和操作后，奖励才进入局面。
    /// 需要由运营端匹配逐怪结果时用 [`Self::finish_with_spawns`]。
    ///
    /// # 示例
    ///
    /// 以下示例从首关名单提取已击败敌人对应的固定掉落。
    ///
    /// ```
    /// use run_core::route::{NodeResult, session::{ActionResult, BattleReport}};
    /// use run_core::simulation::{Operation, RunSession, SpawnOutcome};
    ///
    /// # let mut game = RunSession::new(42);
    /// # game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// # let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start).unwrap()
    /// #     else { unreachable!() };
    /// let input = game.battle_input(start.id).unwrap();
    /// let enemies: Vec<_> = input.opponents.as_ref().unwrap().members.iter()
    ///     .map(|enemy| (enemy.id, SpawnOutcome::Defeated))
    ///     .collect();
    /// let ids: Vec<_> = input.dropped_crystals(&enemies)?.iter().map(|drop| drop.id).collect();
    ///
    /// let step = game.decision().0;
    /// let report = BattleReport::default();
    /// let finish = game.finish_with_receipt(input.id, NodeResult::Win, 100.0, report, &ids)?;
    /// assert_eq!(game.decision().0, step);
    /// assert!(matches!(game.submit(step, finish)?, ActionResult::Settlement(_)));
    /// assert_eq!(game.game().unwrap().route().current().id, "1-2");
    /// # Ok::<(), run_core::simulation::Error>(())
    /// ```
    pub fn finish_with_receipt(
        &self,
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        ids: &[DropId],
    ) -> Result<Operation, Error> {
        self.finish_plan(attempt, result, progress, report, |_, plan, settled| {
            receipt_drops(plan, ids, settled)
        })
    }

    /// 从本次战斗的完整出场结果生成结算操作。击败、退场、生命阈值和进度分别判定。
    ///
    /// 按 `SpawnId` 关联战果，包含未出场的候补。缺项、重复、无效生命比例、统计击败数与名单不符或过期尝试会返回错误。
    /// 生成操作不改变余额。用当前步凭证调用 [Self::submit] 完成结算。
    ///
    /// ```
    /// use run_core::{
    ///     route::{NodeResult, session::{ActionResult, BattleReport}},
    ///     simulation::{Operation, RunSession, SpawnOutcome},
    /// };
    /// let mut game = RunSession::new(42);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start).unwrap()
    ///     else { unreachable!() };
    /// let lineup = game.battle_input(start.id).unwrap().opponents.unwrap();
    /// let results: Vec<_> = lineup.members.iter().map(|m| (m.id, SpawnOutcome::Defeated)).collect();
    /// let report = BattleReport::default();
    /// let op = game.finish_with_spawns(start.id, NodeResult::Win, 100.0, report, &results)?;
    /// assert!(matches!(game.submit(game.decision().0, op)?, ActionResult::Settlement(_)));
    /// # Ok::<(), run_core::simulation::Error>(())
    /// ```
    pub fn finish_with_spawns(
        &self,
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        enemies: &[(SpawnId, SpawnOutcome)],
    ) -> Result<Operation, Error> {
        self.finish_plan(
            attempt,
            result,
            progress,
            report,
            |lineup, plan, settled| {
                let receipt =
                    receipt::SpawnReceipt::new(lineup.ok_or(Error::InvalidDropReceipt)?, enemies)?;
                if let Some(stats) = report.stats
                    && usize::from(stats.kills) != receipt.kills()
                {
                    return Err(Error::InvalidDropReceipt);
                }
                Ok(plan
                    .into_iter()
                    .filter_map(|(rule, drop)| {
                        receipt.triggered(rule.trigger, settled).then_some(drop)
                    })
                    .collect())
            },
        )
    }

    fn finish_plan(
        &self,
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        select: impl FnOnce(
            Option<&EnemyLineup>,
            Vec<(DropRule, CrystalDrop)>,
            f64,
        ) -> Result<Vec<CrystalDrop>, Error>,
    ) -> Result<Operation, Error> {
        let game = self.game().ok_or(Error::Unexpected)?;
        let start = game
            .active_attempt(attempt)
            .map_err(|e| Error::Action(crate::route::session::ActionError::Finish(e)))?;
        let lineup = game.lineup(start);
        let plan = battle_loot(game, start, lineup.as_ref());
        let drops = select(
            lineup.as_ref(),
            plan,
            settlement_progress(game, result, progress),
        )?;
        Ok(Operation::Finish {
            attempt,
            result,
            progress,
            report,
            drops,
        })
    }
}

fn receipt_drops(
    plan: Vec<(DropRule, CrystalDrop)>,
    ids: &[DropId],
    progress: f64,
) -> Result<Vec<CrystalDrop>, Error> {
    let mut seen = vec![false; plan.len()];
    for id in ids {
        let i = usize::from(id.0);
        if i >= plan.len()
            || seen[i]
            || matches!(plan[i].0.trigger, DropTrigger::ProgressAtLeast(min) if progress < f64::from(min))
        {
            return Err(Error::InvalidDropReceipt);
        }
        seen[i] = true;
    }
    // 同一只扑满只有一个击败事件，双矿必须一同领取或一同放弃。
    if plan.windows(2).zip(seen.windows(2)).any(|(rules, hits)| {
        matches!(rules[0].0.trigger, DropTrigger::Defeat(_))
            && rules[0].0.trigger == rules[1].0.trigger
            && hits[0] != hits[1]
    }) {
        return Err(Error::InvalidDropReceipt);
    }
    let drops = plan
        .into_iter()
        .zip(seen)
        .filter_map(|((rule, drop), hit)| {
            (hit || matches!(rule.trigger, DropTrigger::Replaced(_))).then_some(drop)
        })
        .collect();
    Ok(drops)
}

#[cfg(test)]
mod tests;
