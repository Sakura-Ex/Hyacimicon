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

fn define(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                burn_ratio: None,
            },
            None,
        )
        .map_err(|id| format!("conflicting Hyacine modifier {id}"))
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

fn rainbow(scene: &mut CharacterSetup<'_>, input: &CharacterBuild, i: usize) -> Action {
    const HEAL: &str = "hyacine.rainbow_heal";
    scene.set_value(RAINBOW.into(), 1.);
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
    // 生命变化引发全队扫描，申请后保留机会。执行时检查持有层数和施放权限。
    let charged = Condition::Compare {
        left: value(RAINBOW),
        comparison: Comparison::Greater,
        right: n(0.),
    };
    let scan = when(
        vec![
            Condition::EventTargetInTeam,
            Condition::EventTargetIsCharacter,
            charged.clone(),
            Condition::RosterHp {
                row: BattleRow::Front,
                comparison: Comparison::LessEqual,
                fraction: 0.3,
                include_unselectable: false,
            },
        ],
        vec![Effect::request_insert_effects(HEAL)],
    );
    scene.set_insert_ability_priority(HEAL, InsertAbilityPriority::HealAlly);
    scene.add_triggers([gain, trigger(input, BattleEvent::HpChanged, vec![scan])]);
    Action::insert_effects(
        HEAL,
        vec![when(
            vec![charged],
            vec![
                set(RAINBOW, Target::SelfUnit, add(value(RAINBOW), n(-1.))),
                heal,
            ],
        )],
    )
}

fn threshold(scene: &CharacterSetup<'_>, id: u32) -> usize {
    scene
        .trait_status()
        .iter()
        .find(|t| t.id == Some(id))
        .map_or(0, |t| t.active_threshold)
}

fn sky(
    scene: &mut CharacterSetup<'_>,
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
        scene.add_trigger(trigger(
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
    define(scene, SKY, properties)?;
    let mut mark = trigger(
        input,
        BattleEvent::MemospriteEnter,
        vec![set(ICA, Target::EventTarget, n(1.))],
    );
    mark.subject = Some(format!("{}/ica", input.owner));
    scene.add_trigger(mark);
    for event in [BattleEvent::BattleStart, BattleEvent::Revive] {
        scene.add_speed_aura(trigger(input, event, vec![apply(SKY, Target::AllAllies)]));
    }
    scene.add_trigger(trigger(
        input,
        BattleEvent::MemospriteEnter,
        vec![apply(SKY, Target::EventTarget)],
    ));
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _reg: &CharacterRegistration,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let back = scene.row() == BattleRow::Back;
    let (strength, power) = match threshold(scene, 200602) {
        0 => (0., 0.),
        2 => (0.2, 1.),
        4 => (0.4, 2.),
        6 => (0.8, 3.),
        8 => (1.8, 4.),
        x => return Err(format!("invalid summon threshold {x}")),
    };
    let healing = match threshold(scene, 201002) {
        0 => 0.,
        2 => 0.2,
        4 => 0.4,
        6 => 0.6,
        x => return Err(format!("invalid healing threshold {x}")),
    };
    let base_strength = [175., 245., 400.][i];
    scene
        .set_panel_base(Some(base_strength), Some(base_strength), 0.25, 0.)
        .map_err(|_| "missing Hyacine panel")?;
    scene.add_front_strength(strength);
    scene.add_back_strength(strength);
    if healing > 0. {
        scene.add_team_reduction(0.12);
        if healing == 0.6 {
            scene.add_team_damage_bonus(0.6);
        }
    }
    scene.prepare_ally_speeds();
    let rainbow = rainbow(scene, input, i);
    sky(scene, input, i, back, power)?;
    if power > 0. || healing > 0. {
        let id = "hyacine.traits";
        let mut properties = vec![];
        if power > 0. {
            properties.push(bonus(Property::MaxHpRatio, 0.2));
        }
        if healing > 0. {
            properties.push(bonus(Property::Bonus(Attribute::HealingBonus), healing));
        }
        define(scene, id, properties)?;
        let mut revive = trigger(
            input,
            BattleEvent::Revive,
            vec![apply(id, Target::SelfUnit)],
        );
        revive.subject = Some(input.owner.clone());
        scene.add_triggers([
            trigger(
                input,
                BattleEvent::BattleStart,
                vec![apply(id, Target::SelfUnit)],
            ),
            revive,
        ]);
    }
    if back {
        back::install(scene, input, i)?;
    } else {
        base::install(scene, input)?;
    }
    scene.add_action(rainbow);
    Ok(())
}
