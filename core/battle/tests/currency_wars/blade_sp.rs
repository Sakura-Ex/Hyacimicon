//! 千冶·刃。固定千点生命，无防御与抗性，显式指定行动数。
use super::play;
use super::target_loss as loss;
use crate::common::*;
use battle_core::{
    content::*,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};
use BattleRow::{Back, Front};

const U: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Ultimate, None);
const B: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Basic, Some(UnitId(3)));
const S: (usize, ActionKind, Option<UnitId>) = (0, ActionKind::Skill, None);
const A: (usize, ActionKind, Option<UnitId>) = (1, ActionKind::Basic, None);
fn build(id: u32, energy: f64) -> CharacterBuild {
    super::build_at(UnitId(0), id, Some(energy))
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 100.), row),
            (unit(UnitId(1), 90.), Front),
            (unit(UnitId(2), 1.), Front),
        ],
        n,
    );
    s.ally_skill_points.initial = 3;
    s.allies[1].actions = vec![action("strike", vec![damage(10., Target::AllEnemies)])];
    for p in s.mechanics.element_profiles.values_mut() {
        p.damage_bonus = [(Element::Fire, 0.), (Element::Quantum, 0.)].into();
        p.resistance = p.damage_bonus.clone();
    }
    s
}
fn install(mut s: Scenario, b: CharacterBuild, actions: u32) -> Scenario {
    if b.id == 1507 {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s.max_actions = actions;
    s
}
fn base(actions: u32) -> Scenario {
    install(raw(Front, 1), build(1507, 160.), actions)
}
#[test]
fn basic_taunts_only_the_selected_target_and_restores_sp() {
    let s = install(raw(Front, 2), build(1507, 0.), 1);
    let r = play(&s, &[B]);
    close(loss(&r, UnitId(3)), 500.);
    close(loss(&r, UnitId(4)), 0.);
    close(state(&r, UnitId(0)).energy, 20.);
    assert_eq!(r.ally_skill_points, 4);
    assert!(!state(&r, UnitId(3)).modifiers.is_empty());
    assert!(state(&r, UnitId(4)).modifiers.is_empty());
}
#[test]
fn first_ultimate_pays_hp_and_opens_without_dealing_damage() {
    let r = play(&base(1), &[U]);
    close(state(&r, UnitId(0)).hp, 800.);
    close(state(&r, UnitId(0)).energy, 5.);
    close(loss(&r, UnitId(3)), 0.);
    assert!(!state(&r, UnitId(3)).modifiers.is_empty());
}
#[test]
fn skill_is_locked_before_opening() {
    let s = install(raw(Front, 1), build(1507, 0.), 1);
    let mut session = BattleSession::new(&s, 42).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if d.point == battle_core::decision::DecisionPoint::Insert {
            assert!(d.legal.is_empty());
            let id = d.id;
            session.submit(id, None).unwrap();
            continue;
        }
        assert_eq!(d.legal.len(), 1);
        assert_eq!(
            s.allies[0].actions[d.legal[0].action].kind,
            ActionKind::Basic
        );
        return;
    }
    panic!("没有自然回合");
}
#[test]
fn low_hp_clamps_at_one_and_only_basic_is_available() {
    for hp in [1., 100., 201.] {
        let mut s = raw(Front, 1);
        s.allies[0].initial_hp = hp;
        let s = install(s, build(1507, 160.), 2);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, 1.);
        close(state(&r, UnitId(0)).energy, 25.);
        assert_eq!(r.ally_skill_points, 4);
    }
}
#[test]
fn unlocked_skill_spends_hp_without_sp_and_bounces_on_the_last_enemy() {
    let mut s = base(2);
    s.ally_skill_points.initial = 0;
    let r = play(&s, &[U, S]);
    close(state(&r, UnitId(0)).hp, 700.);
    close(state(&r, UnitId(0)).energy, 35.);
    assert_eq!(r.ally_skill_points, 0);
    let dmg = loss(&r, UnitId(3));
    let normal = 1000. * (0.72 + 4. * 0.24) * 1.5;
    assert!((normal..=normal * 2.6 + 1e-6).contains(&dmg), "{dmg}");
}
#[test]
fn enhanced_basic_keeps_resource_gain_and_doubles_the_base_ratio() {
    let r = play(&base(2), &[U, B]);
    close(state(&r, UnitId(0)).hp, 800.);
    assert_eq!(r.ally_skill_points, 4);
    let dmg = loss(&r, UnitId(3));
    assert!(
        (0..=5).any(|crits| (dmg - 1500. - 480. * f64::from(crits)).abs() < 1e-6),
        "{dmg}"
    );
}
#[test]
fn ally_hits_use_opening_vulnerability_and_team_trace() {
    for (trace, expected) in [(false, 15.), (true, 22.5)] {
        let mut b = build(1507, 160.);
        b.traces.b3 = trace;
        let mut s = raw(Front, 2);
        s.allies[1].stats.speed = 150.;
        let r = play(&install(s, b, 2), &[U, A]);
        for id in [UnitId(3), UnitId(4)] {
            close(loss(&r, id), expected);
        }
    }
}
#[test]
fn countdown_at_seventy_expires_before_the_next_normal_turn() {
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 60.;
    s.allies[1].stats.speed = 1.;
    let s = install(s, build(1507, 160.), 2);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 800.);
    close(loss(&r, UnitId(3)), 750.);

    // 到期发生在两次动作之间。结界自行消失，下一条输入直接选自然回合。
    let mut session = BattleSession::new(&s, 42).unwrap();
    let BattleStep::Decision(first) = session.advance().unwrap() else {
        panic!()
    };
    let id = first.id;
    let ult = first
        .legal
        .iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == ActionKind::Ultimate)
        .unwrap()
        .clone();
    session.submit(id, Some(ult)).unwrap();
    while let BattleStep::Decision(d) = session.advance().unwrap() {
        if d.observation.now > 0. {
            assert_eq!(d.point, battle_core::decision::DecisionPoint::NormalTurn);
            close(d.observation.now, 10_000. / 60.);
            assert!(d.observation.axis.iter().all(|a| a.id
                != battle_core::model::EventId::Timer {
                    owner: battle_core::model::UnitId(0),
                    key: battle_core::variables::ValueKey::from("blade_sp.remaining_av")
                }));
            return;
        }
        let id = d.id;
        let timer = d
            .observation
            .axis
            .iter()
            .find(|a| {
                a.id == battle_core::model::EventId::Timer {
                    owner: battle_core::model::UnitId(0),
                    key: battle_core::variables::ValueKey::from("blade_sp.remaining_av"),
                }
            })
            .unwrap();
        assert!(timer.summon_owner.is_none());
        close(timer.waiting_av, 10_000. / 70.);
        session.submit(id, None).unwrap();
    }
    panic!("缺少结界到期后的自然回合");
}
#[test]
fn lethal_damage_ends_the_zone_and_heals_once() {
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 150.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(1500., Target::AllEnemies)])];
    let mut s = install(s, build(1507, 160.), 2);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 500.);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    close(loss(&r, UnitId(3)), 750.);
}
#[test]
fn zone_saves_blade_before_huohuo_e2() {
    // 藿藿先登记。开界耗血后，敌人连续两次攻击生命比例最低的千冶·刃。
    let mut s = super::quantum_scene(
        vec![
            (unit(UnitId(0), 90.), Front),
            (unit(UnitId(1), 100.), Front),
        ],
        1,
    );
    super::add_elements(&mut s, &[Element::Fire, Element::Wind]);
    let mut huo = super::build_at(UnitId(0), 121702, Some(0.));
    huo.eidolons = 2;
    huo.traces.b1 = true;
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action("lethal", vec![damage(1500., Target::EnemyLowestHp)])];
    s.install_lineup(
        &[huo, super::build_at(UnitId(1), 150702, Some(160.))],
        TeamBuild::default(),
    )
    .unwrap();

    for (actions, remaining) in [(2, 2.), (3, 1.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        let blade = state(&r, UnitId(1));
        close(blade.hp, 500.);
        assert!(!blade.modifiers.iter().any(|m| m.id == "blade_sp.zone"));
        let values = &state(&r, UnitId(0)).dynamic_values;
        close(values[&"huohuo.saves".into()], remaining);
        close(values[&"huohuo.divine_turns".into()], remaining);
    }
}
#[test]
fn taunt_overrides_weight_but_not_aoe() {
    let mut s = raw(Front, 1);
    s.allies[0].stats.taunt = 0.;
    s.allies[1].stats.taunt = 1000.;
    s.waves[0][0].stats.speed = 95.;
    s.waves[0][0].actions = vec![action(
        "answer",
        vec![
            damage(50., Target::EnemyRandomTaunt),
            damage(10., Target::AllEnemies),
        ],
    )];
    let s = install(s, build(1507, 0.), 2);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 940.);
    close(state(&r, UnitId(1)).hp, 990.);
}
#[test]
fn trace_one_floors_starting_energy_without_reducing_a_higher_value() {
    for (initial, expected) in [(0., 140.), (130., 150.)] {
        let mut b = build(1507, initial);
        b.traces.b1 = true;
        let r = play(&install(raw(Front, 1), b, 1), &[B]);
        close(state(&r, UnitId(0)).energy, expected);
    }
}
#[test]
fn automatic_zone_changes_ultimate_order_and_low_health_can_favor_basic() {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 120.;
    let mut other = action("other.ultimate", vec![]);
    other.kind = ActionKind::Ultimate;
    other.energy_cost = 100.;
    s.allies[1].actions = vec![
        action(
            "fill",
            vec![Effect::Energy {
                amount: 300.,
                target: Target::AllAllies,
            }],
        ),
        other,
    ];
    s.mechanics.ultimate_priority.insert(UnitId(1), 20);
    let s = install(s, build(1507, 160.), 3);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(1)).energy, 0.);
    close(state(&r, UnitId(0)).energy, 160.);
    for (hp, left) in [(1., 3), (0.1, 4)] {
        let mut s = base(2);
        s.waves[0][0].initial_hp *= hp;
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, 3);
        s.mechanics
            .auto_profiles
            .get_mut(&UnitId(0))
            .unwrap()
            .tags
            .remove(&battle_core::model::AutoTag::PreferSkill);
        assert_eq!(simulate(&s, 42).unwrap().ally_skill_points, left);
    }
}

