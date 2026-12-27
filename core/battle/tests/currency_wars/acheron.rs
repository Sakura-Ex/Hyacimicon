//! 021 黄泉。攻击 10，无防御、无暴击、无幸运一击，关闭未参与检验的行迹。
use super::enemy_loss as loss;
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{content::*, elements::Element, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn build(id: u32) -> CharacterBuild {
    super::build_at(UnitId(0), id, None)
}
fn raw(n: usize) -> Scenario {
    raw_with_party(
        vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
        n,
    )
}
fn raw_with_party(party: Vec<(Unit, BattleRow)>, n: usize) -> Scenario {
    let mut s = quantum_scene(party, n);
    s.ally_skill_points.initial = 3;
    super::add_elements(&mut s, &[Element::Thunder]);
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == 1308 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn dream(r: &BattleResult) -> f64 {
    state(r, UnitId(0)).ultimate_resource.unwrap()
}
fn curse(s: &mut Scenario, name: &str, target: Target) -> Effect {
    timed_status(s, name, StatusKind::Debuff, 30, &[], None, target).unwrap()
}
#[test]
fn auto_reserves_for_teammates_and_counts_debuffs_before_health() {
    for id in [1308, 130802] {
        let mut s = raw(2);
        s.ally_skill_points.initial = 1;
        s.waves[0][0].initial_hp *= 0.2;
        let curse = curse(&mut s, "test_curse", Target::SelfUnit);
        s.waves[0][1].stats.speed = 120.;
        s.waves[0][1].actions = vec![action("curse", vec![curse])];
        let mut s = install(s, build(id));
        s.max_actions = 2;
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AlwaysNeedsPoint);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 2);
        assert!(loss(&r, 1) > 0.);
    }
}

#[test]
fn basic_preserves_dream_and_skill_builds_one_with_blast() {
    let s = install(raw(3), build(1308));
    let r = play(&s, &[(0, Basic, Some(UnitId(4)))]);
    close(loss(&r, 2), 10.);
    close(loss(&r, 1), 0.);
    close(dream(&r), 0.);
    assert_eq!(r.ally_skill_points, 4);
    let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
    for (i, d) in [6., 16., 6.].into_iter().enumerate() {
        close(loss(&r, i), d);
    }
    close(dream(&r), 1.);
    assert_eq!(r.ally_skill_points, 2);
}
#[test]
fn ordinary_energy_is_not_a_source_of_dream() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 150.;
    s.allies[1].actions = vec![action(
        "battery",
        vec![Effect::Energy {
            amount: 100.,
            target: Target::AllAllies,
        }],
    )];
    let r = simulate(&install(s, build(1308)), 42).unwrap();
    close(dream(&r), 0.);
}
#[test]
fn one_skill_with_two_teamwide_debuffs_gives_one_point_even_on_reapplication() {
    let mut s = raw(4);
    s.allies[1].stats.speed = 450.;
    let a = curse(&mut s, "first", Target::AllEnemies);
    let b = curse(&mut s, "second", Target::AllEnemies);
    s.allies[1].actions = vec![action("hex", vec![a, b])];
    let mut s = install(s, build(1308));
    for turns in 1..=4 {
        s.max_actions = turns;
        let r = simulate(&s, 42).unwrap();
        close(dream(&r), f64::from(turns));
    }
}
#[test]
fn immune_targets_cannot_charge_acheron() {
    use battle_core::modifiers::Property;
    let mut s = raw(1);
    let guard = timed_status(
        &mut s,
        "ward",
        StatusKind::Buff,
        2,
        &[Property::Immunity(StatusKind::Debuff)],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action("ward", vec![guard])];
    s.allies[1].stats.speed = 200.;
    let hex = curse(&mut s, "hex", Target::AllEnemies);
    s.allies[1].actions = vec![action("inflict", vec![hex])];
    s.max_actions = 2;
    let r = simulate(&install(s, build(1308)), 42).unwrap();
    close(dream(&r), 0.);
}
#[test]
fn only_e2_and_opening_trace_contribute_on_first_basic() {
    for rank in [0, 1, 2, 6] {
        for trace in [true, false] {
            let mut b = build(1308);
            b.eidolons = rank;
            b.traces.b1 = trace;
            let r = play(&install(raw(1), b), &[(0, Basic, Some(UnitId(2)))]);
            close(
                dream(&r),
                if trace { 5. } else { 0. } + if rank >= 2 { 1. } else { 0. },
            );
        }
    }
}
#[test]
fn ex_rank_is_independent_of_regular_eidolons_and_requires_an_existing_knot() {
    for (rank, extra, marked) in [
        (0, true, true),
        (0, false, true),
        (6, false, true),
        (0, true, false),
    ] {
        let mut b = build(1308);
        b.eidolons = rank;
        b.ex_rank = extra;
        b.traces.b1 = marked;
        let mut s = raw(1);
        s.allies[1].stats.speed = 400.;
        s.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies); 2])];
        s.max_actions = 3;
        let r = simulate(&install(s, b), 42).unwrap();
        let follow = extra && marked;
        if rank == 0 {
            close(loss(&r, 0), if follow { 82. } else { 6. });
        }
        close(
            dream(&r),
            if marked { 5. } else { 0. } + if follow { 1. } else { 0. },
        );
    }
}
#[test]
fn ex_rank_rearms_only_on_acheron_s_own_turn() {
    let mut b = build(1308);
    b.ex_rank = true;
    b.traces.b1 = true;
    let mut s = raw(1);
    s.allies[1].stats.speed = 250.;
    s.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    s.ally_skill_points.initial = 0;
    let mut s = install(s, b);
    for (actions, points, damage) in [(3, 6., 80.), (6, 7., 169.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        close(dream(&r), points);
        close(loss(&r, 0), damage);
    }
}
#[test]
fn trial_strength_is_per_star_and_backline_is_inactive() {
    for (stars, power) in [(1, 210.), (2, 420.), (3, 900.)] {
        let mut b = build(130802);
        b.stars = stars;
        let s = install(raw(1), b.clone());
        close(s.mechanics.currency_wars[0].front.base, power);
        close(s.mechanics.currency_wars[0].base_correction, 0.5);
        let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
        close(loss(&r, 0), 10. * 1.5 * power / 100.);
        let mut s = raw(1);
        s.mechanics.currency_wars[0].row = Back;
        let s = install(s, b);
        assert!(!s.is_participant(0));
        let r = simulate(&s, 42).unwrap();
        close(loss(&r, 0), 0.);
    }
}
#[test]
fn abyss_counts_only_other_nihility_members_and_e2_lowers_requirement() {
    for (rank, others, expected) in [(0, 0, 10.), (0, 1, 11.5), (0, 2, 16.), (2, 1, 16.)] {
        let mut b = build(1308);
        b.traces.b2 = true;
        b.eidolons = rank;
        let mut party = vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)];
        let mut builds = vec![b];
        if others > 0 {
            builds.push(CharacterBuild::new(UnitId(1), 1005));
        }
        if others > 1 {
            party.push((unit(UnitId(2), 1.), Front));
            builds.push(CharacterBuild::new(UnitId(2), 1507));
        }
        let mut s = raw_with_party(party, 1);
        s.mechanics.currency_wars.clear();
        s.install_lineup_with_fixed_allies(&builds, TeamBuild::default())
            .unwrap();
        let r = play(&s, &[(0, Basic, Some(s.waves[0][0].id))]);
        close(loss(&r, 0), expected);
    }
}

