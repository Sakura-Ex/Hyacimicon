//! 025 符玄。固定攻防与站位，分别核对直接受击、分摊和耗血。
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

const FU_XUAN: UnitId = UnitId(0);
const ALLY_A: UnitId = UnitId(1);
const ALLY_B: UnitId = UnitId(2);
const ALLY_C: UnitId = UnitId(3);
const ALLY_D: UnitId = UnitId(4);
fn build(id: u32) -> CharacterBuild {
    super::build_at(FU_XUAN, id, Some(0.))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut team = vec![(unit(FU_XUAN, 100.), row)];
    for id in [ALLY_A, ALLY_B, ALLY_C, ALLY_D].into_iter().take(n) {
        team.push((unit(id, 1.), Front));
    }
    let mut s = quantum_scene(team, 1);
    s.ally_skill_points.initial = 3;
    s
}
fn setup(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1208 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn enemy(s: &mut Scenario, amount: f64, t: Target) {
    let e = &mut s.waves[0][0];
    e.stats.speed = 200.;
    e.actions = vec![action("strike", vec![damage(amount, t)])];
}
fn loss(r: &BattleResult, id: UnitId) -> f64 {
    state(r, id).accumulated_hp_loss
}
fn points(r: &BattleResult) -> f64 {
    state(r, FU_XUAN).dynamic_values[&"fu_xuan.huitian".into()]
}
#[test]
fn skill_health_talent_reduction_and_ultimate_damage_use_separate_levels() {
    for (rank, hp, reduction, damage) in [
        (0, 1033., 0.10, 850.),
        (3, 1039., 0.116, 850.),
        (5, 1039., 0.116, 950.),
    ] {
        let mut b = build(1208);
        b.eidolons = rank;
        b.levels.skill = 2;
        b.levels.ultimate = 7;
        b.levels.talent = 1;
        b.initial_energy = Some(135.);
        let scene = setup(raw(Front, 1), b);
        let skill = play(&scene, &[(0, Skill, None)]);
        close(state(&skill, ALLY_A).max_hp, hp);
        close(state(&skill, ALLY_A).damage_reduction, reduction);
        let ult = play(&scene, &[(0, Ultimate, None)]);
        close(state(&ult, UnitId(2)).hp, 100000. - damage);
    }
}

#[test]
fn base_hp_scaling_sp_and_energy() {
    for (kind, dmg, sp, energy) in [
        (Basic, 500., 4, 20.),
        (Skill, 0., 2, 30.),
        (Ultimate, 1000., 3, 5.),
    ] {
        let mut b = build(1208);
        if kind == Ultimate {
            b.initial_energy = Some(135.);
        }
        let r = play(&setup(raw(Front, 1), b), &[(0, kind, None)]);
        close(state(&r, FU_XUAN).energy, energy);
        assert_eq!(r.ally_skill_points, sp);
        close(state(&r, UnitId(2)).hp, 100000. - dmg);
        if kind == Skill {
            close(state(&r, ALLY_A).max_hp, 1060.);
        }
    }
}
#[test]
fn before_matrix_talent_mitigates_without_redirecting() {
    let mut s = raw(Front, 1);
    s.allies[1].initial_hp = 800.;
    enemy(&mut s, 100., Target::EnemyLowestHp);
    let r = simulate(&setup(s, build(1208)), 42).unwrap();
    close(loss(&r, ALLY_A), 82.);
    close(loss(&r, FU_XUAN), 0.);
}
fn hit_with_matrix(shield: f64) -> BattleResult {
    let mut b = build(1208);
    b.technique = true;
    let mut s = raw(Front, 2);
    s.allies[1].initial_hp = 800.;
    enemy(&mut s, 100., Target::EnemyLowestHp);
    if shield > 0. {
        s.mechanics.triggers.push(Trigger {
            owner: ALLY_A.into(),
            subject: None,
            action: None,
            event: BattleEvent::BattleStart,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: shield,
                max_total: shield,
                duration_turns: 2,
                target: Target::SelfUnit,
            }],
        });
    }
    simulate(&setup(s, b), 42).unwrap()
}
#[test]
fn technique_opens_matrix_before_the_first_enemy_action() {
    let r = hit_with_matrix(0.);
    close(loss(&r, FU_XUAN), 53.3);
    close(loss(&r, ALLY_A), 28.7);
    close(loss(&r, ALLY_B), 0.);
}
#[test]
fn split_precedes_personal_shields() {
    let r = hit_with_matrix(100.);
    close(loss(&r, FU_XUAN), 53.3);
    close(loss(&r, ALLY_A), 0.);
    close(state(&r, ALLY_A).shield, 71.3);
}
#[test]
fn direct_hit_on_caster_does_not_split_again() {
    let mut b = build(1208);
    b.technique = true;
    let mut s = raw(Front, 2);
    s.allies[0].initial_hp = 800.;
    enemy(&mut s, 100., Target::EnemyLowestHp);
    let r = simulate(&setup(s, b), 42).unwrap();
    close(loss(&r, FU_XUAN), 82.);
    close(loss(&r, ALLY_A), 0.);
}
#[test]
fn talent_reverses_at_half_and_never_revives_a_lethal_hit() {
    for (raw_hit, hp) in [(625., 948.75), (580., 524.4), (1300., 0.)] {
        let mut s = raw(Front, 1);
        enemy(&mut s, raw_hit, Target::EnemyLowestHp);
        s.allies[1].initial_hp = 1000.;
        let r = simulate(&setup(s, build(1208)), 42).unwrap();
        close(state(&r, FU_XUAN).hp, hp);
    }
}
#[test]
fn back_splits_only_among_front_and_does_not_multiply_hit_energy() {
    for (stars, rate, initial) in [(1, 0.10, 1.), (2, 0.15, 2.), (3, 0.30, 3.)] {
        let mut b = build(120802);
        b.stars = stars;
        let mut s = raw(Back, 4);
        s.allies[2].initial_hp = 900.;
        enemy(&mut s, 200., Target::EnemyLowestHp);
        let r = simulate(&setup(s, b), 42).unwrap();
        for id in [ALLY_A, ALLY_B, ALLY_C, ALLY_D] {
            close(loss(&r, id), 200. * (1. - rate) / 4.);
        }
        close(loss(&r, FU_XUAN), 0.);
        close(points(&r), initial);
        close(
            state(&r, FU_XUAN).energy,
            6. * (1. + (12. + 2. * initial) / 100.),
        );
    }
}
#[test]
fn back_matrix_never_splits_an_allied_hp_payment() {
    let mut s = raw(Back, 2);
    s.allies[1].stats.speed = 300.;
    s.allies[1].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.1 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        }],
    )];
    let r = simulate(&setup(s, build(120802)), 42).unwrap();
    close(loss(&r, ALLY_A), state(&r, ALLY_A).max_hp * 0.1);
    close(loss(&r, ALLY_B), 0.);
    close(points(&r), 1.);
}

