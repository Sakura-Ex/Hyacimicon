//! 分组互斥、来源筛选与每次命中读取的防御参数。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{engine::simulate, expression::Expression as X, model::*, modifiers::*};

fn mark(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.to_owned(),
        target,
        stacks: X::Constant { value: 1. },
    }
}
fn rule(property: Property, amount: f64, stack_mode: StackMode) -> ModifierDefinition {
    ModifierDefinition {
        properties: vec![PropertyChange {
            property,
            value: X::Constant { value: amount },
        }],
        stack_mode,
        max_stacks: 1,
        lifetime: None,
    }
}

#[test]
fn group_replacement_needs_a_successful_application_and_is_scoped_to_the_holder() {
    for succeeds in [false, true] {
        let (a, b, x, y) = (UnitId(0), UnitId(1), UnitId(2), UnitId(3));
        let mut s = scenario(
            vec![unit(a, 100.), unit(b, 99.)],
            vec![vec![unit(x, 1.), unit(y, 1.)]],
        );
        s.max_actions = 2;
        for (id, n) in [("a", 0.1), ("b", 0.3)] {
            s.mechanics.modifier_definitions.insert(
                id.into(),
                rule(Property::Vulnerability, n, StackMode::ReplaceGroup(7)),
            );
        }
        s.mechanics.status_rules.insert(
            "b".into(),
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: Some(Chance::Fixed(f64::from(succeeds))),
            },
        );
        s.allies[0].actions = vec![action("open", vec![mark("a", Target::AllEnemies)])];
        s.allies[1].actions = vec![action(
            "test",
            vec![
                Effect::Conditional {
                    condition: Condition::HasModifierGroup {
                        group: 7,
                        target: Target::AbilityTarget,
                    },
                    then_effects: vec![mark("b", Target::AbilityTarget)],
                    else_effects: vec![],
                },
                damage(100., Target::AllEnemies),
            ],
        )];
        let r = simulate(&s, 1).unwrap();
        let mut hp = [x, y].map(|id| {
            let v = state(&r, id);
            assert_eq!(v.modifiers.len(), 1);
            v.hp
        });
        hp.sort_by(f64::total_cmp);
        close(hp[0], if succeeds { 870. } else { 890. });
        close(hp[1], 890.);
    }
}

#[test]
fn critical_damage_from_a_mark_and_defense_ignore_are_local_to_the_hit() {
    let (a, b, x) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(vec![unit(a, 100.), unit(b, 99.)], vec![vec![unit(x, 1.)]]);
    s.max_actions = 2;
    s.waves[0][0].stats.defense = 210.;
    s.mechanics.modifier_definitions.insert(
        "mark".into(),
        rule(
            Property::CritDamageTakenFromSource,
            0.2,
            StackMode::ReplaceGroup(5),
        ),
    );
    let mut pierce = rule(
        Property::HitBonus {
            filter: HitFilter::Attacks {
                basic: true,
                skill: false,
                ultimate: true,
                insert: false,
            },
            stat: HitStat::DefenseIgnore,
        },
        1.,
        StackMode::ReplaceBySource,
    );
    pierce.properties[0].value = X::Hit {
        field: battle_core::expression::HitValue::MarkedByAttacker(5),
    };
    s.mechanics
        .modifier_definitions
        .insert("pierce".into(), pierce);
    for (i, unit) in s.allies.iter_mut().enumerate() {
        unit.stats.crit_rate = 1.;
        let mut effects = vec![mark("pierce", Target::SelfUnit)];
        if i == 0 {
            effects.push(mark("mark", Target::AllEnemies));
        }
        effects.push(Effect::Damage {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            hits: 1,
            can_crit: true,
            target: Target::AllEnemies,
        });
        unit.actions = vec![action("hit", effects)];
    }
    close(state(&simulate(&s, 1).unwrap(), x).hp, 1000. - 220. - 100.);
    s.allies[0].actions[0].kind = ActionKind::Skill;
    close(state(&simulate(&s, 1).unwrap(), x).hp, 1000. - 110. - 100.);
}

#[test]
fn an_attack_and_its_alias_match_each_bonus_once() {
    let (a, x) = (UnitId(0), UnitId(1));
    for (basic, insert, expected) in [
        (true, true, 150.),
        (true, false, 150.),
        (false, true, 150.),
        (false, false, 100.),
    ] {
        let mut s = scenario(vec![unit(a, 100.)], vec![vec![unit(x, 1.)]]);
        s.max_actions = 1;
        s.mechanics.modifier_definitions.insert(
            "bonus".into(),
            rule(
                Property::HitBonus {
                    filter: HitFilter::Attacks {
                        basic,
                        skill: true,
                        ultimate: false,
                        insert,
                    },
                    stat: HitStat::Damage,
                },
                0.5,
                StackMode::ReplaceBySource,
            ),
        );
        s.allies[0].actions = vec![action(
            "basic",
            vec![
                mark("bonus", Target::SelfUnit),
                Effect::WithAttackTypeAlias {
                    original: AttackType::Direct,
                    regarded_as: AttackType::Insert,
                    effects: vec![damage(100., Target::AllEnemies)],
                },
            ],
        )];
        close(state(&simulate(&s, 1).unwrap(), x).hp, 1000. - expected);
    }
}