#[test]
fn trace_one_banks_at_most_eighty_energy_and_swaps_ultimate() {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 120.;
    s.allies[1].actions = vec![action(
        "fill",
        vec![Effect::Energy {
            amount: 300.,
            target: Target::AllAllies,
        }],
    )];
    let mut b = build(1507, 160.);
    b.traces.b1 = true;
    let r = play(&install(s, b, 3), &[U, A, U]);
    close(state(&r, UnitId(0)).hp, 800.);
    close(state(&r, UnitId(0)).energy, 85.);
    assert!(loss(&r, UnitId(3)) >= 5250.);
}

fn rapid_attacks(row: BattleRow, id: u32, n: usize, actions: u32) -> BattleResult {
    let mut s = raw(row, n);
    s.allies[1].stats.speed = 2500.;
    let mut b = build(id, if id == 1507 { 160. } else { 0. });
    if id == 150702 {
        b.equipment_ids = vec![1];
    }
    let s = install(s, b, actions);
    simulate(&s, 42).unwrap()
}
#[test]
fn ninth_attack_triggers_once_and_follow_up_starts_the_next_cycle() {
    for n in [1, 3] {
        let eight = rapid_attacks(Front, 1507, n, 9);
        close(state(&eight, UnitId(0)).hp, 800.);
        let nine = rapid_attacks(Front, 1507, n, 11);
        close(state(&nine, UnitId(0)).hp, 700.);
        close(state(&nine, UnitId(0)).energy, 60.);
        assert!(loss(&nine, UnitId(3)) > 1000.);
        let sixteen = rapid_attacks(Front, 1507, n, 18);
        close(state(&sixteen, UnitId(0)).hp, 700.);
        let seventeen = rapid_attacks(Front, 1507, n, 20);
        close(state(&seventeen, UnitId(0)).hp, 600.);
    }
}
#[test]
fn back_row_automatic_skill_spends_no_hp_or_sp() {
    for stars in 1..=3 {
        let mut b = build(150702, 0.);
        b.stars = stars;
        b.equipment_ids = vec![1];
        let mut s = raw(Back, 1);
        s.ally_skill_points.initial = 0;
        let s = install(s, b, 1);
        assert!(s.mechanics.automatic_allies.contains(&UnitId(0)));
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, 1000.);
        close(state(&r, UnitId(0)).energy, 30.);
        assert_eq!(r.ally_skill_points, 0);
        assert!(loss(&r, UnitId(3)) > 2600.);
    }
}
#[test]
fn back_row_zone_applies_to_the_first_ally_attack() {
    for (stars, bonus, vuln) in [(1, 0.5, 0.5), (2, 0.6, 0.6), (3, 0.8, 0.8)] {
        let mut b = build(150702, 0.);
        b.equipment_ids = vec![1];
        b.stars = stars;
        let mut s = raw(Back, 2);
        s.allies[1].stats.speed = 500.;
        let r = simulate(&install(s, b, 1), 42).unwrap();
        for f in [UnitId(3), UnitId(4)] {
            close(loss(&r, f), 10. * (1. + bonus) * (1. + vuln));
        }
    }
}
#[test]
fn back_row_requires_nine_attacks_not_nine_targets() {
    let eight = rapid_attacks(Back, 150702, 3, 8);
    close(state(&eight, UnitId(0)).energy, 0.);
    let nine = rapid_attacks(Back, 150702, 3, 10);
    close(state(&nine, UnitId(0)).energy, 55.);
    close(state(&nine, UnitId(0)).hp, 1000.);
    assert!(loss(&nine, UnitId(3)) > 1000.);
}
fn holder(stars: u8, extra: bool, resist: f64, kill: bool) -> Scenario {
    let mut s = raw(Front, 3);
    s.allies[1].stats.speed = 130.;
    s.allies[1].actions.clear();
    for id in [UnitId(3), UnitId(4), UnitId(5)] {
        s.mechanics
            .element_profiles
            .get_mut(&id)
            .unwrap()
            .resistance
            .insert(Element::Quantum, resist);
    }
    if kill {
        s.waves[0][1].initial_hp = 1.;
    }
    let mut m = build(150702, 0.);
    m.stars = stars;
    if extra {
        m.equipment_ids = vec![3];
    }
    let mut t = build(1403, 0.);
    t.owner = UnitId(1);
    t.equipment_ids = vec![1, 2];
    s.install_lineup_with_fixed_allies(&[t, m], TeamBuild::default())
        .unwrap();
    s
}
#[test]
fn third_five_open_with_forge_before_buffs_and_snapshot_after_haste() {
    for (blade, support) in [(Front, Back), (Back, Front)] {
        let roles = [
            (UnitId(0), 150702, blade),
            (UnitId(1), 140302, support),
            (UnitId(2), 140902, support),
            (UnitId(3), 121502, Back),
            (UnitId(4), 604202, Back),
        ];
        for reverse in [false, true] {
            let mut s = super::quantum_scene(
                roles
                    .iter()
                    .map(|&(id, _, row)| (unit(id, 100.), row))
                    .collect(),
                1,
            );
            s.max_av = 1.;
            super::add_elements(&mut s, &[Element::Wind, Element::Physical, Element::Fire]);
            let mut builds = roles.map(|(id, n, _)| CharacterBuild::new(id, n));
            builds[1].traces.b3 = true;
            builds[3].eidolons = 3;
            if reverse {
                builds.reverse();
            }
            s.install_lineup(
                &builds,
                TeamBuild {
                    level_base_attack: 100.,
                    ..Default::default()
                },
            )
            .unwrap();
            let m = &s.mechanics;
            for (id, at) in [
                (UnitId(0), -90),
                (UnitId(0), -80),
                (UnitId(1), -80),
                (UnitId(2), -80),
                (UnitId(3), -80),
                (UnitId(4), -80),
            ] {
                assert!(
                    m.priority_triggers
                        .get(&at)
                        .is_some_and(|ts| ts
                            .iter()
                            .any(|t| t.owner == EventId::Unit(id)
                                && t.event == BattleEvent::BattleStart)),
                    "{id} at {at}"
                );
            }
            let follow = if blade == Front {
                "blade_sp.follow"
            } else {
                "blade_sp.back.follow"
            };
            for (owner, key) in [(UnitId(0), follow), (UnitId(1), "tribbie.follow")] {
                assert_eq!(
                    m.insert_abilities[&owner][key].priority,
                    InsertAbilityPriority::Attack
                );
            }
            assert_eq!(
                m.insert_abilities[&UnitId(2)]["hyacine.rainbow_heal"].priority,
                InsertAbilityPriority::HealAlly
            );
            let result = simulate(&s, 42).unwrap();
            // 寒鸦面板速度 100，风堇的 20% 加速按寒鸦白值 110 计算。
            close(state(&result, UnitId(3)).speed, (100. + 110. * 0.2) * 1.6);
        }
    }
}