#[test]
fn a_single_ally_skill_can_charge_and_an_enemy_can_charge_itself() {
    let mut s = raw(1);
    s.waves[0][0].stats.speed = 200.;
    let self_debuff = curse(&mut s, "penalty", Target::SelfUnit);
    s.waves[0][0].actions = vec![action("penalty", vec![self_debuff])];
    let r = simulate(&install(s, build(1308)), 42).unwrap();
    close(dream(&r), 1.);
}
#[test]
fn a_positive_buff_never_counts_as_a_debuff() {
    let mut s = raw(1);
    s.allies[1].stats.speed = 200.;
    let buff = timed_status(
        &mut s,
        "buff",
        StatusKind::Buff,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.allies[1].actions = vec![action("buff", vec![buff])];
    close(dream(&simulate(&install(s, build(1308)), 42).unwrap()), 0.);
}
#[test]
fn abyss_counts_a_backline_nihility_but_not_an_inactive_kafka() {
    for (ally, ratio) in [(150702, 1.15), (100502, 1.)] {
        let mut b = build(130802);
        b.traces.b2 = true;
        let mut s = raw(1);
        s.mechanics.currency_wars[1].row = Back;
        s.allies[0].stats.speed = 300.;
        s.install_lineup(
            &[b, CharacterBuild::new(UnitId(1), ally)],
            TeamBuild::default(),
        )
        .unwrap();
        // 保留命途和站位，隔离千冶·刃的开场增益和攻击后附伤。
        s.mechanics
            .triggers
            .retain(|t| t.owner != EventId::Unit(UnitId(1)));
        for triggers in s.mechanics.priority_triggers.values_mut() {
            triggers.retain(|t| t.owner != EventId::Unit(UnitId(1)));
        }
        let r = play(&s, &[(0, Basic, Some(UnitId(2)))]);
        close(loss(&r, 0), 10. * 2.1 * 1.5 * ratio);
    }
}
#[test]
fn technique_attacks_each_wave_and_only_once_per_wave() {
    let mut b = build(1308);
    b.technique = true;
    let mut s = raw(1);
    // 同一波的首领转阶段不会再放秘技。限制行动值，排除首个普通回合的伤害。
    let mut phase = s.clone();
    phase.max_av = 1.;
    phase.waves[0][0].initial_hp = 10.;
    phase.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 12345.,
            ..Default::default()
        }],
    );
    let result = simulate(&install(phase, b.clone()), 42).unwrap();
    close(state(&result, UnitId(2)).hp, 12345.);
    let mut second = s.waves[0][0].clone();
    second.id = UnitId(3);
    s.mechanics
        .element_profiles
        .insert(UnitId(3), s.mechanics.element_profiles[&UnitId(2)].clone());
    s.waves.push(vec![second]);
    s.waves[0][0].initial_hp = 10.;
    s.ally_skill_points.initial = 0;
    let r = simulate(&install(s, b), 42).unwrap();
    assert!(!state(&r, UnitId(2)).alive);
    close(state(&r, UnitId(3)).hp, 99970.);
}
#[test]
fn second_eidolon_and_ex_rank_stack_without_changing_each_others_unlocks() {
    let mut b = build(1308);
    b.eidolons = 2;
    b.ex_rank = true;
    let mut s = raw(1);
    s.allies[1].stats.speed = 90.;
    s.allies[1].actions = vec![action("hit", vec![damage(1., Target::AllEnemies)])];
    s.max_actions = 3;
    let r = play(
        &install(s, b),
        &[(0, Basic, Some(UnitId(2))), (1, Basic, None)],
    );
    close(dream(&r), 2.);
}
#[test]
fn many_hits_from_one_skill_charge_once_even_if_the_first_enemy_dies() {
    let mut s = raw(3);
    s.allies[1].stats.speed = 200.;
    let first = curse(&mut s, "one", Target::AllEnemies);
    let second = curse(&mut s, "two", Target::AllEnemies);
    s.waves[0][0].initial_hp = 10.;
    s.allies[1].actions = vec![action(
        "combo",
        vec![first, damage(11., Target::AllEnemies), second],
    )];
    let r = simulate(&install(s, build(1308)), 42).unwrap();
    close(dream(&r), 1.);
}
#[test]
fn seeded_runs_cover_all_eidolons_ex_rank_and_stars() {
    for id in [1308, 130802] {
        for stars in 1..=if id == 1308 { 1 } else { 3 } {
            for rank in 0..=6 {
                for ex in [false, true] {
                    let mut b = CharacterBuild::new(UnitId(0), id);
                    b.eidolons = rank;
                    b.ex_rank = ex;
                    b.stars = stars;
                    let mut s = raw(3);
                    s.allies[1].stats.speed = 145.;
                    let hex = curse(&mut s, "debuff", Target::AllEnemies);
                    s.allies[1].actions =
                        vec![action("hit", vec![damage(1., Target::AllEnemies), hex])];
                    s.max_actions = 32;
                    let s = install(s, b);
                    let r = simulate(&s, 42).unwrap();
                    assert!(r.actions >= 5);
                    assert!((0. ..=12.).contains(&dream(&r)));
                    assert_eq!(format!("{r:?}"), format!("{:?}", simulate(&s, 42).unwrap()));
                }
            }
        }
    }
}

