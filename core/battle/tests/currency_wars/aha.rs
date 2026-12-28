//! 星神★阿哈。时刻基础值取 100，行动速度 100，每次相隔 100 AV。
use super::quantum_scene;
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use BattleRow::*;

// 4.8 单人开局和每次时刻后补 1 笑点。
const ONE: f64 = 1. + 5. / 241.;
const TWO: f64 = 1. + 10. / 242.;
fn moment() -> AhaMoment {
    AhaMoment {
        speed: 100.,
        base_damage: 100.,
        ..Default::default()
    }
}
fn install(s: &mut Scenario, id: u32, stars: u8, m: AhaMoment) -> Result<(), String> {
    install_at(s, UnitId(0), id, stars, m)
}
fn install_at(
    s: &mut Scenario,
    owner: UnitId,
    id: u32,
    stars: u8,
    m: AhaMoment,
) -> Result<(), String> {
    let mut b = CharacterBuild::new(owner, id);
    b.stars = stars;
    b.eidolons = s
        .mechanics
        .currency_wars
        .get(owner.index())
        .map_or(0, |p| p.eidolons);
    // 时刻测试固定自然行动时间，避免开场拉条。
    b.traces.b3 = false;
    s.install_lineup_with_fixed_allies(
        &[b],
        TeamBuild {
            moment: Some(m),
            ..Default::default()
        },
    )
}

fn charged_scene(punchlines: f64) -> Scenario {
    let mut s = scene();
    s.max_actions = 2;
    install(&mut s, 151112, 1, moment()).unwrap();
    s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = 7.;
    s.mechanics.register_trigger_at(
        -90,
        Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![Effect::GainPunchlines { amount: punchlines }],
        ),
    );
    s
}

fn scene() -> Scenario {
    let mut s = quantum_scene(vec![(unit(UnitId(0), 1.), Front)], 2);
    s.max_av = 101.;
    s.max_actions = 100;
    s
}

#[test]
fn marked_teammate_is_excluded_from_moment_and_team_affixes() {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Back)],
        1,
    );
    let mut m = moment();
    m.performers.push(AhaPerformer {
        owner: UnitId(1),
        number: 99,
        action: "inactive".into(),
        promoted_action: None,
    });
    let mut equipped = Vec::new();
    s.install_lineup_with_equipment(
        &[
            CharacterBuild::new(UnitId(0), 151112),
            CharacterBuild::new(UnitId(1), 140202),
        ],
        TeamBuild {
            moment: Some(m),
            ..Default::default()
        },
        |_, i| {
            equipped.push(i);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(equipped, [0]);
    assert!(s
        .mechanics
        .aha_moment
        .as_ref()
        .unwrap()
        .performers
        .iter()
        .all(|p| p.owner != UnitId(1)));
    s.add_permanent_wound().unwrap();
    assert!(s.mechanics.dynamic_values.contains_key(&UnitId(0)));
    assert!(!s.mechanics.dynamic_values.contains_key(&UnitId(1)));
    simulate(&s, 42).unwrap();
}

#[test]
fn complete_aha_lineup_is_order_independent_and_rejects_partial_or_repeat_installs() {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Back)],
        1,
    );
    let mut lineup = [
        CharacterBuild::new(UnitId(0), 151112),
        CharacterBuild::new(UnitId(1), 140202),
    ];
    let team = |id: UnitId| {
        let mut m = moment();
        m.elation.insert(id, 0.1);
        m.performers.push(AhaPerformer {
            owner: id,
            number: 99,
            action: "inactive".into(),
            promoted_action: None,
        });
        TeamBuild {
            moment: Some(m),
            ..Default::default()
        }
    };
    let before = format!("{s:?}");
    for (partial, missing) in [(&lineup[..1], UnitId(1)), (&lineup[1..], UnitId(0))] {
        assert_eq!(
            s.install_lineup_with_equipment(partial, team(UnitId(1)), |_, _| panic!(
                "partial equipment"
            ))
            .unwrap_err(),
            format!("missing lineup build for {missing:?}")
        );
        assert_eq!(format!("{s:?}"), before);
    }
    let mut fixed = s.clone();
    fixed
        .install_lineup_with_fixed_allies(
            &lineup[..1],
            TeamBuild {
                moment: Some(moment()),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(
        fixed
            .install_lineup_with_fixed_allies(&lineup[1..], TeamBuild::default())
            .unwrap_err(),
        "lineup already installed"
    );
    assert_eq!(
        fixed.install_lineup(&lineup, team(UnitId(1))).unwrap_err(),
        "lineup already installed"
    );
    let mut reversed = s.clone();
    let error = s.install_lineup(&lineup, team(UnitId(3))).unwrap_err();
    assert_eq!(error, format!("unknown lineup reference {:?}", UnitId(3)));
    assert_eq!(format!("{s:?}"), before);
    s.install_lineup(&lineup, team(UnitId(1))).unwrap();
    let m = s.mechanics.aha_moment.as_ref().unwrap();
    assert!(!m.elation.contains_key(&UnitId(1)));
    assert!(m.performers.iter().all(|p| p.owner != UnitId(1)));
    // 组装会先拒绝未知引用，已组装场景也要校验时刻中的参演者。
    let mut invalid = s.clone();
    let unknown = UnitId(3);
    let invalid_moment = invalid.mechanics.aha_moment.as_mut().unwrap();
    invalid_moment.elation.insert(unknown, 0.1);
    invalid_moment.performers = team(unknown).moment.unwrap().performers;
    assert_eq!(
        simulate(&invalid, 42).unwrap_err(),
        format!("expected unique Aha participant {unknown:?}")
    );
    lineup.reverse();
    reversed.install_lineup(&lineup, team(UnitId(1))).unwrap();
    assert_eq!(format!("{s:?}"), format!("{reversed:?}"));
    let installed = format!("{s:?}");
    assert_eq!(
        s.install_lineup_with_equipment(&lineup, team(UnitId(1)), |_, _| panic!(
            "repeated equipment"
        ))
        .unwrap_err(),
        "lineup already installed"
    );
    assert_eq!(format!("{s:?}"), installed);
    simulate(&s, 42).unwrap();
}

#[test]
fn fixed_allies_reject_reinstallation_in_all_modes() {
    let mut s = scene();
    s.install_lineup_with_fixed_allies(&[], TeamBuild::default())
        .unwrap();
    let builds = [CharacterBuild::new(UnitId(0), 151122)];
    let before = format!("{s:?}");
    assert!(s.install_lineup(&builds, TeamBuild::default()).is_err());
    assert!(s
        .install_lineup_with_fixed_allies(&builds, TeamBuild::default())
        .is_err());
    assert!(s
        .install_lineup_with_equipment(&builds, TeamBuild::default(), |_, _| panic!(
            "locked lineup"
        ))
        .is_err());
    assert_eq!(format!("{s:?}"), before);
}

#[test]
fn assembled_aha_cannot_be_reclassified_as_a_fixed_ally() {
    let mut s = scene();
    s.install_lineup(
        &[CharacterBuild::new(UnitId(0), 151122)],
        TeamBuild {
            moment: Some(moment()),
            ..Default::default()
        },
    )
    .unwrap();
    let before = format!("{s:?}");
    assert!(s
        .install_lineup_with_fixed_allies(&[], TeamBuild::default())
        .is_err());
    assert_eq!(format!("{s:?}"), before);
}

#[test]
fn base_aha_resolves_without_currency_wars_and_ignores_borrowed_bonuses() {
    let mut s = scene();
    s.mechanics.currency_wars.clear();
    let mut m = moment();
    m.bonuses.damage_bonus = 2.;
    install(&mut s, 1511, 1, m).unwrap();
    let r = simulate(&s, 42).unwrap();
    for id in [UnitId(1), UnitId(2)] {
        close(state(&r, id).hp, 100_000. - 72. * ONE);
        close(state(&r, id).recoverable_hp_cap, 100_000. - 18. * ONE);
    }
    close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 1.);
}

