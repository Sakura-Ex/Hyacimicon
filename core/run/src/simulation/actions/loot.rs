//! S2 训练用晶矿。按奖励组合和实测样本推算，已知掉落由 Finish 直接传入。
use super::{BattleReport, CrystalDrop, Draws, Error, NodeKind, NodeResult, Operation, Stream};
use crate::{
    Consumable as Item, CrystalQuality as Q, CrystalReward as R, EquipmentBoxKind as GearBox,
    RunState,
    items::{DICE, WEALTH_DIAMOND},
    route::NodeId,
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

use crate::{
    opponents::{EnemyLineup, SpawnId},
    session::{AttemptId, BattleStart, MatchSession},
};

/// 同一次签发内唯一，配合 AttemptId 回传。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropId(pub u16);

/// 战斗端每条规则最多触发一次。血量取该实例的剩余生命百分比。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DropTrigger {
    /// 进战替换时原单位已发放的奖励。击杀替换后的小扑满另计。
    Replaced(SpawnId),
    Exit(SpawnId),
    /// 仅击败时触发，逃跑或其他退场不发放。
    Defeat(SpawnId),
    HpAtMost(SpawnId, u8),
    /// 遭遇奖励所需的结算进度百分比，0 表示无门槛。
    ProgressAtLeast(u8),
}