#[test]
fn forged_blade_uses_total_equipment_and_only_one_living_target() {
    for (stars, base) in [(1, 0.5), (2, 0.6), (3, 0.8)] {
        for extra in [false, true] {
            let s = holder(stars, extra, 0., false);
            let r = play(&s, &[(1, ActionKind::Basic, Some(UnitId(4)))]);
            let boost = 1. + base * (if extra { 1.3 } else { 1.2 });
            let mut excess = 0;
            for (f, d) in [(UnitId(3), 150.), (UnitId(4), 300.), (UnitId(5), 150.)] {
                let diff = loss(&r, f) - d * boost;
                if diff > 1e-6 {
                    excess += 1;
                    assert!(diff >= 1200. - 1e-6, "{diff}");
                } else {
                    close(diff, 0.);
                }
            }
            assert_eq!(excess, 1);
        }
    }
}
#[test]
fn forged_blade_ignores_dead_targets_and_uses_the_holders_element() {
    let attack = |resist| {
        let r = play(
            &holder(1, false, resist, true),
            &[(1, ActionKind::Basic, Some(UnitId(4)))],
        );
        close(state(&r, UnitId(4)).hp, 0.);
        loss(&r, UnitId(3)) + loss(&r, UnitId(5))
    };
    let total = attack(0.);
    assert!(total > 1500.);
    close(attack(0.2), total * 0.8);
}
#[cfg(feature = "diagnostics")]
#[test]
fn forge_random_target_survives_replay_and_varies_with_seed() {
    let mut s = holder(1, false, 0., false);
    s.ally_skill_points.initial = 0;
    let restored: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..32 {
        let run = |s: &Scenario| {
            let r = simulate(s, seed).unwrap();
            [UnitId(3), UnitId(4), UnitId(5)].map(|id| loss(&r, id))
        };
        let hits = run(&s);
        assert_eq!(hits, run(&restored));
        seen.insert(hits.iter().position(|d| *d > 1000.).unwrap());
    }
    assert!(seen.len() > 1);
}