#[test]
fn all_nine_forms_resolve_both_hits_and_reset_at_the_next_moment() {
    // GridFightFrontSkill 等级 10 与 1。七费三个星级的倍率各不相同。
    for (role, stars, strength, ratio, share, crit) in [
        (151112, 1, 175., 0.8, 0.3, 0.45),
        (151112, 2, 280., 0.8, 0.3, 0.45),
        (151112, 3, 385., 0.8, 0.3, 0.45),
        (151122, 1, 200., 1., 0.4, 0.6),
        (151122, 2, 320., 1., 0.4, 0.6),
        (151122, 3, 440., 1., 0.4, 0.6),
        (151132, 1, 250., 1.2, 0.5, 0.75),
        (151132, 2, 400., 1.5, 0.6, 0.9),
        (151132, 3, 4000., 10., 1., 1.5),
    ] {
        let mut s = scene();
        for foe in &mut s.waves[0] {
            foe.initial_hp = 500_000.;
            foe.stats.max_hp = 500_000.;
        }
        install(&mut s, role, stars, moment()).unwrap();
        close(s.mechanics.currency_wars[0].front.base, strength);
        let config = s.mechanics.finale.as_ref().unwrap();
        let designation = config.designation.as_ref().unwrap();
        close(designation.elation, share);
        close(designation.crit_damage, crit);
        for count in [1., 2.] {
            s.max_av = count * 100. + 1.;
            let r = simulate(&s, 42).unwrap();
            for foe in [UnitId(1), UnitId(2)] {
                close(
                    state(&r, foe).hp,
                    500_000. - count * ONE * strength * ratio * (1. + share),
                );
            }
        }
    }
}

#[test]
fn promotion_precedes_finale_and_damage_is_split_by_survivors_not_by_victim() {
    let mut actor = unit(UnitId(1), 1.);
    for (name, amount) in [("low", 1.), ("high", 60.)] {
        let mut act = action(name, vec![damage(amount, Target::EnemyLowestHp)]);
        act.kind = ActionKind::Elation;
        actor.actions.push(act);
    }
    let mut s = quantum_scene(vec![(unit(UnitId(0), 1.), Front), (actor, Back)], 2);
    s.max_av = 101.;
    s.max_actions = 100;
    let mut m = moment();
    m.performers.push(AhaPerformer {
        owner: UnitId(1),
        number: 99,
        action: "low".into(),
        promoted_action: Some("high".into()),
    });
    install(&mut s, 151122, 1, m).unwrap();
    let unpromoted = simulate(&s, 0).unwrap();
    close(
        state(&unpromoted, UnitId(2)).hp,
        100_000. - 1. - 280. * TWO - 0.2,
    );
    let promote = war_buff(&mut s, AHA_MANIFOLD, &[]);
    s.mechanics.triggers.push(Trigger {
        owner: EventId::Unit(UnitId(0)),
        subject: None,
        action: None,
        event: BattleEvent::BattleStart,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![promote],
    });
    for (hp, first, second) in [
        (
            99_000.,
            99_000. - 60. - 280. * TWO - 12.,
            100_000. - 280. * TWO - 12.,
        ),
        (250., 0., 100_000. - 360. * TWO - 24.),
    ] {
        s.waves[0][0].initial_hp = hp;
        let r = simulate(&s, 0).unwrap();
        close(state(&r, UnitId(2)).hp, first);
        close(state(&r, UnitId(3)).hp, second);
    }
}