fn knots(r: &BattleResult, id: UnitId) -> f64 {
    state(r, id)
        .dynamic_values
        .get(&"acheron.knot".into())
        .copied()
        .unwrap_or(0.)
}
#[test]
fn multi_target_debuff_prefers_the_marked_enemy_over_the_first_enemy() {
    let mut s = raw(3);
    s.allies[1].stats.speed = 90.;
    s.max_actions = 2;
    let hex = curse(&mut s, "aoe", Target::AllEnemies);
    s.allies[1].actions = vec![action("debuff", vec![hex])];
    let r = play(
        &install(s, build(1308)),
        &[(0, Skill, Some(UnitId(4))), (1, Basic, None)],
    );
    close(dream(&r), 2.);
    close(knots(&r, UnitId(4)), 2.);
    close(knots(&r, UnitId(2)), 0.);
}
#[test]
fn killing_a_holder_preserves_the_knots_without_generating_dream() {
    let mut s = raw(2);
    s.allies[1].stats.speed = 90.;
    s.max_actions = 2;
    s.allies[1].actions = vec![action(
        "finish",
        vec![damage(200000., Target::AbilityTarget)],
    )];
    let r = play(
        &install(s, build(1308)),
        &[(0, Skill, Some(UnitId(3))), (1, Basic, Some(UnitId(3)))],
    );
    assert!(!state(&r, UnitId(3)).alive);
    close(dream(&r), 1.);
    close(knots(&r, UnitId(2)), 1.);
}
fn full(s: Scenario, mut b: CharacterBuild) -> Scenario {
    b.initial_energy = Some(9.);
    install(s, b)
}

fn mixed_resources(effects: Vec<Effect>) -> Scenario {
    let mut s = super::elation_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 90.), Front),
        ],
        1,
        true,
    );
    super::add_elements(&mut s, &[Element::Imaginary, Element::Thunder]);
    s.install_lineup(
        &[
            super::elation_build(UnitId(0), 1506),
            super::build_at(UnitId(1), 1308, None),
        ],
        super::elation_team(1.),
    )
    .unwrap();
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap()
        .effects = effects;
    s
}

#[test]
fn one_effect_changes_both_resources_with_independent_limits() {
    for (delta, expected_score, expected_dream) in
        [(1000., 300., 9.), (-1000., 0., 0.), (4., 64., 9.)]
    {
        let s = mixed_resources(vec![
            Effect::ActivateUltimate {
                target: Target::AllAllies,
            },
            Effect::UltimateResource {
                target: Target::AllAllies,
                amount: battle_core::expression::Expression::Constant { value: delta },
            },
        ]);
        let r = play(&s, &[(0, Skill, None)]);
        close(
            state(&r, UnitId(1)).ultimate_resource.unwrap(),
            expected_dream,
        );
        close(
            state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/score".into()],
            expected_score,
        );
    }
}

