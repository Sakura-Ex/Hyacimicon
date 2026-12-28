//! 034 遐蝶。满级队伍、无暴击和幸运一击，用千点生命检查实扣、转化与连携。
use super::{build_at, enemy_loss, play, quantum_scene};
use crate::common::*;
use battle_core::{
    content::*,
    engine::{simulate, BattleSession},
    model::*,
};
use ActionKind::{Basic, Skill, Ultimate};
use BattleRow::{Back, Front};
const BASE: u32 = 1407;
const S2: u32 = 140702;

fn build(id: u32) -> CharacterBuild {
    let mut b = build_at(UnitId(0), id, Some(0.));
    b.levels.memosprite_skill = 6;
    b.levels.memosprite_talent = 6;
    b
}
fn raw(row: BattleRow, n: usize) -> Scenario {
    party(row, n, 2)
}
fn party(row: BattleRow, n: usize, size: usize) -> Scenario {
    let mut allies = vec![(unit(UnitId(0), 100.), row), (unit(UnitId(1), 1.), Front)];
    allies.extend((2..size).map(|i| (unit(UnitId(i), 1.), Back)));
    let mut s = quantum_scene(allies, n);
    for panel in &mut s.mechanics.currency_wars[2..] {
        *panel = CurrencyWarsPanel {
            row: Back,
            ..Default::default()
        };
    }
    s.ally_skill_points.initial = 3;
    for u in &mut s.allies {
        u.stats.level = 80;
    }
    for u in &s.allies[..2] {
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
    }
    s
}
fn install(mut s: Scenario, b: CharacterBuild) -> Scenario {
    if b.id == BASE {
        s.mechanics.currency_wars.clear();
    }
    s.install_lineup_with_fixed_allies(&[b], TeamBuild::default())
        .unwrap();
    s
}
fn buds(r: &BattleResult) -> f64 {
    let c = state(r, UnitId(0));
    c.ultimate_resource
        .unwrap_or_else(|| c.dynamic_values[&"castorice/newbud".into()])
}
fn heal(points: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio: 0.,
        flat: points,
        target: Target::SelfUnit,
    }
}
fn spend(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: Target::SelfUnit,
    }
}

#[test]
fn auto_uses_free_skill_and_prefers_lower_health_at_equal_width() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        let mut s = raw(row, 2);
        s.waves[0][1].initial_hp *= 0.2;
        s.ally_skill_points.initial = 0;
        let s = install(s, build(id));
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.ally_skill_points, 0);
        assert!(20000. - state(&r, UnitId(3)).hp > 100000. - state(&r, UnitId(2)).hp);
    }
}

#[test]
fn automatic_dragon_uses_claw_at_one_hp() {
    let mut s = install(raw(Front, 1), build(BASE));
    prime(&mut s, 34000.);
    s.max_actions = 2;
    s.waves[0][0].initial_hp = 1.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, UnitId(3)).hp, 34000.);
    assert!(!state(&r, UnitId(2)).alive);
}

#[test]
fn ordinary_skill_consumes_current_hp_and_counts_only_real_losses() {
    let mut s = party(Front, 4, 3);
    s.allies[1].initial_hp = 2.;
    s.allies[2].initial_hp = 1.;
    let s = install(s, build(BASE));
    close(s.mechanics.resources[&UnitId(0)].maximum, 34000.);
    let r = play(&s, &[(0, Skill, Some(UnitId(4)))]);
    close(state(&r, UnitId(0)).hp, 700.);
    close(state(&r, UnitId(1)).hp, 1.4);
    close(state(&r, UnitId(2)).hp, 1.);
    close(buds(&r), 10200. + 300.6);
    close(enemy_loss(&r, 1) / enemy_loss(&r, 0), 5. / 3.);
    close(enemy_loss(&r, 0), enemy_loss(&r, 2));
    close(enemy_loss(&r, 3), 0.);
}