#[test]
fn borrowed_panel_is_scoped_to_the_elation_skill() {
    let mut s = scene();
    s.allies[0].stats.speed = 80.;

    s.max_av = 126.;
    let mut m = moment();
    m.bonuses.front_strength = 0.5;
    m.bonuses.back_strength = 2.;
    m.bonuses.damage_bonus = 0.25;
    install(&mut s, 151122, 1, m).unwrap();
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Basic)
        .unwrap()
        .effects = vec![damage(100., Target::AllEnemies)];
    let r = simulate(&s, 42).unwrap();
    close(
        state(&r, UnitId(1)).hp,
        100_000. - 200. * 1.5 * 1.25 * 1.4 * ONE - 200.,
    );
}

#[test]
fn borrowed_strength_samples_the_current_panel_before_each_finale() {
    use battle_core::modifiers::CurrencyWarsProperty::FrontStrengthBonus;
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 80.), Back)],
        2,
    );
    let gain = war_buff(&mut s, "sample_strength", &[(FrontStrengthBonus, 0.5)]);
    s.allies[1].actions = vec![action("gain", vec![gain])];
    let mut m = moment();
    m.bonus_source = Some(UnitId(1));
    install(&mut s, 151122, 1, m).unwrap();
    s.max_actions = 10;
    s.max_av = 201.;
    let r = simulate(&s, 42).unwrap();
    // 100 AV 首次压轴，125 AV 队友增幅，200 AV 第二次压轴。
    close(
        state(&r, UnitId(2)).hp,
        100000. - 200. * (1. + 1.5) * 1.4 * ONE,
    );
}

#[test]
#[cfg(feature = "diagnostics")]
fn promoted_refund_uses_the_consumed_non_multiple_of_ten() {
    let s = charged_scene(47.);
    let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
    let totals: Vec<_> = r
        .events
        .iter()
        .filter(|e| e.kind == "punchline_refund")
        .map(|e| e.amount.unwrap())
        .collect();
    assert_eq!(totals.last(), Some(&4.), "{totals:?}");
}

#[test]
fn invalid_role_row_moment_and_performer_are_rejected_atomically() {
    let mut s = scene();
    let before = format!("{s:?}");
    let mut bad = moment();
    bad.performers.push(AhaPerformer {
        owner: UnitId(3),
        number: 1,
        action: "none".into(),
        promoted_action: None,
    });
    for (role, stars, m) in [
        (151112, 0, moment()),
        (151132, 4, moment()),
        (151142, 1, moment()),
        (151112, 1, AhaMoment::default()),
        (151112, 1, bad),
    ] {
        assert!(install(&mut s, role, stars, m).is_err());
        assert_eq!(format!("{s:?}"), before);
    }
    s.mechanics.ally_positions = vec![BattlePosition::Line { row: Back, slot: 0 }];
    let mut back = s.clone();
    install(&mut back, 151112, 1, moment()).unwrap();
    assert!(back.mechanics.roster_only.contains(&0));
    assert!(back.mechanics.finale.is_none());
    assert!(back.mechanics.hp_occupation.is_none());
    s.mechanics.ally_positions.clear();
    install(&mut s, 151112, 1, moment()).unwrap();
    assert!(install(&mut s, 151112, 1, moment()).is_err());
}

#[test]
fn jade_collects_once_for_the_whole_finale_including_its_true_damage() {
    let mut jade = unit(UnitId(1), 1.);
    jade.actions.clear();
    let mut s = quantum_scene(vec![(unit(UnitId(0), 1.), Front), (jade, Back)], 2);
    s.max_actions = 1;
    s.install_lineup(
        &[
            CharacterBuild::new(UnitId(0), 151122),
            CharacterBuild::new(UnitId(1), 131402),
        ],
        TeamBuild {
            moment: Some(moment()),
            ..Default::default()
        },
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 100.);
    close(state(&r, UnitId(0)).hp, 980.);
    close(
        state(&r, UnitId(1)).dynamic_values[&"jade.charge".into()],
        2.,
    );
    for target in [UnitId(2), UnitId(3)] {
        close(
            state(&r, target).hp,
            100_000. - 280. * ONE - 16. * 2. * 1.75,
        );
    }
}

#[test]
fn emanator_crit_and_elation_are_lost_immediately_on_removal() {
    let mut s = scene();
    s.max_av = 201.;
    s.allies[0].stats.speed = 80.;
    s.allies[0].stats.crit_rate = 1.;
    let mut m = moment();
    m.elation.insert(UnitId(0), 0.1);
    install(&mut s, 151122, 1, m).unwrap();
    let marker = war_buff(&mut s, "emanator", &[]);
    s.mechanics.aha_moment.as_mut().unwrap().emanator_status = Some("emanator".into());
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![marker],
    ));
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Basic)
        .unwrap()
        .effects = vec![Effect::RemoveModifier {
        id: "emanator".into(),
        target: Target::SelfUnit,
        from_any_source: true,
    }];
    let r = simulate(&s, 42).unwrap();
    // 第一次 1.5 倍欢愉、2.6 倍暴击；第二次仅保留基础欢愉和暴击。
    close(
        state(&r, UnitId(1)).hp,
        100_000. - 200. * (1.5 * 2.6 + 1.1 * 2.) * 1.4 * ONE,
    );
}

#[test]
fn true_damage_is_not_scaled_again_by_front_damage_or_resistance() {
    let mut s = scene();
    s.mechanics.ally_damage_percent = vec![DamagePercent {
        dealt: 150,
        taken: 100,
    }];
    s.mechanics
        .element_profiles
        .get_mut(&UnitId(2))
        .unwrap()
        .resistance
        .insert(battle_core::elements::Element::Quantum, 0.2);
    install(&mut s, 151122, 1, moment()).unwrap();
    let r = simulate(&s, 9).unwrap();
    let split = (300. + 240.) * 0.4 / 2.;
    close(state(&r, UnitId(1)).hp, 100_000. - (300. + split) * ONE);
    close(state(&r, UnitId(2)).hp, 100_000. - (240. + split) * ONE);
}

