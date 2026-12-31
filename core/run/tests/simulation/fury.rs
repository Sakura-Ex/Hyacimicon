//! 只用整局入口逐节点核对位面标记、两侧遭遇预览、分叉重开与诊断回放。
use super::*;
use run_core::{
    Difficulty,
    route::{NodeFury, NodeId},
    simulation::{EnemyPreview, observation::Menu},
};

#[test]
fn fury_and_hacks_follow_the_visible_map_through_all_three_planes() {
    // 每个样本都标记了 1-7，两个阵容分支都能通过重试和暂离验证。
    for (seed, portal, wolf, extra) in [
        (0, 2203, false, false),
        (30, 2103, false, true),
        (1129, 101, true, false),
        (50244, 2203, true, true),
    ] {
        #[cfg(feature = "diagnostics")]
        let mut g = RunSession::with_trace(seed, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut g = RunSession::new(seed);
        step(&mut g, Op::SetDifficulty(Difficulty::A8.stage(1).unwrap()));
        let pal = g.companion();
        assert_eq!(pal.effect.0 == 111002, wolf);
        let View::Environments { options, .. } = g.decision().1 else {
            unreachable!()
        };
        let index = options.iter().position(|id| id.number() == portal).unwrap();
        step(&mut g, Op::Choose(index));
        assert_eq!(g.companion(), pal);
        assert_eq!(g.observe().run.unwrap().affixes.contains(&4036), extra);
        full_run(g, wolf, extra);
    }
}

#[test]
fn lower_difficulty_excludes_both_the_affix_and_hack_without_rerolling() {
    let mut g = RunSession::new(50244);
    let View::Environments { options, .. } = g.decision().1 else {
        unreachable!()
    };
    let index = options.iter().position(|id| id.number() == 2203).unwrap();
    let original = g.companion();
    assert_eq!(original.effect.0, 111007);
    for difficulty in [Difficulty::A7, Difficulty::A6, Difficulty::A7] {
        step(&mut g, Op::SetDifficulty(difficulty.stage(1).unwrap()));
        let mut fork = g.fork().unwrap();
        let visible = g.observe();
        assert!(visible.run.is_none());
        step(&mut fork, Op::Choose(index));
        let opened = fork.observe();
        assert_eq!(visible.companion, opened.companion);
        let run = opened.run.unwrap();
        assert_eq!(visible.opening_affixes, run.affixes);
        if difficulty == Difficulty::A6 {
            assert!(!run.affixes.contains(&4036));
            assert_eq!(opened.companion, original);
            assert!(run.plane_fury.is_empty());
        } else {
            assert!(run.affixes.contains(&4036));
            assert_eq!(opened.companion.effect.0, 111002);
            assert_eq!(run.plane_fury.len(), 2);
            assert!(
                run.plane_fury
                    .iter()
                    .all(|(id, state)| id.0 == 1 && *state == NodeFury::Weakened)
            );
        }
    }
}

fn full_run(mut g: RunSession, wolf: bool, extra: bool) {
    let mut maps = [vec![], vec![], vec![]];
    let mut checked = false;
    let special = if wolf {
        NodeFury::Weakened
    } else {
        NodeFury::Furious
    };
    for _ in 0..180 {
        let view = g.observe();
        let run = view.run.as_ref().unwrap();
        let index = usize::from(run.node.0 - 1);
        if maps[index].is_empty() {
            assert_eq!(run.node.1, 1);
            assert!(!run.plane_fury.is_empty());
            assert!(
                run.plane_fury
                    .iter()
                    .all(|(node, kind)| node.0 == run.node.0 && *kind == special)
            );
            maps[index] = run.plane_fury.clone();
        }
        assert_eq!(run.plane_fury, maps[index]);
        if wolf {
            assert!(run.tea.is_empty());
        }
        let marked = run.plane_fury.iter().any(|(id, _)| *id == run.node);
        assert_eq!(run.fury, if marked { special } else { NodeFury::Normal });
        if let Some(EnemyPreview::Encounters(pair)) = &view.enemies {
            assert!(pair.iter().all(|branch| branch.lineup.fury == run.fury));
            if run.node == NodeId(1, 7) {
                let mut fork = g.fork().unwrap();
                assert_eq!(run.fury, special);
                for op in [Op::Choose(1), Op::Restart, Op::Pause, Op::Reenter] {
                    if let ActionResult::Battle(start) = step(&mut fork, op) {
                        let input = fork.battle_input(start.id).unwrap();
                        assert_eq!((start.fury, input.fury), (special, special));
                        assert_eq!(input.opponents.as_ref(), Some(&pair[1].lineup));
                    }
                    assert_eq!(fork.observe().run.unwrap().plane_fury, run.plane_fury);
                }
                #[cfg(feature = "diagnostics")]
                RunSession::replay_all(fork.trace().unwrap().clone()).unwrap();
                assert_eq!(g.observe(), view);
                checked = true;
            }
        }
        let op = match view.menu {
            Menu::Finished => {
                assert!(checked);
                let sizes = maps.each_ref().map(Vec::len);
                assert_eq!(sizes, if extra { [2, 2, 3] } else { [1, 1, 2] });
                #[cfg(feature = "diagnostics")]
                {
                    let trace = g.trace().unwrap();
                    let replay = RunSession::replay_all(trace.clone()).unwrap();
                    assert_eq!(replay.trace(), Some(trace));
                    // 每次回放会重新签发光环效果句柄。按持有顺序关联后再核对所有可见字段。
                    let mut restored = replay.observe().run.unwrap();
                    for (new, original) in restored.spotlights.iter_mut().zip(&run.spotlights) {
                        assert_ne!(new.handle, original.handle);
                        new.handle = original.handle;
                    }
                    assert_eq!(&restored, run);
                    let mut wrong = trace.clone();
                    wrong
                        .events
                        .last_mut()
                        .unwrap()
                        .snapshot
                        .as_mut()
                        .unwrap()
                        .plane_fury
                        .clear();
                    assert!(matches!(
                        RunSession::replay_all(wrong),
                        Err(Error::ReplayMismatch { .. })
                    ));
                }
                return;
            }
            Menu::Battle(attempt) => {
                let input = g.battle_input(attempt).unwrap();
                assert_eq!(input.fury, run.fury);
                assert_eq!(input.opponents.unwrap().fury, run.fury);
                assert_eq!(input.affixes.as_deref(), Some(run.affixes.as_slice()));
                assert_eq!(input.companion, Some(view.companion));
                g.finish_with_loot(
                    attempt,
                    NodeResult::Win,
                    100.,
                    BattleReport {
                        stats: Some(Default::default()),
                        ..Default::default()
                    },
                )
                .unwrap()
            }
            _ => observation::choose(&view),
        };
        step(&mut g, op);
    }
    panic!("unfinished game");
}
