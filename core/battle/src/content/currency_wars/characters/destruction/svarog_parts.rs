//! 4.8.0 GridFightClaraEnhance 3005–3007，GridFightTraitMazebuffS2 110000047–049。
use crate::content::prelude::*;
use crate::expression::{Expression as Expr, TargetHealthField};

/// 克拉拉的零号槽记录反击次数。机兵的剩余次数和累计部署次数分别存放。
const BEETLE: VariableKey = VariableKey::new(1, "svarog.beetle.charge");
const HOUND: VariableKey = VariableKey::new(2, "svarog.hound.charge");
const SUPPORT: [(u32, VariableKey, VariableKey); 2] = [
    (
        3005,
        BEETLE,
        VariableKey::new(3, "svarog.beetle.charge.deployments"),
    ),
    (
        3006,
        HOUND,
        VariableKey::new(4, "svarog.hound.charge.deployments"),
    ),
];
const HEAL: ActionKey = ActionKey::new("svarog.hound");
const FAST: ActionKey = ActionKey::new("svarog.fast_hand");
const SLOW: ActionKey = ActionKey::new("svarog.slow_hand");

fn number(value: f64) -> Expr {
    Expr::Constant { value }
}

fn read(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}

fn change(key: VariableKey, amount: f64) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expr::Add {
            left: Box::new(read(key)),
            right: Box::new(number(amount)),
        },
        target: Target::SelfUnit,
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn charged(key: VariableKey) -> Condition {
    Condition::Compare {
        left: read(key),
        comparison: Comparison::Greater,
        right: number(0.),
    }
}

fn fraction(target: Target, ratio: f64) -> Expr {
    Expr::Multiply {
        left: Box::new(Expr::TargetHealth {
            target,
            field: TargetHealthField::MaxHp,
        }),
        right: Box::new(number(ratio)),
    }
}

fn summon(
    owner: &str,
    action: ActionKey,
    slot: usize,
    speed: f64,
    effects: Vec<Effect>,
) -> TraditionalSummon {
    TraditionalSummon {
        id: format!("{}/{owner}/{slot}", action.name()),
        owner: owner.into(),
        speed,
        action: Action {
            id: action.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects,
        },
    }
}

fn install_hound(scene: &mut CharacterSetup<'_>, ultra: bool) -> Result<(), String> {
    let (speed, ratio) = if ultra { (400., 0.4) } else { (200., 0.2) };
    // Mecha02_00 的 HealHP 仅排除战斗事件，HPListener 另有 RemoveServant。
    let heal = Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Row(BattleRow::Front),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![Effect::DynamicHeal {
            target: Target::ContextTarget,
            amount: fraction(Target::ContextTarget, ratio),
        }],
    };
    let hound = summon(scene.owner(), HEAL, 0, speed, vec![heal]);
    // Mecha02_00 HPListener 对每次负变化检查现有生命，包含恰好半血。
    let threshold = |comparison, ratio| Condition::Compare {
        left: Expr::TargetHealth {
            target: Target::EventTarget,
            field: TargetHealthField::Hp,
        },
        comparison,
        right: fraction(Target::EventTarget, ratio),
    };
    scene.add_summon_with_listener(
        hound,
        BattleEvent::FrontCharacterHpLost,
        vec![when(
            Condition::All {
                conditions: vec![
                    charged(HOUND),
                    threshold(Comparison::LessEqual, 0.5),
                    threshold(Comparison::Greater, 1.0011718e-7),
                ],
            },
            vec![
                change(HOUND, -1.),
                Effect::Advance {
                    target: Target::SelfUnit,
                    fraction: 1.,
                },
            ],
        )],
    )
}

/// 按已选部件登记机兵资源、监听器和召唤物。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, svarog: &SvarogBuild) -> Result<(), String> {
    let ultra = svarog.has(5001);
    for (id, key, count) in SUPPORT {
        if svarog.has(id) {
            scene.set_variable(key, 0.)?;
            scene.set_variable(count, 0.)?;
        }
    }
    if svarog.has(3005) {
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::BeforeFrontCharacterDamage,
            vec![when(
                charged(BEETLE),
                vec![Effect::GuardAttackTarget, change(BEETLE, -1.)],
            )],
        ));
    }
    if svarog.has(3006) {
        install_hound(scene, ultra)?;
    }
    if svarog.has(3007) {
        let (speed, ratio, limit) = if ultra {
            (400., 0.5, 8)
        } else {
            (200., 0.05, 4)
        };
        for (action, count) in [(FAST, 1), (SLOW, limit)] {
            for slot in 0..count {
                scene.add_summon(summon(
                    scene.owner(),
                    action,
                    slot,
                    speed,
                    vec![
                        Effect::MaxHpTrueDamage {
                            ratio,
                            target: Target::EnemyRandomUniform,
                        },
                        Effect::DismissSummon,
                    ],
                ))?;
            }
        }
    }
    // 常规响指已在 BattleStart 调用 on_snap。单独安装部件也提供初始召唤。
    if !(3001..=3004).any(|id| svarog.has(id)) {
        let initial = on_snap(svarog);
        if !initial.is_empty() {
            scene.add_opening(priority::EnterBattle::CharacterBuff, initial);
        }
    }
    Ok(())
}

/// 首次响指部署机兵，后续响指在各自的补充次数上限内恢复充能。
pub(crate) fn on_snap(svarog: &SvarogBuild) -> Vec<Effect> {
    let mut effects = Vec::new();
    let (amount, limit) = if svarog.has(5001) { (2., 4.) } else { (1., 2.) };
    for (id, key, count) in SUPPORT {
        if !svarog.has(id) {
            continue;
        }
        // Svarog_00_Skill07_SummonSupport 首次生成给 1 点，后续才计入 RecoverCount。
        effects.push(Effect::Conditional {
            condition: charged(count),
            then_effects: vec![when(
                Condition::Compare {
                    left: read(count),
                    comparison: Comparison::Less,
                    right: number(limit + 1.),
                },
                vec![change(key, amount), change(count, 1.)],
            )],
            else_effects: vec![change(key, 1.), change(count, 1.)],
        });
    }
    if svarog.has(3007) {
        for (action, immediate) in [(FAST, true), (SLOW, false)] {
            effects.push(Effect::DeploySingleUseSummon {
                action: action.into(),
                immediate,
            });
        }
    }
    effects
}