#[test]
fn debt_is_based_on_team_hp_loss_with_a_separate_limit_at_phase_change() {
    let mut s = quantum_scene(
        vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Front)],
        1,
    );
    s.allies[1].actions = vec![action("hit", vec![damage(600., Target::AllEnemies)])];
    let enemy = &mut s.waves[0][0];
    enemy.stats.max_hp = 1000.;
    enemy.initial_hp = 1000.;
    install(
        &mut s,
        151122,
        1,
        AhaMoment {
            speed: 0.1,
            ..moment()
        },
    )
    .unwrap();
    s.mechanics.enemy_phases.insert(
        UnitId(2),
        vec![EnemyPhase {
            max_hp: 1000.,
            toughness: None,
            actions: None,
            clear_modifiers: true,
        }],
    );
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(2)).hp, 400.);
    close(state(&r, UnitId(2)).recoverable_hp_cap, 850.);
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert_eq!(state(&r, UnitId(2)).phase, 2);
    close(state(&r, UnitId(2)).recoverable_hp_cap, 900.);
    close(state(&r, UnitId(2)).hp, 900.);
    s.mechanics.enemy_phases.clear();
    s.waves.push(vec![unit(UnitId(3), 1.)]);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(3)).recoverable_hp_cap, 1000.);
}

fn full_scene() -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit(UnitId(0), 100.), Front),
            (unit(UnitId(1), 1.), Front),
            (unit(UnitId(2), 1.), Front),
        ],
        1,
    );
    s.ally_skill_points.initial = 1;
    let mut team = TeamBuild {
        moment: Some(AhaMoment {
            speed: 1.,
            ..moment()
        }),
        ..Default::default()
    };
    team.scores.insert(
        UnitId(2),
        AllyScore {
            carry_weight: 2.,
            ..Default::default()
        },
    );
    s.install_lineup_with_fixed_allies(&[CharacterBuild::new(UnitId(0), 151122)], team)
        .unwrap();
    s
}

fn emanator(r: &BattleResult, id: usize) -> bool {
    state(r, UnitId(id))
        .modifiers
        .iter()
        .any(|m| m.id == AHA_EMANATOR)
}

#[test]
fn weighted_designation_uses_the_target_stream_and_respects_manual_choice() {
    let mut s = full_scene();
    let rule = s
        .mechanics
        .finale
        .as_mut()
        .unwrap()
        .designation
        .as_mut()
        .unwrap();
    rule.weights.insert(UnitId(1), 1.);
    rule.weights.insert(UnitId(2), 3.);
    // 同一场景的两个正权重候选都能被选中。最大权重独占或等概率都不符合 1:3。
    let mut first = 0;
    for seed in 0..256 {
        let r = simulate(&s, seed).unwrap();
        assert_ne!(emanator(&r, 1), emanator(&r, 2));
        first += usize::from(emanator(&r, 1));
    }
    assert!((40..90).contains(&first), "first selected {first} times");
    let r = super::play(&s, &[(0, ActionKind::Skill, Some(UnitId(1)))]);
    assert!(emanator(&r, 1));
    assert!(!emanator(&r, 2));
}

#[cfg(feature = "diagnostics")]
#[test]
fn designation_replay_consumes_only_the_required_target_draw() {
    use super::replay_skill_target as run;
    let mut s = full_scene();
    run(&s, None, None).unwrap();
    s.mechanics
        .finale
        .as_mut()
        .unwrap()
        .designation
        .as_mut()
        .unwrap()
        .weights
        .insert(UnitId(1), 1.);
    run(&s, None, Some(1)).unwrap();
    run(&s, None, Some(2)).unwrap();
    assert!(run(&s, None, Some(0)).is_err());
    assert!(run(&s, None, None).is_err());
    run(&s, Some(1), None).unwrap();
}

#[test]
fn designation_refresh_rechecks_the_live_holder_and_skill_points() {
    // 首次指定即使仅剩一点也应通过。第二次选招仅剩一点则普攻，两点则重选。
    for (points, remaining) in [(1, 2), (2, 1), (3, 2)] {
        let mut s = full_scene();
        s.ally_skill_points.initial = points;
        // 第一个动作指定，第二个动作是追击并回一点，第三个动作才是下次选招。
        s.max_actions = 3;
        let r = simulate(&s, 42).unwrap();
        assert!(emanator(&r, 2));
        assert_eq!(r.ally_skill_points, remaining);
    }
}

#[test]
fn first_designation_precedes_reserve_but_refresh_obeys_it() {
    for (points, exempt, remaining) in [(2, false, 3), (6, false, 7), (7, false, 6), (2, true, 1)] {
        let mut s = full_scene();
        s.ally_skill_points.maximum = 7;
        s.ally_skill_points.initial = points;
        s.max_actions = 3;
        s.mechanics
            .auto_profiles
            .entry(UnitId(1))
            .or_default()
            .tags
            .insert(AutoTag::AdvancedReserve);
        if exempt {
            s.mechanics
                .auto_profiles
                .get_mut(&UnitId(0))
                .unwrap()
                .tags
                .insert(AutoTag::ExemptAdvancedReserve);
        }
        let r = simulate(&s, 42).unwrap();
        assert!(emanator(&r, 2));
        assert_eq!(
            r.ally_skill_points, remaining,
            "initial {points}, exempt {exempt}"
        );
    }
}