#[test]
fn saved_charges_chain_twice_after_a_heal_from_one_hp() {
    let mut s = raw(Front, 1);
    s.allies[0].initial_hp = 100.;
    s.allies[1].stats.speed = 2500.;
    s.allies[2].stats.speed = 143.;
    s.allies[2].actions = vec![action(
        "recover",
        vec![Effect::Heal {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 500.,
            target: Target::AllAllies,
        }],
    )];
    let mut s = install(s, build(1507, 160.), 18);
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 1.);
    s.max_actions = 21;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(0)).hp, 301.);
    close(state(&r, UnitId(0)).energy, 115.);
}
#[test]
fn technique_forces_the_first_enemy_attack_and_reduces_incoming_damage() {
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 125.;
    s.waves[0][0].actions = vec![action("opening", vec![damage(100., Target::EnemyLowestHp)])];
    s.allies[1].initial_hp = 200.;
    let mut b = build(1507, 0.);
    b.technique = true;
    let r = simulate(&install(s, b, 1), 42).unwrap();
    close(state(&r, UnitId(1)).hp, 200.);
    close(state(&r, UnitId(0)).hp, 990.);
}
#[test]
fn sixth_eidolon_requires_hp_loss_once_per_turn_even_across_multiple_hits() {
    for (shield, expected) in [(200., 0.), (199., 1.), (0., 1.)] {
        let mut s = raw(Front, 1);
        s.waves[0][0].stats.speed = 125.;
        s.waves[0][0].actions = vec![action("sweep", vec![damage(100., Target::AllEnemies); 2])];
        if shield > 0. {
            s.mechanics.triggers.push(Trigger {
                owner: EventId::Unit(UnitId(0)),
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
        let mut b = build(1507, 160.);
        b.eidolons = 6;
        let r = simulate(&install(s, b, 2), 42).unwrap();
        let m = state(&r, UnitId(0));
        close(m.hp, 600. + shield);
        close(
            m.dynamic_values
                .get(&"blade_sp.charge".into())
                .copied()
                .unwrap_or_default(),
            expected,
        );
    }
}

#[test]
fn trace_two_halves_damage_in_the_zone() {
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 125.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(100., Target::AllEnemies)])];
    let mut b = build(1507, 160.);
    b.traces.b2 = true;
    let r = simulate(&install(s, b, 2), 42).unwrap();
    close(state(&r, UnitId(1)).hp, 900.);
    close(state(&r, UnitId(0)).hp, 750.);
}
#[test]
fn second_eidolon_reduces_the_attack_requirement_to_seven_in_both_forms() {
    for (row, id, count) in [(Front, 1507, 9), (Back, 150702, 8)] {
        let mut s = raw(row, 1);
        s.allies[1].stats.speed = 2500.;
        let mut b = build(id, if row == Front { 160. } else { 0. });
        b.eidolons = 2;
        let mut s = install(s, b, count - 2);
        let r = simulate(&s, 42).unwrap();
        assert!(loss(&r, UnitId(3)) < 500.);
        s.max_actions = count;
        let r = simulate(&s, 42).unwrap();
        assert!(loss(&r, UnitId(3)) > 1000.);
        if row == Back {
            close(state(&r, UnitId(0)).energy, 60.);
        }
    }
}
#[test]
fn backline_eidolon_bonus_is_separate_from_regular_damage_bonus() {
    for (rank, expected) in [
        (0, 22.5),
        (1, 27.),
        (3, 27. * 1.02),
        (4, 36. * 1.02),
        (5, 36. * 1.04),
    ] {
        let mut s = raw(Back, 1);
        s.allies[1].stats.speed = 500.;
        let mut b = build(150702, 0.);
        b.eidolons = rank;
        let r = simulate(&install(s, b, 1), 42).unwrap();
        close(loss(&r, UnitId(3)), expected);
    }
}

