//! 4.7 GridFightRoleStar 140902、GridFightFrontSkill 与 GridFightBackBESkillConfig。
mod back;

use crate::{
    characters::remembrance::hyacine::{self as base, HEALING, HYACINE_ULTIMATE},
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    model::*,
    modifiers::{CurrencyWarsProperty, ModifierDefinition, Property, PropertyChange, StackMode},
};

const RAINBOW: &str = "hyacine.rainbow";
const SKY: &str = "hyacine.sky";
const ICA: &str = "hyacine.ica";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn product(left: Expr, rate: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(rate).into(),
    }
}

fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

fn value(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}

fn set(key: &str, target: Target, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        target,
        value,
    }
}

fn trigger(input: &CharacterBuild, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: input.owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}

fn each(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Friendly)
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

fn define(m: &mut Mechanics, id: &str, properties: Vec<PropertyChange>) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Hyacine modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
        },
    );
    Ok(())
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn other_than_ica(target: Target) -> Condition {
    Condition::Compare {
        left: Expr::TargetVariable {
            target,
            key: ICA.into(),
            default: 0.,
        },
        comparison: Comparison::Equal,
        right: n(0.),
    }
}

fn rainbow(m: &mut Mechanics, input: &CharacterBuild, i: usize) {
    m.dynamic_values
        .entry(input.owner.clone())
        .or_default()
        .insert(RAINBOW.into(), 1.);
    let mut gain = trigger(
        input,
        BattleEvent::ActionEnd,
        vec![set(
            RAINBOW,
            Target::SelfUnit,
            Expr::Minimum {
                left: n(4.).into(),
                right: add(value(RAINBOW), n([1., 1., 2.][i])).into(),
            },
        )],
    );
    gain.subject = Some(input.owner.clone());
    gain.action = Some(HYACINE_ULTIMATE.into());
    let health = |target, field| Expr::TargetHealth { target, field };
    // ScanRainbowHeal 和 HealByTargetMaxHP 均使用 AllLightTeam.RemoveServant。
    let heal = each(
        TargetArea::RosterRow(BattleRow::Front),
        vec![Effect::DynamicHeal {
            amount: product(
                health(Target::ContextTarget, TargetHealthField::MaxHp),
                [0.3, 0.4, 0.5][i],
            ),
            target: Target::ContextTarget,
        }],
    );
    let spend = when(
        vec![
            Condition::Compare {
                left: value(RAINBOW),
                comparison: Comparison::Greater,
                right: n(0.),
            },
            Condition::Compare {
                left: health(Target::EventTarget, TargetHealthField::Hp),
                comparison: Comparison::LessEqual,
                right: product(health(Target::EventTarget, TargetHealthField::MaxHp), 0.3),
            },
        ],
        vec![
            set(RAINBOW, Target::SelfUnit, add(value(RAINBOW), n(-1.))),
            heal,
        ],
    );
    m.triggers.extend([
        gain,
        trigger(input, BattleEvent::FrontCharacterHpLost, vec![spend]),
    ]);
}

fn threshold(m: &Mechanics, id: u32) -> usize {
    m.trait_status
        .iter()
        .find(|t| t.id == Some(id))
        .map_or(0, |t| t.active_threshold)
}

fn sky(
    m: &mut Mechanics,
    input: &CharacterBuild,
    i: usize,
    back: bool,
    summon_power: f64,
) -> Result<(), String> {
    let rate = [0.2, 0.3, 0.5][i];
    let mut properties = vec![bonus(Property::SpeedAddedRatio, rate)];
    if back {
        properties.extend([
            bonus(Property::MaxHpRatio, [0.3, 0.4, 0.6][i]),
            bonus(Property::MaxHpFlat, [600., 800., 1200.][i]),
        ]);
    }
    if summon_power > 0. {
        let extra = rate * summon_power;
        properties.push(bonus(
            Property::CurrencyWars(CurrencyWarsProperty::DamageBonus),
            extra,
        ));
        let record = set(
            HEALING,
            Target::SelfUnit,
            add(
                value(HEALING),
                product(
                    Expr::Event {
                        field: EventValue::Healing,
                    },
                    extra,
                ),
            ),
        );
        m.triggers.push(trigger(
            input,
            BattleEvent::Heal,
            vec![when(
                vec![
                    Condition::EventSourceIsTeammate,
                    other_than_ica(Target::EventSource),
                ],
                vec![record],
            )],
        ));
    }
    define(m, SKY, properties)?;
    let mut mark = trigger(
        input,
        BattleEvent::MemospriteEnter,
        vec![set(ICA, Target::EventTarget, n(1.))],
    );
    mark.subject = Some(format!("{}/ica", input.owner));
    m.triggers.extend([
        mark,
        trigger(
            input,
            BattleEvent::BattleStart,
            vec![apply(SKY, Target::AllAllies)],
        ),
        trigger(
            input,
            BattleEvent::Revive,
            vec![apply(SKY, Target::AllAllies)],
        ),
        trigger(
            input,
            BattleEvent::MemospriteEnter,
            vec![apply(SKY, Target::EventTarget)],
        ),
    ]);
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    _reg: &CharacterRegistration,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let m = &mut scene.mechanics;
    let back = m.ally_row(index) == BattleRow::Back;
    let (strength, power) = match threshold(m, 200602) {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        x => return Err(format!("invalid summon threshold {x}")),
    };
    let healing = match threshold(m, 201002) {
        0 => 0.,
        2 => 0.2,
        4 => 0.4,
        6 => 0.6,
        x => return Err(format!("invalid healing threshold {x}")),
    };
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Hyacine panel")?;
    panel.front.base = [175., 245., 400.][i];
    panel.back.base = panel.front.base;
    panel.front.bonus += strength;
    panel.back.bonus += strength;
    panel.base_correction = 0.25;
    panel.correction_per_eidolon = 0.;
    if healing > 0. {
        for panel in &mut m.currency_wars {
            panel.reductions.push(0.12);
            if healing == 0.6 {
                panel.damage_bonus += 0.6;
            }
        }
    }
    for unit in &scene.allies {
        m.base_speed
            .entry(unit.id.clone())
            .or_insert(unit.stats.speed);
    }
    rainbow(m, input, i);
    sky(m, input, i, back, power)?;
    if power > 0. || healing > 0. {
        let id = "hyacine.traits";
        let mut properties = vec![];
        if power > 0. {
            properties.push(bonus(Property::MaxHpRatio, 0.2));
        }
        if healing > 0. {
            properties.push(bonus(Property::Bonus(Attribute::HealingBonus), healing));
        }
        define(m, id, properties)?;
        let mut revive = trigger(
            input,
            BattleEvent::Revive,
            vec![apply(id, Target::SelfUnit)],
        );
        revive.subject = Some(input.owner.clone());
        m.triggers.extend([
            trigger(
                input,
                BattleEvent::BattleStart,
                vec![apply(id, Target::SelfUnit)],
            ),
            revive,
        ]);
    }
    if back {
        back::install(scene, index, input, i)?;
    } else {
        base::install_front(scene, index, input)?;
    }
    Ok(())
}
