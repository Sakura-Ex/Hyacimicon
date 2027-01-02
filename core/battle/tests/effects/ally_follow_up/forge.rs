//! S2 4.6.54 characters-015，一星 1507029901、1507020401。仅取结界已开后的攻击回调，
//! 不装配开场全体挂标和结界增伤。假设附伤按持刀者的固定风属性、每名敌人一次，先附伤再挂标。
use super::*;
use battle_core::{
    elements::{
        DamageElement::Fixed,
        Element::{Fire, Wind},
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

fn num(value: f64) -> E {
    E::Constant { value }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn scene_with_blade(initial: f64) -> Scenario {
    // 已知前台持刀者装备两件，后台千冶·刃没有装备。
    let equipment = 2.;
    let mut holder = unit(UnitId(0), 100.);
    holder.stats.damage_bonus = 0.5 + 0.05 * equipment;
    holder.actions = vec![action(
        "sweep",
        vec![Effect::WithTargets {
            selection: TargetSelection {
                count: Some(2),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::DynamicElementalDamage {
                scale: Scale::Attack,
                ratio: num(1.),
                flat: num(0.),
                hits: 2,
                element: Fixed { element: Wind },
                attack_type: AttackType::Direct,
                can_crit: false,
                target: Target::ContextTarget,
            }],
        }],
    )];
    let mut forge = unit(UnitId(1), 95.);
    forge.stats.max_hp = 100.;
    forge.initial_hp = 100.;
    forge.actions = vec![
        burial("skill", ActionKind::Skill, AttackType::Direct),
        burial("chase", ActionKind::FollowUp, AttackType::Pursued),
    ];
    let mut s = scenario(
        vec![holder, forge],
        vec![vec![
            unit(UnitId(2), 1.),
            unit(UnitId(3), 1.),
            unit(UnitId(4), 1.),
        ]],
    );
    s.max_actions = 1;
    s.max_av = 110.;
    s.mechanics.ally_positions = [BattleRow::Front, BattleRow::Back]
        .map(|row| BattlePosition::Line { row, slot: 0 })
        .into();
    install_wind_profiles(&mut s);
    for (id, profile) in &mut s.mechanics.element_profiles {
        profile.resistance.insert(Fire, 0.);
        profile.damage_bonus.insert(Fire, 0.);
        if *id == UnitId(1) {
            profile.damage_bonus.insert(Wind, 0.25);
        }
    }
    for enemy in &s.waves[0] {
        s.mechanics.base_defense.insert(enemy.id, 0.);
    }
    s.mechanics.modifier_definitions.insert(
        "煞火缠身".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::DefenseAddedRatio,
                    value: num(-0.3),
                },
                PropertyChange {
                    property: Property::Vulnerability,
                    value: num(0.5),
                },
            ],
        },
    );
    s.mechanics
        .dynamic_values
        .insert(UnitId(1), [("charge".into(), initial)].into());
    s.mechanics.triggers.push(holder_listener(equipment));
    s
}

fn holder_listener(equipment: f64) -> Trigger {
    let extra = Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::MaxHp,
        ratio: num(1.2 + 0.12 * equipment),
        flat: num(0.),
        element: Fixed { element: Wind },
        attack_type: AttackType::Direct,
        can_crit: false,
        counts_as_hit: false,
        target: Target::ContextTarget,
    };
    let mark = Effect::AddModifier {
        id: "煞火缠身".into(),
        stacks: num(1.),
        target: Target::ContextTarget,
    };
    let charge = || E::Variable {
        key: "charge".into(),
    };
    let change = |delta| {
        write(
            "charge",
            E::Add {
                left: charge().into(),
                right: num(delta).into(),
            },
        )
    };
    let full = Condition::Compare {
        left: charge(),
        comparison: Comparison::GreaterEqual,
        right: num(9.),
    };
    let payout = vec![
        change(-9.),
        Effect::Energy {
            amount: 25.,
            target: Target::SelfUnit,
        },
        Effect::Request {
            kind: RequestKind::FollowUp,
            action: Some("chase".into()),
            target: Target::SelfUnit,
        },
    ];
    hook(
        UnitId(1),
        BattleEvent::AfterAttack,
        Some(UnitId(0)),
        vec![
            Effect::ForEachAttackTarget {
                effects: vec![extra, mark],
            },
            change(1.),
            when(full, payout),
        ],
    )
}

