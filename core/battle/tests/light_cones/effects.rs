//! 按光锥编号验证装配和关键战斗时序。面板数据由测试独立提供。
#[path = "regression.rs"]
mod regression;
use super::common::*;
use battle_core::light_cones::{cone_effects, LIGHT_CONES};
use battle_core::{
    elements::{Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    model::*,
};

#[test]
fn named_ids_match_the_equipment_catalog() {
    assert!(LightConeId::new(0).is_none());
    assert!(LIGHT_CONES
        .iter()
        .map(|c| c.id)
        .eq(battle_core::light_cones::LIGHT_CONE_IDS.iter().copied()));
    for (id, number, name) in [
        (LightConeId::SWORDPLAY, 21010, "论剑"),
        (LightConeId::DANCE_DANCE_DANCE, 21018, "舞！舞！舞！"),
        (LightConeId::WE_WILL_MEET_AGAIN, 21029, "后会有期"),
    ] {
        assert_eq!(id.raw(), number);
        assert_eq!(LIGHT_CONES.iter().find(|c| c.id == id).unwrap().name, name);
    }
}

const OWNER: UnitId = UnitId(0);
const ALLY: UnitId = UnitId(1);
const FOE: UnitId = UnitId(2);

fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-5,
        "expected {expected}, got {actual}"
    )
}
fn equip(s: &mut Scenario, id: LightConeId, rank: u8, owner: UnitId) {
    let cone = LIGHT_CONES.iter().find(|c| c.id == id).unwrap();
    s.mechanics.battle_profiles.get_mut(&owner).unwrap().path = Some(cone.path);
    assert_eq!(
        s.install_light_cone(owner, id, rank),
        Ok(true),
        "{id}/{rank}"
    );
}

fn base() -> Scenario {
    let mut s = scenario(
        vec![unit(OWNER, 100.), unit(ALLY, 5.)],
        vec![vec![unit(FOE, 1.)]],
    );
    s.max_actions = 1;
    for id in [OWNER, ALLY] {
        s.mechanics.battle_profiles.insert(
            id,
            BattleProfile::new(
                1000 + id.0 as u32,
                Some(BattlePath::Hunt),
                Element::Physical,
            ),
        );
    }
    for u in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.base_attack.insert(u.id, u.stats.attack);
        s.mechanics.base_speed.insert(u.id, u.stats.speed);
        s.mechanics.base_defense.insert(u.id, u.stats.defense);
        s.mechanics.element_profiles.insert(
            u.id,
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
    s
}
fn scene(id: LightConeId) -> Scenario {
    let mut s = base();
    equip(&mut s, id, 1, OWNER);
    s
}
fn run(s: &Scenario) -> BattleResult {
    simulate(s, 42).unwrap()
}
fn strike() -> Effect {
    damage(100., Target::AllEnemies)
}
fn ultimate(s: &mut Scenario, effects: Vec<Effect>) {
    let u = &mut s.allies[0];
    u.initial_energy = u.max_energy;
    u.actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: u.max_energy,
        ..action("ult", effects)
    });
    s.mechanics.triggers.push(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::Request {
            kind: RequestKind::Ultimate,
            action: Some("ult".into()),
            target: Target::SelfUnit,
        }],
    ));
}

#[test]
fn team_energy_and_healing_keep_caster_and_recipient_separate() {
    for (id, kind, amount) in [
        (LightConeId::FINE_FRUIT, ActionKind::Basic, 6.),
        (LightConeId::SHARED_FEELING, ActionKind::Skill, 2.),
        (LightConeId::SHARED_FEELING, ActionKind::Basic, 0.),
    ] {
        let mut s = scene(id);
        s.allies[0].actions[0].kind = kind;
        let r = run(&s);
        for who in [OWNER, ALLY] {
            close(state(&r, who).energy, amount)
        }
    }
    for (id, hp0, hp1) in [
        (LightConeId::WE_ARE_WILDFIRE, 440., 1300.),
        (LightConeId::WARMTH_SHORTENS_COLD_NIGHTS, 220., 1040.),
    ] {
        let mut s = scene(id);
        s.allies[0].initial_hp = 200.;
        s.allies[1].stats.max_hp = 2000.;
        let r = run(&s);
        close(state(&r, OWNER).hp, hp0);
        close(state(&r, ALLY).hp, hp1);
    }
}

#[test]
fn break_listeners_distinguish_attacker_from_broken_target() {
    for source in [0, 1] {
        let mut s = scene(LightConeId::PIONEERING);
        s.allies[0].initial_hp = 500.;
        s.allies[source].stats.speed = 200.;
        s.allies[source].actions = vec![action(
            "break",
            vec![Effect::Toughness {
                amount: 10.,
                target: Target::AllEnemies,
            }],
        )];
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.toughness.insert(FOE, 10.);
        let r = run(&s);
        close(state(&r, OWNER).hp, if source == 0 { 620. } else { 500. });
    }
}

#[test]
fn basic_cost_updates_the_next_turn_and_attack_stacks_cover_the_first_hit() {
    let mut s = scene(LightConeId::MULTIPLICATION);
    s.max_actions = 2;
    close(run(&s).elapsed_av, 188.);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    close(run(&s).elapsed_av, 200.);
    let mut s = scene(LightConeId::ON_THE_FALL_OF_AN_AEON);
    s.allies[0].actions = vec![action(
        "test",
        vec![
            Effect::AttackInstance {
                effects: vec![Effect::Damage {
                    scale: Scale::Attack,
                    ratio: 1.,
                    flat: 0.,
                    hits: 1,
                    can_crit: false,
                    target: Target::AllEnemies
                }]
            };
            5
        ],
    )];
    let r = run(&s);
    close(
        state(&r, FOE).hp,
        1000. - 50. - 0.8 * (1. + 2. + 3. + 4. + 4.),
    );
}

#[test]
fn ultimate_damage_and_healing_windows_expire_after_the_action() {
    let mut s = scene(LightConeId::POST_OP_CONVERSATION);
    s.allies[0].initial_hp = 100.;
    let heal = Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 100.,
        target: Target::SelfUnit,
    };
    s.allies[0].actions = vec![action("basic", vec![heal.clone()])];
    ultimate(&mut s, vec![heal]);
    s.max_actions = 2;
    close(state(&run(&s), OWNER).hp, 312.);
    let mut s = scene(LightConeId::AN_INSTANT_BEFORE_A_GAZE);
    s.allies[0].max_energy = 300.;
    ultimate(
        &mut s,
        vec![Effect::ElementalDamage {
            attack_type: AttackType::Ultimate,
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 100. },
            element: battle_core::elements::DamageElement::Fixed {
                element: Element::Physical,
            },
            can_crit: false,
            target: Target::AllEnemies,
        }],
    );
    near(state(&run(&s), FOE).hp, 1000. - 100. * (1. + 180. * 0.0036));
}

fn has(r: &BattleResult, who: UnitId, local: &str) -> bool {
    state(r, who)
        .modifiers
        .iter()
        .any(|m| m.id.ends_with(local))
}
fn pay(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio },
        minimum_hp: 1.,
        target: Target::SelfUnit,
    }
}

#[test]
fn actual_cost_controls_the_second_bonus_and_skill_point_refund() {
    for (hp, loss, damage) in [
        (1000., 600., 160.),
        (501., 500., 130.),
        (400., 399., 130.),
        (1., 0., 130.),
    ] {
        let mut s = scene(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH);
        s.allies[0].stats.max_hp = 10000.;
        s.allies[0].initial_hp = hp;
        s.allies[0].actions = vec![Action {
            kind: ActionKind::Skill,
            ..action("pay", vec![strike()])
        }];
        let result = run(&s);
        near(state(&result, OWNER).hp, hp - loss);
        near(state(&result, FOE).hp, 1000. - damage);
    }
    for (paid, expected) in [(139., 0), (140., 1), (280., 1)] {
        let mut s = scene(LightConeId::INTO_THE_UNREACHABLE_VEIL);
        s.allies[0].max_energy = 300.;
        ultimate(&mut s, vec![strike()]);
        s.allies[0].actions[1].energy_cost = paid;
        assert_eq!(run(&s).ally_skill_points, expected);
    }
}

