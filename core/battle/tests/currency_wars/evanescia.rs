use super::{elation_build, elation_scene, elation_team, play, target_loss};
use crate::common::*;
use battle_core::{content::*, engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};

fn solo(b: CharacterBuild, row: BattleRow, foes: usize) -> Scenario {
    let mut s = elation_scene(vec![(unit("eve", 100.), row)], foes, b.id == 1505);
    s.install_lineup(&[b], elation_team(1.)).unwrap();
    s
}

#[test]
fn evanescia_has_two_forms_and_two_ultimate_payments_per_full_bar() {
    let ids = character_forms(1505).map(|r| r.id).collect::<Vec<_>>();
    assert_eq!(ids, [1505, 150502]);
    for (id, row) in [(1505, Front), (150502, Front), (150502, Back)] {
        let s = solo(CharacterBuild::new("eve", id), row, 1);
        let eve = &s.allies[0];
        close(eve.max_energy, 480.);
        close(eve.initial_energy, if id == 1505 { 0. } else { 240. });
        let ult = eve.actions.iter().find(|a| a.kind == Ultimate).unwrap();
        close(ult.energy_cost, 240.);
        assert_eq!(s.mechanics.automatic_allies.contains("eve"), row == Back);
        assert_eq!(
            s.mechanics.aha_moment.as_ref().unwrap().performers[0].owner,
            "eve"
        );
    }
}

#[test]
fn basic_converts_energy_once_without_refunding_itself() {
    let s = solo(elation_build("eve", 1505), Front, 1);
    let r = play(&s, &[(0, Basic, Some("f0"))]);
    // 开场的 20 点好活当赏先回能一次，普攻再回 20 点。
    close(state(&r, "eve").energy, 40.);
    close(
        state(&r, "eve").dynamic_values[&"evanescia/charge".into()],
        40.,
    );
    close(target_loss(&r, "f0"), 10.);
    assert_eq!(r.ally_skill_points, 4);
}

#[test]
fn skill_uses_the_selected_edge_and_spends_one_point() {
    let s = solo(elation_build("eve", 1505), Front, 3);
    let r = play(&s, &[(0, Skill, Some("f2"))]);
    close(state(&r, "eve").energy, 50.);
    close(target_loss(&r, "f0"), 0.);
    assert!(target_loss(&r, "f2") > target_loss(&r, "f1"));
    assert!(target_loss(&r, "f1") >= 15.);
    assert_eq!(r.ally_skill_points, 2);
}

#[test]
fn double_ultimate_can_spend_both_halves_without_a_normal_turn() {
    let mut b = elation_build("eve", 1505);
    b.initial_energy = Some(480.);
    let mut s = solo(b, Front, 1);
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None), (0, Ultimate, None)]);
    close(state(&r, "eve").energy, 10.);
    close(r.elapsed_av, 0.);
    assert!(target_loss(&r, "f0") >= 152.);
}

#[test]
fn both_s2_rows_replay_all_stars_and_ranks() {
    for row in [Front, Back] {
        for stars in 1..=4 {
            for rank in 0..=6 {
                let mut b = CharacterBuild::new("eve", 150502);
                b.stars = stars;
                b.eidolons = rank;
                let mut s = solo(b, row, 3);
                s.max_actions = 12;
                let a = simulate(&s, 42).unwrap();
                assert!(target_loss(&a, "f0") > 0.);
                #[cfg(feature = "diagnostics")]
                {
                    let restored: Scenario =
                        serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
                    let b = simulate(&restored, 42).unwrap();
                    assert_eq!(
                        serde_json::to_value(a).unwrap(),
                        serde_json::to_value(b).unwrap()
                    );
                }
            }
        }
    }
}

#[test]
fn smaller_numbers_share_only_their_own_portion_regardless_of_position() {
    for reverse in [false, true] {
        for rank in [0, 2] {
            let mut party = vec![
                (unit("eve", 100.), Front),
                (unit("yao", 90.), Front),
                (unit("wolf", 80.), Front),
            ];
            if reverse {
                party.reverse();
            }
            let mut s = elation_scene(party, 1, true);
            let mut eve = elation_build("eve", 1505);
            eve.traces.b1 = true;
            eve.eidolons = rank;
            s.install_lineup(
                &[elation_build("wolf", 1506), eve, elation_build("yao", 1502)],
                elation_team(1.),
            )
            .unwrap();
            let order = s
                .mechanics
                .aha_moment
                .as_ref()
                .unwrap()
                .performers
                .iter()
                .map(|p| p.number)
                .collect::<Vec<_>>();
            assert_eq!(order, [116, 146, 999]);
            let r = play(&s, &[(if reverse { 2 } else { 0 }, Basic, Some("f0"))]);
            close(state(&r, "eve").energy, if rank == 0 { 50. } else { 55. });
            #[cfg(feature = "diagnostics")]
            for (owner, held) in [("yao", 10.), ("wolf", 20.)] {
                assert!(r
                    .events
                    .iter()
                    .any(|e| e.kind == "banger" && e.actor == owner && e.amount == Some(held)));
            }
        }
    }
}

#[test]
fn single_banger_gain_caps_energy_and_does_not_create_another_banger() {
    let mut s = solo(elation_build("eve", 1505), Front, 1);
    s.mechanics.triggers.push(Trigger::new(
        "eve",
        BattleEvent::BattleStart,
        vec![Effect::GainBanger { amount: 175. }],
    ));
    let r = play(&s, &[(0, Basic, Some("f0"))]);
    close(state(&r, "eve").energy, 140.);
    #[cfg(feature = "diagnostics")]
    assert_eq!(
        r.events
            .iter()
            .filter(|e| e.kind == "banger")
            .filter_map(|e| e.amount)
            .collect::<Vec<_>>(),
        [20., 195., 215.]
    );
}

