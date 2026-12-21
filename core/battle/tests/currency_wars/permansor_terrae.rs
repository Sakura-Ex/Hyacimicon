use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::Expression,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn solo(stars: u8, rank: u8) -> Scenario {
    scored(stars, rank, 0., 5.)
}

fn scored(stars: u8, rank: u8, first: f64, second: f64) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit("other", 1.), BattleRow::Front),
            (unit("carry", 1.), BattleRow::Front),
            (unit("terra", 100.), BattleRow::Back),
        ],
        2,
    );
    let mut b = CharacterBuild::new("terra", 141402);
    b.stars = stars;
    b.eidolons = rank;
    let mut team = TeamBuild::default();
    team.scores.insert(
        "carry".into(),
        AllyScore {
            damage_carry: second,
            ..Default::default()
        },
    );
    team.scores.insert(
        "other".into(),
        AllyScore {
            damage_carry: first,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[b], team).unwrap();
    s
}

#[test]
fn auto_skill_binds_only_the_carry_and_shields_both_fronts() {
    for (stars, amount) in [(1, 604.4 * 0.8), (2, 906.6), (3, 1208.8 * 1.2)] {
        let s = solo(stars, 0);
        let r = simulate(&s, 42).unwrap();
        let bound = |id| {
            state(&r, id)
                .modifiers
                .iter()
                .any(|m| m.id == "twin_dragons.comrade")
        };
        assert!(bound("carry") && !bound("other"));
        close(state(&r, "other").shield, amount);
        close(state(&r, "carry").shield, amount);
        close(state(&r, "terra").shield, 0.);
        close(state(&r, "f0").hp, 100000.);
    }
}

#[test]
fn spirit_repeats_at_its_own_speed_without_a_joint_attack() {
    for (stars, speed) in [(1, 220.), (2, 280.), (3, 340.)] {
        let mut s = solo(stars, 0);
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 100. + 20000. / speed);
        assert!(state(&r, "f0").hp < 100000.);
        close(state(&r, "f0").hp, state(&r, "f1").hp);
        assert!(!state(&r, "terra")
            .dynamic_values
            .contains_key("twin_dragons.charge"));
    }
}

#[test]
fn shield_ceiling_tracks_in_battle_attack_and_shield_bonus() {
    let mut s = solo(1, 0);
    s.max_actions = 9;
    s.max_av = 500.;
    let n = |value| Expression::Constant { value };
    s.mechanics.modifier_definitions.insert(
        "boost".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
            properties: [(Attribute::Attack, 1000.), (Attribute::ShieldBonus, 0.25)]
                .map(|(stat, value)| PropertyChange {
                    property: Property::Bonus(stat),
                    value: n(value),
                })
                .to_vec(),
        },
    );
    s.mechanics.triggers.push(Trigger {
        owner: "terra".into(),
        event: BattleEvent::ActionEnd,
        subject: Some("terra".into()),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::AddModifier {
            id: "boost".into(),
            target: Target::SelfUnit,
            stacks: n(1.),
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, "carry").shield,
        3. * (1010. * 0.44 + 600.) * 0.8 * 1.25,
    );
}

#[test]
fn spirit_hits_four_times_per_enemy_and_additional_damage_is_not_a_hit() {
    let mut s = solo(1, 0);
    s.max_actions = 2;
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::Hit,
        owner: "other".into(),
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 1.,
        }],
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "other").energy, 8.);
}

#[test]
fn ranks_three_and_five_buff_the_team_and_six_requires_a_comrade() {
    for (rank, multiplier) in [(2, 1.), (3, 1.03), (4, 1.03), (5, 1.06), (6, 1.06)] {
        for after in [false, true] {
            let mut s = solo(1, rank);
            s.allies[0].stats.speed = if after { 90. } else { 110. };
            s.allies[0].actions = vec![action("probe", vec![damage(100., Target::AllEnemies)])];
            s.max_actions = if after { 2 } else { 1 };
            let r = simulate(&s, 42).unwrap();
            let vulnerability = if rank == 6 && after { 1.2 } else { 1. };
            close(
                100000. - state(&r, "f0").hp,
                100. * multiplier * vulnerability,
            );
        }
    }
}