#[test]
fn hp_change_heals_and_damage_share_charges() {
    let mut s = scene(LightConeId::SHE_ALREADY_SHUT_HER_EYES);
    s.allies[0].initial_hp = 500.;
    s.allies[1].initial_hp = 100.;
    s.allies[0].actions = vec![action("sacrifice", vec![pay(0.1), pay(0.1), strike()])];
    let r = run(&s);
    near(state(&r, OWNER).hp, 700.);
    near(state(&r, ALLY).hp, 820.);
    near(state(&r, FOE).hp, 891.);
    let mut s = scene(LightConeId::NINJA_RECORD_SOUND_HUNT);
    s.allies[0].actions = vec![action(
        "sacrifice",
        vec![
            pay(0.1),
            Effect::Heal {
                scale: Scale::MaxHp,
                ratio: 0.1,
                flat: 0.,
                target: Target::SelfUnit,
            },
        ],
    )];
    let r = run(&s);
    let mods = &state(&r, OWNER).modifiers;
    assert_eq!(mods.len(), 1);
    assert_eq!(mods[0].stacks, 1);
}

#[test]
fn lowest_hp_ratio_and_raw_hp_choose_different_allies() {
    for (id, hp0, hp1) in [
        (LightConeId::NIGHT_OF_FRIGHT, 300., 700.),
        (LightConeId::THOUGH_WORLDS_APART, 302., 501.),
    ] {
        let mut s = scene(id);
        s.allies[0].initial_hp = 300.;
        s.allies[1].stats.max_hp = 2000.;
        s.allies[1].initial_hp = 500.;
        ultimate(&mut s, vec![strike()]);
        let r = run(&s);
        near(state(&r, OWNER).hp, hp0);
        near(state(&r, ALLY).hp, hp1);
        if id == LightConeId::NIGHT_OF_FRIGHT {
            assert!(!has(&r, OWNER, "layers"));
            assert!(has(&r, ALLY, "layers"));
        } else {
            near(state(&r, FOE).hp, 876.);
        }
    }
}

#[test]
fn repeated_kill_does_not_heal_until_next_owner_turn_ends() {
    let mut s = scene(LightConeId::SOMETHING_IRREPLACEABLE);
    s.waves[0].push(unit(UnitId(3), 1.));
    s.waves[0].push(unit(UnitId(4), 1.));
    for u in &mut s.waves[0][..2] {
        u.initial_hp = 1.;
    }
    s.allies[0].initial_hp = 500.;
    s.allies[0].actions = vec![action("strike", vec![strike()])];
    let r = run(&s);
    near(state(&r, OWNER).hp, 500.8);
    assert!(has(&r, OWNER, "irreplaceable"));
    s.max_actions = 10;
    s.max_av = 201.;
    assert!(!has(&run(&s), OWNER, "irreplaceable"));
}

#[test]
fn two_basics_after_an_ultimate_advance_exactly_once() {
    let mut s = scene(LightConeId::NINJUTSU_INSCRIPTION_DAZZLING_EVILBREAKER);
    ultimate(&mut s, vec![strike()]);
    s.max_actions = 5;
    near(run(&s).elapsed_av, 350.);
}

use battle_core::mechanics::attributes::{Attribute as A, Read};
fn sample(key: &str, stat: A) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Attribute {
            stat,
            read: Read::Total,
        },
        target: Target::SelfUnit,
    }
}
fn get(r: &BattleResult, u: UnitId, key: &str) -> f64 {
    state(r, u).dynamic_values[&battle_core::variables::ValueKey::from(key)]
}
fn shield(target: Target) -> Effect {
    Effect::Shield {
        scale: Scale::MaxHp,
        ratio: 0.,
        flat: 100.,
        max_total: 2000.,
        duration_turns: 2,
        target,
    }
}

#[test]
fn hp_and_punchline_ranges_switch_on_the_correct_side_of_the_boundary() {
    for (id, stat, before, after, threshold) in [
        (LightConeId::AMBER, A::Defense, 150., 166., 500.),
        (LightConeId::MUTUAL_DEMISE, A::CritRate, 0., 0.12, 800.),
    ] {
        let mut s = scene(id);
        s.allies[0].initial_hp = threshold;
        s.allies[0].stats.defense = 150.;
        s.mechanics.base_defense.insert(OWNER, 100.);
        s.allies[0].actions = vec![action(
            "spend",
            vec![
                sample("before", stat),
                pay(0.001),
                sample("after", stat),
                Effect::Heal {
                    scale: Scale::MaxHp,
                    ratio: 0.,
                    flat: 1.,
                    target: Target::SelfUnit,
                },
                sample("restored", stat),
            ],
        )];
        let r = run(&s);
        near(get(&r, OWNER, "before"), before);
        near(get(&r, OWNER, "after"), after);
        near(get(&r, OWNER, "restored"), before);
    }
    let mut s = scene(LightConeId::LINGERING_TEAR);
    s.allies[0].actions = vec![action(
        "points",
        vec![
            Effect::GainPunchlines { amount: 9. },
            sample("before", A::CritDamage),
            Effect::GainPunchlines { amount: 1. },
            sample("after", A::CritDamage),
        ],
    )];
    let r = run(&s);
    near(get(&r, OWNER, "before"), 1.);
    near(get(&r, OWNER, "after"), 1.2);
}

#[test]
fn field_counts_change_between_attacks_and_do_not_count_shield_layers() {
    for (id, stat, a, b) in [
        (LightConeId::ONLY_SILENCE_REMAINS, A::CritRate, 0., 0.12),
        (LightConeId::NIGHT_ON_THE_MILKY_WAY, A::Attack, 12.7, 11.8),
    ] {
        let mut s = scene(id);
        s.waves[0].extend([unit(UnitId(3), 1.), unit(UnitId(4), 1.)]);
        s.waves[0][2].initial_hp = 1.;
        s.allies[0].actions = vec![action(
            "aoe",
            vec![sample("before", stat), strike(), sample("after", stat)],
        )];
        let r = run(&s);
        near(get(&r, OWNER, "before"), a);
        near(get(&r, OWNER, "after"), b);
    }
    let mut s = scene(LightConeId::CONCERT_FOR_TWO);
    s.allies[0].actions = vec![action(
        "protect",
        vec![
            strike(),
            shield(Target::SelfUnit),
            shield(Target::SelfUnit),
            strike(),
            shield(Target::AllAllies),
            strike(),
        ],
    )];
    near(state(&run(&s), FOE).hp, 688.);
}

#[test]
fn team_thresholds_follow_each_recipient() {
    for id in [
        LightConeId::JOURNEY_FOREVER_PEACEFUL,
        LightConeId::UNTO_TOMORROWS_MORROW,
    ] {
        let mut s = scene(id);
        s.max_actions = 2;
        s.allies[1].stats.speed = 90.;
        s.allies[0].initial_hp = 499.;
        s.allies[1].initial_hp = 500.;
        let effects = if id == LightConeId::JOURNEY_FOREVER_PEACEFUL {
            vec![strike(), shield(Target::AllAllies)]
        } else {
            vec![strike()]
        };
        s.allies[0].actions = vec![action("first", effects)];
        s.allies[1].actions = vec![action("second", vec![strike()])];
        let r = run(&s);
        near(state(&r, FOE).hp, 788.);
        if id == LightConeId::JOURNEY_FOREVER_PEACEFUL {
            near(state(&r, ALLY).shield, 112.)
        }
    }
    for (defense, bonus) in [(99., 0.), (100., 0.008), (999., 0.072), (9000., 0.32)] {
        let mut s = scene(LightConeId::DESTINYS_THREADS_FOREWOVEN);
        s.allies[0].stats.defense = defense;
        s.allies[0].actions = vec![action("read", vec![sample("bonus", A::DamageBonus)])];
        near(get(&run(&s), OWNER, "bonus"), bonus);
    }
}

#[test]
fn shield_is_created_after_the_attack_and_expires_independently_of_cooldown() {
    let mut s = scene(LightConeId::TEXTURE_OF_MEMORIES);
    s.waves[0][0].stats.speed = 180.;
    s.waves[0][0].actions = vec![action("attack", vec![strike()])];
    let r = run(&s);
    near(state(&r, OWNER).hp, 900.);
    near(state(&r, OWNER).shield, 160.);
    near(state(&r, OWNER).damage_reduction, 0.12);
    s.max_actions = 4;
    let r = run(&s);
    near(state(&r, OWNER).shield, 0.);
    near(state(&r, OWNER).damage_reduction, 0.);
    near(state(&r, OWNER).hp, 884.);
}

