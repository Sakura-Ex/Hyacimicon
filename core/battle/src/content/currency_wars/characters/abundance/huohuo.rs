//! 4.8.0 S2 121702 前后台面板与后台战斗事件 62515。技能参数按 GridFightBackBESkillConfig 星级读取。
mod talents;

use crate::{
    content::currency_wars::height,
    content::prelude::*,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, EventTarget, SelfUnit};

const SKILL: ActionKey = ActionKey::new("huohuo.back.skill");
const ULT: ActionKey = ActionKey::new("huohuo.back.ultimate");
const BURN: ModifierKey = ModifierKey::new("huohuo.back.spirit_burn");
const ATK: ModifierKey = ModifierKey::new("huohuo.back.attack");
const TEAM: ModifierKey = ModifierKey::new("huohuo.back.team");
const HEAL: ModifierKey = ModifierKey::new("huohuo.back.healing");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn product(left: Expr, right: Expr) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: right.into(),
    }
}

fn apply(id: ModifierKey, target: Target) -> Effect {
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

fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    stacks: u32,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                max_stacks: stacks,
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
            None,
        )
        .map_err(|id| format!("conflicting Huohuo modifier {id}"))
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

/// 给当前生命值最高的敌人及其相邻目标施加灵灼，按命中事件结算额外伤害。
fn burn(scene: &mut CharacterSetup<'_>, input: &CharacterBuild, i: usize) -> Result<(), String> {
    // 121702 自带 Origin_100902，满足 TraitSourceMask::Role。生效层数由阵容提供。
    let layers = height(scene.trait_status(), input)?;
    let fatigue = [0.04, 0.06, 0.08][i] + 0.02 * layers;
    let extra = [0.08, 0.12, 0.16][i] + 0.04 * layers;
    define(
        scene,
        BURN,
        vec![bonus(Property::Fatigue, fatigue)],
        3,
        Some(2),
    )?;
    let stacks = Expr::ModifierStacks {
        id: BURN.into(),
        target: EventTarget,
    };
    // 按受击者读取整次攻击的原伤害，收尾结算一次，归属原攻击者。
    scene.add_trigger(Trigger::new(
        scene.owner(),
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
    scene.add_trigger(Trigger::new(
        scene.owner(),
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
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Huohuo requires 1 to 3 stars".into()),
    };
    let front_base = [100., 140., 400.][i];
    let back_base = [175., 245., 400.][i];
    scene
        .set_panel_base(Some(front_base), Some(back_base), 1., 0.)
        .map_err(|_| "missing Huohuo panel")?;
    if scene.row() == BattleRow::Front {
        return crate::content::characters::abundance::huohuo::install_front(scene, input);
    }
    scene.set_automatic();
    // 后台倍率也作用于按速度白值计算的增益。无行动条的零速队友无需速度白值。
    if input.eidolons >= 1 {
        scene.prepare_ally_speeds();
    }
    scene.scale_speed([1.6, 2., 2.4][i]);
    scene.set_actions(vec![skill(), ultimate(input)]);
    define(
        scene,
        ATK,
        vec![bonus(Property::AttackAddedRatio, [0.6, 0.8, 1.2][i])],
        1,
        Some(2),
    )?;
    let mut lock = Trigger::new(
        scene.owner(),
        BattleEvent::HpLost,
        vec![Effect::RestoreEventHp { fraction: 0.001 }],
    );
    lock.subject = Some(scene.owner().into());
    scene.add_trigger(lock);
    if input.eidolons >= 1 {
        define(
            scene,
            HEAL,
            vec![bonus(Property::Bonus(Attribute::HealingBonus), 0.2)],
            1,
            None,
        )?;
        let mut properties = vec![bonus(Property::SpeedAddedRatio, 0.12)];
        if input.eidolons >= 6 {
            properties.push(bonus(Property::DamageBonus, 0.5));
        }
        define(scene, TEAM, properties, 1, None)?;
        let aura = || vec![apply(HEAL, SelfUnit), apply(TEAM, Target::AllAllies)];
        scene.add_opening(priority::EnterBattle::CharacterBuff, aura());
        scene.add_speed_aura(Trigger::new(scene.owner(), BattleEvent::Revive, aura()));
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::MemospriteEnter,
            aura(),
        ));
    }
    let ranks = u8::from(input.eidolons >= 3) + u8::from(input.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    burn(scene, input, i)?;
    talents::install(scene, input, i)
}