#[test]
fn activated_counter_trait_gives_first_position_sixty_percent() {
    let mut s = raw(Back, 4);
    s.allies[2].initial_hp = 900.;
    enemy(&mut s, 200., Target::EnemyLowestHp);
    s.mechanics.ally_positions = vec![BattlePosition::Line { row: Back, slot: 0 }];
    s.mechanics
        .ally_positions
        .extend((0..4).map(|slot| BattlePosition::Line { row: Front, slot }));
    let mut team = TeamBuild::default();
    team.trait_status.push(LineupTrait {
        id: Some(200802),
        members: 4,
        active_threshold: 2,
    });
    s.install_lineup_with_fixed_allies(&[build(120802)], team)
        .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, ALLY_A), 108.);
    for id in [ALLY_B, ALLY_C, ALLY_D] {
        close(loss(&r, id), 24.);
    }
}
#[test]
fn back_huitian_heals_low_front_and_immediate_neighbors_only() {
    let mut s = raw(Back, 4);
    for u in &mut s.allies[1..] {
        u.initial_hp = 700.;
    }
    s.allies[2].stats.speed = 300.;
    s.max_actions = 1;
    s.allies[2].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.34 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        }],
    )];
    let r = simulate(&setup(s, build(120802)), 42).unwrap();
    close(points(&r), 0.);
    assert_eq!(r.actions, 1);
    close(state(&r, ALLY_A).hp, state(&r, ALLY_C).hp);
    assert!(state(&r, ALLY_A).hp > state(&r, ALLY_D).hp);
    assert!(state(&r, ALLY_B).hp > 600.);
}
#[test]
fn back_huitian_holds_the_first_valid_patient_and_their_neighbors_until_execution() {
    let mut s = raw(Back, 4);
    for u in &mut s.allies[1..] {
        u.initial_hp = 700.;
    }
    s.allies[1].stats.speed = 300.;
    let set = |fraction| Effect::SetHpFraction {
        fraction,
        target: Target::SelfUnit,
    };
    s.allies[1].actions = vec![action("pay", vec![set(0.35)])];
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY_A.into()),
        ..Trigger::new(ALLY_D, BattleEvent::ActionEnd, vec![set(0.1)])
    });
    for recovered in [false, true] {
        let mut s = s.clone();
        if recovered {
            s.mechanics.register_trigger(Trigger {
                subject: Some(ALLY_A.into()),
                ..Trigger::new(ALLY_A, BattleEvent::ActionEnd, vec![set(0.4)])
            });
        }
        let r = simulate(&setup(s, build(120802)), 42).unwrap();
        close(points(&r), 0.);
        let a = state(&r, ALLY_A);
        let d = state(&r, ALLY_D);
        close(a.hp / a.max_hp, if recovered { 0.4 } else { 0.75 });
        close(d.hp / d.max_hp, if recovered { 0.5 } else { 0.1 });
        let (healed, untouched) = if recovered {
            (ALLY_C, ALLY_B)
        } else {
            (ALLY_B, ALLY_C)
        };
        assert!(state(&r, healed).hp > state(&r, untouched).hp);
    }
}

#[test]
fn bound_patient_death_releases_huitian_even_after_immediate_revival() {
    for (penalty, revive, again, at_start) in [
        (0., 0.30, false, false),
        (1., 0.30, false, false),
        (1., 1., false, false),
        (1., 1., true, false),
        (1., 0.30, false, true),
    ] {
        let mut s = raw(Back, 4);
        for u in &mut s.allies[1..] {
            u.initial_hp = 700.;
        }
        s.allies[1].stats.speed = 300.;
        if penalty > 0. {
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
        }
        s.allies[1].revival = Some(Revival {
            charges: 1,
            hp_fraction: revive,
            av_penalty: penalty,
        });
        let set = |fraction| Effect::SetHpFraction {
            fraction,
            target: Target::SelfUnit,
        };
        s.allies[1].actions = vec![action("pay", vec![set(0.35)])];
        s.mechanics.register_trigger(Trigger {
            subject: Some(ALLY_A.into()),
            ..Trigger::new(ALLY_D, BattleEvent::ActionEnd, vec![set(0.1)])
        });
        s.mechanics.register_trigger(Trigger {
            uses: 1,
            subject: Some(if at_start { FU_XUAN } else { ALLY_A }.into()),
            ..Trigger::new(
                ALLY_A,
                if at_start {
                    BattleEvent::InsertEffectsStart
                } else {
                    BattleEvent::ActionEnd
                },
                if again {
                    vec![set(0.), set(0.30)]
                } else {
                    vec![set(0.)]
                },
            )
        });
        let r = simulate(&setup(s, build(120802)), 42).unwrap();
        let a = state(&r, ALLY_A);
        let d = state(&r, ALLY_D);
        close(points(&r), 0.);
        close(d.hp / d.max_hp, 0.5);
        close(a.hp / a.max_hp, if again { 0.3 } else { revive });
        assert!(state(&r, ALLY_C).hp > state(&r, ALLY_B).hp);
        assert_eq!(a.revivals_left, 0);
    }
}