#[test]
fn one_activation_two_legal_ultimates_and_independent_branch_payments() {
    use battle_core::engine::BattleSession;
    let mut s = mixed_resources(vec![Effect::ActivateUltimate {
        target: Target::AllAllies,
    }]);
    s.max_actions = 2;
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut parent);
    let op = d
        .legal
        .iter()
        .find(|o| o.actor == 0 && s.allies[0].actions[o.action].kind == Skill)
        .unwrap()
        .clone();
    parent.submit(d.id, Some(op)).unwrap();
    let d = super::next_decision(&mut parent);
    for i in [0, 1] {
        assert!(d
            .legal
            .iter()
            .any(|o| o.actor == i && s.allies[i].actions[o.action].kind == Ultimate));
    }
    for (owner, amount) in [(UnitId(0), 60.), (UnitId(1), 9.)] {
        close(
            super::observed(&d, owner).ultimate_resource.unwrap(),
            amount,
        );
    }
    let wolf = super::play_steps(&s, parent.fork().unwrap(), &[(0, Ultimate, None)]);
    let ach = super::play_steps(
        &s,
        parent,
        &[
            (1, Ultimate, None),
            (1, Ultimate, Some(UnitId(2))),
            (1, Ultimate, Some(UnitId(2))),
            (1, Ultimate, Some(UnitId(2))),
        ],
    );
    close(state(&wolf, UnitId(1)).ultimate_resource.unwrap(), 9.);
    close(state(&ach, UnitId(1)).ultimate_resource.unwrap(), 0.);
    for result in [&wolf, &ach] {
        close(
            state(result, UnitId(0)).dynamic_values[&"silver_wolf_999/score".into()],
            60.,
        );
    }
}
#[test]
fn full_ultimate_on_one_enemy_spends_nine_and_gets_its_own_resistance_reduction() {
    let s = full(raw(1), build(1308));
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Ultimate, Some(UnitId(2))),
            (0, Ultimate, Some(UnitId(2))),
            (0, Ultimate, Some(UnitId(2))),
        ],
    );
    close(loss(&r, 0), 37.2 * 1.2);
    close(dream(&r), 0.);
    close(knots(&r, UnitId(2)), 0.);
    close(r.elapsed_av, 0.);
}
#[test]
fn overcap_is_limited_to_three_and_replenished_only_after_the_ultimate() {
    let mut b = build(1308);
    b.traces.b1 = true;
    let s = full(raw(1), b);
    let r = play(
        &s,
        &[
            (0, Ultimate, None),
            (0, Ultimate, Some(UnitId(2))),
            (0, Ultimate, Some(UnitId(2))),
            (0, Ultimate, Some(UnitId(2))),
        ],
    );
    close(dream(&r), 3.);
    close(knots(&r, UnitId(2)), 3.);
    close(
        state(&r, UnitId(0)).dynamic_values[&"acheron.overflow".into()],
        0.,
    );
}
#[test]
fn technique_leaves_one_charge_after_the_ultimate() {
    let mut b = build(1308);
    b.technique = true;
    let s = full(raw(1), b);
    let r = simulate(&s, 42).unwrap();
    close(dream(&r), 1.);
    close(knots(&r, UnitId(2)), 1.);
}
#[test]
fn ordinary_attacks_do_not_execute_enemies_even_with_the_third_star() {
    let mut b = build(130802);
    b.stars = 3;
    let mut s = install(raw(1), b);
    s.ally_skill_points.initial = 0;
    for seed in 1..=30 {
        let r = simulate(&s, seed).unwrap();
        close(loss(&r, 0), 135.);
    }
}

#[test]
fn samidare_rolls_on_ordinary_targets_and_respects_elite_eligibility() {
    for stars in 1..=3 {
        for elite in [false, true] {
            let mut b = build(130802);
            b.stars = stars;
            let mut s = raw(1);
            if elite {
                s.mechanics.elite_enemies.insert(UnitId(2));
            }
            let s = full(s, b);
            let mut kills = 0;
            for seed in 1..=120 {
                let r = simulate(&s, seed).unwrap();
                if !state(&r, UnitId(2)).alive {
                    kills += 1;
                }
            }
            if stars < 3 && elite {
                assert_eq!(kills, 0);
            } else {
                assert!(kills > 0 && kills < 120, "{stars}, {elite}, {kills}");
            }
        }
    }
}
#[test]
fn samidare_cannot_skip_the_next_boss_phase() {
    let mut b = build(130802);
    b.stars = 3;
    let mut s = raw(1);
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 12345.,
            ..Default::default()
        }],
    );
    let s = full(s, b);
    let mut changed = false;
    for seed in 1..=48 {
        let r = simulate(&s, seed).unwrap();
        let boss = state(&r, UnitId(2));
        assert!(boss.alive);
        if boss.hp <= 12345. {
            close(boss.hp, 12345.);
            changed = true;
        }
    }
    assert!(changed);
}

mod slashes {
    use super::*;
    use battle_core::{
        decision::{Decision, DecisionPoint, Operation},
        engine::{BattleSession, BattleStep},
    };

