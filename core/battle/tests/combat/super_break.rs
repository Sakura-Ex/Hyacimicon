//! 合成输入按单段削韧量手算，覆盖与普通击破共用的结算路径。
use crate::common::*;
use battle_core::{
    elements::{Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Property, PropertyChange},
};

fn hit(element: Element, ratio: Option<f64>) -> Effect {
    hit_on(element, ratio, Target::AllEnemies)
}

fn hit_on(element: Element, ratio: Option<f64>, target: Target) -> Effect {
    Effect::ElementalToughness {
        element,
        amount: 10.,
        efficiency: 0.,
        ignore_weakness: 0.,
        super_break: ratio,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target,
    }
}

fn scene() -> Scenario {
    let mut hero = unit(UnitId(0), 200.);
    hero.actions = vec![action("strike", vec![hit(Element::Imaginary, Some(0.5))])];
    let mut s = scenario(vec![hero], vec![vec![unit(UnitId(1), 100.)]]);
    s.max_actions = 1;
    s.mechanics.toughness.insert(UnitId(1), 0.);
    s.mechanics.max_toughness.insert(UnitId(1), 20.);
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(1), vec![Element::Imaginary]);
    s
}

fn buff(s: &mut Scenario, id: &str, changes: &[(Property, f64)]) -> Effect {
    let add = war_buff(s, id, &[]);
    let definition = s.mechanics.modifier_definitions.get_mut(id).unwrap();
    definition.properties = changes
        .iter()
        .map(|&(property, value)| PropertyChange {
            property,
            value: Expression::Constant { value },
        })
        .collect();
    add
}

#[test]
fn super_break_snapshots_mode_bonus_until_next_segment() {
    let mut s = scene();
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    let grant = buff(&mut s, "grant", &[(Property::SuperBreak, 0.5)]);
    let mut increase = war_buff(
        &mut s,
        "bonus",
        &[(battle_core::modifiers::CurrencyWarsProperty::BreakBonus, 1.)],
    );
    if let Effect::AddModifier { target, .. } = &mut increase {
        *target = Target::AllEnemies;
    }
    s.mechanics.triggers.push(Trigger {
        owner: UnitId(1).into(),
        event: BattleEvent::HpLost,
        subject: Some(UnitId(1).into()),
        action: None,
        uses: 1,
        expires_on: None,
        duration: 0,
        effects: vec![increase],
    });
    s.allies[0].actions[0].effects = vec![
        grant,
        hit(Element::Imaginary, Some(0.5)),
        hit(Element::Imaginary, Some(0.5)),
    ];
    // 第一段 50 + 50，第二段 100 + 100。
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 700.);
}

#[test]
fn each_segment_checks_its_own_target_before_reduction() {
    let mut s = scene();
    for (id, current) in [(UnitId(2), 5.), (UnitId(3), 10.), (UnitId(4), 20.)] {
        let mut enemy = unit(id, 100.);
        enemy.stats.toughness_broken = false;
        s.waves[0].push(enemy);
        s.mechanics.toughness.insert(id, current);
        s.mechanics.max_toughness.insert(id, 20.);
        s.mechanics
            .natural_weaknesses
            .insert(id, vec![Element::Fire]);
    }
    // 普通火击破 200，超击破每段 50。溢出的 5 点不会额外转化。
    s.allies[0].actions[0].effects = vec![hit(Element::Fire, Some(0.5)); 2];
    let r = simulate(&s, 1).unwrap();
    for (id, hp, count) in [
        (UnitId(1), 900., 0),
        (UnitId(2), 750., 1),
        (UnitId(3), 750., 1),
        (UnitId(4), 800., 1),
    ] {
        let u = state(&r, id);
        close(u.hp, hp);
        close(u.toughness, 0.);
        assert_eq!(u.modifiers.len(), count);
        close(u.remaining_distance, if count == 0 { 5000. } else { 7500. });
    }
}

