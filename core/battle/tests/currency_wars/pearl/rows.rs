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

fn with_hyacine(row: BattleRow, b: CharacterBuild) -> Scenario {
    let mut s = raw(S2, row);
    add_elements(&mut s, &[Element::Ice, Element::Wind]);
    s.allies[1].stats.speed = 160.;
    s.mechanics.base_speed.insert(ALLY, 160.);
    s.mechanics.currency_wars[0].eidolons = b.eidolons;
    let mut h = super::super::build_at(ALLY, 140902, Some(0.));
    h.levels.memosprite_skill = 6;
    h.levels.memosprite_talent = 6;
    s.install_lineup(&[b, h], elation_team(1.)).unwrap();
    s
}

#[test]
fn a_new_memosprite_receives_the_active_front_auras() {
    let mut b = build(S2);
    b.eidolons = 6;
    b.initial_energy = Some(180.);
    b.traces.b2 = true;
    let mut s = with_hyacine(Front, b);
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

/// 同一批群攻同时命中实际参战的前台和后台角色。
fn protected_party(row: BattleRow, rank: u8, health: [f64; 2], hits: &[f64]) -> Scenario {
    let mut s = elation_scene(
        vec![
            (unit(OWNER, 20.), row),
            (unit(ALLY, 10.), Front),
            (unit(SPARXIE, 5.), Back),
        ],
        1,
        false,
    );
    add_elements(&mut s, &[Element::Thunder, Element::Ice, Element::Fire]);
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action(
        "sweep",
        hits.iter()
            .map(|&n| damage(n, Target::AllEnemies))
            .collect(),
    )];
    s.allies[ALLY.index()].initial_hp = health[0];
    s.allies[SPARXIE.index()].initial_hp = health[1];
    let mut b = build(S2);
    b.eidolons = rank;
    s.mechanics.currency_wars[0].eidolons = rank;
    let hanya = super::super::build_at(ALLY, 121502, Some(0.));
    let fox = elation_build(SPARXIE, 150102);
    s.install_lineup(&[b, hanya, fox], elation_team(1.))
        .unwrap();
    measure(
        &mut s,
        OWNER,
        BattleEvent::AfterAttack,
        "balance",
        Expression::Banger,
    );
    s
}

#[test]
fn a_backliner_cannot_consume_banger_needed_by_later_hits() {
    let s = protected_party(Front, 0, [1000., 1000.], &[1000., 1200., 200.]);
    let r = simulate(&s, 42).unwrap();
    for id in [OWNER, ALLY] {
        close(state(&r, id).hp, 64.);
    }
    // 每名前台依次消耗 3、3.6、0.42 点好活，最后一段先按低血减伤结算。
    close(observed(&r, OWNER, "balance"), 20. - 2. * (3. + 3.6 + 0.42));
    assert!(!state(&r, SPARXIE).alive);
}

#[test]
fn only_a_lethal_hit_on_a_front_character_spends_a_rescue() {
    for row in [Front, Back] {
        for (hp, expected, left) in [(1000., 840., 2.), (100., 500., 1.)] {
            let s = protected_party(row, 1, [hp, 100.], &[400.]);
            let r = simulate(&s, 42).unwrap();
            close(state(&r, SPARXIE).hp, 0.);
            close(observed(&r, OWNER, "pearl.rescues_left"), left);
            close(state(&r, ALLY).hp, expected);
        }
    }
}

#[test]
fn low_hp_guard_excludes_the_back_row_on_entry_and_after_damage() {
    for row in [Front, Back] {
        for hp in [500., 501.] {
            let s = protected_party(row, 0, [hp, hp], &[100.]);
            let r = simulate(&s, 42).unwrap();
            assert!(tagged(&r, ALLY, "pearl.low_hp_guard"));
            assert!(!tagged(&r, SPARXIE, "pearl.low_hp_guard"));
            close(state(&r, SPARXIE).hp, hp - 100.);
            let lost = if row == Front && hp == 500. { 28. } else { 40. };
            close(state(&r, ALLY).hp, hp - lost);
        }
    }
}

