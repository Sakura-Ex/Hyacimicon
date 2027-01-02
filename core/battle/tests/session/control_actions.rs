//! 同一名受控者可在自动模拟和外部交权会话中执行由状态指定的动作。
mod instant_dot;

use crate::common::*;
use battle_core::{
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression::Constant,
    model::*,
    modifiers::{Lifetime, TickUnit},
};

const ACTOR: UnitId = UnitId(0);
const OTHER: UnitId = UnitId(1);
const CASTER: UnitId = UnitId(2);

fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(ACTOR, 200.), unit(OTHER, 20.)],
        vec![vec![unit(CASTER, 1.)]],
    );
    s.max_actions = 1;
    s.allies[0].initial_hp = 900.;
    s.allies[0].actions = vec![action("normal", vec![damage(25., Target::AllEnemies)])];
    s.waves[0][0].stats.attack = 40.;
    war_buff(&mut s, "confused", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("confused")
        .unwrap()
        .lifetime = Some(Lifetime {
        unit: TickUnit::Owner,
        event: BattleEvent::TurnEnd,
        ticks: 1,
    });
    s.mechanics.status_rules.insert(
        "confused".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.register_trigger(Trigger::new(
        CASTER,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "confused".into(),
            target: Target::EnemyLowestHp,
            stacks: Constant { value: 1. },
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        subject: Some(ACTOR.into()),
        action: Some("turn".into()),
        ..Trigger::new(
            ACTOR,
            BattleEvent::ActionEnd,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 7.,
            }],
        )
    });
    s.mechanics.control_actions.insert(
        "confused".into(),
        action(
            "turn",
            vec![Effect::Damage {
                scale: Scale::Attack,
                ratio: 1.,
                flat: 0.,
                hits: 1,
                can_crit: false,
                target: Target::AbilityTarget,
            }],
        ),
    );
    s
}