#[test]
fn each_element_uses_the_same_conversion_and_its_own_resistance() {
    for element in Element::ALL {
        let mut s = scene();
        s.mechanics.max_toughness.insert(UnitId(1), 500.);
        s.mechanics.natural_weaknesses.insert(UnitId(1), vec![]);
        s.mechanics.element_profiles.insert(
            UnitId(1),
            ElementProfile {
                resistance: [(element, 0.2)].into(),
                damage_bonus: Default::default(),
            },
        );
        let hero = &mut s.allies[0];
        hero.stats.crit_rate = 1.;
        hero.stats.crit_damage = 5.;
        hero.stats.damage_bonus = 3.;
        hero.actions[0].effects = vec![hit(element, Some(1.))];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(1)).hp, 920.);
    }
}

#[test]
fn efficiency_conversion_break_effect_and_mode_bonuses_are_separate() {
    let mut s = scene();
    let add = buff(
        &mut s,
        "power",
        &[
            (Property::BreakEfficiency, 0.25),
            (Property::Bonus(Attribute::BreakEffect), 0.5),
            (Property::SuperBreakBonus, 0.25),
        ],
    );
    let mut strike = hit(Element::Imaginary, Some(0.5));
    if let Effect::ElementalToughness {
        efficiency,
        break_damage,
        amount,
        ignore_weakness,
        ..
    } = &mut strike
    {
        *efficiency = 0.25;
        *amount = 30.;
        *ignore_weakness = 0.5;
        break_damage.stance_unit = 30.;
        break_damage.break_effect = 0.5;
    }
    s.mechanics.natural_weaknesses.insert(UnitId(1), vec![]);
    s.mechanics.currency_wars.push(CurrencyWarsPanel {
        break_bonus: 0.5,
        basic_bonus: 2.,
        dot_bonus: 3.,
        lucky_hit_rate: 1.,
        lucky_hit_damage: 2.,
        ..Default::default()
    });
    s.waves[0][0].stats.damage_reduction = 0.2;
    s.waves[0][0].stats.vulnerability = 0.1;
    s.allies[0].actions[0].effects = vec![add, strike];
    let r = simulate(&s, 1).unwrap();
    close(
        state(&r, UnitId(1)).hp,
        1000. - 100. * 1.5 * 0.5 * 2. * 1.25 * 1.5 * 0.8 * 1.1,
    );
}

#[test]
fn granted_conversion_is_independent_and_disappears_on_removal() {
    let mut s = scene();
    let grant = buff(&mut s, "grant", &[(Property::SuperBreak, 0.75)]);
    let normal = hit(Element::Imaginary, None);
    s.allies[0].actions[0].effects = vec![
        normal.clone(),
        grant,
        normal.clone(),
        hit(Element::Imaginary, Some(0.5)),
        Effect::RemoveModifier {
            id: "grant".into(),
            from_any_source: true,
            target: Target::SelfUnit,
        },
        normal,
    ];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 800.);
    #[cfg(feature = "diagnostics")]
    {
        let r = battle_core::diagnostics::simulate(&s, 1, true).unwrap();
        let hits: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "super_break_damage")
            .map(|e| {
                assert_eq!(e.critical, Some(false));
                assert_eq!(e.target.clone(), Some(EventId::Unit(UnitId(1))));
                e.amount.unwrap()
            })
            .collect();
        assert_eq!(hits, [75., 50., 75.]);
        assert!(!r
            .events
            .iter()
            .any(|e| matches!(e.kind.as_str(), "break" | "break_damage" | "lucky_hit")));
    }
}

#[test]
fn shield_and_revival_stop_damage_from_spilling_into_the_next_life() {
    let mut s = scene();
    s.waves[0][0].initial_hp = 40.;
    s.waves[0][0].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let grant = buff(&mut s, "grant", &[(Property::SuperBreak, 1.)]);
    s.allies[0].actions[0].effects.insert(0, grant);
    for (shield, expected) in [(10., 500.), (125., 15.)] {
        s.mechanics.triggers = vec![Trigger {
            owner: UnitId(1).into(),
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
        }];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(1)).hp, expected);
        close(state(&r, UnitId(1)).shield, 0.);
    }
}