fn elemental(kind: AttackType, flat: f64, target: Target) -> Effect {
    Effect::ElementalDamage {
        attack_type: kind,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: flat },
        element: battle_core::elements::DamageElement::Fixed {
            element: Element::Physical,
        },
        can_crit: false,
        target,
    }
}
fn pursue() -> Effect {
    elemental(AttackType::Insert, 100., Target::AllEnemies)
}
#[test]
fn all_registered_ranks_install_and_run_a_mixed_battle() {
    let mut failures = vec![];
    let ids = battle_core::light_cones::LIGHT_CONE_IDS;
    assert!(ids.windows(2).all(|a| a[0] < a[1]));
    for &id in ids {
        for rank in [0, 6] {
            assert!(cone_effects(id, rank).is_none(), "{id}/{rank}")
        }
        for rank in 1..=5 {
            let mut s = base();
            equip(&mut s, id, rank, OWNER);
            s.max_actions = 6;
            s.allies[0].stats.defense = 100.;
            s.mechanics.base_defense.insert(OWNER, 100.);
            s.allies[0].initial_hp = 600.;
            s.allies[0].stats.crit_rate = 1.;
            s.allies[1].stats.speed = 70.;
            s.waves[0][0].stats.speed = 95.;
            s.waves[0][0].actions = vec![action("answer", vec![strike()])];
            s.waves[0][0].stats.max_hp = 10000.;
            s.waves[0][0].initial_hp = 10000.;
            s.mechanics
                .natural_weaknesses
                .insert(FOE, vec![Element::Physical]);
            let kind = if rank % 2 == 0 {
                ActionKind::Skill
            } else {
                ActionKind::Basic
            };
            s.allies[0].actions = vec![Action {
                kind,
                ..action(
                    "mixed",
                    vec![
                        shield(Target::AllAllies),
                        pay(0.04),
                        Effect::Heal {
                            scale: Scale::MaxHp,
                            ratio: 0.01,
                            flat: 0.,
                            target: Target::AllAllies,
                        },
                        strike(),
                        pursue(),
                    ],
                )
            }];
            ultimate(&mut s, vec![strike()]);
            match simulate(&s, 103) {
                Err(msg) => failures.push(format!("{id}/{rank} {msg}")),
                Ok(result) => assert!(result.elapsed_av.is_finite(), "{id}/{rank}"),
            }
        }
    }
    assert!(failures.is_empty(), "{}", failures.join("\n"));
}

fn stack_count(r: &BattleResult, who: UnitId, suffix: &str) -> u32 {
    state(r, who)
        .modifiers
        .iter()
        .filter(|m| m.id.ends_with(suffix))
        .map(|m| m.stacks)
        .sum()
}
fn grant(s: &mut Scenario, stat: A, value: f64, who: UnitId) {
    use battle_core::modifiers::*;
    let id = format!("panel.{stat:?}.{}", who.0);
    s.mechanics.modifier_definitions.insert(
        id.clone(),
        ModifierDefinition {
            lifetime: None,
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
            properties: vec![PropertyChange {
                property: Property::Bonus(stat),
                value: Expression::Constant { value },
            }],
        },
    );
    s.mechanics.triggers.push(Trigger::new(
        who,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id,
            stacks: Expression::Constant { value: 1. },
            target: Target::SelfUnit,
        }],
    ));
}

#[test]
fn first_hit_can_install_a_debuff_and_a_second_wearer_cannot_overwrite_ensnared() {
    let mut s = scene(LightConeId::RESOLUTION_SHINES_AS_PEARLS_OF_SWEAT);
    equip(
        &mut s,
        LightConeId::RESOLUTION_SHINES_AS_PEARLS_OF_SWEAT,
        5,
        ALLY,
    );
    grant(&mut s, A::EffectHit, 1., OWNER);
    s.allies[1].stats.speed = 90.;
    s.waves[0][0].stats.defense = 210.;
    for u in &mut s.allies {
        u.actions = vec![action("hit", vec![strike(), strike()])]
    }
    s.max_actions = 2;
    let r = run(&s);
    near(state(&r, FOE).hp, 1000. - 400. / 1.88);
    assert_eq!(stack_count(&r, FOE, "ensnared"), 1);
    assert_eq!(state(&r, FOE).modifiers[0].source, OWNER.into());
}

#[test]
fn each_attack_selects_one_unmarked_victim_and_turn_start_uses_real_energy() {
    let mut s = scene(LightConeId::INCESSANT_RAIN);
    s.waves[0].push(unit(UnitId(3), 1.));
    s.allies[0].actions = vec![action(
        "split",
        vec![
            Effect::AttackInstance {
                effects: vec![strike(), strike()],
            },
            Effect::AttackInstance {
                effects: vec![strike()],
            },
        ],
    )];
    let r = run(&s);
    for id in [FOE, UnitId(3)] {
        assert!(has(&r, id, "aether"))
    }
    for (initial, receive) in [(49., 57.), (50., 50.)] {
        let mut s = scene(LightConeId::QUID_PRO_QUO);
        s.allies[1].initial_energy = initial;
        let r = run(&s);
        near(state(&r, OWNER).energy, 0.);
        near(state(&r, ALLY).energy, receive);
    }
}

#[test]
fn defense_based_burn_ticks_on_the_attacker_and_not_on_the_holder() {
    let mut s = scene(LightConeId::TREND_OF_THE_UNIVERSAL_MARKET);
    s.waves[0][0].stats.speed = 105.;
    s.allies[0].stats.defense = 250.;
    s.waves[0][0].actions = vec![action("attack", vec![strike()])];
    s.max_actions = 3;
    let r = run(&s);
    assert!(has(&r, FOE, "burn"));
    assert!(!has(&r, OWNER, "burn"));
    near(state(&r, FOE).hp, 900.);
}

#[test]
fn follow_up_debuffs_use_the_right_side_of_the_hit() {
    for (id, loss, mark) in [
        (LightConeId::INHERENTLY_UNJUST_DESTINY, 220., "exposed"),
        (LightConeId::WORRISOME_BLISSFUL, 260., "tame"),
        (LightConeId::ALONG_THE_PASSING_SHORE, 248., "mirage"),
    ] {
        let mut s = scene(id);
        s.allies[0].actions = vec![action("follow", vec![pursue(), pursue()])];
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - loss);
        assert_eq!(stack_count(&r, FOE, mark), 1, "{id}");
    }
    let mut s = scene(LightConeId::I_VENTURE_FORTH_TO_HUNT);
    s.allies[0].actions = vec![action(
        "follow",
        vec![
            Effect::AttackInstance {
                effects: vec![pursue(), pursue()],
            },
            Effect::AttackInstance {
                effects: vec![pursue()],
            },
        ],
    )];
    assert_eq!(stack_count(&run(&s), OWNER, "stream"), 2);
    s.max_av = 101.;
    s.max_actions = 10;
    assert_eq!(stack_count(&run(&s), OWNER, "stream"), 1);
}
#[test]
fn a_live_crit_damage_conversion_uses_whole_steps_and_stops_at_the_cap() {
    for (crit, expected) in [
        (1.2, 100.),
        (1.399, 100.),
        (1.4 - 3e-11, 100.),
        (1.4 - 5e-12, 112.),
        (1.4, 112.),
        (1.8, 136.),
        (3.2, 148.),
    ] {
        let mut s = scene(LightConeId::YET_HOPE_IS_PRICELESS);
        s.allies[0].stats.crit_damage = crit;
        s.allies[0].actions = vec![action("hit", vec![pursue()])];
        near(state(&run(&s), FOE).hp, 1000. - expected);
    }
    for (energy, expected) in [(100., 1.1), (129., 1.1), (130., 1.103), (900., 1.208)] {
        let mut s = scene(LightConeId::UNTIL_THE_FLOWERS_BLOOM_AGAIN);
        s.allies[0].max_energy = energy;
        s.allies[0].actions = vec![action("test", vec![sample("regen", A::EnergyRegenRate)])];
        near(get(&run(&s), OWNER, "regen"), expected);
    }
}

