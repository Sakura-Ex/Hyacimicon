//! 货币战争镜流（121202）。五段伤害共用一次耗层结果，后台将清空加成计入各段倍率。
use crate::variables::ValueKey;
use crate::{
    content::characters::{
        destruction::jingliu as base,
        n, skill_growth_steps,
        support::{change as bonus, grant, when},
    },
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{
        CurrencyWarsProperty, Lifetime, ModifierDefinition, Property, PropertyChange, StackMode,
        TickUnit,
    },
};
use base::{remove, ENHANCED, FORM, MOON, SYZYGY};
use Target::{ContextTarget, SelfUnit};

const TEAM: ModifierKey = ModifierKey::new("jingliu.team_damage");
const SPENT: VariableKey = VariableKey::new(1, "jingliu.spent");
const EMPTY: VariableKey = VariableKey::new(2, "jingliu.depleted");
const E1: ModifierKey = ModifierKey::new("jingliu.back.rank1");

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

/// 扣血和返还按每位队友各自支付的生命值结算。
fn write_paid(paid: &ValueKey, target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: paid.clone(),
        value,
    }
}

fn cmp(left: Expr, comparison: Comparison, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison,
        right: n(right),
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

fn refund(key: &ValueKey) -> Effect {
    let paid = Expr::TargetVariable {
        target: ContextTarget,
        key: key.clone(),
        default: 0.,
    };
    front(vec![when(
        cmp(paid.clone(), Comparison::Greater, 0.),
        vec![
            Effect::DynamicHeal {
                amount: mul(paid, 0.8),
                target: ContextTarget,
            },
            write_paid(key, ContextTarget, n(0.)),
        ],
    )])
}

fn gain(input: &CharacterBuild) -> Vec<Effect> {
    let cap = if input.eidolons >= 6 { 6. } else { 5. };
    vec![Effect::Conditional {
        condition: cmp(SYZYGY.read(), Comparison::Less, cap),
        then_effects: vec![SYZYGY.set(add(SYZYGY.read(), n(1.)))],
        else_effects: if input.traces.b3 {
            vec![grant(base::OVERFLOW, SelfUnit)]
        } else {
            vec![]
        },
    }]
}

fn growth(level: u8) -> f64 {
    1. + 0.1 * skill_growth_steps(level)
}

fn enhanced(input: &CharacterBuild, i: usize, back: bool) -> Action {
    let mut effects = if back {
        if input.eidolons >= 1 {
            vec![grant(E1, SelfUnit)]
        } else {
            vec![]
        }
    } else {
        base::before_attack(input)
    };

    let cost = if back && input.eidolons >= 6 { 2. } else { 1. };

    // 在队友扣血之前确定本次耗层，在伤害结算之后才扣除朔望。
    effects.extend([
        SPENT.set(n(cost)),
        Effect::Chance {
            chance: Chance::Fixed(0.3),
            target: SelfUnit,
            effects: vec![SPENT.set(SYZYGY.read())],
        },
        EMPTY.set(n(0.)),
        when(
            Condition::Compare {
                left: SYZYGY.read(),
                comparison: Comparison::LessEqual,
                right: SPENT.read(),
            },
            vec![SPENT.set(SYZYGY.read()), EMPTY.set(n(1.))],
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
        mul(SPENT.read(), scale),
        mul(EMPTY.read(), if back { scale } else { 2. * scale }),
    );

    base::enhanced_hits(input, &mut effects, |weight| {
        let part = |ratio: f64| mul(add(n(ratio * scale), extra.clone()), weight);
        (part(3.), part(1.5))
    });
    effects.push(SYZYGY.set(Expr::Subtract {
        left: SYZYGY.read().into(),
        right: SPENT.read().into(),
    }));

    if !back {
        effects.extend(base::after_attack());
    }

    Action {
        id: ENHANCED.into(),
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
        max_stacks: base::MOON_LIMIT,
        stack_mode: StackMode::AddBySource,
        ..definition(vec![bonus(Property::CritDamage, crit)], None)
    };

    (definition(props, None), moon)
}

/// 按一至三星设置强度和连击率。前台共用本体终结技，后台独立维护月色。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Jingliu requires 1 to 3 stars".into()),
    };

    let back = scene.row() == BattleRow::Back;
    base::automatic(scene, false, back);

    if !back {
        base::install_ultimate(scene, input, drain(), gain(input))?;
    }

    let owner = scene.owner();
    let base_strength = [150., 210., 270.][i];
    scene.set_panel_base(Some(base_strength), Some(base_strength), 1., 0.05)?;

    for key in [SYZYGY, SPENT, EMPTY] {
        scene.set_variable(key, 0.)?;
    }
    // 连击基础概率由玩法的公共结算读取。
    if scene
        .set_value(CURRENCY_WARS_BASE_COMBO_RATE.into(), [0.2, 0.25, 0.35][i])
        .is_some()
    {
        return Err(format!(
            "conflicting Jingliu variable {CURRENCY_WARS_BASE_COMBO_RATE}"
        ));
    }

    let (state, moon) = state(input, i, back);

    let team = definition(
        vec![bonus(Property::DamageBonus, [0.6, 0.8, 1.][i])],
        Some(3),
    );

    let mut definitions = vec![(FORM, state), (MOON, moon), (TEAM, team)];

    if back && input.eidolons >= 1 {
        definitions.push((
            E1,
            definition(vec![bonus(Property::CritDamage, 0.36)], Some(1)),
        ));
    }

    for (key, def) in definitions {
        scene
            .register_modifier(key.name(), def, None)
            .map_err(|key| format!("conflicting Jingliu modifier {key}"))?;
    }

    let trigger = |event, subject: Option<UnitId>, effects| Trigger {
        subject: subject.map(Into::into),
        ..Trigger::new(owner, event, effects)
    };

    let enter = vec![
        SYZYGY.set(n(if !back && input.eidolons >= 6 { 5. } else { 3. })),
        grant(FORM, SelfUnit),
        grant(TEAM, Target::AllAllies),
    ];

    let mut opening = enter.clone();

    opening.push(Effect::Advance {
        fraction: 1.,
        target: SelfUnit,
    });

    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);

    let mut reset = vec![remove(FORM), remove(MOON)];

    reset.extend(enter);

    // 插入终结技可能在回合结束前补回朔望。仅首次入场拉条。
    for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
        scene.add_trigger(trigger(
            event,
            Some(owner),
            vec![when(
                cmp(SYZYGY.read(), Comparison::Equal, 0.),
                reset.clone(),
            )],
        ));
    }

    let paid = ValueKey::from(format!("jingliu.hp_paid.{}", owner.index()));
    scene.add_trigger(trigger(
        BattleEvent::HpConsumed,
        None,
        vec![when(
            Condition::EventFlag {
                flag: EventFlag::SourceIsSelf,
            },
            vec![write_paid(
                &paid,
                Target::EventTarget,
                Expr::Event {
                    field: EventValue::HpConsumed,
                },
            )],
        )],
    ));

    scene.add_trigger(trigger(
        BattleEvent::ActionEnd,
        Some(owner),
        vec![refund(&paid)],
    ));

    if back {
        scene.set_automatic();

        scene.add_trigger(trigger(
            BattleEvent::AllyHpLostOncePerAttack,
            None,
            vec![base::gain_moon(Condition::EventTargetOnRow {
                row: BattleRow::Front,
            })],
        ));
        scene.set_actions(vec![enhanced(input, i, back)]);
    } else {
        scene.add_action(enhanced(input, i, back));
    }

    Ok(())
}