#[test]
fn basic_and_skill_forks_do_not_share_newbud_or_party_costs() {
    let s = install(raw(Front, 2), build(BASE));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let _ = super::next_decision(&mut session);
    let fork = session.fork().unwrap();
    let skill = super::play_steps(&s, session, &[(0, Skill, Some(UnitId(2)))]);
    let basic = super::play_steps(&s, fork, &[(0, Basic, Some(UnitId(3)))]);
    close(buds(&skill), 10200. + 600.);
    close(buds(&basic), 10200.);
    close(state(&basic, UnitId(1)).hp, 1000.);
    close(enemy_loss(&basic, 0), 0.);
    close(enemy_loss(&basic, 1), 500.);
    assert_eq!(basic.ally_skill_points, 4);
    assert_eq!(skill.ally_skill_points, 3);
}

#[test]
fn healing_trace_caps_each_recipient_per_action_and_resets_next_action() {
    for trace in [false, true] {
        let mut s = raw(Front, 1);
        let a = &mut s.allies[1];
        a.stats.max_hp = 50000.;
        a.initial_hp = 1000.;
        a.stats.speed = 400.;
        a.actions = vec![action("twice", vec![heal(3000.), heal(3000.)])];
        s.max_actions = 2;
        let mut b = build(BASE);
        b.traces.b1 = trace;
        let r = simulate(&install(s, b), 42).unwrap();
        close(state(&r, UnitId(1)).hp, 13000.);
        close(buds(&r), 10200. + if trace { 2. * 4080. } else { 0. });
    }
}

#[test]
fn s2_front_uses_current_hp_and_its_own_three_star_blast_ratios() {
    for stars in 1..=3 {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Front, 4);
        s.allies[1].initial_hp = 600.;
        let s = install(s, b);
        close(s.mechanics.resources[&UnitId(0)].maximum, 120000.);
        let r = play(&s, &[(0, Skill, Some(UnitId(3)))]);
        close(state(&r, UnitId(0)).hp, 850.);
        close(state(&r, UnitId(1)).hp, 510.);
        close(buds(&r), 36000. + 240. * 2.2);
        close(enemy_loss(&r, 1) / enemy_loss(&r, 0), 1.5);
        close(enemy_loss(&r, 2), enemy_loss(&r, 0));
        close(enemy_loss(&r, 3), 0.);
    }
}

#[test]
fn s2_party_size_ignores_the_dragon_and_counts_each_participant_once() {
    for (size, mult) in [(2, 2.2), (4, 2.2), (5, 1.7), (6, 1.4), (7, 1.2), (8, 1.)] {
        for row in [Front, Back] {
            let mut s = party(row, 1, size);
            s.allies[1].stats.speed = 500.;
            s.allies[1].actions = vec![action("spend", vec![spend(0.1)])];
            let r = simulate(&install(s, build(S2)), 42).unwrap();
            close(
                buds(&r),
                if row == Front {
                    36000. + 100. * mult
                } else {
                    100. * mult
                },
            );
        }
    }
}

#[test]
fn back_skill_spends_only_front_health_and_does_not_require_player_input() {
    for (stars, speed) in [(1, 160.), (2, 200.), (3, 240.)] {
        let mut b = build(S2);
        b.stars = stars;
        let mut s = raw(Back, 3);
        s.allies[1].initial_hp = 800.;
        let s = install(s, b);
        assert!(s.mechanics.automatic_allies.contains(&UnitId(0)));
        let r = play(&s, &[]);
        close(state(&r, UnitId(0)).speed, speed);
        close(state(&r, UnitId(0)).hp, 1000.);
        close(state(&r, UnitId(1)).hp, 680.);
        close(buds(&r), 120. * 2.2);
        assert_eq!(r.ally_skill_points, 3);
        assert!(enemy_loss(&r, 1) > 0.);
    }
}

fn prime(s: &mut Scenario, points: f64) {
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("castorice/newbud".into(), points);
}

#[test]
fn world_level_changes_only_the_base_threshold() {
    for (world, level, expected) in [
        (4, 10, 2000.),
        (4, 40, 8500.),
        (5, 40, 34000.),
        (6, 80, 34000.),
    ] {
        let mut s = raw(Front, 1);
        s.mechanics.currency_wars.clear();
        s.allies[0].stats.level = level;
        s.allies[1].stats.level = 1;
        s.install_lineup_with_fixed_allies(
            &[build(BASE)],
            TeamBuild {
                world_level: Some(world),
                ..Default::default()
            },
        )
        .unwrap();
        close(s.mechanics.resources[&UnitId(0)].threshold, expected);
    }
}

