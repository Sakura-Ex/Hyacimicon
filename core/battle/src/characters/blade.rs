//! 4.7 图鉴前台刃「此身未尽」「倏忽恩赐」。追击耗血与充能顺序按录像推断。
use std::collections::BTreeMap;

use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::{
        Action, ActionKind, AttackType, BattleEvent, Comparison, Condition, Effect, HpCost,
        HpStepBonus, LimitScope, RequestKind, Scale, SupportCost, Target, Trigger,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const CHARGE_LIMIT_KEY: u32 = 12050204;
const CHARGE: &str = "blade.charge";
const LEFT: &str = "blade.extra_remaining";
const EXTRA: &str = "blade.extra";
const NORMAL: &str = "blade.charged";

fn number(value: f64) -> Expr {
    Expr::Constant { value }
}
fn read(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn change(key: &str, delta: f64) -> Effect {
    set(
        key,
        Expr::Add {
            left: Box::new(read(key)),
            right: Box::new(number(delta)),
        },
    )
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn compare(key: &str, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: read(key),
        comparison,
        right: number(value),
    }
}
fn request(id: &str) -> Effect {
    Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some(id.into()),
        target: Target::SelfUnit,
    }
}

fn charge_once(effects: Vec<Effect>) -> Effect {
    Effect::Limited {
        scope: LimitScope::Action,
        key: CHARGE_LIMIT_KEY,
        max_uses: 1,
        effects,
    }
}

fn follow_up(id: &str, ratio: f64, consume_charge: bool) -> Action {
    let mut effects = vec![
        Effect::ElementalDamage {
            scale: Scale::MaxHp,
            ratio: number(ratio),
            flat: number(0.0),
            element: DamageElement::Fixed {
                element: Element::Wind,
            },
            attack_type: AttackType::Pursued,
            can_crit: true,
            target: Target::AllEnemies,
        },
        Effect::AttackFinish,
        // 追击收尾先占用本行动的充能次数，扣血仍派发低血恢复与增伤。
        charge_once(vec![]),
        Effect::ConsumeHp {
            cost: HpCost::Max { ratio: 0.1 },
            minimum_hp: 0.0,
            target: Target::SelfUnit,
        },
    ];
    if consume_charge {
        effects.push(set(CHARGE, number(0.0)));
    }
    Action {
        id: id.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.0,
        energy_gain: 0.0,
        effects,
    }
}

fn on_loss(buff: String) -> Vec<Effect> {
    vec![
        when(
            Condition::EventHpBelow { fraction: 0.01 },
            vec![
                Effect::RestoreEventHp { fraction: 1.0 },
                Effect::AddModifier {
                    id: buff,
                    target: Target::SelfUnit,
                    stacks: number(1.0),
                },
                when(
                    compare(LEFT, Comparison::Greater, 0.0),
                    vec![change(LEFT, -1.0), request(EXTRA)],
                ),
            ],
        ),
        // 只在从四层升到五层时排队。等待执行时的后续扣血不会重复排队。
        charge_once(vec![when(
            compare(CHARGE, Comparison::Less, 5.0),
            vec![
                change(CHARGE, 1.0),
                when(
                    compare(CHARGE, Comparison::Equal, 5.0),
                    vec![request(NORMAL)],
                ),
            ],
        )]),
    ]
}

pub(crate) struct BladeFront {
    pub(crate) support: SupportCost,
    pub(crate) variables: BTreeMap<String, f64>,
    pub(crate) damage_id: String,
    pub(crate) damage: ModifierDefinition,
    pub(crate) actions: [Action; 2],
    pub(crate) triggers: [Trigger; 2],
}

pub(crate) fn front(owner: &str, stars: u8) -> Result<BladeFront, String> {
    let (bonus, ratio) = match stars {
        1 => (0.10, 1.30),
        2 => (0.15, 1.625),
        3 => (0.20, 2.34),
        _ => return Err("Blade requires 1 to 3 stars".into()),
    };
    let damage_id = format!("cw/blade/{owner}/damage");
    let trigger = |event, effects| Trigger {
        owner: owner.into(),
        event,
        subject: Some(owner.into()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };
    Ok(BladeFront {
        support: SupportCost {
            ratio: 0.5,
            hp_steps: Some(HpStepBonus {
                threshold: 12000.0,
                step: 1000.0,
                bonus: 0.01,
            }),
            max_hp_fraction: 0.25,
        },
        variables: BTreeMap::from([(CHARGE.into(), 0.0), (LEFT.into(), 2.0)]),
        damage: ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: u32::MAX,
            lifetime: None,
            burn_ratio: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: number(bonus),
            }],
        },
        actions: [
            follow_up(EXTRA, ratio, false),
            follow_up(NORMAL, ratio, true),
        ],
        triggers: [
            trigger(BattleEvent::TurnStart, vec![set(LEFT, number(2.0))]),
            trigger(BattleEvent::HpLost, on_loss(damage_id.clone())),
        ],
        damage_id,
    })
}