#[test]
fn second_rank_doubles_only_the_spirit_shield() {
    for rank in 0..=2 {
        let mut s = solo(1, rank);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        let factor = if rank == 2 { 2. } else { 1. };
        close(state(&r, "carry").shield, (604.4 + 302.1 * factor) * 0.8);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn dynamic_shield_limit_round_trips_and_legacy_number_still_loads() {
    let mut s = solo(2, 6);
    s.max_actions = 8;
    let bytes = serde_json::to_vec(&s).unwrap();
    let restored: Scenario = serde_json::from_slice(&bytes).unwrap();
    let run = |scene| serde_json::to_value(simulate(scene, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
    let mut old = serde_json::to_value(Effect::LayeredShield {
        key: 1,
        mode: ShieldMode::Stack,
        amount: Expression::Constant { value: 2. },
        max_total: Expression::Constant { value: 3. },
        duration_turns: 1,
        target: Target::SelfUnit,
    })
    .unwrap();
    old["max_total"] = serde_json::json!(3.);
    assert!(matches!(
        serde_json::from_value::<Effect>(old).unwrap(),
        Effect::LayeredShield {
            max_total: Expression::Constant { value: 3. },
            ..
        }
    ));
}

#[test]
fn comrade_advances_the_spirit_once_per_attack_even_against_two_targets() {
    for who in [0, 1] {
        let mut s = solo(1, 0);
        s.allies[who].stats.speed = 80.;
        s.allies[who].actions = vec![action(
            "strike",
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies)],
            }],
        )];
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        close(
            r.elapsed_av,
            100. + (if who == 1 { 8500. } else { 10000. }) / 220.,
        );
    }
}

#[test]
fn imbibitors_ultimate_refunds_a_point_and_advances_the_spirit() {
    for rank in 0..=2 {
        let mut s = super::quantum_scene(
            vec![
                (unit("moon", 1.), BattleRow::Front),
                (unit("terra", 100.), BattleRow::Back),
            ],
            1,
        );
        let mut moon = CharacterBuild::new("moon", 121302);
        moon.initial_energy = Some(0.);
        moon.traces = Traces {
            b1: false,
            b2: false,
            b3: false,
        };
        let mut terra = CharacterBuild::new("terra", 141402);
        terra.eidolons = rank;
        let team = TeamBuild {
            twin_dragons: Some(TwinDragonsBuild {
                imbibitor: "moon".into(),
                companion: "terra".into(),
                level_base_attack: 10.,
            }),
            ..Default::default()
        };
        s.install_lineup(&[moon, terra], team).unwrap();
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::ActionEnd,
            owner: "moon".into(),
            subject: Some("terra".into()),
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 140.,
            }],
        });
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, u8::from(rank >= 1));
        close(
            r.elapsed_av,
            if rank == 2 { 100. } else { 100. + 8500. / 220. },
        );
    }
}

#[test]
fn additional_damage_uses_the_comrades_crit_and_reports_the_comrade_as_source() {
    let mut s = solo(1, 0);
    s.max_actions = 2;
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::DamageResolved,
        owner: "other".into(),
        subject: Some("carry".into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Energy {
            target: Target::SelfUnit,
            amount: 1.,
        }],
    });
    let before = simulate(&s, 42).unwrap();
    s.allies[1].stats.crit_rate = 1.;
    let after = simulate(&s, 42).unwrap();
    assert!(state(&after, "f0").hp < state(&before, "f0").hp);
    close(state(&after, "other").energy, 2.);
}

#[test]
fn auto_target_is_weighted_not_locked_to_the_top_scorer() {
    let s = scored(1, 0, 1., 2.);
    let chosen = |seed| {
        state(&simulate(&s, seed).unwrap(), "carry")
            .modifiers
            .iter()
            .any(|m| m.id == "twin_dragons.comrade")
    };
    let count = (0..128).filter(|&seed| chosen(seed)).count();
    assert!((80..120).contains(&count), "carry selected {count} times");
}