#[test]
fn after_refresh_trace_only_grants_extra_energy_on_recast() {
    let mut b = build(1208);
    b.traces.b1 = true;
    let mut s = setup(raw(Front, 2), b);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, None), (0, Skill, None)]);
    close(state(&r, FU_XUAN).energy, 80.);
}
#[test]
fn second_rank_protects_multiple_victims_of_one_lethal_aoe() {
    for (id, row) in [(1208, Front), (120802, Back)] {
        let mut b = build(id);
        b.technique = id == 1208;
        b.eidolons = 2;
        let mut s = raw(row, 3);
        enemy(&mut s, 10000., Target::AllEnemies);
        let r = simulate(&setup(s, b), 42).unwrap();
        for id in [FU_XUAN, ALLY_A, ALLY_B, ALLY_C] {
            assert!(state(&r, id).hp > 0., "{id} {row:?}");
        }
    }
}
#[test]
fn all_ranks_and_forms_simulate_reproducibly() {
    for (id, row) in [(1208, Front), (120802, Front), (120802, Back)] {
        for rank in 0..=6 {
            let mut b = build(id);
            b.eidolons = rank;
            b.traces = Traces::default();
            b.technique = true;
            let mut s = raw(row, 3);
            enemy(&mut s, 50., Target::AllEnemies);
            s.max_actions = 12;
            s.max_av = 1500.;
            let s = setup(s, b);
            let r = simulate(&s, 42).unwrap();
            let again = simulate(&s, 42).unwrap();
            assert!(r.actions >= 2);
            assert_eq!(r.actions, again.actions);
            for id in [FU_XUAN, ALLY_A, ALLY_B, ALLY_C, UnitId(4)] {
                close(state(&r, id).hp, state(&again, id).hp);
            }
        }
    }
}

const ACHERON: UnitId = UnitId(0);
const CYRENE: UnitId = UnitId(1);
const HIMEKO: UnitId = UnitId(2);
const JINGLIU: UnitId = UnitId(3);
const CATALOG_FU_XUAN: UnitId = UnitId(4);
#[test]
fn catalog_021_to_025_opening_buffs_precede_damage_and_assist_requests() {
    let roles = [
        (ACHERON, 1308),
        (CYRENE, 1415),
        (HIMEKO, 1510),
        (JINGLIU, 1212),
        (CATALOG_FU_XUAN, 1208),
    ];
    let mut s = quantum_scene(
        roles
            .iter()
            .map(|&(id, _)| (unit(id, 100.), Front))
            .collect(),
        1,
    );
    s.mechanics.currency_wars.clear();
    s.max_av = 1.;
    use battle_core::elements::Element;
    super::add_elements(
        &mut s,
        &[
            Element::Thunder,
            Element::Ice,
            Element::Fire,
            Element::Physical,
            Element::Imaginary,
            Element::Wind,
        ],
    );
    let builds = roles.map(|(id, role)| {
        let mut b = CharacterBuild::new(id, role);
        b.technique = true;
        b.ex_rank = id == ACHERON;
        b
    });
    s.install_lineup(&builds, TeamBuild::default()).unwrap();
    let m = &s.mechanics;
    let opening = |owner: UnitId, at| {
        assert!(
            m.priority_triggers.get(&at).is_some_and(|ts| ts
                .iter()
                .any(|t| t.event == BattleEvent::BattleStart && t.owner == owner.into())),
            "{owner} at {at}"
        )
    };
    for (id, _) in roles {
        opening(id, -80);
    }
    opening(ACHERON, -60);
    opening(HIMEKO, -55);
    for (id, key, expected) in [
        (ACHERON, "acheron.follow", InsertAbilityPriority::Attack),
        (
            JINGLIU,
            "jingliu.enter_transmigration",
            InsertAbilityPriority::BuffSelf,
        ),
        (
            CATALOG_FU_XUAN,
            "fu_xuan.restore",
            InsertAbilityPriority::HealSelf,
        ),
    ] {
        assert_eq!(m.insert_abilities[&id][key].priority, expected);
    }
    assert!(m.insert_action_priorities[&HIMEKO].iter().any(|r| r.action
        == "himeko_departure.assist"
        && r.priority == InsertActionPriority::Assist));
    simulate(&s, 42).unwrap();
}