#[test]
fn back_healing_and_costs_apply_only_to_the_front_and_wings_reinstall_the_dragon() {
    for tier in [0, 2, 4, 6, 8] {
        let mut s = raw(Back, 1);
        s.allies[1].stats.speed = 1000.;
        s.allies[1].initial_hp = 500.;
        s.allies[1].actions = vec![action("heal", vec![heal(100.)])];
        s.install_lineup_with_fixed_allies(
            &[build(S2)],
            TeamBuild {
                trait_status: vec![LineupTrait {
                    id: Some(200602),
                    members: tier,
                    active_threshold: tier,
                }],
                ..Default::default()
            },
        )
        .unwrap();
        let first = simulate(&s, 42).unwrap();
        close(buds(&first), 220.);
        let stacks = |r: &BattleResult| {
            state(r, UnitId(0))
                .dynamic_values
                .get(&"castorice/storm".into())
                .copied()
                .unwrap_or_default()
        };
        close(stacks(&first), if tier == 0 { 0. } else { 1. });
        prime(&mut s, 119900.);
        s.max_actions = 2;
        let r = simulate(&s, 42).unwrap();
        assert!(enemy_loss(&r, 0) > 0.);
        close(state(&r, UnitId(1)).hp, 1000.);
        close(stacks(&r), if tier == 0 { 0. } else { 2. });
        assert!(buds(&r) < 120000.);
    }
}

#[test]
fn back_rescue_is_once_per_battle_and_spends_the_star_specific_price() {
    for (stars, cost) in [(1, 50000.), (2, 30000.), (3, 10000.)] {
        let mut s = raw(Back, 1);
        s.waves[0][0].stats.speed = 1000.;
        s.waves[0][0].actions = vec![action("kill", vec![damage(5000., Target::AllEnemies)])];
        let mut b = build(S2);
        b.stars = stars;
        let mut s = install(s, b);
        prime(&mut s, 110000.);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, 1.);
        close(
            state(&r, UnitId(0)).dynamic_values[&"castorice/protection_used".into()],
            1.,
        );
        close(buds(&r), 110000. + 999. * 2.2 - cost);
        s.max_actions = 2;
        let twice = simulate(&s, 42).unwrap();
        close(state(&twice, UnitId(1)).hp, 0.);
    }
}

#[test]
fn both_s2_positions_mix_with_aglaea_and_replay_in_either_install_order() {
    for row in [Front, Back] {
        let mut s = raw(row, 3);
        super::add_elements(&mut s, &[battle_core::elements::Element::Thunder]);
        s.allies[1].stats.speed = 120.;
        s.mechanics.base_speed.insert(UnitId(1), 120.);
        s.allies[1].max_energy = 350.;
        for foe in &mut s.waves[0] {
            foe.stats.max_hp = 1e9;
            foe.initial_hp = 1e9;
        }
        s.max_actions = 18;
        let mut reverse = s.clone();
        let mut builds = [build(S2), CharacterBuild::new(UnitId(1), 140202)];
        builds[0].technique = true;
        builds[1].initial_energy = Some(350.);
        s.install_lineup(&builds, TeamBuild::default()).unwrap();
        builds.reverse();
        reverse
            .install_lineup(&builds, TeamBuild::default())
            .unwrap();
        assert_eq!(s.mechanics.memosprites.len(), 2);
        let r = simulate(&s, 42).unwrap();
        let other = simulate(&reverse, 42).unwrap();
        assert_eq!(r.actions, 18);
        for id in [UnitId(1), UnitId(0), UnitId(2), UnitId(3), UnitId(4)] {
            let (a, b) = (state(&r, id), state(&other, id));
            assert_eq!(a.dynamic_values, b.dynamic_values);
            close(a.hp, b.hp);
            close(a.energy, b.energy);
        }
        assert!(!state(&r, UnitId(1))
            .dynamic_values
            .contains_key(&"castorice/newbud".into()));
        assert!(!state(&r, UnitId(0))
            .dynamic_values
            .contains_key(&"aglaea.edge".into()));
        #[cfg(feature = "diagnostics")]
        {
            let saved: Scenario = serde_json::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
            assert_eq!(
                serde_json::to_value(&r).unwrap(),
                serde_json::to_value(simulate(&saved, 42).unwrap()).unwrap()
            );
        }
    }
}

