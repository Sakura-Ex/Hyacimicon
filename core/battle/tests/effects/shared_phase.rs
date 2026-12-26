//! 共享进度、插入切换和可选的独立倒计时。
use crate::common::{action, damage, scenario, state, unit};
use battle_core::{
    engine::simulate,
    model::*,
    modifiers::{ModifierDefinition, StackMode},
};

fn scene() -> Scenario {
    let mut attacker = unit(UnitId(1), 200.);
    attacker.actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    let mut s = scenario(
        vec![unit(UnitId(0), 1.)],
        vec![vec![attacker, unit(UnitId(2), 1.)]],
    );
    for id in ["count", "active"] {
        s.mechanics.modifier_definitions.insert(
            id.into(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 3,
                lifetime: None,
                properties: vec![],
            },
        );
    }
    s.mechanics.shared_phases.insert(
        "shared".into(),
        SharedPhase {
            enemy: true,
            gain: BattleEvent::AfterAttack,
            threshold: 2,
            exit: Some(BattleEvent::Break),
            speed: Some(125.),
            priority: InsertAbilityPriority::EnemyChangeState,
            progress: "count".into(),
            active: "active".into(),
        },
    );
    for id in [UnitId(1), UnitId(2)] {
        s.mechanics.phase_members.insert(id, vec!["shared".into()]);
    }
    s
}
#[test]
fn counts_each_attack_once_then_expires_once() {
    for (av, mark) in [
        (51., "count"),
        (101., "active"),
        (151., "active"),
        (181., ""),
    ] {
        let mut s = scene();
        s.max_av = av;
        let r = simulate(&s, 0).unwrap();
        for id in [UnitId(1), UnitId(2)] {
            let marks = &state(&r, id).modifiers;
            assert_eq!(marks.first().map_or("", |m| m.id.as_str()), mark, "av={av}");
            assert_eq!(marks.len(), usize::from(!mark.is_empty()));
            if mark == "count" {
                assert_eq!(marks[0].stacks, 1);
            }
        }
    }
}
#[test]
fn countdown_survives_the_attacker() {
    for av in [170., 181.] {
        let mut s = scene();
        s.max_av = av;
        s.allies[0].stats.speed = 80.;
        s.allies[0].actions = vec![action("kill", vec![damage(5., Target::EnemyLowestHp)])];
        s.waves[0][0].initial_hp = 1.;
        let r = simulate(&s, 0).unwrap();
        assert!(!state(&r, UnitId(1)).alive);
        assert_eq!(state(&r, UnitId(2)).modifiers.len(), usize::from(av < 180.));
    }
}

#[test]
fn break_ends_only_the_affected_members_phase() {
    for all in [false, true] {
        let mut s = scene();
        s.max_av = 140.;
        s.allies[0].stats.speed = 80.;
        s.mechanics.shared_phases.get_mut("shared").unwrap().speed = None;
        for u in [UnitId(1), UnitId(2)] {
            s.mechanics.toughness.insert(u, 10.);
            s.mechanics.max_toughness.insert(u, 10.);
        }
        for unit in &mut s.waves[0] {
            unit.stats.toughness_broken = false;
        }
        s.waves[0][0].initial_hp = 50.;
        s.allies[0].actions = vec![action(
            "break",
            vec![Effect::Toughness {
                amount: 10.,
                target: if all {
                    Target::AllEnemies
                } else {
                    Target::EnemyLowestHp
                },
            }],
        )];
        let r = simulate(&s, 0).unwrap();
        assert!(
            state(&r, UnitId(1)).modifiers.is_empty(),
            "{:?}",
            state(&r, UnitId(1))
        );
        assert_eq!(state(&r, UnitId(2)).modifiers.len(), usize::from(!all));
    }
}