#[test]
fn recovery_restores_the_normal_gauge_path() {
    let mut s = scene();
    s.max_actions = 3;
    s.allies[0].stats.speed = 150.;
    s.mechanics.toughness_recovery.insert(UnitId(1));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 950.);
    close(state(&r, UnitId(1)).toughness, 10.);
}

/// 主体可复活一次，首位的共生部位以空韧性入场。
pub(super) fn shared_hp_part(hp: f64, speed: f64) -> Scenario {
    let owner = UnitId(1);
    let part = UnitId(2);
    let mut body = unit(owner, 1.);
    body.initial_hp = hp;
    body.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![body, unit(part, speed)]],
    );
    s.max_actions = 1;
    s.mechanics.toughness.insert(part, 0.);
    s.mechanics.max_toughness.insert(part, 90.);
    s.mechanics.enemy_reserves.insert(part, owner);
    s.mechanics.shared_hp_reserves.insert(part);
    s.mechanics.register_trigger(Trigger::new(
        owner,
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemyAt {
            reserve: 0,
            position: EnemyPlacement::BeforeCaster,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    ));
    s
}

fn part_attack(hp: f64, grants: &[(Property, f64)], effects: Vec<Effect>) -> Scenario {
    let mut s = shared_hp_part(hp, 1.);
    let grant = buff(&mut s, "grant", grants);
    s.allies[0].actions[0].effects = vec![
        grant,
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::Slot {
                    row: BattleRow::Front,
                    slot: 0,
                },
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects,
        },
    ];
    // 部位记录命中前通知，出手者记录完成的伤害，便于区分撤销和跳过。
    for (event, target) in [
        (BattleEvent::BeforeDamage, Target::EventTarget),
        (BattleEvent::DamageResolved, Target::SelfUnit),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Energy { amount: 1., target }],
        ));
    }
    s
}

fn check_part_attack(s: &Scenario, hp: f64, before: f64, resolved: f64) {
    let r = simulate(s, 0).unwrap();
    let part = state(&r, UnitId(2));
    close(part.hp, hp);
    close(state(&r, UnitId(1)).hp, hp);
    close(part.energy, before);
    close(state(&r, UnitId(0)).energy, resolved);
}

#[test]
fn shared_hp_segment_stops_after_owner_revival() {
    for (hp, expected, hits) in [(1000., 850., 2.), (40., 500., 1.)] {
        let s = part_attack(
            hp,
            &[(Property::SuperBreak, 1.)],
            vec![hit_on(Element::Fire, Some(0.5), Target::ContextTarget)],
        );
        check_part_attack(&s, expected, hits, hits);
    }
}

#[test]
fn shared_hp_group_only_converts_segments_from_the_current_life() {
    // 直伤开启攻击组。首段的 50 点触发复活后，新段仍可转化 50 + 100 点。
    for (hp, segments, expected, hits) in [
        (1000., 1, 849., 3.),
        (1000., 2, 699., 4.),
        (40., 1, 500., 2.),
        (40., 2, 350., 4.),
    ] {
        let target = Target::ContextTarget;
        let mut effects = vec![damage(1., target)];
        effects.extend(vec![hit_on(Element::Fire, Some(0.5), target); segments]);
        let s = part_attack(hp, &[(Property::SkillSuperBreak, 1.)], effects);
        check_part_attack(&s, expected, hits, hits);
    }
}

#[test]
fn shared_hp_group_rechecks_owner_between_sources() {
    let target = Target::ContextTarget;
    let grants = [
        (Property::SkillSuperBreak, 1.),
        (Property::AttackSuperBreak, 0.5),
        (Property::TeamSuperBreak, 0.5),
    ];
    let effects = vec![damage(1., target), hit_on(Element::Fire, None, target)];
    let control = part_attack(1000., &grants, effects);
    check_part_attack(&control, 799., 4., 4.);

    // 命中前复活会撤销首笔超击破，结算后复活会保留它。两者都停止后续行迹和队友转化。
    for (event, resolved) in [
        (BattleEvent::BeforeDamage, 1.),
        (BattleEvent::DamageResolved, 2.),
    ] {
        let mut s = control.clone();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::BreakDamage,
                },
                then_effects: vec![Effect::ConsumeHp {
                    cost: HpCost::Max { ratio: 1. },
                    minimum_hp: 0.,
                    target: Target::EventTarget,
                }],
                else_effects: vec![],
            }],
        ));
        check_part_attack(&s, 500., 2., resolved);
    }
}

