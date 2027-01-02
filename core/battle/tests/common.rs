//! Artificial fixtures. Values are chosen for hand calculation, not game kits.
use battle_core::model::*;

pub fn war_buff(
    s: &mut Scenario,
    id: &str,
    bonuses: &[(battle_core::modifiers::CurrencyWarsProperty, f64)],
) -> Effect {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 10,
            lifetime: None,
            properties: bonuses
                .iter()
                .map(|&(kind, value)| PropertyChange {
                    property: Property::CurrencyWars(kind),
                    value: Expression::Constant { value },
                })
                .collect(),
        },
    );
    Effect::AddModifier {
        id: id.into(),
        target: Target::SelfUnit,
        stacks: Expression::Constant { value: 1.0 },
    }
}

/// 构造无需暴击、可手算的固定伤害效果。
pub fn damage(amount: f64, target: Target) -> Effect {
    Effect::Damage {
        scale: Scale::Attack,
        ratio: 0.0,
        flat: amount,
        hits: 1,
        can_crit: false,
        target,
    }
}

/// 构造无费用和收益的普攻动作。
pub fn action(id: &str, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.0,
        energy_gain: 0.0,
        preselection: None,
        effects,
    }
}

/// 构造不改变资源的等待动作。
pub fn idle() -> Action {
    action(
        "wait",
        vec![Effect::Energy {
            amount: 0.0,
            target: Target::SelfUnit,
        }],
    )
}

/// 构造具有指定速度的最小合成人工单位。
pub fn unit(id: UnitId, speed: f64) -> Unit {
    Unit {
        id,
        stats: Stats {
            level: 1,
            max_hp: 1000.0,
            attack: 10.0,
            defense: 0.0,
            speed,
            taunt: 1.0,
            crit_rate: 0.0,
            crit_damage: 1.0,
            damage_bonus: 0.0,
            defense_reduction: 0.0,
            defense_ignore: 0.0,
            resistance: 0.0,
            resistance_penetration: 0.0,
            vulnerability: 0.0,
            damage_reduction: 0.0,
            independent_multiplier: 1.0,
            toughness_broken: true,
            healing_bonus: 0.0,
            incoming_healing_bonus: 0.0,
            shield_bonus: 0.0,
        },
        initial_hp: 1000.0,
        initial_energy: 0.0,
        max_energy: 100.0,
        revival: None,
        actions: vec![idle()],
    }
}

/// 模拟局面层已组装完成的双方配置和初始预算。
pub fn scenario(allies: Vec<Unit>, waves: Vec<Vec<Unit>>) -> Scenario {
    Scenario {
        mechanics: Mechanics::default(),
        max_av: 1000.0,
        max_actions: 1000,
        ally_skill_points: SkillPoints {
            initial: 0,
            maximum: 5,
        },
        enemy_skill_points: SkillPoints {
            initial: 0,
            maximum: 5,
        },
        allies,
        waves,
    }
}

/// 在测试夹具扩充友方阵容后、登记敌方规则前，按波次给敌人分配连续编号。
#[cfg(test)]
pub fn number_enemies(s: &mut Scenario) {
    for (i, unit) in s.waves.iter_mut().flatten().enumerate() {
        unit.id = UnitId(s.allies.len() + i);
    }
}

/// 检查浮点结果与独立手算期望的绝对误差。
pub fn close(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "expected {expected}, got {actual}"
    );
}

/// 按单位 ID 取得最终状态，样例保证该单位已经入场。
pub fn state(result: &BattleResult, id: UnitId) -> &UnitResult {
    result
        .units
        .iter()
        .find(|unit| unit.id == id)
        .expect("unit in result")
}

/// 可驱散的测试状态，按持有者回合结束计时。
pub fn timed_status(
    s: &mut Scenario,
    id: &str,
    kind: StatusKind,
    turns: u32,
    properties: &[battle_core::modifiers::Property],
    chance: Option<Chance>,
    target: Target,
) -> Result<Effect, String> {
    use battle_core::{
        expression::Expression,
        modifiers::{Lifetime, ModifierDefinition, PropertyChange, StackMode, TickUnit},
    };
    s.register_status(
        id,
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: Some(Lifetime {
                event: BattleEvent::TurnEnd,
                unit: TickUnit::Owner,
                ticks: turns,
            }),
            properties: properties
                .iter()
                .map(|property| PropertyChange {
                    property: *property,
                    value: Expression::Constant { value: 1.0 },
                })
                .collect(),
        },
        StatusRule {
            kind,
            dispellable: true,
            chance,
        },
        target,
    )
}

pub fn restrict_turn(
    s: &mut Scenario,
    id: &str,
    permission: Permission,
    target: Target,
    chance: Option<Chance>,
) -> Effect {
    timed_status(
        s,
        id,
        StatusKind::Control,
        1,
        &[battle_core::modifiers::Property::Restrict(permission)],
        chance,
        target,
    )
    .unwrap()
}

#[cfg(test)]
/// 用回能标记选区内每个实际接收者。
pub fn area_energy(pattern: TargetPattern, side: TargetSide, amount: f64) -> Effect {
    pattern.with_effects(
        side,
        vec![Effect::Energy {
            target: Target::ContextTarget,
            amount,
        }],
    )
}

#[cfg(test)]
#[track_caller]
/// 动作声明冲突应在准备阶段报告，并指出具体动作。
pub fn assert_conflicting_centers(s: &Scenario, action: &str) {
    let error = battle_core::engine::PreparedBattle::new(s)
        .err()
        .expect("expected conflicting primary target sides");
    assert!(
        error.contains("conflicting primary target sides") && error.contains(action),
        "{error}"
    );
}

#[cfg(test)]
/// 给选择器的实际落点加一层可观测标记。
pub fn damage_mark(s: &mut Scenario, id: &str, bonus: f64) -> Effect {
    use battle_core::{
        expression::Expression,
        modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
    };
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: u32::MAX,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: Expression::Constant { value: bonus },
            }],
        },
    );
    Effect::AddModifier {
        id: id.into(),
        target: Target::ContextTarget,
        stacks: Expression::Constant { value: 1. },
    }
}

#[cfg(test)]
/// 在能力临时帧里进入一条确定采用的条件分支。
pub fn ability_branch(effects: Vec<Effect>) -> Effect {
    Effect::WithDynamicScope {
        scope: battle_core::dynamic_scope::DynamicScope::Ability,
        effects: vec![Effect::Conditional {
            condition: Condition::All {
                conditions: Vec::new(),
            },
            then_effects: effects,
            else_effects: Vec::new(),
        }],
    }
}