#[test]
fn s2_reserve_tag_depends_on_the_actual_teammate_form() {
    for (id, advanced) in [(1213, false), (121302, true)] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 300.), Front), (unit(UnitId(1), 1.), Front)],
            1,
        );
        s.ally_skill_points.initial = 2;
        s.max_actions = 3;
        s.install_lineup(
            &[
                CharacterBuild::new(UnitId(0), 151122),
                CharacterBuild::new(UnitId(1), id),
            ],
            TeamBuild {
                moment: Some(AhaMoment {
                    speed: 1.,
                    ..moment()
                }),
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            s.mechanics
                .auto_profiles
                .get(&UnitId(1))
                .is_some_and(|p| p.tags.contains(&AutoTag::AdvancedReserve)),
            advanced
        );
        let r = simulate(&s, 42).unwrap();
        assert!(emanator(&r, 1));
        assert_eq!(r.ally_skill_points, if advanced { 3 } else { 1 });
    }
}

#[test]
fn spotlight_normal_priority_can_outrank_the_initial_designation() {
    let mut s = full_scene();
    s.mechanics
        .auto_profiles
        .get_mut(&UnitId(0))
        .unwrap()
        .tags
        .insert(AutoTag::PreferBasic);
    let r = simulate(&s, 42).unwrap();
    assert!(!emanator(&r, 2));
    assert_eq!(r.ally_skill_points, 2);
    let manual = super::play(&s, &[(0, ActionKind::Skill, Some(UnitId(2)))]);
    assert!(emanator(&manual, 2));
}

#[test]
fn opening_buff_owner_delays_newly_ready_ultimate_only_for_auto() {
    let mut s = full_scene();
    let ally = UnitId(1);
    s.allies[1].stats.speed = 320.;
    let mut fill = Trigger::new(
        UnitId(0),
        BattleEvent::TurnStart,
        vec![Effect::UltimateResource {
            amount: battle_core::expression::Expression::Constant { value: 8. },
            target: Target::SelfUnit,
        }],
    );
    fill.subject = Some(EventId::Unit(ally));
    fill.uses = 1;
    s.mechanics.register_trigger(fill);
    // 自然行动结束与回合结束之间有插入窗口。结束时扣一点愿力，区分窗口内和窗口后。
    let mut expire = Trigger::new(
        UnitId(0),
        BattleEvent::TurnEnd,
        vec![Effect::UltimateResource {
            amount: battle_core::expression::Expression::Constant { value: -1. },
            target: Target::SelfUnit,
        }],
    );
    expire.subject = Some(EventId::Unit(ally));
    expire.uses = 1;
    s.mechanics.register_trigger(expire);
    s.max_actions = 2;
    let immediate = simulate(&s, 42).unwrap();
    close(state(&immediate, UnitId(0)).ultimate_resource.unwrap(), 0.);
    s.mechanics
        .auto_profiles
        .entry(ally)
        .or_default()
        .tags
        .insert(AutoTag::DamageBuffSkill);
    let wait = simulate(&s, 42).unwrap();
    close(state(&wait, UnitId(0)).ultimate_resource.unwrap(), 7.);
    let manual = super::play(
        &s,
        &[
            (1, ActionKind::Basic, None),
            (0, ActionKind::Ultimate, None),
        ],
    );
    close(state(&manual, UnitId(0)).ultimate_resource.unwrap(), 0.);
}

#[test]
fn default_attack_flags_affect_auto_targeting_without_changing_manual_legality() {
    for (flag, hp, first) in [
        (AutoTargetPriority::Higher, 90_000., true),
        (AutoTargetPriority::Lower, 10_000., false),
    ] {
        let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 2);
        s.waves[0][0].initial_hp = hp;
        s.mechanics
            .natural_weaknesses
            .insert(UnitId(2), vec![battle_core::elements::Element::Quantum]);
        let mut mark = damage_mark(&mut s, "enemy.preference", 0.);
        if let Effect::AddModifier { target, .. } = &mut mark {
            *target = Target::EnemyLowestHp;
        }
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::BattleStart,
            vec![mark],
        ));
        s.mechanics
            .auto_target_priorities
            .insert("enemy.preference".into(), flag);
        install(
            &mut s,
            151112,
            1,
            AhaMoment {
                speed: 1.,
                ..moment()
            },
        )
        .unwrap();
        let auto = simulate(&s, 42).unwrap();
        assert_eq!(state(&auto, UnitId(1)).hp < hp, first);
        let manual = super::play(
            &s,
            &[(
                0,
                ActionKind::Basic,
                Some(UnitId(if first { 2 } else { 1 })),
            )],
        );
        assert_eq!(state(&manual, UnitId(1)).hp < hp, !first);
    }
}

#[test]
fn full_kit_assigns_emanator_and_spends_only_one_skill_point() {
    let mut s = full_scene();
    s.max_actions = 2;
    let r = simulate(&s, 42).unwrap();
    assert!(state(&r, UnitId(2))
        .modifiers
        .iter()
        .any(|m| m.id == AHA_EMANATOR));
    assert!(!state(&r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == AHA_EMANATOR));
    close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 1.);
    assert_eq!(r.ally_skill_points, 1);
    assert!(state(&r, UnitId(3)).hp < 100_000.);
    close(
        state(&r, UnitId(3)).recoverable_hp_cap,
        100_000. - (100_000. - state(&r, UnitId(3)).hp) * 0.25,
    );
}

#[test]
fn full_kit_requires_a_teammate_for_skill_and_falls_back_to_basic() {
    let mut s = scene();
    s.allies[0].stats.speed = 200.;
    s.ally_skill_points.initial = 1;
    s.max_actions = 1;
    s.install_lineup(
        &[CharacterBuild::new(UnitId(0), 151122)],
        TeamBuild {
            moment: Some(moment()),
            ..Default::default()
        },
    )
    .unwrap();
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.ally_skill_points, 2);
    close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 1.);
}