#[test]
fn all_ranks_and_both_positions_survive_multiple_turns() {
    for (id, row) in [(BASE, Front), (S2, Front), (S2, Back)] {
        for rank in 0..=6 {
            let mut s = raw(row, 3);
            s.max_actions = 16;
            s.max_av = 1500.;
            s.allies[1].stats.speed = 120.;
            s.allies[1].actions = vec![action("restore", vec![heal(400.)])];
            let mut b = build(id);
            b.traces = Traces {
                b1: true,
                b2: true,
                b3: true,
            };
            b.eidolons = rank;
            b.technique = true;
            if id == S2 {
                b.stars = 1 + rank % 3;
            }
            let s = install(s, b);
            let r = simulate(&s, 42).unwrap();
            let again = simulate(&s, 42).unwrap();
            assert!(r.actions >= 3);
            assert!(enemy_loss(&r, 0) > 0.);
            close(buds(&r), buds(&again));
            assert_eq!(
                state(&r, UnitId(0)).dynamic_values,
                state(&again, UnitId(0)).dynamic_values
            );
        }
    }
}

fn cast(s: &Scenario) -> BattleSession<'_> {
    let mut battle = BattleSession::new(s, 42).unwrap();
    let d = super::next_decision(&mut battle);
    let ult = d
        .legal
        .iter()
        .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Ultimate)
        .unwrap()
        .clone();
    battle.submit(d.id, Some(ult)).unwrap();
    battle
}

fn dragon_input(session: &mut BattleSession<'_>, s: &Scenario, expected: &str, hp: f64) {
    let d = super::next_decision(session);
    let dragon = &s.mechanics.memosprites[0].unit;
    close(super::observed(&d, dragon.id).hp, hp);
    assert!(d
        .legal
        .iter()
        .all(|o| d.observation.units[o.actor].id == dragon.id));
    let actions = &dragon.actions;
    let chosen = d
        .legal
        .iter()
        .find(|o| actions[o.action].id == expected)
        .unwrap_or_else(|| panic!("{expected} absent from {:?} {:?}", d.point, d.legal))
        .clone();
    session.submit(d.id, Some(chosen)).unwrap();
}

#[test]
fn breath_sequence_can_stop_early_or_finish_without_granting_extra_turns() {
    use battle_core::engine::BattleStep;
    let mut s = install(raw(Front, 1), build(BASE));
    prime(&mut s, 34000.);
    s.max_actions = 2;
    let mut battle = cast(&s);
    dragon_input(&mut battle, &s, "castorice.dragon.breath", 34000.);
    let _ = super::next_decision(&mut battle);
    let mut early = battle.fork().unwrap();
    dragon_input(&mut early, &s, "castorice.dragon.claw", 25500.);
    assert!(matches!(early.advance().unwrap(), BattleStep::Finished(_)));
    let short = early.into_result().unwrap();
    close(state(&short, UnitId(3)).hp, 25500.);
    dragon_input(&mut battle, &s, "castorice.dragon.breath", 25500.);
    dragon_input(&mut battle, &s, "castorice.dragon.breath", 17000.);
    dragon_input(&mut battle, &s, "castorice.dragon.wings", 8500.);
    assert!(matches!(battle.advance().unwrap(), BattleStep::Finished(_)));
    let r = battle.into_result().unwrap();
    assert_eq!(r.actions, 2);
    close(r.elapsed_av, short.elapsed_av);
    assert!(enemy_loss(&r, 0) > enemy_loss(&short, 0));
    close(buds(&r), 0.);
}

#[test]
fn technique_starts_at_half_health_then_routes_party_loss_into_dragon() {
    let mut b = build(BASE);
    b.technique = true;
    let s = install(raw(Front, 1), b);
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let d = super::next_decision(&mut battle);
    for id in [UnitId(0), UnitId(1)] {
        close(super::observed(&d, id).hp, 600.);
    }
    close(super::observed(&d, UnitId(3)).hp, 17000. + 800.);
    assert_eq!(super::observed(&d, UnitId(0)).ultimate_resource, Some(0.));
}

