//! 4.7 GridFight 121202。前后台 Skill21 的五段伤害均读取本次耗层和清空标志。
//! 后台按 BattleEvent 的攻击公式结算，清空加成并入每段倍率。
use crate::{
    characters::{destruction::jingliu as base, skill_growth_steps},
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

const SYZYGY: &str = "jingliu.syzygy";
const MOON: &str = "jingliu.moonlight";
const STATE: &str = "jingliu.transmigration";
const TEAM: &str = "jingliu.team_damage";
const PAID: &str = "jingliu.hp_paid";
const SPENT: &str = "jingliu.spent";
const EMPTY: &str = "jingliu.depleted";
const E1: &str = "jingliu.back.rank1";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn mul(left: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(factor).into(),
    }
}

fn write(target: Target, key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: key.into(),
        value,
    }
}

fn set(key: &str, value: Expr) -> Effect {
    write(SelfUnit, key, value)
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: false,
    }
}

fn cmp(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn front(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

fn drain() -> Vec<Effect> {
    vec![front(vec![Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 0.05 },
        minimum_hp: 1.,
        target: ContextTarget,
    }])]
}

fn refund() -> Effect {
    let paid = Expr::TargetVariable {
        target: ContextTarget,
        key: PAID.into(),
        default: 0.,
    };
    front(vec![when(
        cmp(paid.clone(), Comparison::Greater, 0.),
        vec![
            Effect::DynamicHeal {
                amount: mul(paid, 0.8),
                target: ContextTarget,
            },
            write(ContextTarget, PAID, n(0.)),
        ],
    )])
}

fn gain(input: &CharacterBuild) -> Vec<Effect> {
    let cap = if input.eidolons >= 6 { 6. } else { 5. };
    vec![Effect::Conditional {
        condition: cmp(var(SYZYGY), Comparison::Less, cap),
        then_effects: vec![set(SYZYGY, add(var(SYZYGY), n(1.)))],
        else_effects: if input.traces.b3 {
            vec![apply(base::OVERFLOW, SelfUnit)]
        } else {
            vec![]
        },
    }]
}

fn growth(level: u8) -> f64 {
    1. + 0.1 * skill_growth_steps(level)
}

fn damage(target: Target, ratio: Expr) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }
}

fn enhanced(input: &CharacterBuild, i: usize, back: bool) -> Action {
    let mut effects = if back {
        if input.eidolons >= 1 {
            vec![apply(E1, SelfUnit)]
        } else {
            vec![]
        }
    } else {
        base::before_attack(input)
    };

    let cost = if back && input.eidolons >= 6 { 2. } else { 1. };

    // 在队友扣血之前确定本次耗层，在伤害结算之后才扣除朔望。
    effects.extend([
        set(SPENT, n(cost)),
        Effect::Chance {
            chance: Chance::Fixed(0.3),
            target: SelfUnit,
            effects: vec![set(SPENT, var(SYZYGY))],
        },
        set(EMPTY, n(0.)),
        when(
            Condition::Compare {
                left: var(SYZYGY),
                comparison: Comparison::LessEqual,
                right: var(SPENT),
            },
            vec![set(SPENT, var(SYZYGY)), set(EMPTY, n(1.))],
        ),
    ]);

    effects.extend(drain());

    let scale = [1., 1.25, 1.8][i]
        * if back {
            1.
        } else {
            0.25 * growth(input.levels.skill + 2 * u8::from(input.eidolons >= 5))
        };

    let extra = add(
        mul(var(SPENT), scale),
        mul(var(EMPTY), if back { scale } else { 2. * scale }),
    );

    for weight in [0.1, 0.1, 0.1, 0.2, 0.5] {
        let hit = |target, ratio, stance: f64| {
            let mut parts = vec![damage(
                target,
                mul(add(n(ratio * scale), extra.clone()), weight),
            )];

            if let Some(break_damage) = input.break_damage {
                parts.push(Effect::ElementalToughness {
                    amount: stance * weight,
                    element: Element::Ice,
                    ignore_weakness: 0.,
                    efficiency: 0.,
                    super_break: None,
                    break_damage,
                    target,
                });
            }

            parts
        };

        effects.extend(hit(AbilityTarget, 3., 20.));

        effects.push(base::splash(hit(ContextTarget, 1.5, 10.)));
        effects.extend(base::extra_hit_part(input, weight));
    }

    effects.extend([
        Effect::AttackFinish,
        set(
            SYZYGY,
            Expr::Subtract {
                left: var(SYZYGY).into(),
                right: var(SPENT).into(),
            },
        ),
    ]);

    if !back {
        effects.extend(base::after_attack());
    }

    Action {
        id: "jingliu.enhanced".into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if back {
            0.
        } else if input.traces.b2 {
            38.
        } else {
            30.
        },
        effects,
    }
}

fn bonus(property: Property, amount: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(amount),
    }
}

fn definition(properties: Vec<PropertyChange>, turns: Option<u32>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        burn_ratio: None,
    }
}