#[test]
fn manual_emanator_target_excludes_self_and_rejects_invalid_choices() {
    use battle_core::engine::{BattleSession, BattleStep};
    let s = full_scene();
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let d = loop {
        let BattleStep::Decision(d) = battle.advance().unwrap() else {
            panic!("missing turn")
        };
        if d.point != battle_core::decision::DecisionPoint::Insert {
            break d.clone();
        }
        let id = d.id;
        battle.submit(id, None).unwrap();
    };
    let id = d.id;
    let op = d
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].id == AHA_SKILL)
        .unwrap()
        .clone();
    assert!(battle.submit_targeted(id, op.clone(), UnitId(0)).is_err());
    battle.submit_targeted(id, op, UnitId(1)).unwrap();
    let BattleStep::Finished(r) = battle.advance().unwrap() else {
        panic!("unfinished skill")
    };
    assert!(state(r, UnitId(1))
        .modifiers
        .iter()
        .any(|m| m.id == AHA_EMANATOR));
}

#[test]
fn moment_without_aeon_defers_insert_and_follow_up_until_the_last_performer() {
    use battle_core::engine::{BattleSession, BattleStep};
    let mut first = unit(UnitId(0), 1.);
    let mut second = unit(UnitId(1), 1.);
    let mut applause = action("applause", vec![damage(100., Target::AllEnemies)]);
    applause.kind = ActionKind::FollowUp;
    let mut ult = action("ultimate", vec![damage(1000., Target::AllEnemies)]);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = 100.;
    let mut opener = action(
        "opener",
        vec![
            Effect::Energy {
                amount: 100.,
                target: Target::SelfUnit,
            },
            Effect::GainPunchlines { amount: 10. },
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some("applause".into()),
                target: Target::SelfUnit,
            },
            damage(5., Target::AllEnemies),
        ],
    );
    opener.kind = ActionKind::Elation;
    let mut finisher = action(
        "finisher",
        vec![Effect::ElationDamage {
            element: battle_core::elements::Element::Quantum,
            ratio: 0.5,
            target: Target::AllEnemies,
        }],
    );
    finisher.kind = ActionKind::Elation;
    first.actions.extend([opener, applause, ult]);
    second.actions.push(finisher);
    let mut s = scenario(vec![first, second], vec![vec![unit(UnitId(2), 1.)]]);
    let profile = scene().mechanics.element_profiles[&UnitId(0)].clone();
    s.mechanics.element_profiles = [UnitId(0), UnitId(1), UnitId(2)]
        .map(|id| (id, profile.clone()))
        .into();
    let mut m = moment();
    for (owner, action, number) in [(UnitId(1), "finisher", 2), (UnitId(0), "opener", 1)] {
        m.performers.push(AhaPerformer {
            owner,
            number,
            action: action.into(),
            promoted_action: None,
        });
    }
    let team = TeamBuild {
        moment: Some(m),
        ..Default::default()
    };
    let mut invalid = team.clone();
    invalid.moment.as_mut().unwrap().performers[0].action = "missing".into();
    super::rejected_install(&mut s, |s| s.install_lineup_with_fixed_allies(&[], invalid));
    s.install_lineup_with_fixed_allies(&[], team.clone())
        .unwrap();
    super::rejected_install(&mut s, |s| s.install_lineup_with_fixed_allies(&[], team));
    s.max_actions = 1;
    let mut session = BattleSession::new(&s, 9).unwrap();
    let r = loop {
        match session.advance().unwrap() {
            BattleStep::Finished(r) => break r,
            BattleStep::Decision(d) => {
                assert!(d.legal.is_empty());
                let id = d.id;
                session.submit(id, None).unwrap();
            }
        }
    };
    close(r.elapsed_av, 100.);
    // 首轮 2+10 点，下一轮再次补 2 点。
    let first = 5. + 50. * (1. + 60. / 252.);
    close(state(r, UnitId(2)).hp, 1000. - first);
    close(state(r, UnitId(0)).energy, 100.);
    s.max_actions = 3;
    let mut session = BattleSession::new(&s, 9).unwrap();
    let mut can_insert = false;
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if !d.legal.is_empty() {
            can_insert = true;
            let foe = d
                .observation
                .units
                .iter()
                .find(|u| u.id == UnitId(2))
                .unwrap();
            assert!(
                foe.hp <= 1000. - first + 1e-9,
                "second performer must cast before an insert"
            );
        }
        let id = d.id;
        session.submit(id, None).unwrap();
    }
    assert!(can_insert);
    close(
        state(&session.into_result().unwrap(), UnitId(2)).hp,
        1000. - 2. * first - 100.,
    );
}

#[test]
fn moment_resumes_after_a_phase_and_wave_without_replaying_earlier_skills() {
    let mut cast = Vec::new();
    let mut m = moment();
    for (number, owner, hit) in [
        (1, UnitId(0), 10.),
        (2, UnitId(1), 20.),
        (3, UnitId(2), 30.),
    ] {
        let mut u = unit(owner, 1.);
        let mut skill = action(
            "perform",
            vec![
                Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                },
                damage(hit, Target::AllEnemies),
            ],
        );
        skill.kind = ActionKind::Elation;
        u.actions.push(skill);
        cast.push((u, Front));
        m.performers.push(AhaPerformer {
            owner,
            number,
            action: "perform".into(),
            promoted_action: None,
        });
    }
    cast.push((unit(UnitId(3), 1.), Front));
    let mut s = quantum_scene(cast, 2);
    let next = s.waves[0].pop().unwrap();
    s.waves.push(vec![next]);
    s.waves[0][0].initial_hp = 10.;
    s.mechanics.enemy_phases.insert(
        UnitId(4),
        vec![EnemyPhase {
            max_hp: 20.,
            toughness: None,
            actions: None,
            clear_modifiers: false,
        }],
    );
    install_at(&mut s, UnitId(3), 151122, 1, m).unwrap();
    s.max_actions = 1;
    for extra in [false, true] {
        let mut s = s.clone();
        if extra {
            s.mechanics.register_trigger(Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::ExtraMoment { punchlines: 12. }],
            ));
        }
        #[cfg(feature = "diagnostics")]
        let r = battle_core::diagnostics::simulate(&s, 42, true).unwrap();
        #[cfg(not(feature = "diagnostics"))]
        let r = simulate(&s, 42).unwrap();
        #[cfg(feature = "diagnostics")]
        {
            let events = r
                .events
                .iter()
                .filter(|e| e.kind.starts_with("aha_moment_"))
                .map(|e| e.kind.as_str())
                .collect::<Vec<_>>();
            assert_eq!(
                events,
                [
                    "aha_moment_start",
                    "aha_moment_pause",
                    "aha_moment_resume",
                    "aha_moment_pause",
                    "aha_moment_resume",
                    "aha_moment_end"
                ]
            );
        }
        assert_eq!(r.actions, 1);
        close(r.elapsed_av, if extra { 0. } else { 100. });
        for owner in [UnitId(0), UnitId(1), UnitId(2)] {
            close(state(&r, owner).energy, 10.);
        }
        // 压轴沿用整个时刻的三次伤害，转阶段和换波都不清空累计量。
        let points = if extra { 12. } else { 4. };
        close(
            state(&r, UnitId(5)).hp,
            100_000. - 30. - 280. * (1. + 5. * points / (240. + points)) - (10. + 20. + 30.) * 0.4,
        );
    }
}