#[test]
fn an_extra_nihility_changes_the_ultimate_bonus_and_e2_adds_follow_up_bonus() {
    use battle_core::{elements::DamageElement, expression::Expression};
    for (partner, eidolon, expected) in [(false, 0, 22.5), (true, 0, 33.75), (true, 2, 54.)] {
        let mut s = raw(Front, 1);
        s.mechanics.currency_wars.clear();
        let c = |value| Expression::Constant { value };
        let mut u = action(
            "ally.ultimate",
            vec![Effect::ElementalDamage {
                scale: Scale::Attack,
                ratio: c(0.),
                flat: c(10.),
                element: DamageElement::Fixed {
                    element: Element::Fire,
                },
                attack_type: AttackType::Ultimate,
                can_crit: false,
                target: Target::AllEnemies,
            }],
        );
        u.kind = ActionKind::Ultimate;
        u.energy_cost = 100.;
        s.allies[1].initial_energy = 100.;
        s.allies[1].actions.push(u);
        let mut m = build(1507, 160.);
        m.traces.b3 = true;
        m.eidolons = eidolon;
        let mut lineup = vec![m];
        if partner {
            let mut k = build(1005, 0.);
            k.owner = UnitId(2);
            lineup.push(k);
        }
        s.install_lineup_with_fixed_allies(&lineup, TeamBuild::default())
            .unwrap();
        s.max_actions = 2;
        let r = play(&s, &[U, (1, ActionKind::Ultimate, None)]);
        close(loss(&r, UnitId(3)), expected);
    }
}
#[test]
fn five_character_cleanup_replays_both_rows_independent_of_build_order() {
    for row in [Front, Back] {
        let roles = [
            (UnitId(0), 140302, Front),
            (UnitId(1), 150702, row),
            (UnitId(2), 140902, if row == Front { Back } else { Front }),
            (UnitId(3), 604202, Back),
            (UnitId(4), 121502, Back),
        ];
        let make = |reverse| {
            let mut s = super::quantum_scene(
                roles
                    .iter()
                    .map(|&(id, _, r)| (unit(id, 100.), r))
                    .collect(),
                3,
            );
            for f in &mut s.waves[0] {
                f.initial_hp = 1e9;
                f.stats.max_hp = 1e9;
                f.stats.speed = 80.;
                f.actions = vec![action("sweep", vec![damage(5., Target::AllEnemies)])];
            }
            let mut builds = roles.map(|(id, num, _)| CharacterBuild::new(id, num));
            builds[0].equipment_ids = vec![1, 2];
            builds[4].equipment_ids = vec![3];
            if reverse {
                builds.reverse();
            }
            s.install_lineup_with_fixed_allies(
                &builds,
                TeamBuild {
                    level_base_attack: 100.,
                    ..Default::default()
                },
            )
            .unwrap();
            s.max_actions = 45;
            s
        };
        let s = make(false);
        let reversed = make(true);
        for seed in [1, 42, 123] {
            let r = simulate(&s, seed).unwrap();
            assert_eq!(r.actions, 45);
            assert!(state(&r, UnitId(5)).hp < 1e9);
            assert_eq!(
                format!("{r:?}"),
                format!("{:?}", simulate(&reversed, seed).unwrap())
            );
        }
    }
}