#[test]
fn reviving_the_front_guard_renews_low_health_protection_only_in_front() {
    let mut s = protected_party(Front, 0, [400., 400.], &[100.]);
    s.allies[OWNER.index()].initial_hp = 1.;
    s.allies[OWNER.index()].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.2,
        av_penalty: 0.,
    });
    s.waves[0][0].actions = vec![action("strike", vec![damage(1000., Target::EnemyLowestHp)])];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, OWNER).hp, 200.);
    for id in [OWNER, ALLY] {
        assert!(tagged(&r, id, "pearl.low_hp_guard"));
    }
    assert!(!tagged(&r, SPARXIE, "pearl.low_hp_guard"));
}

#[test]
fn a_front_memosprite_can_receive_low_hp_reduction_without_spending_a_rescue() {
    for row in [Front, Back] {
        for (hit, expected) in [(750., 180.), (1400., 0.)] {
            let mut b = build(S2);
            b.eidolons = 1;
            let mut s = with_hyacine(row, b);
            let ica = s.mechanics.memosprites[0].unit.id;
            // 风堇在 62.5 AV 召唤小伊卡，敌人在约 71.4 AV 群攻。
            s.waves[0][0].stats.speed = 140.;
            s.waves[0][0].actions = vec![action("sweep", vec![damage(hit, Target::AllEnemies)])];
            s.max_actions = 8;
            s.max_av = 75.;
            let r = play(&s, &[(1, Skill, None)]);
            close(state(&r, ica).hp, expected);
            assert_eq!(tagged(&r, ica, "pearl.low_hp_guard"), expected > 0.);
            close(observed(&r, OWNER, "pearl.rescues_left"), 2.);
        }
    }
}

fn matrix(id: UnitId) -> CharacterBuild {
    let mut b = super::super::build_at(id, 120802, Some(0.));
    b.technique = true;
    b.levels.skill = 1;
    b
}

/// 符玄开阵后在同一伤害段内分摊群攻，交换真珠与寒鸦的受击次序。
fn matrix_sweep(
    row: BattleRow,
    pearl_first: bool,
    pearl_hp: f64,
    hanya_hp: f64,
    hits: &[f64],
) -> (BattleResult, UnitId, UnitId) {
    let (pearl, hanya) = if pearl_first {
        (ALLY, UnitId(2))
    } else {
        (UnitId(2), ALLY)
    };
    let mut s = elation_scene(
        (0..3)
            .map(|i| {
                (
                    unit(UnitId(i), 10.),
                    if UnitId(i) == pearl { row } else { Front },
                )
            })
            .collect(),
        1,
        false,
    );
    add_elements(&mut s, &[Element::Ice, Element::Thunder, Element::Fire]);
    s.allies[pearl.index()].initial_hp = pearl_hp;
    s.allies[hanya.index()].initial_hp = hanya_hp;
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action(
        "sweep",
        hits.iter()
            .map(|&n| damage(n, Target::AllEnemies))
            .collect(),
    )];
    s.mechanics.currency_wars[pearl.index()].eidolons = 1;
    let mut p = elation_build(pearl, S2);
    p.eidolons = 1;
    let h = super::super::build_at(hanya, 121502, Some(0.));
    let fu = matrix(UnitId(0));
    let lineup = if pearl_first { [fu, p, h] } else { [fu, h, p] };
    s.install_lineup(&lineup, elation_team(1.)).unwrap();
    let r = simulate(&s, 42).unwrap();
    (r, pearl, hanya)
}

fn shared_sweep(pearl_first: bool, hanya_hp: f64, hit: f64) -> (BattleResult, UnitId, UnitId) {
    matrix_sweep(Front, pearl_first, 10., hanya_hp, &[hit])
}

#[test]
fn a_shared_sweep_can_save_both_the_guard_and_her_teammate_in_either_order() {
    for first in [true, false] {
        // 1 级穷观阵将两人的生命上限都提高到 1030。
        let (r, p, h) = shared_sweep(first, 10., 500.);
        for id in [p, h] {
            close(state(&r, id).hp, 515.);
            assert!(tagged(&r, id, "pearl.low_hp_guard"));
        }
        close(observed(&r, p, "pearl.rescues_left"), 0.);
    }
}

#[test]
fn a_pending_fatal_hit_does_not_turn_off_banger_during_the_same_sweep() {
    for first in [true, false] {
        let (r, p, h) = shared_sweep(first, 200., 500.);
        close(state(&r, p).hp, 515.);
        close(state(&r, h).hp, 200. - 500. * 0.82 * 0.35 * 0.7 * 0.4);
        close(observed(&r, p, "pearl.rescues_left"), 1.);
    }
}