#[test]
fn eight_wish_ultimate_advances_the_moment_and_unlocks_promotion() {
    let s = charged_scene(40.);
    let r = simulate(&s, 42).unwrap();
    close(r.elapsed_av, 80.);
    let hero = state(&r, UnitId(0));
    close(hero.ultimate_resource.unwrap(), 1.);
    assert!(hero.modifiers.iter().any(|m| m.id == AHA_MANIFOLD));
    assert!(hero.modifiers.iter().any(|m| m.id == AHA_CRIT));
}

#[test]
fn enemy_phases_inherit_occupation_by_ratio_without_an_old_unit_id() {
    for (rank, cap) in [(0, 1800.), (6, 1600.)] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 100.), Front)],
            1,
        );
        s.mechanics.currency_wars[0].eidolons = rank;
        s.allies[1].actions = vec![action("hit", vec![damage(3000., Target::AllEnemies)])];
        s.waves[0][0].stats.max_hp = 1000.;
        s.waves[0][0].initial_hp = 1000.;
        install(
            &mut s,
            151122,
            1,
            AhaMoment {
                speed: 0.1,
                ..moment()
            },
        )
        .unwrap();
        s.mechanics.enemy_phases.insert(
            UnitId(2),
            vec![EnemyPhase {
                max_hp: 2000.,
                toughness: None,
                actions: None,
                clear_modifiers: true,
            }],
        );
        let r = simulate(&s, 42).unwrap();
        let boss = state(&r, UnitId(2));
        assert_eq!(boss.phase, 2);
        close(boss.max_hp, 2000.);
        close(boss.recoverable_hp_cap, cap);
        close(boss.hp, cap);
        assert_eq!(r.units.len(), 3);
    }
}

#[test]
fn v48_auto_basic_balances_quantum_weakness_and_hp() {
    for id in [151112, 151122, 151132] {
        let mut s = quantum_scene(vec![(unit(UnitId(0), 100.), Front)], 2);
        s.ally_skill_points.initial = 0;
        s.waves[0][0].initial_hp = 65_000.;
        s.mechanics
            .natural_weaknesses
            .insert(UnitId(2), vec![battle_core::elements::Element::Quantum]);
        install(
            &mut s,
            id,
            1,
            AhaMoment {
                speed: 1.,
                ..moment()
            },
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 65_000.);
        assert!(state(&r, UnitId(2)).hp < 100_000.);
        let manual = super::play(&s, &[(0, ActionKind::Basic, Some(UnitId(1)))]);
        assert!(state(&manual, UnitId(1)).hp < 65_000.);
        close(state(&manual, UnitId(2)).hp, 100_000.);

        s.waves[0][0].initial_hp = 40_000.;
        let low = simulate(&s, 42).unwrap();
        assert!(state(&low, UnitId(1)).hp < 40_000.);
        close(state(&low, UnitId(2)).hp, 100_000.);
    }
}

#[test]
fn v48_basic_and_designation_keep_different_target_sets() {
    use battle_core::engine::BattleSession;
    for id in [1511, 151112, 151122, 151132] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 100.), Front), (unit(UnitId(1), 1.), Front)],
            2,
        );
        if id == 1511 {
            s.mechanics.currency_wars.clear();
        }
        s.ally_skill_points.initial = 2;
        install(
            &mut s,
            id,
            1,
            AhaMoment {
                speed: 1.,
                ..moment()
            },
        )
        .unwrap();
        let mut battle = BattleSession::new(&s, 42).unwrap();
        let d = super::next_decision(&mut battle);
        for (action, expected) in [
            (AHA_BASIC, vec![UnitId(2), UnitId(3)]),
            (AHA_SKILL, vec![UnitId(1)]),
        ] {
            let op = d
                .legal
                .iter()
                .find(|op| s.allies[op.actor].actions[op.action].id == action)
                .unwrap();
            assert_eq!(battle.legal_primary_targets(d.id, op).unwrap(), expected);
        }
    }
}