#[test]
fn catalog_021_to_025_assembly_order_and_partial_install_rollback() {
    use battle_core::elements::Element;
    let entries = [
        (ACHERON, 130802),
        (CYRENE, 141502),
        (HIMEKO, 151002),
        (JINGLIU, 121202),
        (CATALOG_FU_XUAN, 120802),
    ];
    let mut template = quantum_scene(
        entries
            .iter()
            .enumerate()
            .map(|(i, &(id, _))| (unit(id, 110. + i as f64), if i == 4 { Back } else { Front }))
            .collect(),
        3,
    );
    for p in template.mechanics.element_profiles.values_mut() {
        for e in [
            Element::Ice,
            Element::Thunder,
            Element::Fire,
            Element::Physical,
            Element::Imaginary,
            Element::Wind,
        ] {
            p.damage_bonus.insert(e, 0.);
            p.resistance.insert(e, 0.);
        }
    }
    for u in &mut template.allies {
        u.actions.clear();
    }
    template.max_actions = 35;
    template.ally_skill_points.initial = 3;
    for u in &mut template.waves[0] {
        u.stats.speed = 95.;
        u.actions = vec![action("aoe", vec![damage(20., Target::AllEnemies)])];
        u.initial_hp = 1e8;
        u.stats.max_hp = 1e8;
    }
    let mut builds = entries.map(|(id, role)| CharacterBuild::new(id, role));
    let mut reference = Vec::new();
    for reverse in [false, true] {
        if reverse {
            builds.reverse();
        }
        let mut s = template.clone();
        let mut callbacks = 0;
        assert!(s
            .install_lineup_with_equipment(&builds[..4], TeamBuild::default(), |_, _| {
                callbacks += 1;
                Ok(())
            })
            .is_err());
        assert_eq!(callbacks, 0);
        assert!(s.allies.iter().all(|u| u.actions.is_empty()));
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        for (id, _) in entries {
            assert!(
                s.mechanics.priority_triggers[&-80]
                    .iter()
                    .any(|t| t.event == BattleEvent::BattleStart && t.owner == id.into()),
                "{id}"
            );
        }
        assert_eq!(
            s.mechanics.insert_abilities[&CYRENE]["cw.cyrene.wave"].priority,
            InsertAbilityPriority::Attack
        );
        assert_eq!(
            s.mechanics.insert_abilities[&CATALOG_FU_XUAN]["fu_xuan.rescue"].priority,
            InsertAbilityPriority::HealAlly
        );
        let mut samples = vec![format!("{:?}", s.allies)];
        for seed in [1, 42, 123] {
            let r = simulate(&s, seed).unwrap();
            assert!(r.actions >= 10);
            samples.push(format!("{r:?}"));
        }
        if reverse {
            assert_eq!(reference, samples);
        } else {
            reference = samples;
        }
    }
}

#[test]
fn control_resistance_covers_one_whole_enemy_action() {
    for actions in [1, 2] {
        let mut b = build(1208);
        b.technique = true;
        b.traces.b3 = true;
        let mut s = raw(Front, 2);
        s.waves[0][0].stats.speed = 300.;
        s.max_actions = actions;
        let control = timed_status(
            &mut s,
            "test_control",
            StatusKind::Control,
            3,
            &[],
            Some(Chance::Fixed(1.)),
            Target::AllEnemies,
        )
        .unwrap();
        s.waves[0][0].actions = vec![action("cc", vec![control.clone(), control])];
        let r = simulate(&setup(s, b), 42).unwrap();
        for id in [FU_XUAN, ALLY_A, ALLY_B] {
            assert_eq!(
                state(&r, id)
                    .modifiers
                    .iter()
                    .any(|m| m.id.ends_with("test_control")),
                actions == 2
            );
        }
    }
}
#[test]
fn death_guard_is_spent_for_the_next_enemy_action() {
    let mut b = build(1208);
    b.eidolons = 2;
    b.technique = true;
    let mut s = raw(Front, 1);
    s.max_actions = 2;
    enemy(&mut s, 10000., Target::AllEnemies);
    s.waves[0][0].stats.speed = 300.;
    let r = simulate(&setup(s, b), 42).unwrap();
    assert_eq!(r.actions, 2);
    assert_eq!(r.outcome, Outcome::Defeat);
}
#[test]
fn back_gets_energy_from_actual_attack_targets_not_the_split() {
    for (rank, amount) in [(0, 6.), (4, 11.)] {
        let mut b = build(120802);
        b.eidolons = rank;
        let mut s = raw(Back, 3);
        enemy(&mut s, 10., Target::AllEnemies);
        let r = simulate(&setup(s, b), 42).unwrap();
        close(state(&r, FU_XUAN).energy, 3. * amount * 1.14);
    }
}
#[test]
fn back_ultimate_heals_front_replenishes_and_damages() {
    let mut b = build(120802);
    b.initial_energy = Some(135.);
    let mut s = raw(Back, 2);
    s.allies[1].initial_hp = 650.;
    let r = simulate(&setup(s, b), 42).unwrap();
    close(points(&r), 2.);
    assert!(state(&r, ALLY_A).hp > 800.);
    assert!(state(&r, UnitId(3)).hp < 100000.);
}
#[test]
fn field_refresh_does_not_compound_hp_and_expires_after_three_turns() {
    for actions in [2, 6] {
        let mut s = setup(raw(Front, 1), build(1208));
        s.max_actions = actions;
        let mut seq = vec![(0, Skill, None); 2];
        seq.resize(actions as usize, (0, Basic, None));
        let r = play(&s, &seq);
        for id in [FU_XUAN, ALLY_A] {
            close(
                state(&r, id).max_hp,
                if actions == 2 { 1060. } else { 1000. },
            );
        }
    }
}