#[test]
fn break_vulnerability_adds_to_regular_vulnerability_only_on_break_hits() {
    let mut s = scene();
    s.waves[0][0].stats.vulnerability = 0.1;
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 10.);
    let mut debuff = buff(&mut s, "exposed", &[(Property::BreakVulnerability, 0.3)]);
    if let Effect::AddModifier { target, .. } = &mut debuff {
        *target = Target::AllEnemies;
    }
    let strike = hit(Element::Imaginary, Some(0.5));
    s.allies[0].actions[0].effects = vec![
        debuff,
        strike.clone(),
        strike,
        damage(100., Target::AllEnemies),
    ];
    // 虚数首次击破和超击破各 50，两种易伤加算。直伤只读取通用易伤。
    close(
        state(&simulate(&s, 1).unwrap(), UnitId(1)).hp,
        1000. - 100. * 1.4 - 100. * 1.1,
    );
}

#[test]
fn stacked_grant_is_one_conversion_and_other_sources_keep_their_own_hits() {
    let mut s = scene();
    let grant = buff(&mut s, "grant", &[(Property::SuperBreak, 0.25)]);
    let second = buff(&mut s, "second", &[(Property::SuperBreak, 0.75)]);
    s.allies[0].actions[0].effects =
        vec![grant.clone(), grant, second, hit(Element::Imaginary, None)];
    let result = simulate(&s, 4).unwrap();
    close(state(&result, UnitId(1)).hp, 875.);
    #[cfg(feature = "diagnostics")]
    {
        let r = battle_core::diagnostics::simulate(&s, 4, true).unwrap();
        let amounts: Vec<_> = r
            .events
            .iter()
            .filter(|e| e.kind == "super_break_damage")
            .map(|e| e.amount.unwrap())
            .collect();
        assert_eq!(amounts, [50., 75.]);
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn old_json_stays_opt_in_and_new_json_round_trips() {
    let mut raw = serde_json::to_value(hit(Element::Imaginary, None)).unwrap();
    assert!(raw.get("super_break").is_none());
    let mut s = scene();
    for (value, hp) in [(None, 1000.), (Some(0.5), 950.)] {
        if let Some(ratio) = value {
            raw["super_break"] = serde_json::json!(ratio);
        }
        let effect: Effect = serde_json::from_value(raw.clone()).unwrap();
        assert_eq!(serde_json::to_value(&effect).unwrap(), raw);
        s.allies[0].actions[0].effects = vec![effect];
        close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, hp);
    }
}

#[test]
fn invalid_multipliers_fail_and_zero_contributes_no_hit() {
    for ratio in [f64::NAN, f64::INFINITY, -1.] {
        let mut s = scene();
        s.allies[0].actions[0].effects = vec![hit(Element::Fire, Some(ratio))];
        assert!(simulate(&s, 1).is_err());
    }
    let mut s = scene();
    s.allies[0].actions[0].effects = vec![hit(Element::Fire, Some(0.))];
    close(state(&simulate(&s, 1).unwrap(), UnitId(1)).hp, 1000.);
}

#[test]
fn locked_gauge_still_converts_only_eligible_reduction() {
    for (weak, ignore, zone, loss) in [
        (true, 0., true, 67.5),
        (false, 0., true, 0.),
        (false, 0.5, true, 33.75),
        (true, 0., false, 0.),
    ] {
        let mut s = scene();
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.toughness.insert(UnitId(1), 20.);
        if !weak {
            s.mechanics
                .natural_weaknesses
                .get_mut(&UnitId(1))
                .unwrap()
                .clear();
        }
        let mut lock = buff(&mut s, "lock", &[(Property::ToughnessLock, 1.)]);
        if let Effect::AddModifier { target, .. } = &mut lock {
            *target = Target::AllEnemies;
        }
        let grant = buff(
            &mut s,
            "zone",
            &[(Property::SuperBreakBeforeBreak, if zone { 1. } else { 0. })],
        );
        let mut strike = hit(Element::Imaginary, Some(0.5));
        if let Effect::ElementalToughness {
            ignore_weakness,
            efficiency,
            ..
        } = &mut strike
        {
            *ignore_weakness = ignore;
            *efficiency = 0.5;
        }
        s.allies[0].actions[0].effects = vec![lock, grant, strike];
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(1)).toughness, 20.);
        close(state(&r, UnitId(1)).hp, 1000. - loss);
    }
}
#[test]
fn fixed_reduction_ignores_efficiency_and_weakness_and_uses_source() {
    let mut s = scene();
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(1), 20.);
    let grant = buff(
        &mut s,
        "zone",
        &[
            (Property::SuperBreakBeforeBreak, 1.),
            (Property::SuperBreak, 0.5),
            (Property::BreakEfficiency, 0.5),
        ],
    );
    let fixed = Effect::FixedElementalToughness {
        source: Target::SelfUnit,
        ignore_weakness: 1.,
        amount: Expression::Constant { value: 10. },
        element: Element::Fire,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::AllEnemies,
    };
    s.allies[0].actions[0].effects = vec![grant, fixed];
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).toughness, 10.);
    close(state(&r, UnitId(1)).hp, 955.);
}