    fn next(session: &mut BattleSession<'_>) -> Decision {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing decision")
        };
        d.clone()
    }
    fn launch(session: &mut BattleSession<'_>, s: &Scenario) -> u64 {
        let d = next(session);
        assert_eq!(d.point, DecisionPoint::Insert);
        let op = d
            .legal
            .iter()
            .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
            .unwrap()
            .clone();
        assert!(session
            .submit_targeted(d.id, op.clone(), UnitId(2))
            .is_err());
        session.submit(d.id, Some(op)).unwrap();
        d.id
    }
    fn slash(session: &mut BattleSession<'_>, ordinal: usize) -> (Decision, Operation) {
        let d = next(session);
        assert_eq!(d.point, DecisionPoint::SegmentTarget);
        assert_eq!(d.observation.segment_index, Some(ordinal));
        assert_eq!(d.legal.len(), 1);
        let op = d.legal[0].clone();
        assert_eq!(op.actor, 0);
        close(d.observation.now, 0.);
        assert_eq!(d.observation.ally_skill_points, 3);
        assert_eq!(d.observation.units[0].ultimate_resource, Some(0.));
        (d, op)
    }
    fn finish(mut session: BattleSession<'_>) -> BattleResult {
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        let r = session.into_result().unwrap();
        assert_eq!(r.actions, 1);
        close(r.elapsed_av, 0.);
        r
    }
    #[test]
    fn fork_between_slashes_preserves_the_cast_and_allows_independent_targets() {
        let s = full(raw(3), build(1308));
        let mut root = BattleSession::new(&s, 42).unwrap();
        launch(&mut root, &s);
        let (first, op) = slash(&mut root, 1);
        root.submit_targeted(first.id, op, UnitId(2)).unwrap();
        let (second, op) = slash(&mut root, 2);
        let mut child = root.fork().unwrap();
        let (copied, child_op) = slash(&mut child, 2);
        assert_eq!(second.id, copied.id);
        assert_eq!(child_op, op);
        child
            .submit_targeted(second.id, child_op, UnitId(3))
            .unwrap();
        let (third_child, op_child) = slash(&mut child, 3);
        root.submit_targeted(second.id, op, UnitId(4)).unwrap();
        let (third_root, op_root) = slash(&mut root, 3);
        assert_eq!(third_root.id, third_child.id);
        let hp = |d: &Decision, id: UnitId| super::super::observed(d, id).hp;
        // 引爆集真赤会额外伤害全体。比较同一分支的两个目标，只保留本刀直伤。
        close(
            hp(&third_child, UnitId(4)) - hp(&third_child, UnitId(3)),
            2.4 * 1.2,
        );
        close(
            hp(&third_root, UnitId(3)) - hp(&third_root, UnitId(4)),
            2.4 * 1.2,
        );
        child
            .submit_targeted(third_child.id, op_child, UnitId(4))
            .unwrap();
        root.submit_targeted(third_root.id, op_root, UnitId(3))
            .unwrap();
        for result in [finish(root), finish(child)] {
            close(dream(&result), 0.);
            for i in 0..3 {
                close(loss(&result, i), (2.4 + 6. + 12.) * 1.2);
            }
        }
    }
    #[test]
    fn one_launch_three_observations_then_automatic_finisher() {
        let s = full(raw(3), build(1308));
        let mut battle = BattleSession::new(&s, 42).unwrap();
        let mut previous = launch(&mut battle, &s);
        let unknown = UnitId(5);
        let mut old_hp = 100000.;
        for (i, target) in [UnitId(2), UnitId(3), UnitId(4)].into_iter().enumerate() {
            let (d, op) = slash(&mut battle, i + 1);
            assert!(d.id > previous);
            let current = d
                .observation
                .units
                .iter()
                .find(|u| u.id == UnitId(2))
                .unwrap()
                .hp;
            if i == 0 {
                close(current, old_hp);
            } else if i == 1 {
                assert!(current < old_hp);
            }
            old_hp = current;
            assert_eq!(
                battle.legal_primary_targets(d.id, &op).unwrap(),
                [UnitId(2), UnitId(3), UnitId(4)]
            );
            assert!(battle.submit(d.id, None).is_err());
            assert!(battle.submit(previous, Some(op.clone())).is_err());
            assert!(battle.submit_targeted(d.id, op.clone(), UnitId(1)).is_err());
            assert!(battle.submit_targeted(d.id, op.clone(), unknown).is_err());
            assert!(battle
                .submit(
                    d.id,
                    Some(Operation {
                        actor: 1,
                        action: 0
                    })
                )
                .is_err());
            let retry = next(&mut battle);
            assert_eq!(retry.id, d.id);
            assert_eq!(format!("{retry:?}"), format!("{d:?}"));
            battle.submit_targeted(d.id, op, target).unwrap();
            previous = d.id;
        }
        let r = finish(battle);
        for i in 0..3 {
            close(loss(&r, i), (2.4 + 6. + 12.) * 1.2);
        }
        close(dream(&r), 0.);
    }
    #[test]
    fn second_slash_can_follow_the_six_transferred_knots_and_reject_a_dead_target() {
        let mut s = raw(3);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.elite_enemies.insert(UnitId(2));
        let s = full(s, build(1308));
        let mut battle = BattleSession::new(&s, 42).unwrap();
        launch(&mut battle, &s);
        let (d, op) = slash(&mut battle, 1);
        let target = d
            .observation
            .units
            .iter()
            .find(|u| u.dynamic_values.get(&"acheron.knot".into()) == Some(&9.))
            .unwrap();
        assert_eq!(target.id, UnitId(2));
        battle.submit_targeted(d.id, op, target.id).unwrap();
        let (d, op) = slash(&mut battle, 2);
        assert!(
            !d.observation
                .units
                .iter()
                .find(|u| u.id == UnitId(2))
                .unwrap()
                .alive
        );
        assert_eq!(
            battle.legal_primary_targets(d.id, &op).unwrap(),
            [UnitId(3), UnitId(4)]
        );
        assert!(battle.submit_targeted(d.id, op.clone(), UnitId(2)).is_err());
        let survivor = d
            .observation
            .units
            .iter()
            .find(|u| u.alive && u.dynamic_values.get(&"acheron.knot".into()) == Some(&6.))
            .unwrap();
        battle.submit_targeted(d.id, op, survivor.id).unwrap();
        let (d, op) = slash(&mut battle, 3);
        let struck = d
            .observation
            .units
            .iter()
            .find(|u| u.id == survivor.id)
            .unwrap();
        close(struck.dynamic_values[&"acheron.knot".into()], 3.);
        assert!(struck.hp < survivor.hp);
        battle.submit(d.id, Some(op)).unwrap();
        let r = finish(battle);
        close(knots(&r, survivor.id), 0.);
    }
    #[test]
    fn last_kill_does_not_wait_for_targets_or_spend_extra_actions() {
        let mut s = raw(1);
        s.waves[0][0].initial_hp = 1.;
        let s = full(s, build(1308));
        let mut battle = BattleSession::new(&s, 42).unwrap();
        launch(&mut battle, &s);
        let (d, op) = slash(&mut battle, 1);
        battle.submit_targeted(d.id, op, UnitId(2)).unwrap();
        let r = finish(battle);
        assert!(!state(&r, UnitId(2)).alive);
        close(dream(&r), 0.);
    }
    #[test]
    fn automatic_targeting_and_three_default_choices_agree() {
        let s = full(raw(3), build(1308));
        let mut battle = BattleSession::new(&s, 42).unwrap();
        launch(&mut battle, &s);
        for i in 1..=3 {
            let (d, op) = slash(&mut battle, i);
            battle.submit(d.id, Some(op)).unwrap();
        }
        let manual = finish(battle);
        assert_eq!(
            format!("{manual:?}"),
            format!("{:?}", simulate(&s, 42).unwrap())
        );
    }

    #[test]
    fn four_remaining_knots_join_two_existing_ones_instead_of_an_unmarked_enemy() {
        let mut s = raw(3);
        s.mechanics.elite_enemies.insert(UnitId(2));
        s.waves[0][0].initial_hp = 1.;
        let mut b = build(1308);
        b.initial_energy = Some(7.);
        s.max_actions = 3;
        let s = install(s, b);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let mut casts = 0;
        loop {
            let d = next(&mut session);
            if let Some(op) = d
                .legal
                .iter()
                .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
            {
                session.submit(d.id, Some(op.clone())).unwrap();
                break;
            }
            if d.point == DecisionPoint::Insert {
                session.submit(d.id, None).unwrap();
                continue;
            }
            let skill = d
                .legal
                .iter()
                .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Skill)
                .unwrap();
            session
                .submit_targeted(d.id, skill.clone(), UnitId(4))
                .unwrap();
            casts += 1;
        }
        assert_eq!(casts, 2);
        let read = |d: &Decision, id: UnitId| {
            d.observation
                .units
                .iter()
                .find(|u| u.id == id)
                .unwrap()
                .dynamic_values
                .get(&"acheron.knot".into())
                .copied()
                .unwrap_or(0.)
        };
        for (index, target) in [(1, UnitId(2)), (2, UnitId(4)), (3, UnitId(4))] {
            let d = next(&mut session);
            assert_eq!(d.point, DecisionPoint::SegmentTarget);
            let expected = match index {
                1 => [7., 0., 2.],
                2 => [0., 0., 6.],
                _ => [0., 0., 3.],
            };
            for (id, n) in [UnitId(2), UnitId(3), UnitId(4)].into_iter().zip(expected) {
                close(read(&d, id), n);
            }
            session
                .submit_targeted(d.id, d.legal[0].clone(), target)
                .unwrap();
        }
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        let r = session.into_result().unwrap();
        assert_eq!(r.actions, 3);
        close(dream(&r), 0.);
    }

    #[test]
    fn other_ultimates_stay_out_until_the_finisher_has_resolved() {
        let mut s = raw(1);
        let mut ult = action("peer_ult", vec![damage(100., Target::AllEnemies)]);
        ult.kind = Ultimate;
        ult.energy_cost = 100.;
        s.allies[1].actions.push(ult);
        s.allies[1].initial_energy = 100.;
        s.max_actions = 2;
        let s = full(s, build(1308));
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next(&mut session);
        let other = d.legal.iter().find(|op| op.actor == 1).unwrap().clone();
        launch(&mut session, &s);
        for i in 1..=3 {
            let (d, op) = slash(&mut session, i);
            assert!(session.submit(d.id, Some(other.clone())).is_err());
            session.submit_targeted(d.id, op, UnitId(2)).unwrap();
        }
        let d = next(&mut session);
        assert!(d.legal.contains(&other));
        close(
            d.observation
                .units
                .iter()
                .find(|u| u.id == UnitId(2))
                .unwrap()
                .hp,
            100000. - 37.2 * 1.2,
        );
        session.submit(d.id, Some(other)).unwrap();
        assert!(matches!(
            session.advance().unwrap(),
            BattleStep::Finished(_)
        ));
        close(loss(&session.into_result().unwrap(), 0), 37.2 * 1.2 + 100.);
    }
    #[cfg(feature = "diagnostics")]
    #[test]
    fn replay_keeps_each_choice_and_current_targets_but_only_one_action_and_payment() {
        use battle_core::diagnostics::{
            replay::{replay, ReplayScript},
            ScenarioFile,
        };
        use serde_json::json;
        let mut s = raw(2);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.elite_enemies.insert(UnitId(2));
        let file =
            ScenarioFile::from_slice(&serde_json::to_vec(&full(s, build(1308))).unwrap()).unwrap();
        let step = |point: &str, target: Option<UnitId>| {
            let mut choice = json!({"kind":"action","actor":UnitId(0),"action":"acheron.ultimate"});
            if let Some(id) = target {
                choice["target"] = json!(id);
            }
            json!({"point":point,"choice":choice})
        };
        let mut steps = vec![
            step("insert", None),
            step("segment_target", Some(UnitId(2))),
            step("segment_target", Some(UnitId(3))),
            step("segment_target", None),
        ];
        let run = |steps: &[serde_json::Value]| {
            let script: ReplayScript =
                serde_json::from_value(json!({"schema_version":1,"steps":steps})).unwrap();
            replay(&file, 42, &script).map(|r| serde_json::to_value(r).unwrap())
        };
        let report = run(&steps).unwrap();
        for i in 1..=3 {
            let entry = &report["steps"][i];
            assert_eq!(
                entry["legal"][0]["primary_targets"],
                if i == 1 {
                    json!([UnitId(2), UnitId(3)])
                } else {
                    json!([UnitId(3)])
                }
            );
            assert!(entry["event_end"].as_u64().unwrap() > entry["event_start"].as_u64().unwrap());
        }
        for kind in ["ultimate_resource_cost", "action", "action_end"] {
            assert_eq!(
                report["events"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .filter(|e| e["kind"] == kind)
                    .count(),
                1,
                "{kind}"
            );
        }
        assert!(run(&steps[..3]).is_err());
        steps[2] = step("segment_target", Some(UnitId(2)));
        assert!(run(&steps).is_err());
    }
}
#[test]
fn six_eidolons_convert_the_basic_to_ultimate_damage_without_unlocking_ex_rank() {
    let mut b = build(1308);
    b.eidolons = 6;
    let mut s = raw(1);
    s.allies[0].stats.crit_damage = 0.;
    let r = play(&install(s, b), &[(0, Basic, Some(UnitId(2)))]);
    close(loss(&r, 0), 11. * 1.2 * 1.08);
}
#[test]
fn fourth_rank_does_not_charge_on_wave_entry_for_any_number_of_enemies() {
    let mut b = build(1308);
    b.eidolons = 4;
    let r = play(&install(raw(5), b), &[(0, Basic, Some(UnitId(2)))]);
    close(dream(&r), 1.);
}
#[test]
fn full_ultimate_has_three_detonations_and_falls_back_to_the_most_knots() {
    let s = full(raw(3), build(1308));
    let r = simulate(&s, 42).unwrap();
    let mut losses = [loss(&r, 0), loss(&r, 1), loss(&r, 2)];
    losses.sort_by(f64::total_cmp);
    for (v, ratio) in losses.into_iter().zip([3., 3., 3.72]) {
        close(v, 10. * ratio * 1.2);
    }
}