#[test]
fn a_lethal_hit_cannot_fund_its_own_backline_protection() {
    for (balance, hp) in [(49999., 0.), (50000., 1.)] {
        let mut s = raw(Back, 1);
        s.waves[0][0].stats.speed = 1000.;
        s.waves[0][0].actions = vec![action("kill", vec![damage(5000., Target::AllEnemies)])];
        let mut s = install(s, build(S2));
        prime(&mut s, balance);
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, hp);
    }
}

#[test]
fn enhanced_skill_links_two_attackers_and_pays_the_party_cost_only_once() {
    for (id, max, cost) in [(BASE, 34000., 400.), (S2, 120000., 150.)] {
        let mut s = raw(Front, 2);
        s.allies[0].stats.speed = 180.;
        s.mechanics.base_speed.insert(UnitId(0), 180.);
        s.max_actions = 3;
        let mut s = install(s, build(id));
        prime(&mut s, max);
        for (owner, amount) in [(UnitId(0), 1.), (UnitId(4), 10.)] {
            let mut t = Trigger::new(
                UnitId(1),
                BattleEvent::AfterAttack,
                vec![Effect::Energy {
                    amount,
                    target: Target::SelfUnit,
                }],
            );
            t.subject = Some(owner.into());
            s.mechanics.triggers.push(t);
        }
        let mut battle = cast(&s);
        dragon_input(&mut battle, &s, "castorice.dragon.claw", max);
        let d = super::next_decision(&mut battle);
        assert!(!d
            .legal
            .iter()
            .any(|op| op.actor == 0 && s.allies[0].actions[op.action].id == "castorice.skill"));
        let r = super::play_steps(&s, battle, &[(0, Skill, None)]);
        for u in [UnitId(1), UnitId(0)] {
            close(state(&r, u).hp, 1000. - cost);
        }
        close(state(&r, UnitId(1)).energy, 21.);
        close(state(&r, UnitId(4)).hp, max);
        close(buds(&r), 0.);
        close(enemy_loss(&r, 0), enemy_loss(&r, 1));
        if id == S2 {
            close(
                state(&r, UnitId(0)).dynamic_values[&"castorice/overflow".into()],
                2. * cost,
            );
        }
    }
}

#[test]
fn e2_first_two_breaths_spend_ardor_before_dragon_hp() {
    let mut b = build(BASE);
    b.eidolons = 2;
    let mut s = install(raw(Front, 1), b);
    prime(&mut s, 34000.);
    s.max_actions = 5;
    let mut battle = cast(&s);
    let d = super::next_decision(&mut battle);
    if d.legal[0].actor == 0 {
        let op = d
            .legal
            .iter()
            .find(|op| s.allies[0].actions[op.action].kind == Basic)
            .unwrap()
            .clone();
        battle.submit_targeted(d.id, op, UnitId(2)).unwrap();
    }
    for hp in [34000., 34000., 34000., 25500.] {
        dragon_input(&mut battle, &s, "castorice.dragon.breath", hp);
    }
}

#[test]
fn allied_damage_is_paid_by_the_dragon_but_enemies_cannot_hit_it_directly() {
    let mut s = raw(Front, 1);
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(100., Target::AllEnemies)])];
    s.max_actions = 3;
    let mut s = install(s, build(BASE));
    prime(&mut s, 34000.);
    let mut battle = cast(&s);
    dragon_input(&mut battle, &s, "castorice.dragon.breath", 34000.);
    dragon_input(&mut battle, &s, "castorice.dragon.claw", 25500.);
    let r = super::play_steps(&s, battle, &[]);
    close(state(&r, UnitId(1)).hp, 900.);
    close(state(&r, UnitId(0)).hp, 900.);
    close(state(&r, UnitId(3)).hp, 25500. + 200.);
    close(buds(&r), 0.);
}

fn account_scene(avatar: u32, ready: Option<bool>) -> Scenario {
    global_scene(avatar, ready, false, false)
}

