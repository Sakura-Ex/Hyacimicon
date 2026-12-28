//! 各项测量使用相同的场景、种子和批次大小。
pub mod scenes;
use battle_core::{
    batch::{run_batch, BatchRequest},
    decision::Automatic,
    diagnostics,
    engine::{simulate, simulate_with_policy, BattleSession, BattleStep, PreparedBattle},
};
use std::hint::black_box;

/// 逐项交给计时器或分配计数器。单场循环与批量评估都保留结果到本次调用结束。
pub fn suite(filter: Option<&str>, mut measure: impl FnMut(&str, u32, &mut dyn FnMut(u32))) {
    let mut matched = false;
    for (name, input, count) in scenes::scenes() {
        let mut case = |suffix: &str, n, run: &mut dyn FnMut(u32)| {
            let label = format!("{name}{suffix}");
            if filter.is_none_or(|only| only == label) {
                matched = true;
                measure(&label, n, run);
            }
        };
        case("", count, &mut |n| {
            repeat(n, |seed| simulate(&input, seed).unwrap())
        });
        case("-setup", 1024, &mut |n| {
            repeat(n, |seed| BattleSession::new(&input, seed).unwrap())
        });
        let prepared = PreparedBattle::new(&input).unwrap();
        case("-start", 1024, &mut |n| {
            repeat(n, |seed| prepared.start(seed).unwrap())
        });
        case("-prepared", count, &mut |n| {
            repeat(n, |seed| prepared.simulate(seed).unwrap())
        });
        case("-player", count, &mut |n| {
            repeat(n, |seed| {
                run_player(prepared.start_player(seed).unwrap(), None)
            })
        });
        if name == "team-waves-128-idle" {
            continue;
        }
        case("-batch", count, &mut |trials| {
            let request = BatchRequest { trials, seed: 0 };
            black_box(run_batch(&input, &request, &mut || false).unwrap());
        });
        if name == "duel" {
            continue;
        }
        case("-policy", count, &mut |n| {
            repeat(n, |seed| {
                simulate_with_policy(&input, seed, &mut || false, &mut Automatic).unwrap()
            })
        });
        case("-choices", count, &mut |n| {
            repeat(n, |seed| {
                BattleSession::new(&input, seed)
                    .unwrap()
                    .run_with_choices(&mut || false, &mut |_, legal| legal.first().cloned())
                    .unwrap()
            })
        });
        case("-trace", count, &mut |n| {
            repeat(n, |seed| diagnostics::simulate(&input, seed, true).unwrap())
        });
        let mut root = BattleSession::new(&input, 42).unwrap();
        assert!(matches!(root.advance().unwrap(), BattleStep::Decision(_)));
        case("-fork", 1024, &mut |n| repeat(n, |_| root.fork().unwrap()));
        // 跳过可放弃的插入窗口，提交一次实际选招并创建下次观测或终局。
        let (id, choice) = loop {
            let BattleStep::Decision(d) = root.advance().unwrap() else {
                panic!("expected a turn decision in {name}");
            };
            if d.point != battle_core::decision::DecisionPoint::Insert {
                break (d.id, d.legal[0].clone());
            }
            let id = d.id;
            root.submit(id, None).unwrap();
        };
        case("-fork-step", 256, &mut |n| {
            for _ in 0..n {
                let mut trial = root.fork().unwrap();
                trial.submit(id, Some(choice.clone())).unwrap();
                black_box(trial.advance().unwrap());
            }
        });
    }
    assert!(matched, "unknown benchmark {filter:?}");
}

fn repeat<T>(count: u32, mut run: impl FnMut(u64) -> T) {
    for seed in 0..u64::from(count) {
        black_box(run(seed));
    }
}

/// 按候选顺序查询名称和主目标，选取第一项操作及其最后一个目标。
/// 计时和跨版本检查走同一路径，只有检查时序列化观测、事件和候选。
pub fn run_player(
    mut session: BattleSession<'_>,
    mut digest: Option<&mut sha2::Sha256>,
) -> battle_core::model::BattleResult {
    use sha2::Digest;
    loop {
        let step = match session.advance().unwrap() {
            BattleStep::Decision(d) => {
                if let Some(hash) = &mut digest {
                    hash.update(serde_json::to_vec(d).unwrap());
                }
                Some((d.id, d.legal.clone()))
            }
            BattleStep::Finished(_) => None,
        };
        let events = session.interval_events().unwrap();
        if let Some(hash) = &mut digest {
            hash.update(serde_json::to_vec(events).unwrap());
        }
        black_box(events);
        let Some((id, legal)) = step else {
            return session.into_result().unwrap();
        };
        let mut chosen = None;
        for op in legal {
            let name = session.legal_operation_names(id, &op).unwrap();
            let targets = session.optional_primary_targets(id, &op).unwrap();
            if let Some(hash) = &mut digest {
                hash.update(serde_json::to_vec(&(name, &targets)).unwrap());
            }
            black_box(name);
            if chosen.is_none() {
                chosen = Some((op, targets.last().copied()));
            }
            black_box(targets);
        }
        let (op, target) = chosen.expect("player decisions have candidates");
        if let Some(target) = target {
            session.submit_targeted(id, op, target).unwrap();
        } else {
            session.submit(id, Some(op)).unwrap();
        }
    }
}