#[test]
fn reaching_full_energy_cleanses_both_control_and_debuff() {
    for enabled in [false, true] {
        let mut s = raw(Front, 1);
        s.waves[0][0].stats.speed = 110.;
        let effects =
            [("stun", StatusKind::Control), ("weak", StatusKind::Debuff)].map(|(name, kind)| {
                timed_status(&mut s, name, kind, 3, &[], None, Target::AllEnemies).unwrap()
            });
        s.waves[0][0].actions = vec![action("curse", effects.into())];
        let mut b = build(1507, 140.);
        b.traces.b1 = enabled;
        let r = simulate(&install(s, b, 2), 42).unwrap();
        close(state(&r, UnitId(0)).energy, 160.);
        for id in ["cw/status/weak", "cw/status/stun"] {
            assert_eq!(
                state(&r, UnitId(0)).modifiers.iter().any(|m| m.id == id),
                !enabled
            );
        }
    }
}
#[test]
fn overflow_when_already_full_is_preserved_once() {
    let mut s = raw(Front, 1);
    s.allies[1].stats.speed = 125.;
    s.allies[1].actions = vec![action(
        "battery",
        vec![Effect::Energy {
            target: Target::AllAllies,
            amount: 33.,
        }],
    )];
    let mut b = build(1507, 160.);
    b.traces.b1 = true;
    let r = play(&install(s, b, 2), &[A, U]);
    close(state(&r, UnitId(0)).energy, 38.);
}
#[test]
fn first_eidolon_extends_zone_past_original_expiry_after_a_follow_up() {
    for (rank, hp) in [(0, 700.), (1, 600.)] {
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 65.;
        s.allies[1].stats.speed = 60.;
        let mut b = build(1507, 160.);
        b.eidolons = rank;
        let mut s = install(s, b, 3);
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("blade_sp.charge".into(), 9.);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(0)).hp, hp);
    }
}
#[test]
fn tied_equipment_prefers_formation_order_over_build_order() {
    for reverse in [true, false] {
        let mut s = raw(Front, 1);
        s.allies[1].actions.clear();
        let mut m = build(150702, 0.);
        m.equipment_ids = vec![1];
        let mut t = build(1403, 0.);
        t.owner = UnitId(1);
        t.equipment_ids = vec![2];
        let mut builds = [m, t];
        if reverse {
            builds.reverse();
        }
        s.install_lineup_with_fixed_allies(&builds, TeamBuild::default())
            .unwrap();
        let r = play(&s, &[B]);
        let dmg = loss(&r, UnitId(3));
        close(dmg, (500. + 1440.) * 1.6 * 1.75);
    }
}
#[test]
fn sixth_eidolon_skill_adds_one_extra_charge_in_the_back_row() {
    for rank in [5, 6] {
        let mut b = build(150702, 0.);
        b.eidolons = rank;
        let r = simulate(&install(raw(Back, 1), b, 1), 42).unwrap();
        let charge = &state(&r, UnitId(0)).dynamic_values[&"blade_sp.back.charge".into()];
        close(*charge, if rank == 5 { 1. } else { 2. });
    }
}