#[test]
fn before_damage_reads_hit_type_and_applies_only_to_the_matching_segment() {
    let (a, x) = (UnitId(0), UnitId(1));
    let mut s = scenario(vec![unit(a, 100.)], vec![vec![unit(x, 1.)]]);
    s.max_actions = 1;
    s.mechanics.modifier_definitions.insert(
        "tag".into(),
        rule(Property::Vulnerability, 0.5, StackMode::ReplaceBySource),
    );
    s.mechanics.triggers.push(Trigger::new(
        a,
        BattleEvent::BeforeDamage,
        vec![Effect::Conditional {
            condition: Condition::HitAttackType {
                attack_type: AttackType::Insert,
            },
            then_effects: vec![mark("tag", Target::EventTarget)],
            else_effects: vec![],
        }],
    ));
    s.allies[0].actions = vec![action(
        "two",
        vec![
            damage(100., Target::AllEnemies),
            Effect::WithAttackTypeAlias {
                original: AttackType::Direct,
                regarded_as: AttackType::Insert,
                effects: vec![damage(100., Target::AllEnemies)],
            },
        ],
    )];
    close(state(&simulate(&s, 1).unwrap(), x).hp, 750.);
}

#[test]
fn a_bonus_to_the_base_applies_before_damage_multipliers_and_only_to_its_source() {
    let (a, b, x) = (UnitId(0), UnitId(1), UnitId(2));
    let mut s = scenario(vec![unit(a, 100.), unit(b, 99.)], vec![vec![unit(x, 1.)]]);
    s.max_actions = 2;
    s.mechanics.modifier_definitions.insert(
        "base".into(),
        rule(Property::HitBaseFromSource, 40., StackMode::ReplaceBySource),
    );
    s.allies[0].stats.damage_bonus = 0.5;
    s.allies[0].actions = vec![action(
        "tag",
        vec![
            mark("base", Target::AllEnemies),
            damage(100., Target::AllEnemies),
        ],
    )];
    s.allies[1].actions = vec![action("other", vec![damage(100., Target::AllEnemies)])];
    close(state(&simulate(&s, 1).unwrap(), x).hp, 1000. - 210. - 100.);
}

#[test]
fn derived_damage_keeps_the_listener_amount_source_element_and_recipient_defenses() {
    use battle_core::elements::{Element, ElementProfile};
    let (a, b, x) = (UnitId(0), UnitId(1), UnitId(2));
    for (formula, expected) in [
        (FinalFormulaType::Default, 150.),
        (FinalFormulaType::ByPureDamage, 75.),
        (FinalFormulaType::ByBaseDamage, 100.),
    ] {
        let mut s = scenario(vec![unit(a, 100.), unit(b, 90.)], vec![vec![unit(x, 1.)]]);
        s.max_actions = 1;
        s.mechanics
            .battle_profiles
            .insert(b, BattleProfile::new(1, None, Element::Ice));
        for u in [a, b, x] {
            s.mechanics.element_profiles.insert(
                u,
                ElementProfile {
                    damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                    resistance: Element::ALL
                        .map(|e| (e, if e == Element::Ice { 0.25 } else { 0. }))
                        .into(),
                },
            );
        }
        s.allies[1].stats.damage_bonus = 1.;
        s.allies[1].stats.max_hp = 2000.;
        // 首位角色给队友转交一笔由首位生命上限计算的伤害。队友的自身面板只影响普通公式。
        s.allies[0].actions = vec![action(
            "share",
            vec![Effect::WithTargets {
                selection: TargetSelection {
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                effects: vec![Effect::DerivedDamage {
                    source: Target::ContextTarget,
                    amount: X::Multiply {
                        left: Box::new(X::MaxHp),
                        right: Box::new(X::Constant { value: 0.1 }),
                    },
                    final_formula: formula,
                    target: Target::AllEnemies,
                }],
            }],
        )];
        let reward = |amount| Effect::Energy {
            amount,
            target: Target::SelfUnit,
        };
        s.mechanics.triggers.push(Trigger::new(
            b,
            BattleEvent::DamageResolved,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::AdditionalDamage,
                },
                then_effects: vec![reward(1.)],
                else_effects: vec![],
            }],
        ));
        for event in [BattleEvent::AttackCompleted, BattleEvent::Hit] {
            s.mechanics
                .triggers
                .push(Trigger::new(b, event, vec![reward(5.)]));
        }
        let r = simulate(&s, 1).unwrap();
        close(state(&r, x).hp, 1000. - expected);
        close(state(&r, b).energy, 1.);
    }
}