#[test]
fn a_back_guard_protects_the_next_hit_after_a_half_hp_rescue_or_revival() {
    for rank in [1, 0] {
        let mut s = protected_party(Back, rank, [400., 1000.], &[100.]);
        if rank == 0 {
            s.allies[ALLY.index()].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
        }
        s.waves[0][0].actions = vec![action(
            "strike",
            vec![
                damage(1500., Target::EnemyLowestHp),
                damage(1300., Target::EnemyLowestHp),
            ],
        )];
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ALLY).hp, 500. - 1300. * 0.7 * 0.4);
        assert!(tagged(&r, ALLY, "pearl.low_hp_guard"));
        if rank == 1 {
            close(observed(&r, OWNER, "pearl.rescues_left"), 1.);
        }
    }
}

#[test]
fn death_disables_banger_and_low_hp_reduction_before_the_next_hit() {
    let mut s = protected_party(Front, 0, [200., 1000.], &[100.]);
    s.allies[OWNER.index()].initial_hp = 1.;
    s.waves[0][0].actions = vec![action(
        "strike",
        vec![
            damage(1000., Target::EnemyLowestHp),
            damage(100., Target::EnemyLowestHp),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    assert!(!state(&r, OWNER).alive);
    close(state(&r, ALLY).hp, 100.);
    assert!(!tagged(&r, ALLY, "pearl.low_hp_guard"));
}

#[test]
fn a_saved_guard_rechecks_allies_who_crossed_half_hp_in_the_same_sweep() {
    for first in [true, false] {
        for hp in [550., 700.] {
            let (r, p, h) = shared_sweep(first, hp, 500.);
            close(state(&r, p).hp, 515.);
            close(state(&r, h).hp, hp - 500. * 0.82 * 0.35 * 0.4);
            assert_eq!(tagged(&r, h, "pearl.low_hp_guard"), hp == 550.);
        }
    }
}

#[test]
fn pending_guard_cannot_spend_two_rescues_on_three_fatal_hits() {
    for first in [true, false] {
        let (r, p, h) = shared_sweep(first, 10., 5000.);
        let survivors = [UnitId(0), p, h]
            .into_iter()
            .filter(|&id| state(&r, id).alive)
            .count();
        assert_eq!(survivors, 2);
        close(observed(&r, p, "pearl.rescues_left"), 0.);
    }
}

#[test]
fn a_saved_front_sprite_receives_low_hp_reduction_before_the_next_effect() {
    for (row, heal) in [(Front, true), (Front, false), (Back, true), (Back, false)] {
        let mut s = with_hyacine(row, build(S2));
        let ica = s.mechanics.memosprites[0].unit.id;
        let save = if heal {
            Effect::PreventDeathHeal { fraction: 0.5 }
        } else {
            Effect::RestoreEventHp { fraction: 0.5 }
        };
        s.mechanics.register_trigger(Trigger {
            subject: Some(ica.into()),
            ..Trigger::new(
                OWNER,
                BattleEvent::BeforeIncapacitation,
                vec![
                    save,
                    Effect::SetDynamicValue {
                        key: "guard_after_save".into(),
                        target: Target::SelfUnit,
                        value: Expression::ModifierStacks {
                            id: "pearl.low_hp_guard".into(),
                            target: Target::EventTarget,
                        },
                    },
                ],
            )
        });
        s.waves[0][0].stats.speed = 140.;
        s.waves[0][0].actions = vec![action("sweep", vec![damage(1400., Target::AllEnemies)])];
        s.max_actions = 8;
        s.max_av = 75.;
        let r = play(&s, &[(1, Skill, None)]);
        // 小伊卡稍后还要消耗 4% 生命替队友治疗，在保命调用返回时立即检查。
        assert!(state(&r, ica).alive);
        assert_eq!(
            observed(&r, OWNER, "guard_after_save"),
            1.,
            "{row:?}, heal = {heal}"
        );
    }
}

#[test]
fn an_ordinary_heal_cannot_start_the_back_guard_before_the_first_hp_loss() {
    let mut s = protected_party(Back, 0, [400., 1000.], &[100.]);
    s.waves[0][0].actions = vec![action(
        "heal then strike",
        vec![
            Effect::Heal {
                scale: Scale::Attack,
                flat: 50.,
                ratio: 0.,
                target: Target::EnemyLowestHp,
            },
            damage(100., Target::EnemyLowestHp),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY).hp, 450. - 100. * 0.4);
    assert!(tagged(&r, ALLY, "pearl.low_hp_guard"));
}

#[test]
fn a_back_guard_ignores_revival_above_half_hp() {
    let mut s = protected_party(Back, 0, [400., 1000.], &[100.]);
    s.allies[ALLY.index()].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.6,
        av_penalty: 0.,
    });
    s.waves[0][0].actions = vec![action(
        "strike",
        vec![
            damage(1500., Target::EnemyLowestHp),
            damage(100., Target::EnemyLowestHp),
        ],
    )];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY).hp, 600. - 100. * 0.4);
    assert!(!tagged(&r, ALLY, "pearl.low_hp_guard"));
}