fn global_scene(avatar: u32, owned: Option<bool>, trial: bool, wars: bool) -> Scenario {
    let mut s = raw(Front, 1);
    if !wars {
        s.mechanics.currency_wars.clear();
    }
    s.waves[0][0].stats.speed = 300.;
    s.waves[0][0].actions = vec![action("sweep", vec![damage(2000., Target::AllEnemies)])];
    s.install_lineup_with_fixed_allies(
        &[if avatar == BASE {
            build(BASE)
        } else {
            build_at(UnitId(0), avatar, Some(0.))
        }],
        TeamBuild {
            castorice_global_ready: owned,
            castorice_trial: trial,
            ..Default::default()
        },
    )
    .unwrap();
    s
}

#[test]
fn account_rescue_covers_the_whole_lethal_action_even_without_castorice_in_party() {
    for (id, ready, protected) in [
        (1314, None, false),
        (1314, Some(true), true),
        (BASE, None, true),
        (BASE, Some(false), false),
    ] {
        let s = account_scene(id, ready);
        let r = simulate(&s, 42).unwrap();
        for target in [UnitId(0), UnitId(1)] {
            assert_eq!(
                state(&r, target).hp > 0.,
                protected,
                "avatar={id} ready={ready:?} target={target}"
            );
        }
    }
}

#[test]
fn back_dragon_adds_six_bounces_and_e6_adds_three_more() {
    let damage_at = |eidolons, hp| {
        let mut b = build(S2);
        b.eidolons = eidolons;
        let mut s = install(raw(Back, 1), b);
        s.waves[0][0].stats.max_hp = hp;
        s.waves[0][0].initial_hp = hp;
        prime(&mut s, 120000.);
        let r = simulate(&s, 42).unwrap();
        assert!(state(&r, UnitId(2))
            .modifiers
            .iter()
            .any(|m| m.id == "castorice.back.vulnerability"));
        hp - state(&r, UnitId(2)).hp
    };
    // 三、五魂独立增幅相同，六魂额外穿透 20%，弹射次数由六变九。
    close(damage_at(6, 1e6) / damage_at(5, 1e6), 1.5 * 1.2);
    // 十万血时第八、九段命中前已跨过一魂的 80% 血线。
    close(
        damage_at(6, 1e5) / damage_at(5, 1e5),
        (7. + 2. * 1.2) / 6. * 1.2,
    );
}

#[test]
fn s2_back_overhealing_is_recorded_even_on_a_full_target() {
    let mut s = raw(Back, 1);
    s.allies[1].stats.speed = 500.;
    s.allies[1].actions = vec![action("full", vec![heal(100.), heal(200.)])];
    let r = simulate(&install(s, build(S2)), 42).unwrap();
    close(buds(&r), 300. * 2.2);
    close(state(&r, UnitId(1)).hp, 1000.);
}

#[test]
fn mooncocoon_expires_on_second_turn_unless_healed() {
    for recover in [false, true] {
        let mut s = account_scene(1314, Some(true));
        s.allies[0].stats.speed = 1.;
        s.allies[1].stats.speed = 500.;
        s.allies[1].actions = vec![action(
            "wait",
            if recover { vec![heal(10.)] } else { vec![] },
        )];
        s.max_actions = 10;
        s.max_av = 61.;
        let r = simulate(&s, 42).unwrap();
        close(state(&r, UnitId(1)).hp, if recover { 21. } else { 0. });
    }
}

#[test]
fn third_dragon_turn_forces_breaths_even_after_two_claws() {
    let mut s = raw(Front, 1);
    s.allies[0].stats.speed = 10.;
    s.mechanics.base_speed.insert(UnitId(0), 10.);
    s.waves[0][0].stats.max_hp = 1e6;
    s.waves[0][0].initial_hp = 1e6;
    let mut s = install(s, build(BASE));
    prime(&mut s, 34000.);
    s.max_actions = 4;
    let mut battle = cast(&s);
    for _ in 0..2 {
        dragon_input(&mut battle, &s, "castorice.dragon.claw", 34000.);
    }
    for (i, hp) in [34000., 25500., 17000., 8500.].into_iter().enumerate() {
        let d = super::next_decision(&mut battle);
        assert_eq!(d.legal.len(), 1);
        dragon_input(
            &mut battle,
            &s,
            if i == 3 {
                "castorice.dragon.wings"
            } else {
                "castorice.dragon.breath"
            },
            hp,
        );
    }
    assert!(matches!(
        battle.advance().unwrap(),
        battle_core::engine::BattleStep::Finished(_)
    ));
    close(buds(&battle.into_result().unwrap()), 0.);
}