#[test]
fn break_takes_pre_hit_vulnerability_and_filters_source() {
    for (id, modifier) in [
        (LightConeId::WHEREABOUTS_SHOULD_DREAMS_REST, 1.24),
        (LightConeId::LONG_ROAD_LEADS_HOME, 1.18),
        (LightConeId::SAILING_TOWARDS_A_SECOND_LIFE, 1.),
        (LightConeId::IN_PURSUIT_OF_THE_WIND, 1.16),
    ] {
        let mut s = scene(id);
        s.mechanics
            .natural_weaknesses
            .insert(FOE, vec![Element::Fire]);
        s.mechanics.toughness.insert(FOE, 10.);
        s.mechanics.max_toughness.insert(FOE, 10.);
        s.waves[0][0].stats.toughness_broken = false;
        s.allies[0].actions = vec![action(
            "break",
            vec![Effect::ElementalToughness {
                amount: 10.,
                element: Element::Fire,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage: BreakDamage {
                    level_multiplier: 100.,
                    break_effect: 0.,
                    stance_unit: 10.,
                },
                target: Target::AllEnemies,
            }],
        )];
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - 150. * modifier);
    }
}

#[test]
fn restoration_counts_overflow_and_flame_refresh_excludes_the_wearer() {
    for (gain, remaining, flames) in [(3, 3., 3.), (4, 4., 0.), (5, 4., 0.)] {
        let mut s = scene(LightConeId::EARTHLY_ESCAPADE);
        s.ally_skill_points.initial = 5;
        s.allies[0].actions[0].sp_gain = gain;
        let r = run(&s);
        assert_eq!(r.ally_skill_points, 5);
        assert!(!has(&r, OWNER, "aura") && has(&r, ALLY, "aura"));
        near(get(&r, OWNER, "cone.23021.left"), remaining);
        near(get(&r, OWNER, "cone.23021.flames"), flames);
    }
}
#[test]
fn refresh_and_expiry_follow_the_wearers_turns() {
    let mut s = scene(LightConeId::IF_TIME_WERE_A_FLOWER);
    s.max_actions = 3;
    let r = run(&s);
    near(state(&r, OWNER).energy, 21.);
    assert!(!has(&r, ALLY, "aura"));
    s.allies[0].actions = vec![action("follow", vec![pursue()])];
    let r = run(&s);
    near(state(&r, OWNER).energy, 57.);
    assert!(has(&r, OWNER, "aura") && has(&r, ALLY, "aura"));
    near(get(&r, OWNER, "cone.23038.left"), 2.);
    let mut s = scene(LightConeId::THE_FINALE_OF_A_LIE);
    s.allies[0].actions = vec![action(
        "burst",
        vec![
            Effect::AttackInstance {
                effects: vec![pursue(), pursue()]
            };
            4
        ],
    )];
    let r = run(&s);
    near(get(&r, OWNER, "cone.23056.count"), 0.);
    near(state(&r, FOE).hp, 40.);
}
#[test]
fn four_points_must_be_paid_in_one_turn_and_aura_precedes_skill_damage() {
    for cost in [3, 4] {
        let mut s = scene(LightConeId::FLICKERING_STARS);
        s.ally_skill_points.initial = 5;
        s.allies[0].actions = vec![Action {
            kind: ActionKind::Skill,
            sp_cost: cost,
            ..action(
                "skill",
                vec![elemental(AttackType::Direct, 100., Target::AllEnemies)],
            )
        }];
        let r = run(&s);
        assert_eq!(has(&r, ALLY, "aura"), cost == 4);
        near(state(&r, FOE).hp, if cost == 4 { 828. } else { 900. });
    }
}
#[test]
fn paid_energy_uses_actual_cost_and_caps_the_bonus() {
    for (cost, expected) in [(100., 120.), (400., 172.)] {
        let mut s = scene(LightConeId::I_AM_AS_YOU_BEHOLD);
        s.allies[0].max_energy = 400.;
        ultimate(
            &mut s,
            vec![elemental(AttackType::Ultimate, 100., Target::AllEnemies)],
        );
        s.allies[0].actions[1].energy_cost = cost;
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - expected);
        assert!(has(&r, ALLY, "aura"));
    }
}
#[test]
fn wave_start_refills_only_once_across_two_wearers_and_rearms_next_wave() {
    let mut s = scene(LightConeId::PAST_SELF_IN_MIRROR);
    equip(&mut s, LightConeId::PAST_SELF_IN_MIRROR, 1, ALLY);
    let r = run(&s);
    for u in [OWNER, ALLY] {
        near(state(&r, u).energy, 10.)
    }
    s.max_actions = 2;
    s.allies[0].actions = vec![action("kill", vec![strike()])];
    s.waves[0][0].initial_hp = 1.;
    s.waves.push(vec![unit(UnitId(3), 1.)]);
    let r = run(&s);
    for u in [OWNER, ALLY] {
        near(state(&r, u).energy, 20.)
    }
}
#[test]
fn offensive_and_support_ultimates_use_different_branches() {
    for support in [false, true] {
        let mut s = scene(LightConeId::BUT_THE_BATTLE_ISNT_OVER);
        ultimate(
            &mut s,
            vec![if support {
                shield(Target::AllAllies)
            } else {
                strike()
            }],
        );
        assert_eq!(run(&s).ally_skill_points, u8::from(support));
    }
    let s = scene(LightConeId::WHEN_SHE_DECIDED_TO_SEE);
    let r = run(&s);
    near(state(&r, OWNER).energy, 15.);
    assert!(has(&r, OWNER, "personal") && !has(&r, ALLY, "personal") && has(&r, ALLY, "aura"));
}
#[test]
fn next_action_relay_and_opening_speed_have_separate_recipients() {
    for id in [
        LightConeId::PAST_AND_FUTURE,
        LightConeId::BUT_THE_BATTLE_ISNT_OVER,
    ] {
        let mut s = scene(id);
        s.allies[0].actions[0].kind = ActionKind::Skill;
        let r = run(&s);
        assert!(has(&r, ALLY, "relay") && !has(&r, OWNER, "relay"));
    }
    let s = scene(LightConeId::RISE_AND_SING);
    let r = run(&s);
    near(r.elapsed_av, 10000. / 120. * 0.7);
    assert!(has(&r, ALLY, "aura"));
}

fn assist(s: &mut Scenario) {
    s.mechanics
        .ally_target_actions
        .insert(OWNER, vec!["assist".into()].into_iter().collect());
    s.allies[1].initial_hp = 100.;
    s.allies[0].actions = vec![Action {
        kind: ActionKind::Skill,
        ..action("assist", vec![shield(Target::AbilityTarget)])
    }];
}
#[test]
fn ally_cast_requires_a_single_friendly_recipient() {
    for (id, name) in [
        (LightConeId::A_GROUNDED_ASCENT, "hymn"),
        (LightConeId::EPOCH_ETCHED_IN_GOLDEN_BLOOD, "recipient"),
        (LightConeId::ELATION_BRIMMING_WITH_BLESSINGS, "recipient"),
        (LightConeId::UPON_THE_FIRST_ECHO_OF_AHA, "pierce"),
    ] {
        let mut s = scene(id);
        s.allies[0].actions = vec![Action {
            kind: ActionKind::Skill,
            ..action("all", vec![shield(Target::AllAllies)])
        }];
        assert!(!has(&run(&s), ALLY, name), "{id}");
        assist(&mut s);
        let r = run(&s);
        assert!(has(&r, ALLY, name), "{id}");
        if id == LightConeId::A_GROUNDED_ASCENT {
            near(state(&r, OWNER).energy, 6.);
            s.max_actions = 2;
            let r = run(&s);
            assert_eq!(stack_count(&r, ALLY, name), 2);
            assert_eq!(r.ally_skill_points, 1);
        }
    }
}