#[test]
fn fox_spends_one_threshold_and_its_energy_begins_the_next_cycle() {
    let mut s = solo(elation_build("eve", 1505), Front, 2);
    s.mechanics.triggers.push(Trigger::new(
        "eve",
        BattleEvent::BattleStart,
        vec![Effect::Energy {
            amount: 350.,
            target: Target::SelfUnit,
        }],
    ));
    let r = play(&s, &[]);
    close(state(&r, "eve").energy, 380.);
    close(
        state(&r, "eve").dynamic_values[&"evanescia/charge".into()],
        30.,
    );
    close(r.elapsed_av, 0.);
    close(target_loss(&r, "f0"), target_loss(&r, "f1"));
    assert!(target_loss(&r, "f0") > 10.);
}

#[test]
fn moon_progress_scales_both_parts_of_the_ultimate_and_carries_layers() {
    let run = |moon_game| {
        let mut s = elation_scene(vec![(unit("eve", 100.), Front)], 1, false);
        let mut b = elation_build("eve", 150502);
        b.initial_energy = Some(220.);
        s.install_lineup(
            &[b],
            TeamBuild {
                moon_game,
                evanescia_layers: 13,
                ..elation_team(1.)
            },
        )
        .unwrap();
        let r = play(&s, &[(0, Ultimate, None)]);
        close(
            state(&r, "eve").dynamic_values[&"evanescia/amplification".into()],
            14.,
        );
        target_loss(&r, "f0")
    };
    let base = run(MoonGame::Inactive);
    close(run(MoonGame::Shop(3)), base * 1.12);
    close(run(MoonGame::Wishes(3)), base * 1.12);
    close(run(MoonGame::Protagonist), base * 1.28);
}

#[test]
fn aha_moment_uses_one_performance_before_the_first_normal_action() {
    let mut s = elation_scene(vec![(unit("eve", 100.), Front)], 1, true);
    s.install_lineup(&[elation_build("eve", 1505)], elation_team(200.))
        .unwrap();
    let r = play(&s, &[]);
    close(r.elapsed_av, 50.);
    assert!(target_loss(&r, "f0") > 0.);
    assert!(state(&r, "eve").energy >= 30.);
}

#[test]
fn expired_banger_returns_only_the_part_that_remained_on_the_teammate() {
    for (rank, expected) in [(0, 35.), (2, 45.)] {
        let mut s = elation_scene(
            vec![(unit("eve", 1.), Front), (unit("yao", 150.), Front)],
            1,
            true,
        );
        let mut eve = elation_build("eve", 1505);
        eve.traces.b1 = true;
        eve.traces.b3 = true;
        eve.eidolons = rank;
        s.install_lineup(&[eve, elation_build("yao", 1502)], elation_team(1.))
            .unwrap();
        // 第三次出手前第二次自然回合已经结算完毕。
        s.max_actions = 3;
        let r = play(&s, &[(1, Basic, Some("f0")); 3]);
        close(state(&r, "eve").energy, expected);
    }
}

#[test]
fn opening_fox_and_first_eidolon_performance_resolve_once_each() {
    let mut eve = elation_build("eve", 1505);
    eve.eidolons = 1;
    eve.initial_energy = Some(240.);
    let mut s = solo(eve, Front, 1);
    s.max_actions = 2;
    let r = play(&s, &[]);
    close(r.elapsed_av, 0.);
    close(state(&r, "eve").energy, 290.);
    close(
        state(&r, "eve").dynamic_values[&"evanescia/charge".into()],
        50.,
    );
    close(
        state(&r, "eve").dynamic_values[&"evanescia/encore".into()],
        0.,
    );
}

#[test]
fn sixth_eidolon_refunds_the_first_ultimate_only_in_a_double_cast() {
    let mut b = elation_build("eve", 1505);
    b.eidolons = 6;
    b.initial_energy = Some(480.);
    let mut s = solo(b, Front, 1);
    s.max_actions = 2;
    let r = play(&s, &[(0, Ultimate, None); 2]);
    close(state(&r, "eve").energy, 130.);
    close(
        state(&r, "eve").dynamic_values[&"evanescia/ultimates".into()],
        2.,
    );
}

#[test]
fn promoted_overflow_is_banked_before_cast_and_consumed_once() {
    for row in [Front, Back] {
        for (rank, limit) in [(0, 60.), (2, 240.)] {
            let mut s = elation_scene(
                vec![(unit("eve", 90.), row), (unit("aha", 100.), Front)],
                1,
                false,
            );
            let mut aha = elation_build("aha", 151112);
            aha.eidolons = rank;
            let mut eve = elation_build("eve", 150502);
            eve.initial_energy = Some(480.);
            s.install_lineup(&[eve, aha], elation_team(1.)).unwrap();
            let effect = war_buff(&mut s, AHA_MANIFOLD, &[]);
            s.mechanics
                .triggers
                .push(Trigger::new("aha", BattleEvent::BattleStart, vec![effect]));
            s.mechanics.triggers.push(Trigger::new(
                "eve",
                BattleEvent::BattleStart,
                vec![Effect::Energy {
                    target: Target::SelfUnit,
                    amount: 300.,
                }],
            ));
            let r = if row == Front {
                play(&s, &[(0, Ultimate, None)])
            } else {
                simulate(&s, 42).unwrap()
            };
            close(state(&r, "eve").energy, (245_f64 + limit).min(480.));
            close(
                state(&r, "eve").dynamic_values[&"evanescia/overflow".into()],
                if rank == 2 { 5. } else { 0. },
            );
        }
    }
}