#[test]
fn back_follow_up_resumes_at_its_own_threshold_after_unlock() {
    for (rank, threshold) in [(0, 9.), (2, 7.)] {
        let mut b = build(150702, 0.);
        b.eidolons = rank;
        let mut s = raw(Back, 1);
        s.allies[1].stats.speed = 550.;
        let mut s = install(s, b, 6);
        s.max_av = 21.;
        let key = "blade_sp.back.charge";
        s.mechanics
            .dynamic_values
            .get_mut(&UnitId(0))
            .unwrap()
            .insert(key.into(), threshold - 1.);
        super::block_follow_until(&mut s, UnitId(0), BattleEvent::BattleStart, None, UnitId(1));
        let r = simulate(&s, 42).unwrap();
        // 队友攻击后立即解控。自身追击贡献下一轮的一层。
        assert_eq!(r.actions, 2);
        close(state(&r, UnitId(0)).dynamic_values[&key.into()], 1.);
    }
}

#[test]
fn phasing_the_only_enemy_does_not_drop_a_ready_zone_follow_up() {
    for id in [1507, 150702] {
        let mut s = raw(Front, 1);
        s.allies[1].stats.speed = 150.;
        super::phase_first_enemy(&mut s, 1., false);
        let mut s = install(s, build(id, 160.), 4);
        s.max_av = 68.;
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert("blade_sp.charge".into(), 8.);
        let r = play(&s, &[U, A]);
        assert_eq!(r.actions, 3);
        close(
            state(&r, UnitId(0)).dynamic_values[&"blade_sp.charge".into()],
            1.,
        );
        assert!(state(&r, UnitId(3)).hp < 100000.);
    }
}