/// 只有 1 号能受互妨控制，2 号仍可成为其攻击目标。
fn mind_control_scene(effects: Vec<Effect>) -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 10.)],
        vec![vec![unit(UnitId(1), 200.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    for (name, kind) in [
        ("mutual", StatusKind::Control),
        ("self_harm", StatusKind::Debuff),
    ] {
        timed_status(&mut s, name, kind, 1, &[], None, Target::AbilityTarget).unwrap();
    }
    s.mechanics.mind_control_resistant.insert(UnitId(2));
    s.mechanics.mind_control = Some(MindControl {
        owner: UnitId(0),
        mutual: "cw/status/mutual".into(),
        self_harm: "cw/status/self_harm".into(),
        action: action("charm", effects),
    });
    s
}

#[test]
fn control_on_a_player_spends_the_holders_turn_but_uses_the_casters_attack() {
    let s = scene();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ACTOR).hp, 900.);
    close(state(&r, OTHER).hp, 960.);
    close(state(&r, CASTER).hp, 1000.);
    close(state(&r, ACTOR).energy, 7.);
    let mut session = BattleSession::new(&s, 1).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        assert_eq!(d.point, battle_core::decision::DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    close(state(&session.into_result().unwrap(), OTHER).hp, 960.);
}

#[test]
fn expired_or_dispelled_control_allows_the_holders_normal_choice() {
    let mut s = scene();
    s.max_actions = 2;
    let r = simulate(&s, 2).unwrap();
    close(state(&r, OTHER).hp, 960.);
    close(state(&r, CASTER).hp, 975.);
    s.max_actions = 1;
    s.mechanics.register_trigger(Trigger {
        subject: Some(ACTOR.into()),
        ..Trigger::new(
            ACTOR,
            BattleEvent::TurnStart,
            vec![Effect::Dispel {
                kind: StatusKind::Control,
                target: Target::SelfUnit,
                count: None,
            }],
        )
    });
    let r = simulate(&s, 3).unwrap();
    close(state(&r, OTHER).hp, 1000.);
    close(state(&r, CASTER).hp, 975.);
}

fn lone_controlled_ally() -> Scenario {
    let mut s = scene();
    s.allies.pop();
    number_enemies(&mut s);
    s.mechanics.triggers[0].owner = UnitId(1).into();
    s
}

#[test]
fn no_eligible_ally_still_consumes_the_turn_without_self_damage() {
    let r = simulate(&lone_controlled_ally(), 4).unwrap();
    close(state(&r, ACTOR).hp, 900.);
    close(state(&r, ACTOR).energy, 7.);
    close(state(&r, UnitId(1)).hp, 1000.);
}

#[test]
fn fixed_control_rejects_conflicting_centers_even_without_a_victim() {
    for mut s in [scene(), lone_controlled_ally()] {
        s.mechanics
            .control_actions
            .get_mut("confused")
            .unwrap()
            .effects = vec![
            area_energy(TargetPattern::Single, TargetSide::Friendly, 4.),
            area_energy(TargetPattern::Single, TargetSide::Opposing, 4.),
        ];
        assert_conflicting_centers(&s, "turn");
    }
}

#[test]
fn mind_control_rejects_conflicting_centers_across_branches_before_targeting() {
    let mut s = mind_control_scene(vec![Effect::Conditional {
        condition: Condition::HasLivingEnemy,
        then_effects: vec![area_energy(TargetPattern::Blast, TargetSide::Friendly, 4.)],
        else_effects: vec![area_energy(TargetPattern::Single, TargetSide::Opposing, 4.)],
    }]);
    s.mechanics
        .mind_control_excluded
        .extend([UnitId(1), UnitId(2)]);
    assert_conflicting_centers(&s, "charm");
}

#[test]
fn invalid_control_actions_are_rejected_at_setup() {
    let mut s = scene();
    s.mechanics
        .control_actions
        .get_mut("confused")
        .unwrap()
        .sp_cost = 1;
    assert!(BattleSession::new(&s, 1).is_err());
    let mut s = scene();
    s.mechanics.status_rules.get_mut("confused").unwrap().kind = StatusKind::Debuff;
    assert!(BattleSession::new(&s, 1).is_err());
}

#[test]
fn hostile_control_checks_the_live_original_source_on_each_turn() {
    let mut s = scene();
    s.waves[0].push(unit(UnitId(3), 1.));
    s.mechanics.register_trigger(Trigger {
        subject: Some(ACTOR.into()),
        uses: 1,
        ..Trigger::new(
            CASTER,
            BattleEvent::TurnStart,
            vec![Effect::ForceDefeatSelf],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, OTHER).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 975.);
    close(state(&r, ACTOR).energy, 0.);
}

#[test]
fn a_control_action_can_read_the_holder_and_the_actual_target() {
    let mut s = scene();
    use battle_core::expression::{Expression as E, TargetHealthField};
    s.mechanics
        .control_actions
        .get_mut("confused")
        .unwrap()
        .effects = vec![Effect::TrueDamage {
        amount: E::Multiply {
            left: Box::new(E::TargetHealth {
                target: Target::ActionCaster,
                field: TargetHealthField::Hp,
            }),
            right: Box::new(Constant { value: 0.1 }),
        },
        target: Target::AbilityTarget,
    }];
    let r = simulate(&s, 7).unwrap();
    close(state(&r, OTHER).hp, 910.);
}

fn own_basic_scene() -> Scenario {
    let mut s = scene();
    s.mechanics.control_actions.clear();
    s.mechanics.control_basics.insert("confused".into());
    let mut skill = action("skill", vec![damage(300., Target::AllEnemies)]);
    skill.kind = ActionKind::Skill;
    let mut basic = action("real", vec![damage(12., Target::AbilityTarget)]);
    basic.energy_gain = 11.;
    let mut enhanced = action("active", vec![damage(39., Target::AbilityTarget)]);
    enhanced.energy_gain = 22.;
    s.allies[0].actions = vec![skill, basic, enhanced];
    s.mechanics
        .action_replacements
        .insert("confused".into(), vec!["active".into()]);
    s.waves[0].push(unit(UnitId(3), 1.));
    s
}
#[test]
fn control_uses_holders_current_basic_and_a_single_opponent() {
    let s = own_basic_scene();
    let mut seen = [false; 2];
    for seed in 0..24 {
        let r = simulate(&s, seed).unwrap();
        let hp = [state(&r, CASTER).hp, state(&r, UnitId(3)).hp];
        assert!(hp == [961., 1000.] || hp == [1000., 961.]);
        seen[usize::from(hp[1] < 1000.)] = true;
        close(state(&r, ACTOR).energy, 22.);
        close(state(&r, OTHER).hp, 1000.);
    }
    assert_eq!(seen, [true, true]);
    let mut s = s;
    s.mechanics.action_replacements.clear();
    s.allies[0].actions.pop();
    let mut session = BattleSession::new(&s, 2).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        assert_eq!(d.point, battle_core::decision::DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    close(state(&session.into_result().unwrap(), ACTOR).energy, 11.);
}
#[test]
fn control_without_legal_basic_spends_turn_and_conflicts_fail_at_binding() {
    let mut s = own_basic_scene();
    s.allies[0].actions.truncate(1);
    s.max_av = 51.;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, CASTER).hp, 1000.);
    assert!(!state(&r, ACTOR)
        .modifiers
        .iter()
        .any(|m| m.id == "confused"));
    let mut s = scene();
    s.mechanics.control_basics.insert("confused".into());
    assert!(BattleSession::new(&s, 1).is_err());
}

#[test]
fn controlled_and_ordinary_basics_share_opening_target_requirements() {
    let next = Effect::SelectNextEnemy {
        target: Target::EnemyLowestHp,
    };
    let hit = damage(10., Target::AbilityTarget);
    let clear = Effect::RemoveModifier {
        id: "cw/status/hidden".into(),
        from_any_source: true,
        target: Target::EnemyAuraRecipients,
    };
    for (effects, expected_hp, energy) in [
        (vec![damage(10., Target::AllEnemies)], [990., 990.], 22.),
        (
            vec![clear.clone(), next.clone(), hit.clone()],
            [990., 1000.],
            22.,
        ),
        (vec![hit.clone(), clear, next, hit], [1000., 1000.], 0.),
    ] {
        let mut s = own_basic_scene();
        s.max_av = 51.;
        let hide = restrict_turn(
            &mut s,
            "hidden",
            Permission::PrimaryTarget,
            Target::AllEnemies,
            None,
        );
        s.mechanics
            .register_trigger(Trigger::new(ACTOR, BattleEvent::BattleStart, vec![hide]));
        s.allies[0].actions[2].effects = effects;
        s.allies[0].actions.remove(0);
        for controlled in [true, false] {
            if !controlled {
                s.mechanics.control_basics.clear();
            }
            let r = simulate(&s, 42).unwrap();
            assert_eq!([CASTER, UnitId(3)].map(|id| state(&r, id).hp), expected_hp);
            assert_eq!(state(&r, ACTOR).energy, energy);
        }
    }
}

#[test]
fn controlled_basic_draws_for_the_opening_hit_before_reselecting() {
    let mut s = own_basic_scene();
    s.waves[0][0].initial_hp = 500.;
    s.allies[0].actions[2].effects = vec![
        damage(10., Target::AbilityTarget),
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ];
    let result = simulate(&s, 1).unwrap();
    close(state(&result, CASTER).hp, 499.);
    close(state(&result, UnitId(3)).hp, 990.);
}

#[test]
fn controlled_basic_draws_for_a_conditional_opening_hit() {
    let mut s = own_basic_scene();
    s.waves[0][0].initial_hp = 500.;
    s.allies[0].actions[2].effects = vec![
        Effect::Conditional {
            condition: Condition::HasSelectableEnemy,
            then_effects: vec![damage(10., Target::AbilityTarget)],
            else_effects: vec![],
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyLowestHp,
        },
        damage(1., Target::AbilityTarget),
    ];
    let result = simulate(&s, 1).unwrap();
    assert_eq!(
        [state(&result, CASTER).hp, state(&result, UnitId(3)).hp],
        [499., 990.]
    );
}

#[test]
fn controlled_basic_without_an_opening_target_keeps_the_first_draw_for_the_segment() {
    let mut s = own_basic_scene();
    s.allies[0].actions[2].effects = vec![
        Effect::Energy {
            amount: 5.,
            target: Target::SelfUnit,
        },
        Effect::SelectNextEnemy {
            target: Target::EnemyRandomUniform,
        },
        damage(10., Target::AbilityTarget),
    ];
    let result = simulate(&s, 3).unwrap();
    close(state(&result, ACTOR).energy, 27.);
    close(state(&result, CASTER).hp, 1000.);
    close(state(&result, UnitId(3)).hp, 990.);
}

#[test]
fn controlled_segments_stay_automatic_after_dispel() {
    let mut s = own_basic_scene();
    let next = Effect::SelectNextEnemy {
        target: Target::EnemyRandomUniform,
    };
    let hit = damage(11., Target::AbilityTarget);
    s.allies[0].actions[2].effects = vec![
        next.clone(),
        hit.clone(),
        Effect::Dispel {
            kind: StatusKind::Control,
            count: None,
            target: Target::SelfUnit,
        },
        next,
        hit,
    ];
    let mut session = BattleSession::new(&s, 14).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        assert_eq!(d.point, battle_core::decision::DecisionPoint::Insert);
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    let r = session.into_result().unwrap();
    close(state(&r, CASTER).hp + state(&r, UnitId(3)).hp, 1978.);
    close(state(&r, ACTOR).energy, 22.);
}

#[test]
fn modifier_parameters_read_the_controlled_basics_bound_opponent() {
    use battle_core::expression::Expression;
    let mut s = own_basic_scene();
    timed_status(
        &mut s,
        "tag",
        StatusKind::Debuff,
        1,
        &[],
        None,
        Target::AbilityTarget,
    )
    .unwrap();
    s.waves[0][0].initial_energy = 3.;
    s.waves[0][1].initial_energy = 5.;
    s.allies[0].actions[2].effects = vec![Effect::ApplyModifier {
        id: "cw/status/tag".into(),
        stacks: Constant { value: 1. },
        target: Target::AbilityTarget,
        options: Box::new(ModifierOptions {
            duration_ticks: Some(Expression::TargetEnergy {
                target: Target::AbilityTarget,
            }),
            ..Default::default()
        }),
    }];
    let result = simulate(&s, 1).unwrap();
    let tags: Vec<_> = [CASTER, UnitId(3)]
        .into_iter()
        .flat_map(|id| {
            state(&result, id)
                .modifiers
                .iter()
                .filter(|m| m.id == "cw/status/tag")
                .map(move |m| (id, m.remaining_ticks))
        })
        .collect();
    assert!(tags == [(CASTER, Some(3))] || tags == [(UnitId(3), Some(5))]);
}
