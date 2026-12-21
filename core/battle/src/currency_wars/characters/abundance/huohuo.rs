//! 4.7 S2 121702 前后台面板与后台战斗事件 62515。技能参数按 GridFightBackBESkillConfig 星级读取。
mod talents;

use crate::{
    currency_wars::height,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, EventTarget, SelfUnit};

const SKILL: &str = "huohuo.back.skill";
const ULT: &str = "huohuo.back.ultimate";
const BURN: &str = "huohuo.back.spirit_burn";
const ATK: &str = "huohuo.back.attack";
const TEAM: &str = "huohuo.back.team";
const HEAL: &str = "huohuo.back.healing";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn product(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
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

fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn define(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    stacks: u32,
    turns: Option<u32>,
) -> Result<(), String> {
    if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
        return Err(format!("conflicting Huohuo modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            max_stacks: stacks,
            burn_ratio: None,
            stack_mode: if stacks > 1 {
                StackMode::AddBySource
            } else {
                StackMode::ReplaceBySource
            },
            lifetime: turns.map(|ticks| Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks,
            }),
        },
    );
    Ok(())
}

fn highest(count: Option<u16>) -> TargetSelection {
    TargetSelection {
        order: TargetOrder::HighestHp,
        count,
        ..TargetSelection::new(TargetSide::Opposing)
    }
}

fn skill() -> Action {
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: 30.,
        sp_cost: 0,
        sp_gain: 0,
        effects: vec![Effect::WithTargets {
            selection: highest(Some(1)),
            effects: vec![Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::ContextBlast,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![apply(BURN, ContextTarget)],
            }],
        }],
    }
}

fn ultimate(input: &CharacterBuild) -> Action {
    let mut effects = talents::ultimate(input);
    // 忆灵与主人共享回能时只计算一次，攻击增益覆盖前后台及忆灵。
    for row in [BattleRow::Front, BattleRow::Back] {
        effects.push(Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                area: TargetArea::RosterRow(row),
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![Effect::DynamicEnergy {
                amount: product(
                    Expr::TargetMaxEnergy {
                        target: ContextTarget,
                    },
                    n(0.2),
                ),
                target: ContextTarget,
            }],
        });
    }
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![apply(ATK, ContextTarget)],
    });
    Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        energy_cost: 140.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

fn burn(m: &mut Mechanics, input: &CharacterBuild, i: usize) -> Result<(), String> {
    let layers = height(m, input)?;
    let fatigue = [0.04, 0.06, 0.08][i] + 0.02 * layers;
    let extra = [0.08, 0.12, 0.16][i] + 0.04 * layers;
    define(m, BURN, vec![bonus(Property::Fatigue, fatigue)], 3, Some(2))?;
    let stacks = Expr::ModifierStacks {
        id: BURN.into(),
        target: EventTarget,
    };
    // 按受击者读取整次攻击的原伤害，收尾结算一次，归属原攻击者。
    m.triggers.push(trigger(
        input,
        BattleEvent::UnitAttacked,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::TeamDamageToEnemy,
                    Condition::HasModifier {
                        id: BURN.into(),
                        target: EventTarget,
                    },
                ],
            },
            vec![Effect::EventSourceTrueDamage {
                amount: product(
                    Expr::Event {
                        field: EventValue::TargetAttackDamage,
                    },
                    product(stacks, n(extra)),
                ),
            }],
        )],
    ));
    // 转移保留剩余回合与层数。按当前生命降序跳过已有灵灼的目标，成功后原状态被移走。
    m.triggers.push(trigger(
        input,
        BattleEvent::EnemyDefeated,
        vec![Effect::WithTargets {
            selection: highest(None),
            effects: vec![when(
                Condition::Not {
                    condition: Box::new(Condition::HasModifier {
                        id: BURN.into(),
                        target: ContextTarget,
                    }),
                },
                vec![Effect::TransferModifier {
                    id: BURN.into(),
                    target: ContextTarget,
                }],
            )],
        }],
    ));
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(input.stars - 1);
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Huohuo panel")?;
    panel.front.base = [100., 140., 400.][i];
    panel.back.base = [175., 245., 400.][i];
    panel.base_correction = 1.;
    panel.correction_per_eidolon = 0.;
    if m.ally_row(index) == BattleRow::Front {
        return crate::characters::abundance::huohuo::install_front(scene, index, input);
    }
    m.automatic_allies.insert(input.owner.clone());
    // 后台倍率也作用于按速度白值计算的增益。无行动条的零速队友无需速度白值。
    if input.eidolons >= 1 {
        for unit in scene.allies.iter().filter(|unit| unit.stats.speed > 0.) {
            m.base_speed
                .entry(unit.id.clone())
                .or_insert(unit.stats.speed);
        }
    }
    let stage = [1.6, 2., 2.4][i];
    let unit = &mut scene.allies[index];
    *m.base_speed
        .entry(input.owner.clone())
        .or_insert(unit.stats.speed) *= stage;
    unit.stats.speed *= stage;
    unit.actions = vec![skill(), ultimate(input)];
    define(
        m,
        ATK,
        vec![bonus(Property::AttackAddedRatio, [0.6, 0.8, 1.2][i])],
        1,
        Some(2),
    )?;
    let mut lock = trigger(
        input,
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(input.owner.clone());
    m.triggers.push(lock);
    if input.eidolons >= 1 {
        define(
            m,
            HEAL,
            vec![bonus(Property::Bonus(Attribute::HealingBonus), 0.2)],
            1,
            None,
        )?;
        let mut properties = vec![bonus(Property::SpeedAddedRatio, 0.12)];
        if input.eidolons >= 6 {
            properties.push(bonus(Property::DamageBonus, 0.5));
        }
        define(m, TEAM, properties, 1, None)?;
        for event in [
            BattleEvent::BattleStart,
            BattleEvent::Revive,
            BattleEvent::MemospriteEnter,
        ] {
            m.triggers.push(trigger(
                input,
                event,
                vec![apply(HEAL, SelfUnit), apply(TEAM, Target::AllAllies)],
            ));
        }
    }
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    for panel in &mut m.currency_wars {
        panel.independent_multiplier += 0.03 * f64::from(ranks);
    }
    burn(m, input, i)?;
    talents::install(m, input, team)
}