#[test]
fn zone_closes_for_restricted_holders_on_timeout_or_death_prevention() {
    for early in [false, true] {
        let mut s = raw(Front, 1);
        s.allies[0].stats.speed = 60.;
        s.allies[1].stats.speed = 1.;
        if early {
            s.waves[0][0].stats.speed = 150.;
            s.waves[0][0].actions = vec![action("lethal", vec![damage(1500., Target::AllEnemies)])];
        }
        let mut b = build(1507, 160.);
        b.eidolons = 1;
        b.traces.b3 = true;
        let mut s = install(s, b, 4);
        s.max_av = if early { 70. } else { 150. };
        for owner in [UnitId(1), UnitId(3)] {
            let hide = timed_status(
                &mut s,
                &format!("hide_{owner}"),
                StatusKind::Control,
                2,
                &[battle_core::modifiers::Property::Restrict(
                    Permission::Target,
                )],
                None,
                Target::SelfUnit,
            )
            .unwrap();
            s.mechanics.register_trigger(Trigger {
                subject: Some(EventId::Unit(UnitId(0))),
                ..Trigger::new(owner, BattleEvent::ActionEnd, vec![hide])
            });
        }
        let affected = [
            (UnitId(0), "blade_sp.zone"),
            (UnitId(1), "blade_sp.team"),
            (UnitId(3), "blade_sp.e1"),
        ];
        for (limit, active) in [(1, true), (4, false)] {
            s.max_actions = limit;
            let r = simulate(&s, 42).unwrap();
            for (target, id) in affected {
                assert_eq!(
                    state(&r, target).modifiers.iter().any(|m| m.id == id),
                    active,
                    "{target} {id} {early}"
                );
            }
            if early && !active {
                close(state(&r, UnitId(0)).hp, 500.);
            }
        }
    }
}

#[test]
fn removing_the_forged_sword_removes_both_the_buff_and_the_extra_hit() {
    let mut s = holder(1, false, 0., false);
    let sword = s
        .mechanics
        .modifier_definitions
        .keys()
        .find(|k| k.ends_with("/forge"))
        .unwrap()
        .clone();
    let basic = s.allies[1]
        .actions
        .iter_mut()
        .find(|a| a.kind == ActionKind::Basic)
        .unwrap();
    basic.effects.insert(
        0,
        Effect::RemoveModifier {
            id: sword,
            target: Target::SelfUnit,
            from_any_source: true,
        },
    );
    let r = play(&s, &[(1, ActionKind::Basic, Some(UnitId(4)))]);
    for (id, amount) in [(3, 150.), (4, 300.), (5, 150.)] {
        close(loss(&r, UnitId(id)), amount);
    }
}
