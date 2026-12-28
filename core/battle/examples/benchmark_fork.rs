//! 比较在同一自然回合选招点创建分支与从开局回放的耗时。
//!
//! 固定种子 42，手动回放默认提交首个合法操作。`turn` 按自然回合选招窗口计数，
//! `team-waves` 取第 1、3 次，`silver-wolf` 和 `aventurine-sp` 取第 2 次。
//! `fork` 复制等待提交的会话，`replay` 从头重建到同一窗口。
//! `fork_and_advance` 创建分支后提交首项，再推进到下一决策或战斗结束。
//! `auto` 从开局运行自动战斗，计入模拟期间的会话销毁。
//!
//! 计时包含保存返回值的开销，返回的会话或战果在计时结束后销毁。
//! `session_inline_bytes` 仅统计 [`BattleSession`] 自身的字节数，不含堆分配和借用的场景。
//!
//! 在仓库根目录运行 `cargo run -p battle-core --example benchmark_fork --features diagnostics --release --locked`。
use battle_core::{
    content::{CharacterBuild, TeamBuild},
    decision::{DecisionPoint, Operation},
    diagnostics::ScenarioFile,
    elements::{Element, ElementProfile},
    engine::{simulate, BattleSession, BattleStep},
    model::{AhaMoment, BattleRow, CurrencyWarsPanel, Scenario},
};
use std::{hint::black_box, time::Instant};

const SEED: u64 = 42;

fn performer(id: u32, element: Element) -> Scenario {
    let mut s = ScenarioFile::from_slice(include_bytes!("duel.json"))
        .unwrap()
        .battle;
    s.allies[0].actions.clear();
    s.max_actions = 6;
    s.waves[0][0].stats.speed = 1.;
    s.waves[0][0].stats.max_hp = 1_000_000.;
    s.waves[0][0].initial_hp = 1_000_000.;
    for unit in s.allies.iter().chain(&s.waves[0]) {
        s.mechanics.element_profiles.insert(
            unit.id,
            ElementProfile {
                damage_bonus: [(element, 0.)].into(),
                resistance: [(element, 0.)].into(),
            },
        );
    }
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        row: BattleRow::Front,
        ..Default::default()
    });
    let mut b = CharacterBuild::new(s.allies[0].id, id);
    b.initial_energy = Some(0.);
    s.mechanics
        .base_speed
        .insert(s.allies[0].id, s.allies[0].stats.speed);
    s.install_lineup(
        &[b],
        TeamBuild {
            moment: Some(AhaMoment {
                speed: 1.,
                base_damage: 100.,
                ..Default::default()
            }),
            ..Default::default()
        },
    )
    .unwrap();
    s
}

/// 在第 `turn` 次 [`DecisionPoint::NormalTurn`] 提交前暂停，其他决策窗口照常处理。
fn replay(input: &Scenario, turn: usize) -> BattleSession<'_> {
    let mut session = BattleSession::new(input, SEED).unwrap();
    let mut turns = 0;
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn {turn}")
        };
        if d.point == DecisionPoint::NormalTurn {
            turns += 1;
            if turns == turn {
                return session;
            }
        }
        let (id, choice) = (d.id, d.legal.first().cloned());
        session.submit(id, choice).unwrap();
    }
}

/// 预热一次后测量 7 批，每批 64 次，返回各批单次平均耗时的中位数，单位为纳秒。
fn median_ns<T>(mut run: impl FnMut() -> T) -> u128 {
    const BATCH: usize = 64;
    let mut batch = Vec::with_capacity(BATCH);
    black_box(run());
    let mut samples = [0; 7];
    for sample in &mut samples {
        let start = Instant::now();
        for _ in 0..BATCH {
            batch.push(black_box(run()));
        }
        *sample = start.elapsed().as_nanos() / BATCH as u128;
        batch.clear();
    }
    samples.sort_unstable();
    samples[3]
}

fn advance(session: &mut BattleSession<'_>, id: u64, op: Operation) {
    session.submit(id, Some(op)).unwrap();
    black_box(session.advance().unwrap());
}

fn measure(name: &str, input: &Scenario, turn: usize) {
    let mut parent = replay(input, turn);
    let BattleStep::Decision(d) = parent.advance().unwrap() else {
        unreachable!()
    };
    let (id, op) = (d.id, d.legal[0].clone());
    let fork = median_ns(|| parent.fork().unwrap());
    let replay_ns = median_ns(|| replay(input, turn));
    let next = median_ns(|| {
        let mut child = parent.fork().unwrap();
        advance(&mut child, id, op.clone());
        child
    });
    let auto = median_ns(|| simulate(input, SEED).unwrap());
    println!("{name} turn={turn} decision={id} fork={fork} replay={replay_ns} fork_and_advance={next} auto={auto}");
}

fn main() {
    println!(
        "ns/op, session_inline_bytes={}",
        size_of::<BattleSession<'_>>()
    );
    let team = ScenarioFile::from_slice(include_bytes!("team-waves.json"))
        .unwrap()
        .battle;
    let wolf = performer(150602, Element::Imaginary);
    let wave = performer(151302, Element::Quantum);
    measure("team-waves", &team, 1);
    measure("team-waves", &team, 3);
    measure("silver-wolf", &wolf, 2);
    measure("aventurine-sp", &wave, 2);
}
