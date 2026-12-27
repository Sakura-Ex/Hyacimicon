//! 使用独立的固定结果检查条件、触发者、状态叠加与消耗。
use super::*;
use battle_core::modifiers::{
    Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit,
};

fn attack(effects: Vec<Effect>) -> Effect {
    Effect::AttackInstance { effects }
}
fn crit(hits: u8) -> Effect {
    Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 100.,
        hits,
        can_crit: true,
        target: Target::AllEnemies,
    }
}

fn mark(s: &mut Scenario, id: &str, kind: StatusKind, element: Option<Element>) -> Effect {
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: element.map(|_| Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: element
                .into_iter()
                .map(|element| PropertyChange {
                    property: Property::Dot(element),
                    value: Expression::Constant { value: 1. },
                })
                .collect(),
        },
    );
    s.mechanics.status_rules.insert(
        id.into(),
        StatusRule {
            kind,
            dispellable: true,
            chance: None,
        },
    );
    Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1. },
        target: Target::AllEnemies,
    }
}
fn open(s: &mut Scenario, source: UnitId, effects: Vec<Effect>) {
    s.mechanics
        .triggers
        .push(Trigger::new(source, BattleEvent::BattleStart, effects));
}
fn dot(s: &mut Scenario, id: &str, element: Element) -> Effect {
    mark(s, id, StatusKind::Debuff, Some(element))
}

#[test]
fn defense_gains_after_incoming_attack_and_taunt_are_independent() {
    for (id, hp, def) in [
        (LightConeId::LANDAUS_CHOICE, 916., 0.),
        (LightConeId::MOMENT_OF_VICTORY, 900., 24.),
    ] {
        let mut s = scene(id);
        s.mechanics.base_defense.insert(OWNER, 100.);
        s.waves[0][0].stats.speed = 120.;
        s.waves[0][0].actions = vec![action("incoming", vec![strike()])];
        s.allies[0].actions = vec![action(
            "check",
            vec![sample("taunt", A::Taunt), sample("def", A::Defense)],
        )];
        s.max_actions = 2;
        let r = run(&s);
        near(get(&r, OWNER, "taunt"), 3.);
        near(get(&r, OWNER, "def"), def);
        near(state(&r, OWNER).hp, hp);
        s.max_actions = 5;
        s.max_av = 101.;
        assert!(!has(&run(&s), OWNER, "defense"));
    }
}

#[test]
fn healing_conversion_is_live_and_caps_resistance_contributions() {
    for (effect_res, expected) in [(0., 0.), (0.4, 0.132), (0.5, 0.15), (1., 0.15)] {
        let mut s = scene(LightConeId::PERFECT_TIMING);
        grant(&mut s, A::EffectRes, effect_res, OWNER);
        s.allies[0].actions = vec![action("check", vec![sample("heal", A::HealingBonus)])];
        near(get(&run(&s), OWNER, "heal"), expected);
    }
}

#[test]
fn spring_ignores_payment_and_recovers_after_the_wearers_turn() {
    let mut s = scene(LightConeId::RIVER_FLOWS_IN_SPRING);
    s.allies[0].actions = vec![action("pay", vec![pay(0.01), strike()])];
    near(state(&run(&s), FOE).hp, 888.);
    s.waves[0][0].stats.speed = 120.;
    s.waves[0][0].actions = vec![action("incoming", vec![strike()])];
    s.max_actions = 2;
    let r = run(&s);
    near(state(&r, FOE).hp, 900.);
    assert!(!has(&r, OWNER, "spring"));
    s.max_actions = 4;
    s.max_av = 110.;
    assert!(has(&run(&s), OWNER, "spring"));
}

#[test]
fn critical_dispel_removes_at_most_one_buff_in_each_attack() {
    let mut s = scene(LightConeId::RETURN_TO_DARKNESS);
    let first = mark(&mut s, "first", StatusKind::Buff, None);
    let last = mark(&mut s, "last", StatusKind::Buff, None);
    open(&mut s, OWNER, vec![first, last]);
    let many = attack(vec![crit(1); 32]);
    s.waves[0][0].stats.max_hp = 20000.;
    s.waves[0][0].initial_hp = 20000.;
    s.allies[0].actions = vec![action("multi", vec![many.clone()])];
    let r = run(&s);
    assert!(has(&r, FOE, "first") && has(&r, FOE, "last"));
    s.allies[0].stats.crit_rate = 1.;
    let r = run(&s);
    assert!(has(&r, FOE, "first") && !has(&r, FOE, "last"));
    s.allies[0].actions[0].effects.push(many);
    assert!(!has(&run(&s), FOE, "first"));
}