#[test]
fn kafkas_teamwide_shock_and_acherons_ex_followup_are_distinct_sources() {
    for reverse in [false, true] {
        for extra in [false, true] {
            let mut b = build(1308);
            b.traces.b1 = true;
            b.ex_rank = extra;
            let mut peer = CharacterBuild::new(UnitId(1), 1005);
            peer.initial_energy = Some(120.);
            peer.traces = Traces {
                b1: false,
                b2: false,
                b3: false,
            };
            let mut builds = [b, peer];
            if reverse {
                builds.reverse();
            }
            let mut s = raw(3);
            s.mechanics.currency_wars.clear();
            s.max_actions = if extra { 2 } else { 1 };
            s.install_lineup(&builds, TeamBuild::default()).unwrap();
            let r = play(&s, &[(1, Ultimate, None)]);
            let total = if extra { 7. } else { 6. };
            close(dream(&r), total);
            close(
                [UnitId(2), UnitId(3), UnitId(4)]
                    .into_iter()
                    .map(|id| knots(&r, id))
                    .sum(),
                total,
            );
        }
    }
}

#[test]
fn ordinary_energy_from_huohuo_cannot_fill_either_slot() {
    let mut b = build(1308);
    b.traces.b1 = true;
    let mut peer = CharacterBuild::new(UnitId(1), 1217);
    peer.initial_energy = Some(140.);
    let mut s = raw(1);
    s.mechanics.currency_wars.clear();
    s.install_lineup(&[b, peer], TeamBuild::default()).unwrap();
    let r = play(&s, &[(1, Ultimate, None)]);
    close(dream(&r), 5.);
    close(state(&r, UnitId(0)).energy, 0.);
}