#[test]
fn automatic_matrix_yields_to_emergency_healing_but_ignores_advanced_reserve() {
    for id in [1208, 120802] {
        let mut s = setup(raw(Front, 1), build(id));
        assert_eq!(s.mechanics.ultimate_priority[&FU_XUAN], 50);
        s.ally_skill_points.initial = 1;
        s.mechanics
            .auto_profiles
            .entry(ALLY_A)
            .or_default()
            .tags
            .extend([AutoTag::AdvancedReserve, AutoTag::HealingSkill]);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 0);
        s.allies[1].initial_hp = 400.;
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 2);
        assert_eq!(play(&s, &[(0, Skill, None)]).ally_skill_points, 0);
    }
}
#[test]
fn automatic_recast_after_two_basics_keeps_field_energy() {
    let mut b = build(1208);
    b.traces.b1 = true;
    let mut s = setup(raw(Front, 1), b);
    s.max_actions = 4;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FU_XUAN).energy, 120.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn fourth_rank_recharges_only_once_after_a_multi_hit_attack() {
    let mut b = build(1208);
    b.eidolons = 4;
    b.technique = true;
    let mut s = raw(Front, 1);
    s.allies[1].initial_hp = 800.;
    enemy(&mut s, 10., Target::EnemyLowestHp);
    s.waves[0][0].actions[0]
        .effects
        .push(damage(10., Target::EnemyLowestHp));
    let r = simulate(&setup(s, b), 42).unwrap();
    close(state(&r, FU_XUAN).energy, 5.);
}
#[test]
fn second_rank_cannot_be_rearmed_by_recasting_matrix() {
    let mut b = build(1208);
    b.eidolons = 2;
    b.technique = true;
    let mut s = raw(Front, 1);
    s.max_actions = 3;
    enemy(&mut s, 10000., Target::AllEnemies);
    s.waves[0][0].stats.speed = 150.;
    let s = setup(s, b);
    let mut session = battle_core::engine::BattleSession::new(&s, 42).unwrap();
    let mut casts = 0;
    while let battle_core::engine::BattleStep::Decision(d) = session.advance().unwrap() {
        let op = d
            .legal
            .iter()
            .find(|op| {
                op.actor == 2 || (op.actor == 0 && s.allies[0].actions[op.action].kind == Skill)
            })
            .cloned();
        if op.as_ref().is_some_and(|op| op.actor == 0) {
            casts += 1;
        }
        let id = d.id;
        session.submit(id, op).unwrap();
    }
    assert_eq!(casts, 1);
    let r = session.into_result().unwrap();
    assert_eq!(r.outcome, Outcome::Defeat);
}

#[test]
fn segment_caster_death_does_not_cancel_other_shares() {
    for caster_last in [false, true] {
        let mut s = raw(Front, 2);
        let (caster, first, second) = if caster_last {
            s.allies.rotate_left(1);
            s.allies[0].id = UnitId(0);
            s.allies[1].id = UnitId(1);
            s.allies[2].id = UnitId(2);
            (UnitId(2), UnitId(0), UnitId(1))
        } else {
            (UnitId(0), UnitId(1), UnitId(2))
        };
        let mut b = super::build_at(caster, 1208, Some(0.));
        b.technique = true;
        enemy(&mut s, 1500., Target::AllEnemies);
        let r = simulate(&setup(s, b), 42).unwrap();
        close(state(&r, caster).hp, 0.);
        for id in [first, second] {
            close(loss(&r, id), 1500. * 0.82 * 0.35);
        }
    }
}
#[test]
fn segment_all_shares_before_e2_healing() {
    for (id, row, amount) in [(1208, Front, 0.7), (120802, Back, 1.)] {
        let mut s = raw(row, 3);
        let mut b = build(id);
        b.technique = id == 1208;
        b.eidolons = 2;
        enemy(&mut s, 10000., Target::AllEnemies);
        let r = simulate(&setup(s, b), 42).unwrap();
        for name in [ALLY_A, ALLY_B, ALLY_C] {
            let u = state(&r, name);
            close(u.hp, u.max_hp * amount);
            close(loss(&r, name), 1000.);
        }
        if row == Front {
            let fx = state(&r, FU_XUAN);
            close(fx.hp, fx.max_hp * amount);
        }
    }
}
#[test]
fn segment_dead_front_stays_in_divisor_until_all_targets_are_hit() {
    for low in 1..=3 {
        let mut s = raw(Back, 3);
        s.allies[low].initial_hp = 450.;
        enemy(&mut s, 800., Target::AllEnemies);
        let r = simulate(&setup(s, build(120802)), 42).unwrap();
        for (index, id) in [ALLY_A, ALLY_B, ALLY_C].into_iter().enumerate() {
            close(loss(&r, id), if index + 1 == low { 450. } else { 720. });
        }
    }
}
#[test]
fn segment_next_hit_uses_surviving_team() {
    for packed in [false, true] {
        let mut s = raw(Front, 2);
        let mut b = build(1208);
        b.technique = true;
        enemy(&mut s, 600., Target::AllEnemies);
        let effects = &mut s.waves[0][0].actions[0].effects;
        if packed {
            if let Effect::Damage { hits, .. } = &mut effects[0] {
                *hits = 2;
            }
        } else {
            effects.push(damage(600., Target::AllEnemies));
        }
        let r = simulate(&setup(s, b), 42).unwrap();
        close(state(&r, FU_XUAN).hp, 0.);
        for id in [ALLY_A, ALLY_B] {
            close(loss(&r, id), 600. * 0.82 * 0.35 + 600.);
        }
    }
}