#[test]
fn tempered_blade_hits_and_marks_each_recipient_once_but_charges_per_attack() {
    let mut s = scene_with_blade(0.);
    s.mechanics.triggers.push(hook(
        UnitId(0),
        BattleEvent::DamageResolved,
        Some(UnitId(1)),
        vec![when(
            Condition::EventFlag {
                flag: EventFlag::AdditionalDamage,
            },
            vec![Effect::SetDynamicValue {
                key: "from_forge".into(),
                value: E::Event {
                    field: EventValue::Damage,
                },
                target: Target::EventTarget,
            }],
        )],
    ));
    let r = simulate(&s, 42).unwrap();
    for id in [UnitId(2), UnitId(3)] {
        let target = state(&r, id);
        // 持刀者两段各 10 × 1.6，附伤取千冶·刃生命上限 100 × 1.44 × 风增伤 1.25。
        close(target.dynamic_values[&"from_forge".into()], 180.);
        close(target.hp, 788.);
        let [mark] = target.modifiers.as_slice() else {
            panic!("expected a single mark on {id}")
        };
        assert_eq!(
            (mark.id.as_str(), &mark.source),
            ("煞火缠身", &EventId::Unit(UnitId(1)))
        );
    }
    let untouched = state(&r, UnitId(4));
    close(untouched.hp, 1000.);
    assert!(untouched.modifiers.is_empty());
    close(state(&r, UnitId(1)).dynamic_values[&"charge".into()], 1.);
}

fn burial(id: &str, kind: ActionKind, attack_type: AttackType) -> Action {
    let hit = |ratio, target| Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: num(ratio),
        flat: num(0.),
        element: Fixed { element: Fire },
        attack_type,
        can_crit: false,
        target,
    };
    // 1507020201。假设四段随机攻击可重复命中。
    Action {
        kind,
        ..action(
            id,
            vec![
                hit(1., Target::AllEnemies),
                Effect::Repeat {
                    count: num(4.),
                    effects: vec![hit(0.4, Target::EnemyRandomUniform)],
                },
            ],
        )
    }
}

#[test]
fn ninth_charge_queues_a_follow_up_distinct_from_an_extra_skill() {
    let mut s = scene_with_blade(8.);
    // 1507021401：仅给普通战技配置 30 点回能。满九触发的施放是否也回能、是否自充仍待核。
    s.allies[1].actions[0].energy_gain = 30.;
    let flag = |key, condition| when(condition, vec![write(key, num(1.))]);
    s.mechanics.triggers.push(hook(
        UnitId(1),
        BattleEvent::Hit,
        Some(UnitId(1)),
        vec![
            flag(
                "skill",
                Condition::ActionKind {
                    kind: ActionKind::Skill,
                },
            ),
            flag(
                "follow_up",
                Condition::ActionKind {
                    kind: ActionKind::FollowUp,
                },
            ),
            flag(
                "pursued",
                Condition::HitAttackType {
                    attack_type: AttackType::Pursued,
                },
            ),
            flag("extra_skill", Condition::ExtraSkill),
            write(
                "hits",
                E::Event {
                    field: EventValue::HitIndex,
                },
            ),
        ],
    ));
    // 持刀者出手、独立追击、千冶·刃自然回合的战技。
    for (actions, energy) in [(1, 25.), (2, 25.), (3, 55.)] {
        s.max_actions = actions;
        let r = simulate(&s, 42).unwrap();
        let forge = state(&r, UnitId(1));
        let flags = &forge.dynamic_values;
        assert_eq!(r.actions, actions);
        close(flags[&"charge".into()], 0.);
        close(forge.energy, energy);
        assert_eq!(flags.contains_key(&"follow_up".into()), actions >= 2);
        assert_eq!(flags.contains_key(&"pursued".into()), actions >= 2);
        assert_eq!(flags.contains_key(&"skill".into()), actions == 3);
        assert!(!flags.contains_key(&"extra_skill".into()));
        if actions >= 2 {
            close(flags[&"hits".into()], 7.);
        }
    }
}
