//! 后台型移到前台时安装角色本体，保留玩法场景、普通行动和手动选人。
use super::{play, quantum_scene};
use crate::common::*;
use battle_core::{engine::simulate, model::*};
use ActionKind::{Basic, Skill, Ultimate};

fn setup(role: u32, energy: f64, eid: u8) -> Scenario {
    let mut s = quantum_scene(
        vec![
            (unit("main", 110.), BattleRow::Front),
            (unit("peer", 100.), BattleRow::Front),
        ],
        3,
    );
    s.ally_skill_points.initial = 3;
    for u in &s.allies {
        s.mechanics.base_attack.insert(u.id.clone(), u.stats.attack);
        s.mechanics.base_speed.insert(u.id.clone(), u.stats.speed);
    }
    s.allies[1].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
    let mut b = CharacterBuild::new("main", role);
    b.eidolons = eid;
    b.initial_energy = Some(energy);
    s.install_lineup(&[b], TeamBuild::default()).unwrap();
    s
}

#[test]
fn manual_jade_bonus_is_a_blast_and_contract_costs_the_collector_hp() {
    let s = setup(131402, 0., 0);
    let r = play(&s, &[(0, Basic, Some("f1"))]);
    let loss = |i: usize| s.waves[0][i].initial_hp - r.units[2 + i].hp;
    assert!(loss(0) > 0.);
    close(loss(0), loss(2));
    close(loss(1), 3. * loss(0));
    close(r.units[0].energy, 20.);
    let mut s = setup(1314, 0., 0);
    s.max_actions = 2;
    let r = play(&s, &[(0, Skill, Some("peer")), (1, Basic, None)]);
    assert!(r.units[1].hp < s.allies[1].initial_hp);
    close(r.units[0].energy, 30.);
}

#[test]
fn ashveil_skill_refunds_only_against_existing_bait() {
    let s = setup(150402, 0., 0);
    let outcomes: Vec<_> = ["f0", "f1", "f2"]
        .map(|target| {
            let r = play(&s, &[(0, Skill, Some(target))]);
            close(r.units[0].energy, 30.);
            r.ally_skill_points
        })
        .into();
    assert_eq!(outcomes.iter().filter(|&&sp| sp == 3).count(), 1);
    assert_eq!(outcomes.iter().filter(|&&sp| sp == 2).count(), 2);
}

#[test]
fn base_and_off_position_match_for_all_ranks_and_automatic_play() {
    for (base, war, energy) in [
        (1314, 131402, 140.),
        (1504, 150402, 150.),
        (1215, 121502, 140.),
    ] {
        for eid in 0..=6 {
            let mut a = setup(base, energy, eid);
            let mut b = setup(war, energy, eid);
            a.max_actions = 15;
            b.max_actions = 15;
            assert_eq!(format!("{a:?}"), format!("{b:?}"));
            let r = simulate(&b, 42).unwrap();
            assert!(r.units[2].hp < b.waves[0][0].initial_hp);
        }
    }
}

#[test]
fn manual_ultimates_spend_normal_energy() {
    for (role, energy, target) in [(131402, 140., None), (150402, 150., Some("f0"))] {
        let s = setup(role, energy, 0);
        let r = play(&s, &[(0, Ultimate, target)]);
        assert!(r.units[0].energy < energy);
        assert!(r.units[2].hp < s.waves[0][0].initial_hp);
    }
}

#[test]
fn inactive_slots_do_not_act_receive_damage_or_trigger_defeat() {
    for role in [151112, 151122, 151132, 140202, 100502, 121302, 121402] {
        let mut s = quantum_scene(
            vec![
                (unit("red", 200.), BattleRow::Back),
                (unit("peer", 100.), BattleRow::Front),
            ],
            1,
        );
        s.max_actions = 3;
        s.allies[1].actions = vec![action("hit", vec![damage(10., Target::AllEnemies)])];
        s.waves[0][0].stats.speed = 110.;
        s.waves[0][0].actions = vec![action("aoe", vec![damage(1., Target::AllEnemies)])];
        s.install_lineup_with_equipment(
            &[CharacterBuild::new("red", role)],
            TeamBuild::default(),
            |_, i, _| {
                assert_ne!(i, 0);
                Ok(())
            },
        )
        .unwrap();
        assert!(s.mechanics.roster_only.contains(&0));
        assert!(s.mechanics.aha.is_none() && s.mechanics.memosprites.is_empty());
        let r = simulate(&s, 11).unwrap();
        assert!(r.units[0].absent && r.units[0].alive);
        close(r.units[0].hp, s.allies[0].initial_hp);
        close(r.units[0].speed, 0.);
        assert!(r.units[1].hp < s.allies[1].initial_hp);
        s.waves[0][0].actions = vec![action("lethal", vec![damage(100000., Target::AllEnemies)])];
        assert_eq!(simulate(&s, 11).unwrap().outcome, Outcome::Defeat);
    }
}

#[test]
fn only_two_backline_exceptions_are_rejected_before_phainon_conversion() {
    for role in [604202, 141402] {
        let mut s = quantum_scene(
            vec![
                (unit("p", 100.), BattleRow::Front),
                (unit("invalid", 100.), BattleRow::Front),
            ],
            1,
        );
        let before = format!("{s:?}");
        let e = s
            .install_lineup(
                &[
                    CharacterBuild::new("p", 140802),
                    CharacterBuild::new("invalid", role),
                ],
                TeamBuild::default(),
            )
            .unwrap_err();
        assert!(e.contains("back row required"));
        assert_eq!(before, format!("{s:?}"));
    }
}

#[test]
fn ashveil_spends_one_charge_on_a_teammates_multi_target_attack() {
    for row in [BattleRow::Front, BattleRow::Back] {
        let mut s = setup(150402, 0., 0);
        s.mechanics.currency_wars[1].row = row;
        s.allies[1].actions = vec![action(
            "burst",
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::AllEnemies); 2],
            }],
        )];
        s.max_actions = 3;
        let r = play(&s, &[(0, Basic, Some("f0")), (1, Basic, None)]);
        close(r.units[0].energy, 20. + 8. + 5.);
    }
}

#[test]
fn jade_converts_eight_charge_into_a_single_follow_up() {
    let mut s = setup(131402, 0., 0);
    s.mechanics
        .dynamic_values
        .get_mut("main")
        .unwrap()
        .insert("jade.charge".into(), 5.);
    s.max_actions = 2;
    let r = play(&s, &[(0, Basic, Some("f1"))]);
    close(r.units[0].energy, 20. + 10.);
}