#[test]
fn segment_death_listener_cannot_shield_an_unsettled_teammate() {
    let mut s = raw(Front, 1);
    let mut b = build(1208);
    b.technique = true;
    enemy(&mut s, 1500., Target::AllEnemies);
    s.mechanics.triggers.push(Trigger {
        owner: ALLY_A.into(),
        subject: Some(FU_XUAN.into()),
        action: None,
        event: BattleEvent::Death,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 600.,
            max_total: 600.,
            duration_turns: 1,
            target: Target::SelfUnit,
        }],
    });
    let r = simulate(&setup(s, b), 42).unwrap();
    close(state(&r, ALLY_A).shield, 600.);
    close(loss(&r, ALLY_A), 430.5);
}
#[test]
fn segment_e2_front_cleanses_before_heal_and_back_after_heal() {
    use battle_core::{
        expression::Expression, mechanics::attributes::Attribute, modifiers::Property,
    };
    for (id, row, fraction) in [(1208, Front, 0.7), (120802, Back, 0.5)] {
        let mut s = raw(row, 2);
        let mut b = build(id);
        b.technique = id == 1208;
        b.eidolons = 2;
        let weak = timed_status(
            &mut s,
            "reduced_healing",
            StatusKind::Debuff,
            5,
            &[Property::Bonus(Attribute::IncomingHealingBonus)],
            Some(Chance::Fixed(1.)),
            Target::AllEnemies,
        )
        .unwrap();
        let Effect::AddModifier { id: ref key, .. } = weak else {
            panic!("missing status")
        };
        s.mechanics
            .modifier_definitions
            .get_mut(key)
            .unwrap()
            .properties[0]
            .value = Expression::Constant { value: -0.5 };
        let cc = timed_status(
            &mut s,
            "fear",
            StatusKind::Control,
            5,
            &[],
            Some(Chance::Fixed(1.)),
            Target::AllEnemies,
        )
        .unwrap();
        enemy(&mut s, 10000., Target::AllEnemies);
        s.waves[0][0].actions[0].effects.splice(0..0, [weak, cc]);
        let r = simulate(&setup(s, b), 42).unwrap();
        for name in [ALLY_A, ALLY_B] {
            let u = state(&r, name);
            close(u.hp, u.max_hp * fraction);
            assert!(!u
                .modifiers
                .iter()
                .any(|m| m.id.ends_with("fear") || m.id.ends_with("reduced_healing")));
        }
    }
}
#[test]
fn segment_e2_only_heals_once_even_across_separate_hits() {
    for (id, row) in [(1208, Front), (120802, Back)] {
        let mut s = raw(row, 2);
        let mut b = build(id);
        b.technique = id == 1208;
        b.eidolons = 2;
        enemy(&mut s, 10000., Target::AllEnemies);
        s.waves[0][0].actions[0]
            .effects
            .push(damage(10000., Target::AllEnemies));
        let r = simulate(&setup(s, b), 42).unwrap();
        assert_eq!(r.actions, 1);
        if row == Back {
            close(points(&r), 0.);
        }
        for name in [ALLY_A, ALLY_B] {
            let u = state(&r, name);
            // 第二击后只剩 1 点。后台回天在行动结束后另外治疗 40%，不影响两段失血。
            close(u.hp, 1. + if row == Back { u.max_hp * 0.4 } else { 0. });
            close(
                loss(&r, name),
                1000. + u.max_hp * if row == Front { 0.7 } else { 1. } - 1.,
            );
        }
    }
}

#[test]
fn segment_opening_without_an_action_still_protects_everyone_once() {
    let s = raw(Front, 2);
    let mut b = build(1208);
    b.technique = true;
    b.eidolons = 2;
    let mut s = setup(s, b);
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(3).into(),
        subject: None,
        action: None,
        event: BattleEvent::WaveStart,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![damage(10000., Target::AllEnemies)],
    });
    enemy(&mut s, 100., Target::AllEnemies);
    let r = simulate(&s, 42).unwrap();
    for id in [ALLY_A, ALLY_B] {
        close(state(&r, id).hp, 742. - 28.7);
    }
}
#[test]
fn segment_dynamic_and_dot_aoe_keep_matrix_until_the_end() {
    use battle_core::{elements::Element, expression::Expression};
    for effect in [
        Effect::DynamicDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 1500. },
            hits: 1,
            can_crit: false,
            target: Target::AllEnemies,
        },
        Effect::DotAttack {
            element: Element::Fire,
            ratio: 150.,
            target: Target::AllEnemies,
        },
        Effect::InstantDot {
            element: Element::Fire,
            ratio: 150.,
            target: Target::AllEnemies,
        },
    ] {
        let mut s = raw(Front, 2);
        for p in s.mechanics.element_profiles.values_mut() {
            p.damage_bonus.insert(Element::Fire, 0.);
            p.resistance.insert(Element::Fire, 0.);
        }
        let mut b = build(1208);
        b.technique = true;
        enemy(&mut s, 0., Target::AllEnemies);
        s.waves[0][0].actions[0].effects = vec![effect];
        let r = simulate(&setup(s, b), 42).unwrap();
        for id in [ALLY_A, ALLY_B] {
            close(loss(&r, id), 430.5);
        }
    }
}

#[test]
fn segment_opening_protection_never_leaks_into_the_first_action() {
    let mut b = build(1208);
    b.technique = true;
    b.eidolons = 2;
    let mut s = setup(raw(Front, 2), b);
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(3).into(),
        subject: None,
        action: None,
        event: BattleEvent::WaveStart,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![damage(10000., Target::AllEnemies)],
    });
    enemy(&mut s, 10000., Target::AllEnemies);
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    assert_eq!(r.outcome, Outcome::Defeat);
}