#[test]
fn free_ultimate_waives_payment_but_keeps_the_transformation_gate() {
    for (actor, initial) in [(0, 58.), (0, 59.), (1, 4.)] {
        let mut s = mixed_resources(vec![]);
        if actor == 0 {
            s.mechanics
                .dynamic_values
                .get_mut(&UnitId(0))
                .unwrap()
                .insert("silver_wolf_999/score".into(), initial);
        } else {
            s.mechanics.resources.get_mut(&UnitId(1)).unwrap().initial = initial;
        }
        let unit = &s.allies[actor];
        let ult = unit.actions.iter().find(|a| a.kind == Ultimate).unwrap();
        s.mechanics.triggers.push(Trigger {
            owner: unit.id.into(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Request {
                kind: RequestKind::FreeUltimate,
                action: Some(ult.id.clone()),
                target: Target::SelfUnit,
            }],
        });
        let r = simulate(&s, 42).unwrap();
        if actor == 1 {
            close(state(&r, UnitId(1)).ultimate_resource.unwrap(), 4.);
            close(r.elapsed_av, 0.);
            assert!(loss(&r, 0) > 0.);
        } else if initial == 59. {
            close(r.elapsed_av, 0.);
            close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 60.);
            close(
                state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
                3.,
            );
        } else {
            assert!(r.elapsed_av > 0.);
            close(
                state(&r, UnitId(0)).dynamic_values[&"silver_wolf_999/remain".into()],
                0.,
            );
        }
    }
}