#[test]
fn break_hit_filters_read_the_victim_and_include_the_segment_panel() {
    use battle_core::{
        mechanics::attributes::Read,
        modifiers::{HitFilter, HitStat},
    };
    let mut s = scene();
    let victim = UnitId(1);
    s.waves[0][0].stats.defense = 210.;
    let grant = buff(
        &mut s,
        "gate",
        &[(Property::Bonus(Attribute::BreakEffect), 0.25)],
    );
    let changes = &mut s
        .mechanics
        .modifier_definitions
        .get_mut("gate")
        .unwrap()
        .properties;
    for (filter, value) in [
        (
            HitFilter::Any,
            Expression::When {
                condition: Box::new(Condition::ContextTargetHasWeakness {
                    element: Element::Imaginary,
                }),
                value: Box::new(Expression::Constant { value: 0.05 }),
            },
        ),
        (
            HitFilter::Break,
            Expression::Attribute {
                stat: Attribute::BreakEffect,
                read: Read::Total,
            },
        ),
        (HitFilter::SuperBreak, Expression::Constant { value: 0.1 }),
    ] {
        changes.push(PropertyChange {
            property: Property::HitBonus {
                filter,
                stat: HitStat::DefenseIgnore,
            },
            value,
        });
    }
    let strike = &mut s.allies[0].actions[0].effects;
    if let Effect::ElementalToughness { break_damage, .. } = &mut strike[0] {
        break_damage.break_effect = 0.5;
    }
    strike.insert(0, grant);
    // 同一削韧段，破韧前仅吃击破加成，已破韧时还计超击破加成。
    for (gauge, ignored) in [(10., 0.80), (0., 0.90)] {
        s.mechanics.toughness.insert(victim, gauge);
        s.waves[0][0].stats.toughness_broken = gauge == 0.;
        let hp = state(&simulate(&s, 1).unwrap(), victim).hp;
        close(1000. - hp, 50. * 1.75 / (2. - ignored));
    }
}

