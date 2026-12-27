use super::*;
use battle_core::mechanics::attributes::Attribute;

const SPARXIE: UnitId = UnitId(2);
const ENEMY: UnitId = UnitId(3);

fn mixed(row: BattleRow, rank: u8, trace: bool) -> Scenario {
    let mut s = elation_scene(
        vec![
            (unit(OWNER, 10.), row),
            (unit(ALLY, 5.), Front),
            (unit(SPARXIE, 120.), Back),
        ],
        1,
        false,
    );
    add_elements(&mut s, &[Element::Thunder, Element::Ice, Element::Fire]);
    let mut b = build(S2);
    b.initial_energy = Some(180.);
    b.eidolons = rank;
    b.traces.b2 = trace;
    s.mechanics.currency_wars[0].eidolons = rank;
    let yao = elation_build(ALLY, 150202);
    let fox = elation_build(SPARXIE, 150102);
    s.install_lineup(&[b, yao, fox], elation_team(1.)).unwrap();
    s.max_actions = 2;
    for id in [OWNER, ALLY, SPARXIE] {
        measure(
            &mut s,
            id,
            BattleEvent::ActionEnd,
            "el",
            Expression::attribute(Attribute::Elation),
        );
        measure(
            &mut s,
            id,
            BattleEvent::ActionEnd,
            "res",
            Expression::attribute(Attribute::EffectRes),
        );
    }
    s
}

fn patient(back_hp: f64, front_hp: f64) -> Scenario {
    let mut s = elation_scene(
        vec![
            (unit(OWNER, 150.), Front),
            (unit(ALLY, 5.), Front),
            (unit(SPARXIE, 5.), Back),
        ],
        1,
        false,
    );
    add_elements(&mut s, &[Element::Thunder, Element::Ice, Element::Fire]);
    let mut b = build(S2);
    b.traces.b2 = true;
    let bailu = super::super::build_at(ALLY, 121102, Some(0.));
    let fox = elation_build(SPARXIE, 150102);
    s.allies[2].initial_hp = back_hp;
    s.allies[1].initial_hp = front_hp;
    s.install_lineup(&[b, bailu, fox], elation_team(1.))
        .unwrap();
    s
}

#[test]
fn a_wounded_backliner_neither_calls_for_nor_receives_the_front_heal() {
    for (hp, expected_sp, auto_hp) in [(1000., 4, 1000.), (500., 4, 500.), (499., 2, 979.)] {
        let s = patient(100., hp);
        let auto = simulate(&s, 5).unwrap();
        assert_eq!(auto.ally_skill_points, expected_sp, "front {hp}");
        close(state(&auto, ALLY).hp, auto_hp);
        close(state(&auto, SPARXIE).hp, 100.);
        let manual = play(&s, &[(0, Skill, None)]);
        close(state(&manual, ALLY).hp, (hp + 480.).min(1000.));
        close(state(&manual, SPARXIE).hp, 100.);
        assert_eq!(manual.ally_skill_points, 2);
    }
}

#[test]
fn the_front_trace_and_first_eidolon_limit_stats_to_the_front_line() {
    for (row, front_ela, back_ela, res) in [(Front, 0.1, 0., 0.5), (Back, 0.2, 0.2, 0.)] {
        let r = simulate(&mixed(row, 1, true), 5).unwrap();
        close(observed(&r, ALLY, "el"), front_ela);
        close(observed(&r, SPARXIE, "el"), back_ela);
        close(observed(&r, ALLY, "res"), res);
        close(observed(&r, SPARXIE, "res"), 0.);
        assert!(!tagged(&r, SPARXIE, "pearl.effect_resistance"));
    }
}

#[test]
fn the_second_and_sixth_eidolons_follow_the_source_row_for_a_backline_attacker() {
    for row in [Front, Back] {
        let run = |rank| simulate(&mixed(row, rank, false), 5).unwrap();
        let one = run(1);
        let two = run(2);
        let five = run(5);
        let six = run(6);
        assert!(tagged(&six, ALLY, "pearl.res_pen"));
        assert_eq!(tagged(&six, SPARXIE, "pearl.res_pen"), row == Back);
        if row == Front {
            close(target_loss(&two, ENEMY), target_loss(&one, ENEMY));
            close(target_loss(&six, ENEMY), target_loss(&five, ENEMY));
        } else {
            assert!(target_loss(&two, ENEMY) > target_loss(&one, ENEMY));
            close(target_loss(&six, ENEMY), target_loss(&five, ENEMY) * 1.2);
        }
    }
}

#[test]
fn an_unspent_extra_hit_on_a_non_elation_ally_follows_the_source_row() {
    let third = UnitId(2);
    for row in [Front, Back] {
        let mut s = elation_scene(
            vec![
                (unit(OWNER, 10.), row),
                (unit(ALLY, 5.), Front),
                (unit(third, 5.), Back),
            ],
            1,
            false,
        );
        add_elements(
            &mut s,
            &[
                Element::Thunder,
                Element::Imaginary,
                Element::Ice,
                Element::Fire,
                Element::Wind,
            ],
        );
        let b = build(S2);
        let healer = super::super::build_at(ALLY, 121102, Some(0.));
        let tank = super::super::build_at(third, 130402, Some(0.));
        s.install_lineup(&[b, healer, tank], elation_team(300.))
            .unwrap();
        s.max_actions = 8;
        s.max_av = 40.;
        let r = simulate(&s, 5).unwrap();
        assert!(tagged(&r, ALLY, "pearl.next_attack"));
        assert_eq!(tagged(&r, third, "pearl.next_attack"), row == Back);
    }
}

#[test]
fn a_new_memosprite_receives_the_active_front_auras() {
    let mut s = raw(S2, Front);
    add_elements(&mut s, &[Element::Ice, Element::Wind]);
    s.allies[1].stats.speed = 160.;
    s.mechanics.base_speed.insert(ALLY, 160.);
    let mut b = build(S2);
    b.eidolons = 6;
    b.initial_energy = Some(180.);
    b.traces.b2 = true;
    s.mechanics.currency_wars[0].eidolons = 6;
    let mut h = super::super::build_at(ALLY, 140902, Some(0.));
    h.levels.memosprite_skill = 6;
    h.levels.memosprite_talent = 6;
    s.install_lineup(&[b, h], elation_team(1.)).unwrap();
    let ica = s.mechanics.memosprites[0].unit.id;
    s.max_actions = 2;
    let result = play(&s, &[(0, Ultimate, Some(ALLY)), (1, Skill, None)]);
    for key in ["pearl.effect_resistance", "pearl.res_pen"] {
        assert!(tagged(&result, ALLY, key), "owner {key}");
        assert!(tagged(&result, ica, key), "sprite {key}");
    }
}

#[test]
fn invalid_row_heal_thresholds_are_rejected_at_setup() {
    for bad in [f64::NAN, -0.1, 1.1] {
        let mut s = patient(100., 500.);
        let rule = s
            .mechanics
            .auto_healing
            .get_mut(&OWNER)
            .unwrap()
            .values_mut()
            .next()
            .unwrap();
        let AutoHeal::AtMostOnRow { limit, .. } = rule else {
            panic!("expected row heal")
        };
        *limit = bad;
        assert!(simulate(&s, 5)
            .unwrap_err()
            .contains("invalid automatic heal threshold"));
    }
}