#[test]
fn debuff_stacks_require_the_wearer_and_attack_uses_the_exact_hit_rate_threshold() {
    for (hit, attack) in [(0.799, 10.), (0.8, 12.)] {
        let mut s = scene(LightConeId::ITS_SHOWTIME);
        grant(&mut s, A::EffectHit, hit, OWNER);
        let other = mark(&mut s, "other", StatusKind::Debuff, None);
        open(&mut s, ALLY, vec![other]);
        let mut effects = vec![sample("attack", A::Attack), strike()];
        for n in 0..4 {
            effects.push(mark(&mut s, &format!("mark{n}"), StatusKind::Debuff, None));
            effects.push(strike());
        }
        s.allies[0].actions = vec![action("apply", effects)];
        let r = run(&s);
        near(get(&r, OWNER, "attack"), attack);
        assert_eq!(stack_count(&r, OWNER, "layers"), 3);
        near(state(&r, FOE).hp, 1000. - 500. - 6. * (1. + 2. + 3. + 3.));
    }
}

#[test]
fn haste_refreshes_after_break_and_expires_without_another_break() {
    let mut s = scene(LightConeId::SHADOWED_BY_NIGHT);
    s.mechanics
        .natural_weaknesses
        .insert(FOE, vec![Element::Fire]);
    s.mechanics.toughness.insert(FOE, 10.);
    s.mechanics.max_toughness.insert(FOE, 10.);
    s.waves[0][0].stats.toughness_broken = false;
    let trigger = Effect::ElementalToughness {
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
    };
    s.allies[0].actions = vec![action("hit", vec![sample("speed", A::Speed), trigger])];
    near(get(&run(&s), OWNER, "speed"), 108.);
    s.max_actions = 3;
    near(get(&run(&s), OWNER, "speed"), 100.);
}

#[test]
fn successive_attacks_cap_speed_and_leave_only_one_shock() {
    let mut s = scene(LightConeId::PATIENCE_IS_ALL_YOU_NEED);
    let mut effects = vec![attack(vec![strike()]); 4];
    effects.push(sample("speed", A::Speed));
    s.allies[0].actions = vec![action("series", effects)];
    let r = run(&s);
    near(get(&r, OWNER, "speed"), 114.4);
    assert_eq!(stack_count(&r, FOE, "erode"), 1);
    s.waves[0][0].stats.speed = 90.;
    s.max_actions = 2;
    let r = run(&s);
    near(state(&r, FOE).hp, 594.);
    assert!(!has(&r, FOE, "erode"));
}

#[test]
fn ultimate_uses_capped_target_debuffs_then_pierces_only_follow_ups() {
    for n in [0, 1, 3, 4] {
        let mut s = scene(LightConeId::BAPTISM_OF_PURE_THOUGHT);
        s.allies[0].stats.crit_rate = 1.;
        s.waves[0][0].stats.defense = 210.;
        let marks = (0..n)
            .map(|i| mark(&mut s, &format!("v{i}"), StatusKind::Debuff, None))
            .collect::<Vec<_>>();
        if !marks.is_empty() {
            open(&mut s, ALLY, marks);
        }
        ultimate(&mut s, vec![crit(1)]);
        s.allies[0].actions = vec![
            action("follow", vec![pursue()]),
            s.allies[0].actions[1].clone(),
        ];
        s.max_actions = 2;
        let r = run(&s);
        let ultimate = 136. * (2. + f64::from(n.min(3)) * 0.08) / 2.;
        near(state(&r, FOE).hp, 1000. - ultimate - 136. / 1.76);
    }
}