#[test]
fn account_ownership_or_an_active_trial_enables_global_rescue() {
    for (avatar, owned, trial, wars, expected) in [
        (BASE, false, true, false, true),
        (1314, false, true, false, false),
        (1314, true, false, false, true),
        (S2, false, false, true, false),
        (S2, false, true, true, true),
        (S2, true, false, true, true),
        (131402, false, true, true, false),
        (131402, true, false, true, true),
    ] {
        let s = global_scene(avatar, Some(owned), trial, wars);
        let r = simulate(&s, 42).unwrap();
        for id in [UnitId(1), UnitId(0)] {
            assert_eq!(
                state(&r, id).hp > 0.,
                expected,
                "{avatar} {owned} {trial} {id}"
            );
        }
    }
}

#[test]
fn dragon_exit_clears_domain_even_while_the_boss_awaits_phase_change() {
    let mut s = raw(Front, 1);
    super::phase_first_enemy(&mut s, 1., false);
    let mut s = install(s, build(BASE));
    prime(&mut s, 34000.);
    s.max_actions = 3;
    let r = simulate(&s, 42).unwrap();
    let boss = state(&r, UnitId(2));
    assert_eq!(boss.phase, 2);
    assert!(!boss
        .modifiers
        .iter()
        .any(|m| m.id == "castorice/resistance_down"));
}

#[test]
fn castorice_and_silver_wolf_follow_the_first_ready_party_slot() {
    for (c, w) in [(UnitId(0), UnitId(1)), (UnitId(1), UnitId(0))] {
        let mut s = super::elation_scene(
            vec![
                (unit(UnitId(0), 100.), Front),
                (unit(UnitId(1), 100.), Front),
            ],
            1,
            true,
        );
        for u in &mut s.allies {
            u.stats.level = 80;
        }
        let mut castorice = build(BASE);
        castorice.owner = c;
        let wolf = super::elation_build(w, 1506);
        s.install_lineup(&[castorice, wolf], super::elation_team(1.))
            .unwrap();
        let max = s.mechanics.resources[&c].maximum;
        s.mechanics
            .dynamic_values
            .get_mut(&c)
            .unwrap()
            .insert("castorice/newbud".into(), max);
        s.mechanics
            .dynamic_values
            .get_mut(&w)
            .unwrap()
            .insert("silver_wolf_999/score".into(), 60.);
        s.max_actions = 1;
        assert_eq!(s.mechanics.ultimate_priority[&w], 10);
        assert_eq!(s.mechanics.ultimate_priority[&c], 10);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let battle_core::engine::BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("expected simultaneous ultimates");
        };
        let ready: Vec<_> = d
            .legal
            .iter()
            .map(|op| d.observation.units[op.actor].id)
            .collect();
        assert_eq!(ready, [UnitId(0), UnitId(1)]);
        let r = simulate(&s, 42).unwrap();
        let remaining = state(&r, w).dynamic_values[&"silver_wolf_999/remain".into()];
        assert_eq!(remaining > 0., w == UnitId(0));
        close(
            state(&r, c).dynamic_values[&"castorice/newbud".into()],
            if c == UnitId(0) { 0. } else { max },
        );

        // 模型对照：第一位尚未就绪时，第二位应直接使用终结技。
        let first = s.mechanics.dynamic_values.get_mut(&UnitId(0)).unwrap();
        if c == UnitId(0) {
            first.insert("castorice/newbud".into(), 0.);
        } else {
            first.insert("silver_wolf_999/score".into(), 0.);
        }
        let r = simulate(&s, 42).unwrap();
        if c == UnitId(1) {
            close(state(&r, c).dynamic_values[&"castorice/newbud".into()], 0.);
        } else {
            close(
                state(&r, w).dynamic_values[&"silver_wolf_999/remain".into()],
                3.,
            );
        }
    }
}
