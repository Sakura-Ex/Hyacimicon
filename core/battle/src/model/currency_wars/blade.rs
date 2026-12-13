//! 前台刃的两个天赋。按 4.7 图鉴展开为通用监听器、追击动作和状态。
use super::BattleRow;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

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
        key: 12050204,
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

impl Scenario {
    /// 组装前台「此身未尽」和「倏忽恩赐」。调用方提供开战生命、风属性面板及常规动作。
    pub fn add_blade_front_talents(&mut self, owner: &str, stars: u8) -> Result<(), String> {
        let (bonus, ratio) = match stars {
            1 => (0.10, 1.30),
            2 => (0.15, 1.625),
            3 => (0.20, 2.34),
            _ => return Err("Blade requires 1 to 3 stars".into()),
        };
        let index = self
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or("missing Blade ally")?;
        let unit = &mut self.allies[index];
        let mechanics = &mut self.mechanics;
        let buff = format!("cw/blade/{owner}/damage");
        if mechanics
            .currency_wars
            .get(index)
            .is_some_and(|p| p.row != BattleRow::Front)
            || mechanics.support_costs.contains_key(owner)
            || mechanics.modifier_definitions.contains_key(&buff)
            || mechanics
                .dynamic_values
                .get(owner)
                .is_some_and(|v| v.contains_key(CHARGE) || v.contains_key(LEFT))
            || unit
                .actions
                .iter()
                .any(|a| matches!(a.id.as_str(), NORMAL | EXTRA))
        {
            return Err(format!(
                "incompatible Blade front talent configuration for {owner:?}"
            ));
        }
        mechanics.support_costs.insert(
            owner.into(),
            SupportCost {
                ratio: 0.5,
                hp_steps: Some(HpStepBonus {
                    threshold: 12000.0,
                    step: 1000.0,
                    bonus: 0.01,
                }),
                max_hp_fraction: 0.25,
            },
        );
        unit.actions.extend([
            follow_up(EXTRA, ratio, false),
            follow_up(NORMAL, ratio, true),
        ]);
        let vars = mechanics.dynamic_values.entry(owner.into()).or_default();
        vars.insert(CHARGE.into(), 0.0);
        vars.insert(LEFT.into(), 2.0);
        mechanics.modifier_definitions.insert(
            buff.clone(),
            ModifierDefinition {
                stack_mode: StackMode::AddBySource,
                max_stacks: u32::MAX,
                lifetime: None,
                burn_ratio: None,
                properties: vec![PropertyChange {
                    property: Property::DamageBonus,
                    value: number(bonus),
                }],
            },
        );
        for (event, effects) in [
            (BattleEvent::TurnStart, vec![set(LEFT, number(2.0))]),
            (BattleEvent::HpLost, on_loss(buff)),
        ] {
            mechanics.triggers.push(Trigger {
                owner: owner.into(),
                event,
                subject: Some(owner.into()),
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects,
            });
        }
        Ok(())
    }
}