fn skill_then_basic(s: &mut Scenario, skill: Vec<Effect>, basic: Vec<Effect>) {
    s.ally_skill_points.initial = 1;
    s.allies[0].actions = vec![
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("skill", skill)
        },
        action("basic", basic),
    ];
}
fn second_enemy(s: &mut Scenario) -> UnitId {
    let other = UnitId(3);
    s.waves[0].push(unit(other, 1.));
    s.mechanics
        .element_profiles
        .insert(other, s.mechanics.element_profiles[&FOE].clone());
    other
}
#[test]
fn additional_damage_picks_one_actual_victim_and_fades_after_one_basic() {
    let mut s = scene(LightConeId::HIDDEN_SHADOW);
    skill_then_basic(&mut s, vec![strike()], vec![strike()]);
    s.max_actions = 3;
    let r = run(&s);
    near(state(&r, FOE).hp, 694.);
    let mut s = scene(LightConeId::WE_WILL_MEET_AGAIN);
    let other = second_enemy(&mut s);
    s.allies[0].actions = vec![action("aoe", vec![strike(), strike()])];
    let r = run(&s);
    near(state(&r, FOE).hp + state(&r, other).hp, 1595.2);
}
#[test]
fn duel_stacks_after_each_hit_and_drops_before_damaging_a_new_target() {
    let mut s = scene(LightConeId::SWORDPLAY);
    s.allies[0].actions = vec![action("repeat", vec![strike(); 7])];
    let r = run(&s);
    near(state(&r, FOE).hp, 1000. - 700. - 8. * 20.);
    assert_eq!(stack_count(&r, OWNER, "duel"), 5);
    let other = second_enemy(&mut s);
    s.allies[0].actions = vec![action("switch", vec![strike(), strike()])];
    let r = run(&s);
    for id in [FOE, other] {
        near(state(&r, id).hp, 800.)
    }
    assert_eq!(stack_count(&r, OWNER, "duel"), 1);
}
#[test]
fn ultimate_flat_bonus_uses_the_caster_defense_once_per_target() {
    let mut s = scene(LightConeId::THIS_IS_ME);
    s.allies[0].stats.defense = 100.;
    let other = second_enemy(&mut s);
    ultimate(
        &mut s,
        vec![elemental(AttackType::Ultimate, 100., Target::AllEnemies); 2],
    );
    let r = run(&s);
    for u in [FOE, other] {
        near(state(&r, u).hp, 740.);
        assert!(!has(&r, u, "struck") && !has(&r, u, "impact"))
    }
}
#[test]
fn hp_loss_uses_strict_single_payment_or_accumulated_incoming_attack() {
    for (payment, expected) in [(0.25, 500.), (0.26, 630.)] {
        let mut s = scene(LightConeId::FLAMES_AFAR);
        s.allies[0].actions = vec![action("pay", vec![pay(payment), pay(payment)])];
        let r = run(&s);
        near(state(&r, OWNER).hp, expected);
        assert_eq!(has(&r, OWNER, "flame"), payment > 0.25)
    }
    let mut s = scene(LightConeId::FLAMES_AFAR);
    s.waves[0][0].stats.speed = 120.;
    s.waves[0][0].actions = vec![action("incoming", vec![strike(); 3])];
    let r = run(&s);
    near(state(&r, OWNER).hp, 850.);
    assert!(has(&r, OWNER, "lock"));
}
#[test]
fn weakness_checks_distinct_targets_and_uses_the_wearers_element() {
    for element in [Element::Fire, Element::Physical] {
        let mut s = scene(LightConeId::THE_DAY_THE_COSMOS_FELL);
        let other = second_enemy(&mut s);
        s.mechanics
            .natural_weaknesses
            .insert(FOE, vec![Element::Physical]);
        s.mechanics.natural_weaknesses.insert(other, vec![element]);
        s.allies[0].actions = vec![action("aoe", vec![strike(), strike()])];
        assert_eq!(has(&run(&s), OWNER, "stars"), element == Element::Physical);
    }
}
#[test]
fn dream_covers_the_first_follow_up_and_all_of_its_hits() {
    let mut s = scene(LightConeId::BEFORE_DAWN);
    skill_then_basic(
        &mut s,
        vec![strike()],
        vec![
            Effect::AttackInstance {
                effects: vec![pursue(); 2]
            };
            2
        ],
    );
    s.max_actions = 2;
    let r = run(&s);
    near(state(&r, FOE).hp, 1000. - 118. - 2. * 148. - 2. * 100.);
    assert!(!has(&r, OWNER, "dream"));
}
#[test]
fn failed_crit_requires_a_basic_or_skill_and_cannot_refresh_during_cooldown() {
    let mut s = scene(LightConeId::SLEEP_LIKE_THE_DEAD);
    s.allies[0].actions = vec![action("hit", vec![strike()])];
    assert!(has(&run(&s), OWNER, "sleep"));
    s.max_actions = 2;
    assert!(!has(&run(&s), OWNER, "sleep"));
    s.max_actions = 3;
    assert!(!has(&run(&s), OWNER, "sleep"));
    s.max_actions = 4;
    assert!(has(&run(&s), OWNER, "sleep"));
    s.max_actions = 1;
    s.allies[0].actions[0].effects = vec![pursue()];
    assert!(!has(&run(&s), OWNER, "sleep"));
}
#[test]
fn raw_heal_including_overheal_converts_once_and_keeps_the_next_record() {
    let mut s = scene(LightConeId::TIME_WAITS_FOR_NO_ONE);
    let heal = Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 100.,
        target: Target::AllAllies,
    };
    s.allies[0].stats.damage_bonus = 1.;
    s.allies[0].actions = vec![action(
        "heal",
        vec![
            Effect::AttackInstance {
                effects: vec![heal, strike()]
            };
            2
        ],
    )];
    let r = run(&s);
    near(state(&r, FOE).hp, 528.);
    near(get(&r, OWNER, "cone.23013.total"), 200.);
    // 攻击和附伤分别读取目标防御，只有附伤指定物理属性，因此额外应用物理抗性。
    s.waves[0][0].stats.defense = 210.;
    s.mechanics
        .element_profiles
        .get_mut(&FOE)
        .unwrap()
        .resistance
        .insert(Element::Physical, 0.25);
    near(state(&run(&s), FOE).hp, 1000. - 200. - 27.);
}
#[test]
fn eclipse_counts_only_other_allies_and_is_consumed_by_the_first_attack() {
    let mut s = scene(LightConeId::I_SHALL_BE_MY_OWN_SWORD);
    let payment = Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.05 },
        minimum_hp: 1.,
        target: Target::AllAllies,
    };
    s.allies[0].actions = vec![action(
        "moon",
        vec![
            payment.clone(),
            payment,
            Effect::AttackInstance {
                effects: vec![strike()],
            },
            Effect::AttackInstance {
                effects: vec![strike()],
            },
        ],
    )];
    let r = run(&s);
    near(state(&r, FOE).hp, 772.);
    assert!(!has(&r, OWNER, "eclipse"));
}