/// 奖励内容留在运营端，战斗端按编号回报。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DropRule {
    pub id: DropId,
    pub trigger: DropTrigger,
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
    run.each_kill_drop(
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
                DropTrigger::ProgressAtLeast(run.difficulty().minimum_progress(node.kind)),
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
    /// 训练时用当前签发的战斗和最终战果组装一次 [Operation::Finish]。
    /// 返回的操作交给 [Self::submit] 入账，遭遇倍率由结算统一处理。
    /// 已有实测掉落时直接构造 [Operation::Finish]，空列表表示零掉落。
    ///
    /// 从本次战斗种子单独推算，重复调用不推进会话。战斗过期或尚未开局时返回错误。
    /// 战果、进度与统计的完整性在提交时校验。
    ///
    /// ```
    /// use run_core::{NodeResult,session::{ActionResult,BattleReport},simulation::{Operation,RunSession}};
    /// let mut game = RunSession::new(42);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// let ActionResult::Battle(start) = game.submit(game.decision().0,Operation::Start).unwrap() else {unreachable!()};
    /// let op = game.finish_with_loot(start.id,NodeResult::Win,100.,BattleReport::default()).unwrap();
    /// game.submit(game.decision().0,op).unwrap();
    /// ```
    pub fn finish_with_loot(
        &self,
        attempt: crate::session::AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
    ) -> Result<Operation, Error> {
        let game = self.game().ok_or(Error::Unexpected)?;
        let start = game
            .active_attempt(attempt)
            .map_err(|e| Error::Action(crate::session::ActionError::Finish(e)))?;
        let lineup = game.lineup(start);
        let plan = battle_loot(game, start, lineup.as_ref());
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
                    DropTrigger::ProgressAtLeast(min) => {
                        settlement_progress(game, result, progress) >= f64::from(min)
                    }
                };
                earned.then_some(drop)
            })
            .collect();
        Ok(Operation::Finish {
            attempt,
            result,
            progress,
            report,
            drops,
        })
    }

    /// 按战斗回执组装结算。空回执保留进战时已触发的替换奖励，重复或越界编号整份拒收。
    /// 编号来自 [crate::session::BattleInput::drop_rules]，始终使用签发时的顺序发奖。
    pub fn finish_with_receipt(
        &self,
        attempt: AttemptId,
        result: NodeResult,
        progress: f64,
        report: BattleReport,
        ids: &[DropId],
    ) -> Result<Operation, Error> {
        self.finish_plan(attempt, result, progress, report, |_, plan, settled| {
            receipt_drops(plan, ids, settled, report.stats.map(|stats| stats.kills))
        })
    }

    /// 从本次战斗的完整出场结果生成结算操作。击败、退场、生命阈值和进度分别判定。
    ///
    /// 按 `SpawnId` 关联战果，包含未出场的候补。缺项、重复、无效生命比例、统计击败数与名单不符或过期尝试会返回错误。
    /// 生命刺客攻击次数大于零时，至少一名本次签发的刺客必须已入场。
    /// 生成操作不改变余额。用当前步凭证调用 [Self::submit] 完成结算。
    ///
    /// ```
    /// use run_core::{
    ///     NodeResult, session::{ActionResult, BattleReport},
    ///     simulation::{Operation, RunSession, SpawnOutcome},
    /// };
    /// let mut game = RunSession::new(42);
    /// game.submit(game.decision().0, Operation::Choose(0)).unwrap();
    /// let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start).unwrap()
    ///     else { unreachable!() };
    /// let lineup = game.battle_input(start.id).unwrap().opponents.unwrap();
    /// let results: Vec<_> = lineup.members.iter().map(|m| (m.id, SpawnOutcome::Defeated)).collect();
    /// let op = game.finish_with_spawns(start.id, NodeResult::Win, 100., BattleReport::default(), &results).unwrap();
    /// game.submit(game.decision().0, op).unwrap();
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
                let lineup = lineup.ok_or(Error::InvalidDropReceipt)?;
                let receipt = receipt::SpawnReceipt::new(lineup, enemies)?;
                if let Some(stats) = report.stats
                    && (usize::from(stats.kills) != receipt.kills()
                        || stats.assassin_attacks != 0
                            && !lineup.squad_assassins().any(|id| receipt.entered(id)))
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
            .map_err(|e| Error::Action(crate::session::ActionError::Finish(e)))?;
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
    kills: Option<u16>,
) -> Result<Vec<CrystalDrop>, Error> {
    use DropTrigger::*;
    let mut seen = vec![false; plan.len()];
    let mut triggers = Vec::new();
    for id in ids {
        let i = usize::from(id.0);
        if i >= plan.len()
            || seen[i]
            || matches!(plan[i].0.trigger, DropTrigger::ProgressAtLeast(min) if progress < f64::from(min))
        {
            return Err(Error::InvalidDropReceipt);
        }
        seen[i] = true;
        let trigger = plan[i].0.trigger;
        if !triggers.contains(&trigger) {
            triggers.push(trigger);
        }
    }
    // 同一出场实例的多枚击败矿只证明一次击败。没有掉落的敌人也可能计入统计。
    if kills.is_some_and(|count| {
        triggers.iter().filter(|t| matches!(t, Defeat(_))).count() > usize::from(count)
    }) {
        return Err(Error::InvalidDropReceipt);
    }
    // 一次事件可以触发不相邻的多条规则。低血量档还必须包含此前经过的所有档位。
    for ((rule, _), &hit) in plan.iter().zip(&seen) {
        if hit {
            continue;
        }
        let missing = match rule.trigger {
            Exit(id) => triggers.contains(&Exit(id)) || triggers.contains(&Defeat(id)),
            Defeat(id) => triggers.contains(&Defeat(id)),
            HpAtMost(id, hp) => triggers.iter().any(|&reported| match reported {
                HpAtMost(other, low) => other == id && low <= hp,
                Defeat(other) => other == id,
                _ => false,
            }),
            Replaced(_) | ProgressAtLeast(_) => false,
        };
        if missing {
            return Err(Error::InvalidDropReceipt);
        }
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
mod tests {
    use super::*;
    #[test]
    fn replacing_the_giant_awards_the_original_bundle_even_if_the_new_spawn_escapes() {
        use crate::{environment::TrotterTheme, opponents::Plan, route::ROUTE};
        let mut group = Plan::draw(false, |_| 0)
            .lineup(21, ROUTE[21], None, Some(TrotterTheme::Super), &[], false)
            .unwrap();
        let giant = group.giant_trotter.unwrap();
        group.apply_console(15, true, |_| 0);
        assert_eq!(group.console_trotters, [giant]);
        let bundle = || {
            (0..12)
                .map(|i| {
                    let trigger = if i < 11 {
                        DropTrigger::Replaced(giant)
                    } else {
                        DropTrigger::Defeat(giant)
                    };
                    (
                        DropRule {
                            id: DropId(i),
                            trigger,
                            quality: Q::Gold,
                        },
                        single(Q::Gold, R::Coins(u32::from(i))),
                    )
                })
                .collect::<Vec<_>>()
        };
        let original = receipt_drops(bundle(), &[], 0., None).unwrap();
        assert_eq!(original.len(), 11);
        assert_eq!(
            receipt_drops(bundle(), &[DropId(3)], 100., None).unwrap(),
            original
        );
        for (end, count) in [
            (SpawnOutcome::Exited { min_hp_ratio: 0.2 }, 11),
            (SpawnOutcome::Defeated, 12),
        ] {
            let rows: Vec<_> = group
                .members
                .iter()
                .map(|m| {
                    (
                        m.id,
                        if m.id == giant {
                            end
                        } else {
                            SpawnOutcome::Pending
                        },
                    )
                })
                .collect();
            let receipt = receipt::SpawnReceipt::new(&group, &rows).unwrap();
            let earned: Vec<_> = bundle()
                .into_iter()
                .filter_map(|(rule, drop)| receipt.triggered(rule.trigger, 0.).then_some(drop))
                .collect();
            assert_eq!(earned.len(), count);
            assert_eq!(earned[..11], original);
        }
    }

    #[test]
    fn independent_trotters_can_be_claimed_separately_but_each_bundle_is_atomic() {
        let plan = || {
            // 同一个出场事件的掉落可以穿插在其他编号之间。
            [4, 1, 4, 1]
                .into_iter()
                .enumerate()
                .map(|(i, spawn)| {
                    (
                        DropRule {
                            id: DropId(i as u16),
                            trigger: DropTrigger::Defeat(SpawnId(spawn)),
                            quality: Q::Blue,
                        },
                        single(Q::Blue, R::Coins(i as u32)),
                    )
                })
                .collect()
        };
        for offset in [0, 1] {
            let ids = [DropId(offset), DropId(offset + 2)];
            assert_eq!(
                receipt_drops(plan(), &ids, 100., None).unwrap(),
                ids.map(|d| single(Q::Blue, R::Coins(d.0.into())))
            );
            assert_eq!(
                receipt_drops(plan(), &ids[..1], 100., None),
                Err(Error::InvalidDropReceipt)
            );
        }
        let both = [DropId(2), DropId(1), DropId(0), DropId(3)];
        assert_eq!(
            receipt_drops(plan(), &both, 100., Some(1)),
            Err(Error::InvalidDropReceipt)
        );
        assert_eq!(
            receipt_drops(plan(), &both, 100., Some(2)).unwrap().len(),
            4
        );
        assert_eq!(
            receipt_drops(plan(), &[DropId(0), DropId(3)], 100., None),
            Err(Error::InvalidDropReceipt)
        );
    }
    #[test]
    fn dual_drops_require_both_receipts_and_keep_separate_contents() {
        let plan = || {
            [0, 1]
                .map(|i| {
                    (
                        DropRule {
                            id: DropId(i),
                            trigger: DropTrigger::Defeat(SpawnId(4)),
                            quality: Q::Gold,
                        },
                        single(Q::Gold, R::Coins(u32::from(i) + 1)),
                    )
                })
                .to_vec()
        };
        assert!(receipt_drops(plan(), &[], 100., None).unwrap().is_empty());
        for i in 0..2 {
            assert_eq!(
                receipt_drops(plan(), &[DropId(i)], 100., None),
                Err(Error::InvalidDropReceipt)
            );
        }
        let drops = receipt_drops(plan(), &[DropId(1), DropId(0)], 0., None).unwrap();
        assert_eq!(
            drops,
            vec![single(Q::Gold, R::Coins(1)), single(Q::Gold, R::Coins(2))]
        );
    }

    #[test]
    fn extra_trotter_bundle_weights_by_plane() {
        for (plane, expected) in [
            (1, [35, 10, 35, 10, 8, 2, 0]),
            (2, [8, 2, 42, 13, 25, 10, 0]),
            (3, [0, 0, 10, 5, 50, 25, 10]),
        ] {
            let mut counts = [0; 7];
            for roll in 0..100 {
                let index = match bonus_trotter_reward(plane, roll) {
                    (Q::White, 1) => 0,
                    (Q::White, 2) => 1,
                    (Q::Blue, 1) => 2,
                    (Q::Blue, 2) => 3,
                    (Q::Gold, 1) => 4,
                    (Q::Gold, 2) => 5,
                    (Q::Rainbow, 1) => 6,
                    _ => panic!(),
                };
                counts[index] += 1;
            }
            assert_eq!(counts, expected);
        }
    }

    #[test]
    fn configured_quantity_keeps_whole_units_and_rolls_only_remainder() {
        assert_eq!(quantity(20000, |_| panic!()), 2);
        for units in [
            11000, 1200, 6600, 1000, 13000, 12000, 6700, 6000, 5000, 1500,
        ] {
            let total: usize = (0..10000)
                .map(|roll| {
                    quantity(units, |n| {
                        assert_eq!(n, 10000);
                        roll
                    })
                })
                .sum();
            assert_eq!(total, units);
        }
    }
    #[test]
    fn simulation_accepts_all_training_pools() {
        let mut game = RunSession::new(42);
        game.submit(game.decision().0, Operation::Choose(0))
            .unwrap();
        let run = game.game().unwrap().run();
        let mut rng = Draws::attempt(405, Stream::Settlement);
        for key in [
            NodeId(1, 1),
            NodeId(1, 2),
            NodeId(1, 8),
            NodeId(2, 6),
            NodeId(3, 6),
        ] {
            for tea in [false, true] {
                let drops = reward_node(run, key, tea, &mut rng);
                assert!(!drops.is_empty());
                assert!(drops.iter().all(|d| d.valid_for(run)));
                if tea && key == NodeId(2, 6) {
                    assert_eq!(drops.len(), 7);
                    assert!(
                        matches!(&*drops[2].contents, [R::Character(a),R::Character(b),R::Character(c)] if a==b && b==c && run.actual_cost(*a).number()==3)
                    );
                }
            }
        }
        // 普通节点应保留配置中的固定矿，并覆盖各行的可选额外掉落。
        for (node, min, max) in [
            (NodeId(1, 1), 4, 5),
            (NodeId(1, 2), 4, 6),
            (NodeId(1, 8), 6, 9),
            (NodeId(2, 6), 5, 9),
            (NodeId(3, 6), 4, 8),
        ] {
            let mut limits = (usize::MAX, 0);
            for _ in 0..2048 {
                let group = reward_node(run, node, false, &mut rng);
                limits = (limits.0.min(group.len()), limits.1.max(group.len()));
                if matches!(node, NodeId(1, 8) | NodeId(2, 6)) {
                    assert!(
                        group
                            .iter()
                            .any(|d| d.contents.as_ref() == [R::Box(GearBox::Basic)])
                    );
                }
                if node == NodeId(3, 6) {
                    assert!(
                        group
                            .iter()
                            .any(|d| d.contents.as_ref() == [R::Box(GearBox::Advanced)])
                    );
                }
            }
            assert_eq!(limits, (min, max), "{node:?}");
        }
        for node in crate::route::ROUTE {
            if matches!(node.kind, NodeKind::Battle | NodeKind::Encounter) {
                assert!(!reward_node(run, node.key, false, &mut rng).is_empty());
            }
        }
        for plane in 1..=3 {
            for level in 1..=5 {
                let drop = encounter(run, plane, level, &mut rng);
                assert!(drop.valid_for(run));
                match (plane, level) {
                    (1, 1) => assert_eq!(&*drop.contents, [R::Coins(2)]),
                    (1, 2) => assert_eq!(&*drop.contents, [R::ShopRefreshes(4)]),
                    (2, 4) => assert_eq!(&*drop.contents, [R::Item(Item::PerfectProjector)]),
                    (3, 2) => assert!(
                        matches!(&*drop.contents,[R::Character(id)] if run.actual_cost(*id).number()==5)
                    ),
                    (3, 4) => assert_eq!(&*drop.contents, [R::Equipment(WEALTH_DIAMOND)]),
                    (_, 5) => assert_eq!(drop.quality, Q::Rainbow),
                    _ => {}
                }
            }
        }
        for quality in [Q::White, Q::Blue, Q::Gold, Q::Rainbow] {
            for _ in 0..128 {
                let drop = crystal(run, quality, &mut rng);
                assert_eq!(drop.quality, quality);
                assert!(drop.valid_for(run), "{drop:?}");
            }
        }
    }
}