#[test]
fn segment_e2_second_target_can_first_become_lethal_on_later_hit() {
    let mut b = build(1208);
    b.technique = true;
    b.eidolons = 2;
    let mut s = raw(Front, 1);
    enemy(&mut s, 1500., Target::AllEnemies);
    // 首段只救符玄，次段首次救队友。两段的保护都来自同一行动。
    s.waves[0][0].actions[0]
        .effects
        .push(damage(3000., Target::AllEnemies));
    let r = simulate(&setup(s, b), 42).unwrap();
    // 二魂已为符玄触发过，次段锁至 1 后，天赋按已损生命翻转一次。
    close(points(&r), 0.);
    close(state(&r, FU_XUAN).hp, 1. + 1059. * 0.9);
    close(state(&r, ALLY_A).hp, 742.);
}
#[test]
fn segment_lethal_report_occurs_once_per_target() {
    let mut b = build(1208);
    b.technique = true;
    let mut s = raw(Front, 2);
    enemy(&mut s, 10000., Target::AllEnemies);
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(3).into(),
        subject: None,
        action: None,
        event: BattleEvent::DamageResolved,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::Lethal,
            },
            then_effects: vec![Effect::Energy {
                amount: 1.,
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    });
    let r = simulate(&setup(s, b), 42).unwrap();
    close(state(&r, UnitId(3)).energy, 3.);
}

#[test]
fn revival_does_not_reopen_the_expired_matrix() {
    for id in [1208, 120802] {
        let mut b = build(id);
        b.technique = true;
        b.traces.b3 = true;
        let mut s = raw(Front, 1);
        s.allies[0].initial_hp = 1.;
        enemy(&mut s, 20000., Target::EnemyLowestHp);
        s.mechanics.currency_wars_revival = Some(Revival {
            charges: 1,
            hp_fraction: 1.,
            av_penalty: 10.,
        });
        let r = simulate(&setup(s, b), 42).unwrap();
        let fx = state(&r, FU_XUAN);
        assert_eq!(fx.revivals_left, 0);
        close(fx.hp, 1000.);
        for key in ["fu_xuan.hp_bonus", "fu_xuan.turns"] {
            close(fx.dynamic_values[&key.into()], 0.);
        }
        for ally in [fx, state(&r, ALLY_A)] {
            assert!(ally.modifiers.iter().any(|m| m.id == "fu_xuan.avoidance"));
            assert!(!ally.modifiers.iter().any(|m| matches!(
                m.id.as_str(),
                "fu_xuan_matrix" | "fu_xuan.knowledge" | "fu_xuan_control_resist"
            )));
        }
    }
}