#[test]
fn prophecy_counts_each_distinct_dot_once_and_reads_it_before_damage() {
    for (tags, count) in [
        (vec![Element::Fire, Element::Fire], 1),
        (
            vec![
                Element::Fire,
                Element::Wind,
                Element::Physical,
                Element::Thunder,
            ],
            4,
        ),
    ] {
        let mut s = scene(LightConeId::REFORGED_REMEMBRANCE);
        let marks = tags
            .into_iter()
            .enumerate()
            .map(|(i, e)| dot(&mut s, &format!("dot{i}"), e))
            .collect();
        open(&mut s, ALLY, marks);
        let strike = Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 2,
            can_crit: false,
            target: Target::AllEnemies,
        };
        s.allies[0].actions = vec![action("hit", vec![strike, sample("attack", A::Attack)])];
        let r = run(&s);
        near(get(&r, OWNER, "attack"), 10. + 0.5 * f64::from(count));
        assert_eq!(stack_count(&r, OWNER, "prophet"), count);
    }
}

#[test]
fn song_counts_attacks_and_is_spent_before_ultimate_effects() {
    let mut s = scene(LightConeId::FLOWING_NIGHTGLOW);
    let mut series = vec![attack(vec![strike()]); 6];
    series.push(sample("rate", A::EnergyRegenRate));
    s.allies[0].actions = vec![action("series", series)];
    let r = run(&s);
    assert_eq!(stack_count(&r, OWNER, "song"), 5);
    near(get(&r, OWNER, "rate"), 1.15);
    let mut s = scene(LightConeId::FLOWING_NIGHTGLOW);
    s.allies[1].stats.speed = 120.;
    s.allies[1].actions = vec![action("ally", vec![strike()])];
    let r = run(&s);
    assert_eq!(stack_count(&r, OWNER, "song"), 1);
    ultimate(
        &mut s,
        vec![
            sample("rate", A::EnergyRegenRate),
            sample("attack", A::Attack),
        ],
    );
    s.allies[0].initial_energy = 0.;
    let trigger = s.mechanics.triggers.last_mut().unwrap();
    trigger.effects.insert(
        0,
        Effect::Energy {
            amount: s.allies[0].max_energy,
            target: Target::SelfUnit,
        },
    );
    trigger.event = BattleEvent::AttackCompleted;
    trigger.subject = Some(ALLY.into());
    trigger.uses = 1;
    s.max_actions = 2;
    let r = run(&s);
    near(get(&r, OWNER, "rate"), 1.);
    near(get(&r, OWNER, "attack"), 14.8);
    assert!(has(&r, ALLY, "aura"));
    assert!(!has(&r, OWNER, "song"));
}

#[test]
fn unarmored_upgrades_only_for_a_dot_from_the_wearer() {
    for (source, loss, upgraded) in [(ALLY, 210., false), (OWNER, 224., true)] {
        let mut s = scene(LightConeId::THOSE_MANY_SPRINGS);
        grant(&mut s, A::EffectHit, 1., OWNER);
        let burn = dot(&mut s, "burn", Element::Fire);
        open(&mut s, source, vec![burn]);
        s.allies[0].actions = vec![action("series", vec![attack(vec![strike()]); 2])];
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - loss);
        assert_eq!(has(&r, FOE, "cornered"), upgraded);
        assert_eq!(has(&r, FOE, "unarmored"), !upgraded);
    }
}

#[test]
fn ultimate_vulnerability_uses_the_wearers_break_effect_not_the_victims() {
    for (value, loss) in [(1.49, 210.), (1.5, 218.)] {
        let mut s = scene(LightConeId::SCENT_ALONE_STAYS_TRUE);
        grant(&mut s, A::BreakEffect, value, OWNER);
        ultimate(&mut s, vec![strike()]);
        s.allies[0].actions[0] = action("after", vec![strike()]);
        s.max_actions = 2;
        near(state(&run(&s), FOE).hp, 1000. - loss);
    }
}