#[test]
fn grouped_super_break_keeps_one_hp_loss_across_different_panel_values() {
    use battle_core::{
        mechanics::attributes::Read,
        modifiers::{HitFilter, HitStat},
    };
    for with_gate in [false, true] {
        let mut s = scene();
        let victim = UnitId(1);
        let grant = buff(&mut s, "group", &[(Property::SkillSuperBreak, 1.)]);
        let expose = buff(&mut s, "expose", &[(Property::Vulnerability, 1.)]);
        s.mechanics.register_trigger(Trigger {
            subject: Some(victim.into()),
            uses: 1,
            ..Trigger::new(victim, BattleEvent::HpLost, vec![expose])
        });
        if with_gate {
            s.waves[0][0].stats.defense = 210.;
            s.mechanics
                .modifier_definitions
                .get_mut("group")
                .unwrap()
                .properties
                .push(PropertyChange {
                    property: Property::HitBonus {
                        filter: HitFilter::SuperBreak,
                        stat: HitStat::DefenseIgnore,
                    },
                    value: Expression::Attribute {
                        stat: Attribute::BreakEffect,
                        read: Read::Total,
                    },
                });
        }
        let first = hit(Element::Imaginary, None);
        let mut second = first.clone();
        if let Effect::ElementalToughness { break_damage, .. } = &mut second {
            break_damage.break_effect = 0.5;
        }
        s.allies[0].actions[0].effects = vec![
            grant,
            Effect::AttackInstance {
                effects: vec![first, second],
            },
        ];
        // 两段按各自面板计防御，合并扣血后才触发易伤。
        let hp = state(&simulate(&s, 1).unwrap(), victim).hp;
        close(
            hp,
            if with_gate {
                1000. - 100. / 2. - 150. / 1.5
            } else {
                750.
            },
        );
    }
}

#[test]
fn stance_only_checks_weakness_per_target_and_breaks_without_damage_or_hits() {
    use battle_core::elements::DamageElement;
    let mut s = scene();
    s.mechanics
        .battle_profiles
        .insert(UnitId(0), BattleProfile::new(1, None, Element::Ice));
    s.waves[0].clear();
    for (id, gauge, weaknesses) in [
        (UnitId(1), 8., vec![Element::Ice]),
        (UnitId(2), 12., vec![]),
        (UnitId(3), 16., vec![Element::Fire]),
    ] {
        let mut enemy = unit(id, 100.);
        enemy.stats.toughness_broken = false;
        s.waves[0].push(enemy);
        s.mechanics.toughness.insert(id, gauge);
        s.mechanics.max_toughness.insert(id, 20.);
        s.mechanics.natural_weaknesses.insert(id, weaknesses);
    }
    let grant = buff(
        &mut s,
        "grant",
        &[
            (Property::SuperBreakBeforeBreak, 1.),
            (Property::SuperBreak, 1.),
            (Property::BreakEfficiency, 1.),
        ],
    );
    for (event, amount) in [
        (BattleEvent::BeforeBreak, 1.),
        (BattleEvent::Break, 2.),
        (BattleEvent::AttackStart, 10.),
        (BattleEvent::Hit, 10.),
        (BattleEvent::BeforeDamage, 10.),
        (BattleEvent::DamageResolved, 10.),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            event,
            vec![Effect::Energy {
                amount,
                target: Target::SelfUnit,
            }],
        ));
    }
    let amount = Expression::TargetToughness {
        target: Target::ContextTarget,
        ratio: false,
    };
    // 在外层绑定属性提供者，内层逐敌人读取韧性。
    let by_element = |ignore_weakness| Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Friendly),
        effects: vec![Effect::ElementalToughnessOnly {
            amount: amount.clone(),
            element: DamageElement::Unit {
                target: Target::ContextTarget,
            },
            ignore_weakness,
            efficiency: None,
            target: Target::AllEnemies,
        }],
    };
    let raw = Effect::DynamicToughness {
        amount: amount.clone(),
        target: Target::AllEnemies,
    };
    for (effect, remaining, energy) in [
        (by_element(0.), [0., 12., 16.], 3.),
        (by_element(0.25), [0., 9., 12.], 3.),
        (raw, [0., 0., 0.], 9.),
    ] {
        s.allies[0].actions[0].effects = vec![grant.clone(), effect];
        let r = simulate(&s, 4).unwrap();
        close(state(&r, UnitId(0)).energy, energy);
        for (enemy, left) in s.waves[0].iter().zip(remaining) {
            let enemy = state(&r, enemy.id);
            close(enemy.toughness, left);
            assert_eq!(enemy.toughness_broken, left == 0.);
            close(enemy.hp, 1000.);
        }
    }
    s.mechanics.natural_weaknesses.remove(&UnitId(2));
    s.allies[0].actions[0].effects = vec![by_element(0.)];
    let error = simulate(&s, 4).unwrap_err();
    assert!(
        error.contains("missing natural weaknesses for toughness target"),
        "{error}"
    );
}