#[test]
fn back_rescue_rechecks_lowest_front_hp_after_follow_up_permission_returns() {
    let mut s = raw(Back, 2);
    s.allies[1].stats.speed = 500.;
    s.allies[1].actions = vec![action(
        "pay",
        vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.75 },
            minimum_hp: 1.,
            target: Target::SelfUnit,
        }],
    )];
    s.max_actions = 5;
    s.max_av = 21.;
    let mut s = setup(s, build(120802));
    let lock = restrict_turn(
        &mut s,
        "freeze",
        Permission::FollowUp,
        Target::SelfUnit,
        None,
    );
    s.mechanics
        .register_trigger(Trigger::new(FU_XUAN, BattleEvent::BattleStart, vec![lock]));
    s.mechanics.register_trigger(Trigger {
        subject: Some(ALLY_A.into()),
        ..Trigger::new(
            FU_XUAN,
            BattleEvent::TurnEnd,
            vec![Effect::RevokeModifier {
                id: "cw/status/freeze".into(),
            }],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(points(&r), 0.);
    assert!(state(&r, ALLY_A).hp > 600.);
}

#[test]
fn back_rescue_needs_a_selectable_patient_but_only_a_living_enemy() {
    // 一回合的限制在耗血者回合结束时消失，持续监听应在同一行动值补救。
    for (fraction, hide_turns, expected) in
        [(0.4, 0, 1.), (0.39, 2, 1.), (0.39, 1, 0.), (0.39, 0, 0.)]
    {
        let mut s = raw(Back, 2);
        s.allies[1].stats.speed = 500.;
        let mut effects = vec![restrict_turn(
            &mut s,
            "hide_foe",
            Permission::Target,
            Target::AllEnemies,
            None,
        )];
        if hide_turns > 0 {
            effects.push(
                timed_status(
                    &mut s,
                    "hide_a",
                    StatusKind::Control,
                    hide_turns,
                    &[battle_core::modifiers::Property::Restrict(
                        Permission::Target,
                    )],
                    None,
                    Target::SelfUnit,
                )
                .unwrap(),
            );
        }
        effects.push(Effect::SetHpFraction {
            fraction,
            target: Target::SelfUnit,
        });
        s.allies[1].actions = vec![action("pay", effects)];
        s.max_av = 21.;
        s.max_actions = 5;
        let r = simulate(&setup(s, build(120802)), 42).unwrap();
        assert_eq!(points(&r), expected, "{fraction} with {hide_turns} turns");
        assert_eq!(r.actions, 1, "回天只结算效果");
    }
}

#[test]
fn back_rescue_keeps_the_registered_patient_when_targeting_is_restricted_later() {
    let mut s = raw(Back, 2);
    s.allies[1].stats.speed = 500.;
    s.allies[2].initial_hp = 650.;
    let hide = restrict_turn(
        &mut s,
        "hide_after",
        Permission::Target,
        Target::SelfUnit,
        None,
    );
    s.allies[1].actions = vec![action(
        "pay",
        vec![
            Effect::SetHpFraction {
                fraction: 0.35,
                target: Target::SelfUnit,
            },
            hide,
        ],
    )];
    let mut s = setup(s, build(120802));
    // 让目标左右分别紧邻普通队员和忆灵。回天的邻位治疗排除忆灵。
    s.mechanics.ally_positions = vec![
        BattlePosition::Line { row: Back, slot: 0 },
        BattlePosition::Line {
            row: Front,
            slot: 1,
        },
        BattlePosition::Line {
            row: Front,
            slot: 0,
        },
    ];
    const SPRITE: UnitId = UnitId(4);
    s.mechanics.memosprites.push(Memosprite {
        owner: ALLY_A,
        unit: unit(SPRITE, 1.),
        position: BattlePosition::Line {
            row: Front,
            slot: 2,
        },
        dismiss_on_owner_death: true,
        currency_wars: Some(s.mechanics.currency_wars[1].clone()),
    });
    s.mechanics.register_trigger(Trigger::new(
        ALLY_A,
        BattleEvent::BattleStart,
        vec![
            Effect::SummonMemosprite { id: SPRITE },
            Effect::SetHpFraction {
                fraction: 0.5,
                target: Target::OwnedMemosprite,
            },
        ],
    ));
    let r = simulate(&s, 42).unwrap();
    close(points(&r), 0.);
    let sprite = state(&r, SPRITE);
    close(sprite.hp / sprite.max_hp, 0.5);
    let a = state(&r, ALLY_A);
    close(a.hp / a.max_hp, 0.75);
    let b = state(&r, ALLY_B);
    close(b.hp, b.max_hp);
    assert_eq!(r.actions, 1);
}

#[test]
fn revived_avoidance_also_covers_an_ally_restrained_during_revival() {
    let mut b = build(1208);
    b.technique = true;
    b.traces.b3 = false;
    let mut s = raw(Front, 1);
    s.allies[0].initial_hp = 1.;
    s.allies[0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 1.,
        av_penalty: 0.,
    });
    let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
    s.mechanics
        .register_trigger(Trigger::new(ALLY_A, BattleEvent::WaveStart, vec![hide]));
    enemy(&mut s, 20000., Target::EnemyLowestHp);
    let mut s = setup(s, b);
    s.mechanics.register_trigger(Trigger {
        subject: Some(FU_XUAN.into()),
        ..Trigger::new(
            ALLY_A,
            BattleEvent::Revive,
            vec![Effect::RevokeModifier {
                id: "cw/status/hide".into(),
            }],
        )
    });
    s.waves[0][0].actions[0]
        .effects
        .push(damage(100., Target::AllEnemies));
    let r = simulate(&s, 42).unwrap();
    let ally = state(&r, ALLY_A);
    assert_eq!(state(&r, FU_XUAN).revivals_left, 0);
    assert!(ally.modifiers.iter().any(|m| m.id == "fu_xuan.avoidance"));
    assert!(!ally
        .modifiers
        .iter()
        .any(|m| matches!(m.id.as_str(), "fu_xuan_matrix" | "fu_xuan.knowledge")));
    close(loss(&r, ALLY_A), 82.);
}

#[test]
fn matrix_clock_ticks_even_if_owner_cannot_be_targeted_on_cast() {
    for lock in [false, true] {
        let mut s = setup(raw(Front, 1), build(1208));
        if lock {
            let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
            s.mechanics.register_trigger(Trigger {
                subject: Some(FU_XUAN.into()),
                uses: 1,
                ..Trigger::new(FU_XUAN, BattleEvent::BeforeSkillUse, vec![hide])
            });
        }
        s.max_actions = 5;
        let mut seq = vec![(0, Skill, None)];
        seq.resize(5, (0, Basic, None));
        let r = play(&s, &seq);
        let u = state(&r, ALLY_A);
        let fx = state(&r, FU_XUAN);
        close(u.max_hp, 1000.);
        close(fx.dynamic_values[&"fu_xuan.turns".into()], 0.);
        assert!(!u
            .modifiers
            .iter()
            .any(|m| matches!(m.id.as_str(), "fu_xuan_matrix" | "fu_xuan.knowledge")));
    }
}

#[test]
fn matrix_pays_each_direct_holder_once_but_not_the_caster_or_split_portion() {
    for (id, row, per_ally) in [(1208, Front, 5.), (120802, Back, 11.)] {
        let mut b = build(id);
        b.eidolons = 4;
        b.technique = true;
        let mut s = raw(row, 2);
        enemy(&mut s, 10., Target::AllEnemies);
        s.waves[0][0].actions[0]
            .effects
            .push(damage(10., Target::AllEnemies));
        let s = setup(s, b);
        let rules = &s.mechanics.modifier_triggers["fu_xuan_matrix"];
        assert_eq!(
            rules
                .iter()
                .filter(|r| r.event == BattleEvent::UnitAttacked)
                .count(),
            1
        );
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, FU_XUAN).energy,
            2. * per_ally * if row == Back { 1.14 } else { 1. },
        );
    }
}

#[test]
fn back_matrix_counts_a_front_sprite_once_per_attack_and_skips_back_sprites() {
    for (row, count) in [(Front, 2.), (Back, 1.)] {
        for (rank, energy) in [(0, 6.), (4, 11.)] {
            let mut s = raw(Back, 1);
            enemy(&mut s, 10., Target::AllEnemies);
            let id = UnitId(3);
            s.mechanics.memosprites.push(Memosprite {
                owner: ALLY_A,
                unit: unit(id, 1.),
                position: BattlePosition::Line { row, slot: 1 },
                dismiss_on_owner_death: true,
                currency_wars: Some(CurrencyWarsPanel {
                    row,
                    ..Default::default()
                }),
            });
            s.mechanics.register_trigger(Trigger::new(
                ALLY_A,
                BattleEvent::BattleStart,
                vec![Effect::SummonMemosprite { id }],
            ));
            let mut b = build(120802);
            b.eidolons = rank;
            let r = simulate(&setup(s, b), 42).unwrap();
            close(state(&r, FU_XUAN).energy, count * energy * 1.14);
        }
    }
}