#[test]
fn v48_finale_uses_actual_skill_level_and_rank_bonuses() {
    for (level, rank, ratio, share) in [
        (1, 0, 0.4, 0.30),
        (8, 0, 0.7, 0.30),
        (10, 0, 0.8, 0.30),
        (10, 1, 0.8, 0.30),
        (10, 3, 0.84, 0.30),
        (10, 4, 0.84, 0.375),
        (10, 5, 0.88, 0.375),
        (10, 6, 0.88, 0.375),
    ] {
        let mut s = scene();
        let mut b = CharacterBuild::new(UnitId(0), 151112);
        b.eidolons = rank;
        b.levels.elation = level;
        b.traces.b3 = false;
        s.install_lineup(
            &[b],
            TeamBuild {
                moment: Some(moment()),
                ..Default::default()
            },
        )
        .unwrap();
        let r = simulate(&s, 42).unwrap();
        close(
            state(&r, UnitId(0)).ultimate_resource.unwrap(),
            if rank == 0 { 1. } else { 6. },
        );
        let merry = if rank == 0 { 1. } else { 1.15 };
        for foe in [UnitId(1), UnitId(2)] {
            close(
                state(&r, foe).hp,
                // 六魂开战先占据生命上限的两成。
                (if rank == 6 { 80000. } else { 100000. })
                    - 175. * ratio * ONE * merry * (1. + share),
            );
        }
    }
}

#[test]
fn v48_e6_first_ultimate_advances_the_moment_immediately() {
    for (rank, expected) in [(5, 80.), (6, 0.)] {
        let mut s = scene();
        s.max_actions = 2;
        s.mechanics.currency_wars[0].eidolons = rank;
        install(&mut s, 151112, 1, moment()).unwrap();
        s.mechanics.resources.get_mut(&UnitId(0)).unwrap().initial = 3.;
        let r = simulate(&s, 42).unwrap();
        close(r.elapsed_av, expected);
    }
}

#[test]
fn v48_manifold_uses_series_elation_rank_and_base_aha_honors_eidolons() {
    use battle_core::{
        expression::Expression, mechanics::attributes::Attribute, modifiers::Property,
    };
    for (rank, crit, ignore) in [(1, 0.12, 0.3), (2, 0.2, 0.6)] {
        let mut s = scene();
        s.mechanics.currency_wars.clear();
        let mut b = CharacterBuild::new(UnitId(0), 1511);
        b.eidolons = rank;
        b.traces.b3 = false;
        s.install_lineup(
            &[b],
            TeamBuild {
                moment: Some(moment()),
                ..Default::default()
            },
        )
        .unwrap();
        let props = &s.mechanics.modifier_definitions[AHA_MANIFOLD].properties;
        for (stat, expected) in [
            (Attribute::CritRate, crit),
            (Attribute::DefenseIgnore, ignore),
        ] {
            let p = props
                .iter()
                .find(|p| p.property == Property::Bonus(stat))
                .unwrap();
            let Expression::Constant { value } = p.value else {
                panic!("expected fixed bonus")
            };
            close(value, expected);
        }
        s.max_av = 1.;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).ultimate_resource.unwrap(), 5.);
    }
}

#[test]
fn v48_e4_counts_teammate_banger_once_on_aha_damage() {
    for rank in [3, 4] {
        let mut s = quantum_scene(
            vec![(unit(UnitId(0), 1.), Front), (unit(UnitId(1), 1.), Front)],
            1,
        );
        s.max_av = 101.;
        s.max_actions = 10;
        s.mechanics.currency_wars[0].eidolons = rank;
        install(&mut s, 151112, 1, moment()).unwrap();
        let before = simulate(&s, 42).unwrap();
        s.mechanics.register_trigger_at(
            -70,
            Trigger::new(
                UnitId(1),
                BattleEvent::BattleStart,
                vec![Effect::GainBanger { amount: 20. }],
            ),
        );
        let after = simulate(&s, 42).unwrap();
        let ratio =
            (100000. - state(&after, UnitId(2)).hp) / (100000. - state(&before, UnitId(2)).hp);
        let expected = if rank == 4 {
            (1. + 5. * 21. / 261.) / ONE
        } else {
            1.
        };
        close(ratio, expected);
    }
}

#[test]
fn finale_rejects_invalid_speed_tiers_and_unbound_designation_before_play() {
    let mut s = full_scene();
    let mut invalid = s.clone();
    invalid.mechanics.finale.as_mut().unwrap().speed_tiers = vec![[120., 0.1], [120., 0.3]];
    assert!(simulate(&invalid, 42)
        .unwrap_err()
        .contains("invalid finale bonuses"));
    s.mechanics
        .finale
        .as_mut()
        .unwrap()
        .designation
        .as_mut()
        .unwrap()
        .action = "absent".into();
    assert!(simulate(&s, 42)
        .unwrap_err()
        .contains("invalid teammate designation"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn finale_replay_uses_resolved_rules_without_character_builds() {
    let s = full_scene();
    let value = serde_json::to_value(&s).unwrap();
    let config = &value["mechanics"]["finale"];
    assert!(config.get("build").is_none());
    let weights: std::collections::BTreeMap<UnitId, serde_json::Value> =
        serde_json::from_value(config["designation"]["weights"].clone()).unwrap();
    assert!(weights[&UnitId(2)].is_number());
    let restored: Scenario = serde_json::from_value(value).unwrap();
    let run = |input| serde_json::to_value(simulate(input, 42).unwrap()).unwrap();
    assert_eq!(run(&s), run(&restored));
}

#[test]
fn designation_requires_a_skill_registered_for_friendly_targets() {
    let mut missing = full_scene();
    let mut basic = missing.clone();
    basic
        .mechanics
        .finale
        .as_mut()
        .unwrap()
        .designation
        .as_mut()
        .unwrap()
        .action = AHA_BASIC.into();
    let mut friendly_basic = basic.clone();
    // 将普攻改为友方动作时同步撤下选敌评分，单独验证令使必须由战技指定。
    friendly_basic
        .mechanics
        .break_blast_targets
        .remove(&UnitId(0));
    friendly_basic
        .mechanics
        .ally_target_actions
        .get_mut(&UnitId(0))
        .unwrap()
        .insert(AHA_BASIC.into());
    missing.mechanics.ally_target_actions.clear();
    for scene in [basic, friendly_basic, missing] {
        assert!(
            matches!(simulate(&scene, 42), Err(e) if e.contains("invalid teammate designation"))
        );
    }
}