#[test]
fn stance_only_reveals_hidden_weakness_on_actual_loss_and_respects_lock() {
    use battle_core::elements::DamageElement;
    for locked in [false, true] {
        let mut s = scene();
        s.waves[0][0].stats.toughness_broken = false;
        s.mechanics.toughness.insert(UnitId(1), 10.);
        let mut effects = vec![
            Effect::SetHiddenWeakness {
                target: Target::AllEnemies,
                element: Some(Element::Wind),
            },
            buff(&mut s, "efficiency", &[(Property::BreakEfficiency, 0.5)]),
        ];
        if locked {
            effects.push(
                timed_status(
                    &mut s,
                    "lock",
                    StatusKind::Buff,
                    2,
                    &[Property::ToughnessLock],
                    None,
                    Target::AllEnemies,
                )
                .unwrap(),
            );
        }
        effects.push(Effect::ElementalToughnessOnly {
            amount: Expression::Constant { value: 3. },
            element: DamageElement::Fixed {
                element: Element::Wind,
            },
            ignore_weakness: 0.,
            efficiency: Some(0.5),
            target: Target::AllEnemies,
        });
        s.allies[0].actions[0].effects = vec![Effect::AttackInstance { effects }];
        s.mechanics.register_trigger(Trigger::new(
            UnitId(0),
            BattleEvent::AttackCompleted,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::Event {
                    field: EventValue::ToughnessLoss,
                },
            }],
        ));
        let r = simulate(&s, 4).unwrap();
        let enemy = state(&r, UnitId(1));
        let loss = if locked { 0. } else { 6. };
        close(enemy.toughness, 10. - loss);
        close(state(&r, UnitId(0)).energy, loss);
        assert_eq!(
            enemy
                .weaknesses
                .as_ref()
                .unwrap()
                .all
                .contains(&Element::Wind),
            !locked
        );
    }
}

#[test]
fn stance_break_ratio_and_dynamic_reduction_are_independent() {
    use battle_core::expression::TargetContextField;
    let mut s = scene();
    s.waves[0].push(unit(UnitId(2), 100.));
    for enemy in &mut s.waves[0] {
        enemy.stats.toughness_broken = false;
        s.mechanics.toughness.insert(enemy.id, 10.);
        s.mechanics.max_toughness.insert(enemy.id, 20.);
    }
    s.mechanics.natural_weaknesses.insert(UnitId(2), vec![]);
    let break_damage = BreakDamage {
        level_multiplier: 100.,
        stance_unit: 10.,
        break_effect: 0.,
    };
    s.allies[0].actions[0].effects = vec![
        Effect::AdditionalBreakDamage {
            element: Element::Imaginary,
            ratio: Expression::TargetContext {
                field: TargetContextField::TargetIndex,
            },
            break_damage,
            target: Target::AllEnemies,
        },
        Effect::DynamicElementalToughness {
            amount: Expression::TargetToughness {
                target: Target::ContextTarget,
                ratio: false,
            },
            hits: 1,
            element: Element::Imaginary,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: Target::AllEnemies,
        },
    ];
    let r = simulate(&s, 4).unwrap();
    // 额外虚数击破按未破韧的 0.9 倍分别扣 45 和 90。仅首位另受 50 点初次击破。
    close(state(&r, UnitId(1)).hp, 905.);
    close(state(&r, UnitId(1)).toughness, 0.);
    close(state(&r, UnitId(2)).hp, 910.);
    close(state(&r, UnitId(2)).toughness, 10.);
}