#[test]
fn team_aura_contributes_once_and_another_wearer_can_take_over() {
    for (id, stat, expected) in [
        (LightConeId::CHORUS, A::Attack, 10.8),
        (LightConeId::DAY_ONE_OF_MY_NEW_LIFE, A::Resistance, 0.08),
    ] {
        let mut s = scene(id);
        equip(&mut s, id, 1, ALLY);
        s.allies[0].actions = vec![action(
            "check",
            vec![
                sample("before", stat),
                Effect::FixedDamage {
                    target: Target::SelfUnit,
                },
            ],
        )];
        s.allies[1].actions = vec![action("next", vec![sample("after", stat)])];
        s.max_actions = 2;
        s.max_av = 2500.;
        let r = run(&s);
        near(get(&r, OWNER, "before"), expected);
        near(get(&r, ALLY, "after"), expected);
        assert_eq!(stack_count(&r, ALLY, "aura"), 1);
    }
}
#[test]
fn alternate_team_effects_never_repeat_and_only_the_last_skill_type_matters() {
    let mut s = scene(LightConeId::CARVE_THE_MOON_WEAVE_THE_CLOUDS);
    s.max_av = 1001.;
    let mut last = 0.;
    for i in 1..=10 {
        s.max_actions = i;
        let r = run(&s);
        let index = get(&r, OWNER, "cone.21032.index");
        assert!((1.0..=3.).contains(&index) && index != last, "step {i}");
        let names = ["moon", "cloud", "sky"];
        assert!(has(&r, ALLY, names[index as usize - 1]));
        assert_eq!(names.iter().filter(|key| has(&r, ALLY, key)).count(), 1);
        last = index
    }
    let mut s = scene(LightConeId::DREAMVILLE_ADVENTURE);
    skill_then_basic(&mut s, vec![strike()], vec![strike()]);
    assert!(has(&run(&s), ALLY, "skill"));
    s.max_actions = 3;
    let r = run(&s);
    assert!(has(&r, ALLY, "basic") && !has(&r, ALLY, "skill"));
    near(state(&r, FOE).hp, 688.);
}
#[test]
fn matching_element_uses_the_wearer_and_actual_hit_not_the_allies_identity() {
    for (element, damage) in [(Element::Physical, 112.), (Element::Ice, 100.)] {
        let mut s = scene(LightConeId::PLANETARY_RENDEZVOUS);
        s.mechanics.battle_profiles.get_mut(&OWNER).unwrap().element = element;
        s.allies[1].stats.speed = 120.;
        s.allies[1].actions = vec![action(
            "physical",
            vec![elemental(AttackType::Direct, 100., Target::AllEnemies)],
        )];
        near(state(&run(&s), FOE).hp, 1000. - damage)
    }
}
#[test]
fn paths_and_named_performer_distinguish_the_character_from_a_moment() {
    for same in [true, false] {
        let mut s = scene(LightConeId::POISED_TO_BLOOM);
        if same {
            s.mechanics.battle_profiles.get_mut(&ALLY).unwrap().path = Some(BattlePath::Harmony)
        }
        let r = run(&s);
        for u in [ALLY, OWNER] {
            assert_eq!(has(&r, u, "peers"), same)
        }
    }
    for (character, expected) in [(1511, 1.24), (1512, 1.12)] {
        let mut s = scene(LightConeId::SEE_YOU_AT_THE_WORLDS_END);
        for profile in s.mechanics.battle_profiles.values_mut() {
            profile.path = Some(BattlePath::Elation)
        }
        s.mechanics
            .battle_profiles
            .get_mut(&ALLY)
            .unwrap()
            .character = character;
        s.allies[0].actions = vec![action("observe", vec![sample("crit", A::CritDamage)])];
        near(get(&run(&s), OWNER, "crit"), expected);
    }
}
#[test]
fn capacity_counts_paths_and_spending_threshold_resets_between_turns() {
    for (cost, active) in [(3, false), (4, true)] {
        let mut s = scene(LightConeId::DAZZLED_BY_A_FLOWERY_WORLD);
        for profile in s.mechanics.battle_profiles.values_mut() {
            profile.path = Some(BattlePath::Elation)
        }
        equip(&mut s, LightConeId::DAZZLED_BY_A_FLOWERY_WORLD, 1, ALLY);
        s.ally_skill_points.initial = 5;
        s.max_actions = 2;
        s.allies[0].actions = vec![Action {
            sp_cost: cost,
            sp_gain: 10,
            kind: ActionKind::Skill,
            ..idle()
        }];
        let r = run(&s);
        assert_eq!(r.ally_skill_points, 7);
        assert_eq!(stack_count(&r, OWNER, "crowd"), 4);
        assert_eq!(has(&r, ALLY, "stream"), active);
    }
}
fn moment(s: &mut Scenario, effects: Vec<Effect>) {
    s.allies[0].actions.push(Action {
        kind: ActionKind::Elation,
        ..action("laugh", effects)
    });
    s.mechanics.aha_moment = Some(AhaMoment {
        speed: 175.,
        base_damage: 100.,
        bonus_source: None,
        bonuses: AhaBonuses::default(),
        elation: Default::default(),
        emanator_status: None,
        performers: vec![AhaPerformer {
            owner: OWNER,
            number: 1,
            action: "laugh".into(),
            promoted_action: None,
        }],
    });
}
#[test]
fn moment_only_boost_ends_before_normal_action_and_team_elation_is_classified() {
    let mut s = scene(LightConeId::SNEERING);
    s.allies[0].actions = vec![action("observe", vec![sample("after", A::Elation)])];
    moment(&mut s, vec![sample("during", A::Elation)]);
    s.max_actions = 2;
    let r = run(&s);
    near(get(&r, OWNER, "during"), 0.16);
    near(get(&r, OWNER, "after"), 0.);
    let mut s = scene(LightConeId::COLORS_FOR_TOMORROW);
    s.allies[0].stats.defense = 100.;
    s.allies[1].initial_hp = 500.;
    moment(&mut s, vec![shield(Target::AllAllies)]);
    let r = run(&s);
    near(state(&r, ALLY).hp, 510.);
    near(state(&r, OWNER).energy, 10.);
    assert!(has(&r, FOE, "vulnerable"));
}
#[test]
fn opener_priority_and_weakness_cooldown_use_the_actual_caster() {
    use battle_core::modifiers::*;
    let mut s = scene(LightConeId::NEVER_FORGET_HER_FLAME);
    s.mechanics.battle_profiles.get_mut(&ALLY).unwrap().opener = true;
    s.mechanics.modifier_definitions.insert(
        "weak".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    s.mechanics
        .modifier_weaknesses
        .insert("weak".into(), vec![Element::Ice]);
    s.allies[0].actions = vec![action(
        "apply",
        vec![
            Effect::AddModifier {
                id: "weak".into(),
                stacks: Expression::Constant { value: 1. },
                target: Target::AllEnemies
            };
            2
        ],
    )];
    let r = run(&s);
    assert_eq!(r.ally_skill_points, 1);
    for u in [OWNER, ALLY] {
        assert!(has(&r, u, "embers"))
    }
}

const SPRITE: UnitId = UnitId(3);
fn summon_sprite() -> Effect {
    Effect::SummonMemosprite { id: SPRITE }
}
fn dismiss_sprite() -> Effect {
    Effect::DismissMemosprite { id: SPRITE }
}
fn template(s: &mut Scenario, owner: UnitId, id: UnitId, effects: Vec<Effect>) {
    let mut sprite = unit(id, 150.);
    sprite.actions = vec![Action {
        kind: ActionKind::Skill,
        ..action("spirit", effects)
    }];
    s.mechanics
        .element_profiles
        .insert(id, s.mechanics.element_profiles[&owner].clone());
    s.mechanics
        .battle_profiles
        .insert(id, BattleProfile::new(9000, None, Element::Ice));
    s.mechanics.memosprites.push(Memosprite {
        owner,
        unit: sprite,
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 2 + s.mechanics.memosprites.len(),
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
}
fn spirits(id: LightConeId, effects: Vec<Effect>) -> Scenario {
    let mut s = scene(id);
    template(&mut s, OWNER, SPRITE, effects);
    s.allies[0].actions = vec![action("summon", vec![summon_sprite()])];
    s.max_actions = 2;
    s
}
#[test]
fn first_summon_survives_replacement_and_ignores_another_owners_sprite() {
    let mut s = spirits(LightConeId::SHADOWBURN, vec![strike()]);
    let other = UnitId(4);
    template(&mut s, ALLY, other, vec![strike()]);
    s.mechanics.triggers.push(Trigger::new(
        ALLY,
        BattleEvent::BattleStart,
        vec![Effect::SummonMemosprite { id: other }],
    ));
    s.max_actions = 1;
    let r = run(&s);
    near(state(&r, OWNER).energy, 0.);
    assert_eq!(r.ally_skill_points, 0);
    s.max_actions = 2;
    s.allies[0].actions[0].effects = vec![summon_sprite(), dismiss_sprite(), summon_sprite()];
    let r = run(&s);
    assert_eq!(r.ally_skill_points, 1);
    near(state(&r, OWNER).energy, 12.);
}
#[test]
fn sprite_turn_stacks_on_both_without_inheriting_the_bonus_twice() {
    for (id, expected) in [
        (LightConeId::REMINISCENCE, 108.),
        (LightConeId::SWEAT_NOW_CRY_LESS, 124.),
    ] {
        let mut s = spirits(id, vec![strike()]);
        s.mechanics.memosprite_inheritance.insert(
            SPRITE,
            vec![MemospriteInheritance {
                stat: InheritedStat::DamageBonus,
                mode: InheritanceMode::Dynamic,
                ratio: 1.,
            }],
        );
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - expected);
        let name = if id == LightConeId::REMINISCENCE {
            "memory"
        } else {
            "bond"
        };
        for who in [OWNER, SPRITE] {
            assert_eq!(stack_count(&r, who, name), 1)
        }
        s.mechanics.memosprites[0].unit.actions[0]
            .effects
            .push(dismiss_sprite());
        let r = run(&s);
        assert!(!has(&r, OWNER, name));
    }
}
#[test]
fn sprite_ally_cast_attack_and_personal_crit_have_distinct_recipients() {
    for support in [false, true] {
        let s = spirits(
            LightConeId::VICTORY_IN_A_BLINK,
            vec![if support {
                shield(Target::AllAllies)
            } else {
                strike()
            }],
        );
        let r = run(&s);
        for u in [OWNER, ALLY, SPRITE] {
            assert_eq!(has(&r, u, "sprite_team"), support)
        }
    }
    let r = run(&spirits(LightConeId::THE_STORYS_NEXT_PAGE, vec![strike()]));
    assert!(has(&r, OWNER, "pair") && has(&r, SPRITE, "pair") && !has(&r, ALLY, "pair"));
    let r = run(&spirits(
        LightConeId::THE_FLOWER_REMEMBERS,
        vec![sample("cd", A::CritDamage)],
    ));
    near(get(&r, SPRITE, "cd"), 1.24);
    assert!(!has(&r, OWNER, "sprite"));
}
#[test]
fn ultimate_greeting_includes_the_new_sprite_and_only_modifies_basic_hits() {
    let mut s = spirits(LightConeId::GENIUSES_GREETINGS, vec![strike()]);
    ultimate(&mut s, vec![summon_sprite()]);
    s.max_actions = 1;
    let r = run(&s);
    for u in [OWNER, SPRITE] {
        assert!(has(&r, u, "pair"))
    }
    s.max_actions = 2;
    near(state(&run(&s), FOE).hp, 900.);
    s.mechanics.memosprites[0].unit.actions[0].kind = ActionKind::Basic;
    near(state(&run(&s), FOE).hp, 880.);
}
#[test]
fn named_trailblazer_effect_checks_both_identity_and_enhancement() {
    for (id, enhanced, expected) in [(8007, true, 168.), (8008, false, 108.), (8009, true, 100.)] {
        let mut s = scene(LightConeId::FLY_INTO_A_PINK_TOMORROW);
        let p = s.mechanics.battle_profiles.get_mut(&OWNER).unwrap();
        p.character = id;
        if enhanced {
            p.enhanced_basics.push("tomorrow".into())
        }
        s.allies[0].actions = vec![action("tomorrow", vec![strike()])];
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - expected);
        assert_eq!(has(&r, ALLY, "aura"), id != 8009);
        assert!(!has(&r, OWNER, "tomorrow"));
    }
}
#[test]
fn weave_counts_attacks_and_copies_capped_stacks_to_late_summons() {
    let mut s = spirits(
        LightConeId::TIME_WOVEN_INTO_GOLD,
        vec![sample("cd", A::CritDamage), strike()],
    );
    s.mechanics.memosprites[0].unit.actions[0].kind = ActionKind::Basic;
    let mut effects = vec![
        Effect::AttackInstance {
            effects: vec![strike()]
        };
        6
    ];
    effects.push(summon_sprite());
    s.allies[0].actions[0].effects = effects;
    let r = run(&s);
    assert_eq!(stack_count(&r, OWNER, "weave"), 6);
    assert_eq!(stack_count(&r, SPRITE, "woven"), 6);
    near(get(&r, SPRITE, "cd"), 1.54);
    near(state(&r, FOE).hp, 246.);
    let s = spirits(LightConeId::TIME_WOVEN_INTO_GOLD, vec![strike(), strike()]);
    assert_eq!(stack_count(&run(&s), OWNER, "weave"), 1);
}

#[test]
fn bloom_follows_the_owner_clock_and_departure_uses_the_advance_once() {
    let mut s = spirits(
        LightConeId::MAKE_FAREWELLS_MORE_BEAUTIFUL,
        vec![sample("bloom", A::DefenseIgnore), dismiss_sprite()],
    );
    s.allies[0].actions[0].effects.push(pay(0.01));
    let r = run(&s);
    near(get(&r, SPRITE, "bloom"), 0.3);
    near(get(&r, OWNER, "cone.23040.used"), 1.);
    s.max_actions = 5;
    let r = run(&s);
    near(r.elapsed_av, 288.);
    let mut s = spirits(LightConeId::MAKE_FAREWELLS_MORE_BEAUTIFUL, vec![strike()]);
    s.allies[1].stats.speed = 120.;
    s.allies[1].actions = vec![action(
        "other",
        vec![Effect::ConsumeHp {
            cost: HpCost::Current { ratio: 0.2 },
            minimum_hp: 1.,
            target: Target::AllAllies,
        }],
    )];
    assert!(!has(&run(&s), OWNER, "bloom"));
}
#[test]
fn rainbow_collects_actual_cost_and_spends_it_on_one_sprite_attack_only() {
    let mut s = spirits(
        LightConeId::LONG_MAY_RAINBOWS_ADORN_THE_SKY,
        vec![
            Effect::AttackInstance {
                effects: vec![strike()]
            };
            2
        ],
    );
    s.allies[1].initial_hp = 1.;
    s.mechanics.memosprites[0].unit.stats.damage_bonus = 1.;
    let r = run(&s);
    near(state(&r, OWNER).hp, 990.);
    near(state(&r, ALLY).hp, 1.);
    near(state(&r, SPRITE).hp, 1000.);
    near(get(&r, OWNER, "cone.23042.paid"), 0.);
    near(state(&r, FOE).hp, 1000. - (400. + 10. * 2.5 * 2.) * 1.18);
    assert!(has(&r, FOE, "rainbow"));
    s.mechanics.memosprites[0].unit.actions[0].kind = ActionKind::Basic;
    near(state(&run(&s), FOE).hp, 550.);
}
#[test]
fn night_begins_with_a_sprite_skill_and_late_allied_sprites_inherit_only_pierce() {
    let mut s = spirits(LightConeId::TO_EVERNIGHTS_STARS, vec![strike()]);
    s.max_actions = 1;
    let r = run(&s);
    assert!(!has(&r, OWNER, "night"));
    s.max_actions = 2;
    let r = run(&s);
    for u in [OWNER, SPRITE] {
        assert!(has(&r, u, "night"))
    }
    assert!(has(&r, SPRITE, "moon") && !has(&r, OWNER, "moon"));
    near(state(&r, FOE).hp, 870.);
    let other = UnitId(4);
    template(&mut s, ALLY, other, vec![strike()]);
    s.allies[1].stats.speed = 55.;
    s.allies[1].actions = vec![action("ally", vec![Effect::SummonMemosprite { id: other }])];
    s.max_actions = 3;
    let r = run(&s);
    assert!(has(&r, other, "moon") && !has(&r, other, "night"));
    s.mechanics.memosprites[0].unit.actions[0]
        .effects
        .push(dismiss_sprite());
    near(state(&run(&s), OWNER).energy, 8.);
}
#[test]
fn verse_and_blank_combine_once_and_end_when_the_sprite_leaves() {
    let mut s = spirits(
        LightConeId::THIS_LOVE_FOREVER,
        vec![strike(), sample("verse", A::CritDamage)],
    );
    let r = run(&s);
    near(get(&r, SPRITE, "verse"), 1.16);
    near(state(&r, FOE).hp, 900.);
    s.ally_skill_points.initial = 1;
    s.mechanics.memosprites[0].unit.actions.insert(
        0,
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("friendly", vec![shield(Target::SelfUnit)])
        },
    );
    let r = run(&s);
    assert!(has(&r, FOE, "blank") && !has(&r, OWNER, "verse"));
    s.max_actions = 4;
    let r = run(&s);
    near(get(&r, SPRITE, "verse"), 1. + 0.16 * 1.6);
    near(state(&r, FOE).hp, 884.);
    s.mechanics.memosprites[0].unit.actions[1]
        .effects
        .push(dismiss_sprite());
    let r = run(&s);
    assert!(!has(&r, FOE, "blank") && !has(&r, ALLY, "verse"));
}
#[test]
fn every_cone_handles_five_ranks_with_a_summon_attack_exit_and_resummon() {
    let mut errors = vec![];
    for &id in battle_core::light_cones::LIGHT_CONE_IDS {
        for rank in 1..=5 {
            let mut s = base();
            equip(&mut s, id, rank, OWNER);
            template(&mut s, OWNER, SPRITE, vec![strike(), dismiss_sprite()]);
            s.allies[0].actions = vec![Action {
                kind: ActionKind::Skill,
                ..action(
                    "start",
                    vec![summon_sprite(), shield(Target::AllAllies), strike()],
                )
            }];
            s.max_actions = 4;
            s.allies[0].stats.defense = 100.;
            s.mechanics.base_defense.insert(OWNER, 100.);
            s.mechanics
                .natural_weaknesses
                .insert(FOE, vec![Element::Physical]);
            s.waves[0][0].stats.max_hp = 10000.;
            s.waves[0][0].initial_hp = 10000.;
            if let Err(message) = simulate(&s, 43) {
                errors.push(format!("{id}/{rank} {message}"))
            }
        }
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"))
}

#[test]
fn ordinary_energy_scales_with_each_recipient_and_fixed_energy_ignores_regeneration() {
    for (id, kind, owner, ally) in [
        (LightConeId::FINE_FRUIT, ActionKind::Basic, 9., 7.5),
        (LightConeId::SHARED_FEELING, ActionKind::Skill, 3., 2.5),
        (LightConeId::QUID_PRO_QUO, ActionKind::Basic, 0., 10.),
        (
            LightConeId::PAST_SELF_IN_MIRROR,
            ActionKind::Basic,
            10.,
            10.,
        ),
        (
            LightConeId::WHEN_SHE_DECIDED_TO_SEE,
            ActionKind::Basic,
            15.,
            0.,
        ),
    ] {
        let mut s = scene(id);
        grant(&mut s, A::EnergyRegenRate, 0.5, OWNER);
        grant(&mut s, A::EnergyRegenRate, 0.25, ALLY);
        s.allies[0].actions[0].kind = kind;
        let r = run(&s);
        near(state(&r, OWNER).energy, owner);
        near(state(&r, ALLY).energy, ally);
    }
}

#[test]
fn limited_and_target_count_energy_scale_after_computing_the_grant() {
    for (id, expected) in [
        (LightConeId::MESHING_COGS, 6.),
        (LightConeId::ECHOES_OF_THE_COFFIN, 9.),
    ] {
        let mut s = scene(id);
        grant(&mut s, A::EnergyRegenRate, 0.5, OWNER);
        s.allies[0].actions[0].effects = vec![
            Effect::AttackInstance {
                effects: vec![strike(), strike()]
            };
            2
        ];
        near(state(&run(&s), OWNER).energy, expected);
    }
}

#[test]
fn elation_skill_windows_and_damage_types_are_independent_at_all_ranks() {
    for rank in 1..=5 {
        let step = f64::from(rank - 1);
        let mut s = base();
        equip(&mut s, LightConeId::A_LITTLE_GETAWAY, rank, OWNER);
        s.allies[0].actions = vec![action("observe", vec![sample("outside", A::DefenseIgnore)])];
        moment(&mut s, vec![sample("inside", A::DefenseIgnore)]);
        s.max_actions = 2;
        let r = run(&s);
        near(get(&r, OWNER, "inside"), 0.08 + step * 0.02);
        near(get(&r, OWNER, "outside"), 0.);
        let mut s = base();
        // 用同一场战斗校准笑点乘区。两段中仅欢愉伤害受到易伤加成。
        let other = second_enemy(&mut s);
        moment(
            &mut s,
            vec![
                strike(),
                Effect::ElationDamage {
                    element: Element::Physical,
                    ratio: 1.,
                    target: Target::AllEnemies,
                },
            ],
        );
        let control = run(&s);
        equip(&mut s, LightConeId::MUSHY_SHROOMYS_ADVENTURES, rank, OWNER);
        let r = run(&s);
        for u in [FOE, other] {
            let elation = 900. - state(&control, u).hp;
            assert!(elation > 0.);
            assert!(has(&r, u, "expose"));
            near(state(&r, u).hp, 900. - elation * (1.06 + step * 0.01));
        }
    }
}

#[test]
fn attack_vulnerability_applies_once_after_the_attack_and_only_to_actual_victims() {
    for rank in 1..=5 {
        let mut s = base();
        equip(&mut s, LightConeId::HOLIDAY_THERMAE_ESCAPADE, rank, OWNER);
        let other = second_enemy(&mut s);
        s.waves[0][0].initial_hp = 900.;
        s.allies[0].actions = vec![action(
            "attack",
            vec![
                Effect::AttackInstance {
                    effects: vec![damage(50., Target::EnemyLowestHp); 2],
                },
                Effect::AttackInstance {
                    effects: vec![damage(100., Target::EnemyLowestHp)],
                },
            ],
        )];
        let r = run(&s);
        near(state(&r, FOE).hp, 690. - f64::from(rank - 1) * 1.5);
        assert_eq!(stack_count(&r, FOE, "expose"), 1);
        assert!(!has(&r, other, "expose"));
    }
}

#[test]
fn catalog_equips_every_front_cone_at_all_ranks() {
    assert_eq!(LIGHT_CONES.len(), 174);
    assert!(LIGHT_CONES.windows(2).all(|pair| pair[0].id < pair[1].id));
    for cone in LIGHT_CONES {
        for rank in 1..=5 {
            let mut s = base();
            s.mechanics.battle_profiles.get_mut(&OWNER).unwrap().path = Some(cone.path);
            assert_eq!(
                s.install_light_cone(OWNER, cone.id, rank),
                Ok(true),
                "{cone:?} {rank}"
            );
            assert_eq!(s.mechanics.equipped_light_cones[&OWNER], (cone.id, rank));
            assert!(!s.mechanics.triggers.is_empty() || !s.mechanics.priority_triggers.is_empty());
            assert!(s.install_light_cone(OWNER, cone.id, rank).is_err());
        }
    }
}

#[test]
fn installation_checks_owner_rank_row_path_and_status_conflicts() {
    let mut s = base();
    for (owner, id, rank) in [
        (OWNER, LightConeId::ARROWS, 0),
        (OWNER, LightConeId::ARROWS, 6),
        (OWNER, LightConeId::new(1).unwrap(), 1),
        (FOE, LightConeId::ARROWS, 1),
    ] {
        assert!(s.install_light_cone(owner, id, rank).is_err());
    }
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
        BattlePosition::Support,
    ];
    assert!(s.install_light_cone(OWNER, LightConeId::ARROWS, 1).is_err());
    assert!(s.install_light_cone(ALLY, LightConeId::ARROWS, 1).is_err());
    s.mechanics.ally_positions.clear();
    assert!(s.mechanics.equipped_light_cones.is_empty());
    assert_eq!(
        s.install_light_cone(OWNER, LightConeId::COLLAPSING_SKY, 1),
        Ok(false)
    );
    assert!(s.mechanics.triggers.is_empty());
    assert!(s.mechanics.modifier_definitions.is_empty());
    let mut s = base();
    let mut other = base();
    assert_eq!(
        other.install_light_cone(OWNER, LightConeId::ARROWS, 1),
        Ok(true)
    );
    s.mechanics.modifier_definitions = other.mechanics.modifier_definitions;
    assert!(s.install_light_cone(OWNER, LightConeId::ARROWS, 1).is_err());
    assert!(s.mechanics.equipped_light_cones.is_empty());
    assert!(s.mechanics.triggers.is_empty());
}