#[test]
fn weakness_and_defense_reduction_have_different_source_requirements() {
    for (source, amount) in [(ALLY, 100.), (OWNER, 160.)] {
        let mut s = scene(LightConeId::LIFE_SHOULD_BE_CAST_TO_FLAMES);
        s.waves[0][0].stats.defense = 210.;
        let weak = mark(&mut s, "weakness", StatusKind::Debuff, None);
        s.mechanics
            .modifier_weaknesses
            .insert("weakness".into(), vec![Element::Ice]);
        open(&mut s, source, vec![weak]);
        s.allies[0].actions = vec![action("hit", vec![strike()])];
        let r = run(&s);
        near(state(&r, FOE).hp, 1000. - amount / 1.88);
        near(state(&r, OWNER).energy, 10.);
    }
}

#[test]
fn speed_gate_marks_every_enemy_including_those_outside_the_attack() {
    for speed in [169., 170.] {
        let mut s = scene(LightConeId::LIES_DANCE_ON_THE_BREEZE);
        s.allies[0].stats.speed = speed;
        let other = second_enemy(&mut s);
        s.allies[0].actions = vec![action("hit", vec![damage(100., Target::EnemyLowestHp)])];
        let r = run(&s);
        for u in [FOE, other] {
            assert!(has(&r, u, "bewildered"));
            assert_eq!(has(&r, u, "stolen"), speed >= 170.);
        }
    }
}

#[test]
fn ultimate_damage_window_ends_at_turn_start_and_defense_ignore_persists() {
    let mut s = scene(LightConeId::THUS_BURNS_THE_DAWN);
    ultimate(&mut s, vec![shield(Target::SelfUnit)]);
    let r = run(&s);
    assert!(has(&r, OWNER, "sun"));
    s.max_actions = 2;
    s.allies[0].actions[0] = action("after", vec![sample("pierce", A::DefenseIgnore), strike()]);
    let r = run(&s);
    assert!(!has(&r, OWNER, "sun"));
    near(get(&r, OWNER, "pierce"), 0.18);
    near(state(&r, FOE).hp, 900.);
}

#[test]
fn opening_cap_and_skill_stacks_are_independent() {
    for (maximum, initial) in [(5, 10.), (6, 14.)] {
        let mut s = scene(LightConeId::THE_HELL_WHERE_IDEALS_BURN);
        s.ally_skill_points.maximum = maximum;
        s.allies[0].actions = vec![Action {
            kind: ActionKind::Skill,
            ..action("buff", vec![sample("attack", A::Attack)])
        }];
        near(get(&run(&s), OWNER, "attack"), initial);
        s.max_actions = 6;
        let r = run(&s);
        near(get(&r, OWNER, "attack"), initial + 4.);
        assert_eq!(stack_count(&r, OWNER, "layers"), 4);
    }
}

#[test]
fn trance_counts_debuffs_from_one_source_and_buffs_the_current_attacker() {
    for source in [ALLY, OWNER] {
        let mut s = scene(LightConeId::WHY_DOES_THE_OCEAN_SING);
        grant(&mut s, A::EffectHit, 1., OWNER);
        let own = mark(&mut s, "debuff", StatusKind::Debuff, None);
        open(&mut s, source, vec![own]);
        s.allies[1].stats.speed = 120.;
        s.mechanics.base_speed.insert(ALLY, 100.);
        s.allies[1].actions = vec![action(
            "ally",
            vec![
                strike(),
                sample("speed", A::Speed),
                Effect::InstantDot {
                    element: Element::Fire,
                    ratio: 10.,
                    target: Target::AllEnemies,
                },
            ],
        )];
        let r = run(&s);
        let matched = source == OWNER;
        assert_eq!(has(&r, FOE, "trance"), matched);
        near(get(&r, ALLY, "speed"), if matched { 130. } else { 120. });
        near(state(&r, FOE).hp, if matched { 790. } else { 800. });
    }
}