#[test]
fn a_back_guard_locked_at_one_hp_keeps_the_same_protection_in_either_order() {
    for first in [true, false] {
        for hp in [1000., 10.] {
            for (start, second) in [(550., 100.), (64., 65.)] {
                let (r, pearl, hanya) = matrix_sweep(Back, first, hp, start, &[500., second]);
                let after_first = start - 500. * 0.82 * 0.35 * 0.4;
                close(
                    state(&r, hanya).hp,
                    after_first - second * 0.82 * 0.35 * 0.4 * 0.7,
                );
                assert!(tagged(&r, hanya, "pearl.low_hp_guard"));
                close(observed(&r, pearl, "pearl.rescues_left"), 2.);
            }
        }
    }
}

#[test]
fn an_unhurt_ally_does_not_get_the_back_guard_when_pearl_recovers() {
    let mut s = protected_party(Back, 1, [400., 1000.], &[100.]);
    s.allies[OWNER.index()].initial_hp = 10.;
    s.waves[0][0].actions = vec![action("single", vec![damage(100., Target::EnemyLowestHp)])];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ALLY).hp, 400.);
    assert!(!tagged(&r, ALLY, "pearl.low_hp_guard"));
    close(observed(&r, OWNER, "pearl.rescues_left"), 2.);
}

#[test]
fn spending_the_last_divine_provision_removes_healing_before_huohuo_is_saved() {
    let (fu, hanya, huohuo, pearl) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
    for (hit, hp, charges) in [(5000., 10., 0.), (500., 10., 2.), (500., 1000., 2.)] {
        let mut s = elation_scene(
            (0..4).map(|i| (unit(UnitId(i), 10.), Front)).collect(),
            1,
            false,
        );
        add_elements(
            &mut s,
            &[Element::Ice, Element::Thunder, Element::Fire, Element::Wind],
        );
        s.allies[hanya.index()].initial_hp = 10.;
        s.allies[huohuo.index()].initial_hp = hp;
        s.waves[0][0].stats.speed = 300.;
        s.waves[0][0].actions = vec![action("sweep", vec![damage(hit, Target::AllEnemies)])];
        let mut healer = super::super::build_at(huohuo, 121702, Some(0.));
        healer.traces.b1 = true;
        healer.eidolons = 2;
        let mut guard = elation_build(pearl, S2);
        guard.eidolons = 1;
        s.mechanics.currency_wars[huohuo.index()].eidolons = 2;
        s.mechanics.currency_wars[pearl.index()].eidolons = 1;
        let lineup = [
            matrix(fu),
            super::super::build_at(hanya, 121502, Some(0.)),
            healer,
            guard,
        ];
        s.install_lineup(&lineup, elation_team(1.)).unwrap();
        let r = simulate(&s, 42).unwrap();
        let active = hp == 1000.;
        let left = if active { 1. } else { 0. };
        close(observed(&r, huohuo, "huohuo.divine_turns"), left);
        close(observed(&r, huohuo, "huohuo.saves"), left);
        close(observed(&r, pearl, "pearl.rescues_left"), charges);
        close(
            state(&r, huohuo).hp,
            if active {
                hp - hit * 0.82 * 0.35 * 0.4
            } else {
                515.
            },
        );
        assert_eq!(tagged(&r, huohuo, "huohuo.healing"), active);
        for id in [fu, hanya, huohuo, pearl] {
            assert_eq!(tagged(&r, id, "huohuo.speed"), active);
        }
    }
}
