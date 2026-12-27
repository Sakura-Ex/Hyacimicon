use crate::common::*;
use battle_core::{
    content::*,
    engine::simulate,
    expression::Expression,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const OTHER: UnitId = UnitId(0);
const CARRY: UnitId = UnitId(1);
const TERRA: UnitId = UnitId(2);

fn solo(stars: u8, rank: u8) -> Scenario {
    scored(stars, rank, 0., 5.)
}

fn scored(stars: u8, rank: u8, first: f64, second: f64) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(OTHER, 1.), BattleRow::Front),
            (unit(CARRY, 1.), BattleRow::Front),
            (unit(TERRA, 100.), BattleRow::Back),
        ],
        2,
    );
    let mut b = CharacterBuild::new(TERRA, 141402);
    b.stars = stars;
    b.eidolons = rank;
    let mut team = TeamBuild::default();
    team.scores.insert(
        CARRY,
        AllyScore {
            damage_carry: second,
            ..Default::default()
        },
    );
    team.scores.insert(
        OTHER,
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
        assert!(bound(CARRY) && !bound(OTHER));
        close(state(&r, OTHER).shield, amount);
        close(state(&r, CARRY).shield, amount);
        close(state(&r, TERRA).shield, 0.);
        close(state(&r, UnitId(3)).hp, 100000.);
    }
}

#[test]
fn spirit_repeats_at_its_own_speed_without_a_joint_attack() {
    for (stars, speed) in [(1, 220.), (2, 280.), (3, 340.)] {
        let mut s = solo(stars, 0);
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, 100. + 20000. / speed);
        assert!(state(&r, UnitId(3)).hp < 100000.);
        close(state(&r, UnitId(3)).hp, state(&r, UnitId(4)).hp);
        assert!(!state(&r, TERRA)
            .dynamic_values
            .contains_key(&"twin_dragons.charge".into()));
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
            properties: [(Attribute::Attack, 1000.), (Attribute::ShieldBonus, 0.25)]
                .map(|(stat, value)| PropertyChange {
                    property: Property::Bonus(stat),
                    value: n(value),
                })
                .to_vec(),
        },
    );
    s.mechanics.triggers.push(Trigger {
        owner: TERRA.into(),
        event: BattleEvent::ActionEnd,
        subject: Some(TERRA.into()),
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
        state(&r, CARRY).shield,
        3. * (1010. * 0.44 + 600.) * 0.8 * 1.25,
    );
}