#[test]
fn self_ultimate_punchlines_rearm_after_three_basic_attacks() {
    for target in [Target::AllAllies, Target::SelfUnit] {
        let mut s = scene(LightConeId::WELCOME_TO_THE_COSMIC_CITY);
        ultimate(&mut s, vec![shield(target)]);
        s.allies[0].actions[0] = action(
            "read",
            vec![Effect::SetDynamicValue {
                key: "points".into(),
                target: Target::SelfUnit,
                value: Expression::Field {
                    field: battle_core::expression::FieldValue::Punchlines,
                },
            }],
        );
        s.max_actions = 3;
        let r = run(&s);
        near(
            get(&r, OWNER, "points"),
            if target == Target::SelfUnit { 20. } else { 0. },
        );
        if target == Target::SelfUnit {
            near(get(&r, OWNER, "cone.23057.lock"), 1.);
            s.max_actions = 4;
            near(get(&run(&s), OWNER, "cone.23057.lock"), 0.);
        }
    }
}

#[test]
fn fixed_refill_is_once_per_wave_and_critical_amplification_checks_the_source() {
    let mut s = scene(LightConeId::REFORGED_IN_HELLFIRE);
    grant(&mut s, A::EnergyRegenRate, 1., OWNER);
    s.allies[0].actions = vec![Action {
        kind: ActionKind::Skill,
        ..action("strike", vec![crit(1)])
    }];
    s.allies[1].actions = vec![action("ally", vec![crit(1)])];
    s.allies[0].stats.crit_rate = 1.;
    s.allies[1].stats.crit_rate = 1.;
    s.allies[1].stats.speed = 90.;
    s.max_actions = 3;
    let r = run(&s);
    near(state(&r, FOE).hp, 1000. - 200. - 230. - 260.);
    near(state(&r, OWNER).energy, 20.);
    s.waves[0][0].initial_hp = 100.;
    s.waves.push(vec![unit(UnitId(3), 1.)]);
    near(state(&run(&s), OWNER).energy, 40.);
}

#[test]
fn assists_are_cast_by_the_registered_owner_and_grant_one_layer_each() {
    let mut s = scene(LightConeId::A_STAR_THAT_LIGHTS_THE_NIGHT);
    s.allies[1].stats.speed = 500.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Skill,
        ..action("assist", vec![strike()])
    });
    s.mechanics.assist_skills.insert(
        OWNER,
        AssistSkill {
            action: "assist".into(),
            charges: "charges".into(),
            flag_turns: "turns".into(),
            self_use: "self".into(),
            partner_index: "partner".into(),
            partners: vec![ALLY],
            ..Default::default()
        },
    );
    s.mechanics
        .dynamic_values
        .insert(OWNER, [("charges".into(), 3.)].into());
    s.max_actions = 3;
    let r = run(&s);
    near(state(&r, FOE).hp, 1000. - 120. - 140. - 160.);
    near(state(&r, OWNER).energy, 18.);
    near(state(&r, ALLY).energy, 0.);
    assert_eq!(stack_count(&r, OWNER, "layers"), 3);
}

#[test]
fn elation_actions_restore_points_on_opening_and_every_third_cast() {
    let mut s = scene(LightConeId::SUMMER_RIDES_THE_SURF);
    s.allies[0].stats.speed = 1.;
    moment(
        &mut s,
        vec![sample("speed", A::Speed), sample("elation", A::Elation)],
    );
    s.max_actions = 2;
    let r = run(&s);
    assert_eq!(r.ally_skill_points, 1);
    near(get(&r, OWNER, "speed"), 25.);
    near(get(&r, OWNER, "elation"), 0.);
    s.max_actions = 3;
    let r = run(&s);
    assert_eq!(r.ally_skill_points, 2);
    near(get(&r, OWNER, "cone.23064.count"), 0.);
    assert!(!has(&r, OWNER, "trend"));
}

#[test]
fn any_killer_can_trigger_a_refund_but_only_for_the_wearers_dot() {
    for source in [OWNER, ALLY] {
        let mut s = scene(LightConeId::SOLITARY_HEALING);
        s.waves[0][0].initial_hp = 10.;
        grant(&mut s, A::EnergyRegenRate, 0.5, OWNER);
        let burn = dot(&mut s, "burn", Element::Fire);
        open(&mut s, source, vec![burn]);
        s.allies[1].stats.speed = 150.;
        s.allies[1].actions = vec![action("finish", vec![strike()])];
        let r = run(&s);
        near(
            state(&r, OWNER).energy,
            if source == OWNER { 6. } else { 0. },
        );
    }
}