#[test]
fn finisher_clears_phasing_knots_before_restoring_only_the_overflow() {
    for id in [1308, 130802] {
        for (b1, expected) in [(false, 0.), (true, 3.)] {
            let mut b = build(id);
            b.traces.b1 = b1;
            let mut s = full(raw(1), b);
            s.waves[0][0].initial_hp = 1.;
            s.mechanics.enemy_phases.insert(
                UnitId(2),
                vec![EnemyPhase {
                    max_hp: 12345.,
                    ..Default::default()
                }],
            );
            let r = simulate(&s, 42).unwrap();
            close(state(&r, UnitId(2)).hp, 12345.);
            close(dream(&r), expected);
            close(knots(&r, UnitId(2)), expected);
            close(
                state(&r, UnitId(0)).dynamic_values[&"acheron.pending_knots".into()],
                0.,
            );
            let marks = state(&r, UnitId(2))
                .modifiers
                .iter()
                .filter(|m| m.id == "acheron.knot")
                .map(|m| m.stacks)
                .sum::<u32>();
            assert_eq!(marks, expected as u32);
        }

        // 另一名敌人已接收返还，转阶段结束时不能再发一次。
        let mut b = build(id);
        b.traces.b1 = true;
        let mut s = full(raw(2), b);
        s.waves[0][0].initial_hp = 1.;
        s.mechanics.enemy_phases.insert(
            UnitId(2),
            vec![EnemyPhase {
                max_hp: 12345.,
                ..Default::default()
            }],
        );
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(2)).hp, 12345.);
        close(dream(&r), 3.);
        close(knots(&r, UnitId(2)), 0.);
        close(knots(&r, UnitId(3)), 3.);
        close(
            state(&r, UnitId(0)).dynamic_values[&"acheron.pending_knots".into()],
            0.,
        );
    }
}

#[test]
fn phasing_enemy_loses_debuff_priority_but_keeps_existing_knots() {
    let mut s = raw(2);
    s.allies[1].stats.speed = 90.;
    s.max_actions = 4;
    s.waves[0][0].initial_hp = 100.;
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 12345.,
            ..Default::default()
        }],
    );
    let hex = curse(&mut s, "hex", Target::AbilityTarget);
    s.allies[1].actions = vec![action(
        "hex_hit",
        vec![hex, damage(200., Target::AbilityTarget)],
    )];
    let r = play(
        &install(s, build(1308)),
        &[
            (0, Skill, Some(UnitId(2))),
            (1, Basic, Some(UnitId(2))),
            (0, Basic, Some(UnitId(3))),
            (1, Basic, Some(UnitId(3))),
        ],
    );
    close(state(&r, UnitId(2)).hp, 12345.);
    close(dream(&r), 3.);
    close(knots(&r, UnitId(2)), 1.);
    close(knots(&r, UnitId(3)), 2.);
    close(
        state(&r, UnitId(2)).dynamic_values[&"acheron.debuff_score".into()],
        0.,
    );
}

#[test]
fn forked_skill_binds_knots_to_the_chosen_instance_without_changing_the_parent() {
    let s = install(raw(2), build(1308));
    let mut parent = battle_core::engine::BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut parent);
    for (target, other) in [(UnitId(2), UnitId(3)), (UnitId(3), UnitId(2))] {
        let r = super::play_steps(&s, parent.fork().unwrap(), &[(0, Skill, Some(target))]);
        close(dream(&r), 1.);
        close(knots(&r, target), 1.);
        close(knots(&r, other), 0.);
    }
    let r = super::play_steps(&s, parent, &[(0, Basic, Some(UnitId(2)))]);
    close(dream(&r), 0.);
    close(knots(&r, UnitId(2)) + knots(&r, UnitId(3)), 0.);
}