#[test]
fn spirit_hits_four_times_per_enemy_and_additional_damage_is_not_a_hit() {
    let mut s = solo(1, 0);
    s.max_actions = 2;
    s.mechanics.triggers.push(Trigger {
        event: BattleEvent::Hit,
        owner: OTHER.into(),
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
    close(state(&r, OTHER).energy, 8.);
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
                100000. - state(&r, UnitId(3)).hp,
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
        close(state(&r, CARRY).shield, (604.4 + 302.1 * factor) * 0.8);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn fixed_and_dynamic_shield_limits_round_trip_as_expressions() {
    let mut s = solo(2, 6);
    s.max_actions = 8;
    let bytes = serde_json::to_vec(&s).unwrap();
    let restored: Scenario = serde_json::from_slice(&bytes).unwrap();
    let run = |scene| serde_json::to_value(simulate(scene, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
    let mut encoded = serde_json::to_value(Effect::LayeredShield {
        key: 1,
        mode: ShieldMode::Stack,
        amount: Expression::Constant { value: 2. },
        max_total: Expression::Constant { value: 3. },
        duration_turns: 1,
        target: Target::SelfUnit,
    })
    .unwrap();

    assert!(matches!(
        serde_json::from_value::<Effect>(encoded.clone()).unwrap(),
        Effect::LayeredShield {
            max_total: Expression::Constant { value: 3. },
            ..
        }
    ));
    encoded["max_total"] = serde_json::json!(3.);
    assert!(serde_json::from_value::<Effect>(encoded).is_err());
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
                (unit(UnitId(0), 1.), BattleRow::Front),
                (unit(UnitId(1), 100.), BattleRow::Back),
            ],
            1,
        );
        let mut moon = CharacterBuild::new(UnitId(0), 121302);
        moon.initial_energy = Some(0.);
        moon.traces = Traces {
            b1: false,
            b2: false,
            b3: false,
        };
        let mut terra = CharacterBuild::new(UnitId(1), 141402);
        terra.eidolons = rank;
        let team = TeamBuild {
            twin_dragons: Some(TwinDragonsBuild {
                imbibitor: UnitId(0),
                companion: UnitId(1),
                level_base_attack: 10.,
            }),
            ..Default::default()
        };
        s.install_lineup(&[moon, terra], team).unwrap();
        s.mechanics.triggers.push(Trigger {
            event: BattleEvent::ActionEnd,
            owner: UnitId(0).into(),
            subject: Some(UnitId(1).into()),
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
        owner: OTHER.into(),
        subject: Some(CARRY.into()),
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
    assert!(state(&after, UnitId(3)).hp < state(&before, UnitId(3)).hp);
    close(state(&after, OTHER).energy, 2.);
}

#[test]
fn comrade_uses_front_season_weights_unless_given_team_scores() {
    for supplied in [false, true] {
        let mut s = super::quantum_scene(
            vec![
                (unit(OTHER, 1.), BattleRow::Front),
                (unit(CARRY, 1.), BattleRow::Front),
                (unit(TERRA, 100.), BattleRow::Back),
            ],
            2,
        );
        let mut team = TeamBuild::default();
        if supplied {
            team.scores.insert(
                OTHER,
                AllyScore {
                    damage_carry: 2.,
                    damage_need_attack: Some(0.5),
                    ..Default::default()
                },
            );
        }
        s.install_lineup(
            &[
                CharacterBuild::new(OTHER, 130402),
                CharacterBuild::new(CARRY, 100502),
                CharacterBuild::new(TERRA, 141402),
            ],
            team,
        )
        .unwrap();
        let weights = &s.mechanics.target_scores[&TERRA];
        close(weights[&OTHER], if supplied { 2. } else { 250. });
        close(weights[&CARRY], if supplied { 0. } else { 1000. });
        assert!(!weights.contains_key(&TERRA));
    }
}

#[test]
fn auto_target_is_weighted_not_locked_to_the_top_scorer() {
    let s = scored(1, 0, 1., 2.);
    let chosen = |seed| {
        state(&simulate(&s, seed).unwrap(), CARRY)
            .modifiers
            .iter()
            .any(|m| m.id == "twin_dragons.comrade")
    };
    let count = (0..128).filter(|&seed| chosen(seed)).count();
    assert!((80..120).contains(&count), "carry selected {count} times");
}

#[test]
fn a_named_enemy_or_fixed_ally_cannot_refund_points_for_imbibitor_lunae() {
    for enemy in [true, false] {
        let mut s = solo(1, 2);
        let actor = if enemy {
            &mut s.waves[0][0]
        } else {
            &mut s.allies[0]
        };
        actor.stats.speed = 400.;
        actor.actions = vec![action("imbibitor_lunae.ultimate", vec![])];
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 0);
        assert!(s.mechanics.triggers.iter().all(|t| {
            t.owner != EventId::Unit(TERRA)
                || t.action.as_deref() != Some("imbibitor_lunae.ultimate")
        }));
    }
}

#[test]
fn both_refund_listeners_bind_to_each_real_imbibitor_without_an_active_bond() {
    use BattleRow::{Back, Front};
    for id in [1213, 121302] {
        let mut s = super::quantum_scene(
            vec![(unit(UnitId(0), 1.), Back), (unit(UnitId(1), 100.), Front)],
            1,
        );
        let mut terra = CharacterBuild::new(UnitId(0), 141402);
        terra.eidolons = 2;
        let mut moon = CharacterBuild::new(UnitId(1), id);
        moon.initial_energy = Some(0.);
        s.install_lineup(&[moon, terra], TeamBuild::default())
            .unwrap();
        let listeners: Vec<_> = s
            .mechanics
            .triggers
            .iter()
            .filter(|t| {
                t.owner == EventId::Unit(UnitId(0))
                    && t.action.as_deref() == Some("imbibitor_lunae.ultimate")
            })
            .map(|t| (t.event, t.subject.clone()))
            .collect();
        assert_eq!(
            listeners,
            [
                (BattleEvent::BeforeSkillUse, Some(EventId::Unit(UnitId(1)))),
                (BattleEvent::ActionEnd, Some(EventId::Unit(UnitId(1)))),
            ]
        );
    }
}

#[test]
fn healing_path_speed_uses_the_supplied_or_inferred_base_in_either_field_order() {
    use BattleRow::{Back, Front};
    for white in [None, Some(1.5)] {
        for hyacine_first in [true, false] {
            let (hyacine, companion) = if hyacine_first {
                (UnitId(0), UnitId(1))
            } else {
                (UnitId(1), UnitId(0))
            };
            let mut party = vec![(unit(hyacine, 100.), Front), (unit(companion, 9.6), Back)];
            if !hyacine_first {
                party.reverse();
            }
            let mut s = super::quantum_scene(party, 1);
            if let Some(speed) = white {
                s.mechanics.base_speed.insert(companion, speed);
            }
            let mut terra = CharacterBuild::new(companion, 141402);
            terra.stars = 3;
            let team = TeamBuild {
                imbibitor_lunae: vec![ImbibitorLunaePath::Healing],
                ..Default::default()
            };
            s.install_lineup(&[terra, CharacterBuild::new(hyacine, 140902)], team)
                .unwrap();
            let terra = &s.allies[companion.index()];
            // 初始速度 9.6 已含三星的 300% 增幅和后台 2.4 倍，缺省白值为 1。
            let base = white.unwrap_or(1.);
            close(terra.stats.speed, 9.6 + base * 2. * 2.4);
            close(s.mechanics.base_speed[&companion], base);
        }
    }
}

#[test]
fn changing_comrade_clears_the_previous_bond_even_when_targeting_is_blocked() {
    let mut s = solo(1, 6);
    let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    s.mechanics.triggers.push(Trigger {
        owner: CARRY.into(),
        subject: Some(TERRA.into()),
        action: None,
        event: BattleEvent::ActionEnd,
        uses: 1,
        duration: 0,
        expires_on: None,
        effects: vec![hide],
    });
    // 先让腾荒行动两次，龙灵尚未驱散限制。
    s.allies[2].stats.speed = 300.;
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    let bound = |id| {
        state(&r, id)
            .modifiers
            .iter()
            .any(|m| m.id == "twin_dragons.comrade")
    };
    assert!(state(&r, CARRY)
        .modifiers
        .iter()
        .any(|m| m.id == "cw/status/hidden"));
    assert!(bound(OTHER));
    assert!(!bound(CARRY));
}

#[test]
fn a_dragon_spirit_dispels_an_unselectable_frontliner() {
    let mut s = solo(1, 0);
    let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(OTHER, BattleEvent::BattleStart, vec![hide]));
    for turns in 1..=2 {
        s.max_actions = turns;
        let r = simulate(&s, 42).unwrap();
        assert_eq!(
            state(&r, OTHER)
                .modifiers
                .iter()
                .any(|m| m.id == "cw/status/hidden"),
            turns == 1
        );
    }
}