#[test]
fn light_cone_damage_uses_owner_element_without_prepared_panels() {
    for id in [LightConeId::WE_WILL_MEET_AGAIN, LightConeId::HIDDEN_SHADOW] {
        let mut s = base();
        s.mechanics.element_profiles.clear();
        equip(&mut s, id, 1, OWNER);
        assert_eq!(
            s.mechanics.element_profiles[&OWNER].damage_bonus[&Element::Physical],
            0.
        );
        if id == LightConeId::HIDDEN_SHADOW {
            skill_then_basic(&mut s, vec![strike()], vec![strike()]);
            s.max_actions = 3;
            near(state(&run(&s), FOE).hp, 694.);
        } else {
            s.allies[0].actions = vec![action("basic", vec![strike()])];
            near(state(&run(&s), FOE).hp, 895.2);
        }
    }
}

#[test]
fn equipment_keeps_explicit_element_values_and_prepares_future_waves() {
    let mut s = base();
    s.mechanics
        .element_profiles
        .get_mut(&OWNER)
        .unwrap()
        .damage_bonus
        .insert(Element::Physical, 0.5);
    s.mechanics
        .element_profiles
        .get_mut(&FOE)
        .unwrap()
        .resistance
        .insert(Element::Physical, 0.25);
    let mut next = unit(UnitId(3), 1.);
    next.stats.resistance = 0.2;
    s.waves.push(vec![next]);
    equip(&mut s, LightConeId::WE_WILL_MEET_AGAIN, 1, OWNER);
    let panels = &s.mechanics.element_profiles;
    near(panels[&OWNER].damage_bonus[&Element::Physical], 0.5);
    near(panels[&FOE].resistance[&Element::Physical], 0.25);
    near(panels[&UnitId(3)].resistance[&Element::Physical], 0.2);
    near(panels[&UnitId(3)].resistance[&Element::Wind], 0.2);
}

#[cfg(feature = "diagnostics")]
#[test]
fn equipment_ids_keep_the_numeric_wire_format() {
    let id = LightConeId::SWORDPLAY;
    assert_eq!(serde_json::to_string(&id).unwrap(), "21010");
    assert_eq!(serde_json::from_str::<LightConeId>("21010").unwrap(), id);
    for invalid in ["0", "-1", "65536"] {
        assert!(serde_json::from_str::<LightConeId>(invalid).is_err());
    }
}
