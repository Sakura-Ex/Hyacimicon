//! 敌人按在场角色的增益实例数选一人，用回能记录实际落点。
use crate::common::*;
use battle_core::{engine::simulate, model::*, modifiers::StackMode};

fn status(s: &mut Scenario, id: &str, kind: StatusKind, target: Target) -> Effect {
    timed_status(s, id, kind, 2, &[], None, target).unwrap()
}

fn buffs(s: &mut Scenario, prefix: &str, count: usize, target: Target) -> Vec<Effect> {
    (0..count)
        .map(|i| status(s, &format!("{prefix}_{i}"), StatusKind::Buff, target))
        .collect()
}

fn at_start(s: &mut Scenario, owner: UnitId, effects: Vec<Effect>) {
    s.mechanics
        .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, effects));
}

fn scene(counts: [usize; 3]) -> Scenario {
    let mut enemy = unit(UnitId(3), 100.);
    enemy.actions = vec![action(
        "pick",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Participants,
                order: TargetOrder::HighestBuffCountRandom,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::ContextTarget,
            }],
        }],
    )];
    let allies = (0..3).map(|i| unit(UnitId(i), 10.)).collect();
    let mut s = scenario(allies, vec![vec![enemy]]);
    s.max_actions = 1;
    for (i, count) in counts.into_iter().enumerate() {
        if count > 0 {
            let effects = buffs(&mut s, &format!("hero{i}"), count, Target::SelfUnit);
            at_start(&mut s, UnitId(i), effects);
        }
    }
    s
}

fn selected(result: &BattleResult) -> UnitId {
    let mut recipients = result.units.iter().filter(|u| u.energy > 0.);
    let target = recipients.next().expect("应选中一名角色");
    close(target.energy, 1.);
    assert!(recipients.next().is_none(), "只能有一人回能");
    target.id
}

fn buff_instances(s: &Scenario, result: &BattleResult, id: UnitId) -> usize {
    state(result, id)
        .modifiers
        .iter()
        .filter_map(|m| s.mechanics.status_rules.get(&m.id))
        .filter(|rule| rule.kind == StatusKind::Buff)
        .count()
}

#[test]
fn seven_buffs_beat_six_when_a_sprite_and_an_unselectable_ally_have_eight() {
    let mut s = scene([6, 7, 8]);
    let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    at_start(&mut s, UnitId(2), vec![hide]);

    let line = |slot| BattlePosition::Line {
        row: BattleRow::Front,
        slot,
    };
    s.mechanics.ally_positions = vec![line(0), line(1), line(2)];
    let sprite = UnitId(4);
    s.mechanics.memosprites.push(Memosprite {
        owner: UnitId(0),
        unit: unit(sprite, 10.),
        position: line(3),
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    let mut opening = vec![Effect::SummonMemosprite { id: sprite }];
    opening.extend(buffs(&mut s, "sprite", 8, Target::OwnedMemosprite));
    at_start(&mut s, UnitId(0), opening);

    for seed in 0..8 {
        let result = simulate(&s, seed).unwrap();
        for (id, count) in [(UnitId(0), 6), (UnitId(1), 7), (UnitId(2), 8), (sprite, 8)] {
            assert_eq!(buff_instances(&s, &result, id), count, "{id:?}");
        }
        assert_eq!(selected(&result), UnitId(1), "seed {seed}");
    }
}

#[test]
fn buff_instances_count_separate_sources_but_ignore_stacks_and_debuffs() {
    let mut s = scene([4, 5, 0]);
    // 角色 0 共七个增益实例，其中三个同名，分别来自三名队员。
    let shared = status(&mut s, "shared", StatusKind::Buff, Target::ContextTarget);
    let grant = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Ally(UnitId(0)),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![shared],
    };
    for i in 0..3 {
        at_start(&mut s, UnitId(i), vec![grant.clone()]);
    }

    // 角色 1 共六个增益实例，其中一个叠八层，另有两个负面状态。
    let layered = status(&mut s, "layered", StatusKind::Buff, Target::SelfUnit);
    let def = s
        .mechanics
        .modifier_definitions
        .get_mut("cw/status/layered")
        .unwrap();
    def.stack_mode = StackMode::AddBySource;
    def.max_stacks = 8;
    let mut effects = vec![layered; 8];
    for id in ["slow", "weak"] {
        effects.push(status(&mut s, id, StatusKind::Debuff, Target::SelfUnit));
    }
    at_start(&mut s, UnitId(1), effects);

    let result = simulate(&s, 7).unwrap();
    assert_eq!(buff_instances(&s, &result, UnitId(0)), 7);
    assert_eq!(buff_instances(&s, &result, UnitId(1)), 6);
    assert!(
        state(&result, UnitId(1))
            .modifiers
            .iter()
            .any(|m| m.stacks == 8)
    );
    assert_eq!(selected(&result), UnitId(0));
}

#[test]
fn tied_buff_counts_draw_reproducibly_among_only_the_leaders() {
    for (counts, expected) in [
        ([0, 0, 0], [true, true, true]),
        ([7, 7, 7], [true, true, true]),
        ([6, 7, 7], [false, true, true]),
    ] {
        let mut s = scene(counts);
        // 开场战斗事件也在我方，全员零增益时仍只能抽到阵容角色。
        s.mechanics.opening_battle_event = Some(OpeningBattleEvent {
            id: "arrival".into(),
            stats: s.allies[0].stats.clone(),
            action: Action {
                kind: ActionKind::FollowUp,
                ..action("opening", vec![damage(1., Target::AllEnemies)])
            },
        });
        s.max_actions = 2;
        let mut seen = [false; 3];
        for seed in 0..32 {
            let result = simulate(&s, seed).unwrap();
            assert_eq!(result.actions, 2);
            let winner = selected(&result);
            assert!(s.is_participant(winner.0), "seed {seed}, {winner:?}");
            assert_eq!(
                selected(&simulate(&s, seed).unwrap()),
                winner,
                "seed {seed}"
            );
            seen[winner.0] = true;
        }
        assert_eq!(seen, expected, "buffs {counts:?}");
    }
}