fn state(input: &CharacterBuild, i: usize, back: bool) -> (ModifierDefinition, ModifierDefinition) {
    let growth = if back {
        2.
    } else {
        growth(input.levels.talent + 2 * u8::from(input.eidolons >= 3))
    };

    let mut props = vec![bonus(
        Property::Bonus(Attribute::CritRate),
        0.3 + 0.1 * growth,
    )];

    if back {
        props.push(bonus(Property::Bonus(Attribute::DefenseIgnore), 0.25));

        props.push(PropertyChange {
            property: Property::Conversion {
                target: Attribute::Speed,
                layer: Layer::Extra,
            },
            value: mul(
                Expr::Attribute {
                    stat: Attribute::Speed,
                    read: Read::Basic,
                },
                [0.6, 1., 1.4][i],
            ),
        });

        if input.eidolons >= 2 {
            props.push(bonus(Property::DamageBonus, 0.8));
        }

        for rank in [3, 5] {
            if input.eidolons >= rank {
                props.push(bonus(
                    Property::CurrencyWars(CurrencyWarsProperty::IndependentBonus),
                    0.08,
                ));
            }
        }
    } else if input.traces.b1 {
        props.extend([
            bonus(Property::EffectRes, 0.35),
            bonus(Property::UltimateDamageBonus, 0.2),
        ]);
    }

    if input.eidolons >= 6 {
        props.push(bonus(
            Property::ElementResistancePenetration(Element::Ice),
            0.3,
        ));
    }

    let crit = [0.22, 0.275, 0.33][i] * growth + if input.eidolons >= 4 { 0.2 } else { 0. };

    let moon = ModifierDefinition {
        max_stacks: 5,
        stack_mode: StackMode::AddBySource,
        ..definition(vec![bonus(Property::CritDamage, crit)], None)
    };

    (definition(props, None), moon)
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Jingliu requires 1 to 3 stars".into()),
    };

    let back = scene.mechanics.ally_row(index) == BattleRow::Back;

    if !back {
        base::install_front(scene, index, input, drain(), gain(input))?;
    }

    let unit = &mut scene.allies[index];
    let owner = &unit.id;
    let m = &mut scene.mechanics;

    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Jingliu panel")?;

    panel.front.base = [150., 210., 270.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 1.;
    panel.correction_per_eidolon = 0.05;

    let vars = m.dynamic_values.entry(owner.clone()).or_default();

    for (key, initial) in [
        (SYZYGY, 0.),
        (SPENT, 0.),
        (EMPTY, 0.),
        (CURRENCY_WARS_BASE_COMBO_RATE, [0.2, 0.25, 0.35][i]),
    ] {
        if vars.insert(key.into(), initial).is_some() {
            return Err(format!("conflicting Jingliu variable {key}"));
        }
    }

    if back && vars.insert(MOON.into(), 0.).is_some() {
        return Err("conflicting Jingliu moonlight".into());
    }

    let (state, moon) = state(input, i, back);

    let team = definition(
        vec![bonus(Property::DamageBonus, [0.6, 0.8, 1.][i])],
        Some(3),
    );

    let mut definitions = vec![(STATE, state), (MOON, moon), (TEAM, team)];

    if back && input.eidolons >= 1 {
        definitions.push((
            E1,
            definition(vec![bonus(Property::CritDamage, 0.36)], Some(1)),
        ));
    }

    for (key, def) in definitions {
        if m.status_rules.contains_key(key)
            || m.modifier_definitions.insert(key.into(), def).is_some()
        {
            return Err(format!("conflicting Jingliu modifier {key}"));
        }
    }

    let trigger = |event, subject: Option<&str>, effects| Trigger {
        owner: owner.clone(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    };

    let enter = vec![
        set(
            SYZYGY,
            n(if !back && input.eidolons >= 6 { 5. } else { 3. }),
        ),
        apply(STATE, SelfUnit),
        apply(TEAM, Target::AllAllies),
    ];

    let mut opening = enter.clone();

    opening.push(Effect::Advance {
        fraction: 1.,
        target: SelfUnit,
    });

    m.triggers
        .push(trigger(BattleEvent::BattleStart, None, opening));

    let mut reset = vec![remove(STATE), remove(MOON), set(MOON, n(0.))];

    reset.extend(enter);

    // 插入终结技可能在回合结束前补回朔望。仅首次入场拉条。
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        m.triggers.push(trigger(
            event,
            Some(owner),
            vec![when(cmp(var(SYZYGY), Comparison::Equal, 0.), reset.clone())],
        ));
    }

    m.triggers.push(trigger(
        BattleEvent::HpConsumed,
        None,
        vec![when(
            Condition::EventFlag {
                flag: EventFlag::SourceIsSelf,
            },
            vec![write(
                Target::EventTarget,
                PAID,
                Expr::Event {
                    field: EventValue::HpConsumed,
                },
            )],
        )],
    ));

    m.triggers
        .push(trigger(BattleEvent::ActionEnd, Some(owner), vec![refund()]));

    if back {
        m.automatic_allies.insert(owner.clone());
        unit.actions.clear();

        m.triggers.push(trigger(
            BattleEvent::AllyHpLostOncePerAttack,
            None,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventTargetOnRow {
                            row: BattleRow::Front,
                        },
                        cmp(var(MOON), Comparison::Less, 5.),
                    ],
                },
                vec![set(MOON, add(var(MOON), n(1.))), apply(MOON, SelfUnit)],
            )],
        ));
    }

    unit.actions.push(enhanced(input, i, back));

    Ok(())
}
