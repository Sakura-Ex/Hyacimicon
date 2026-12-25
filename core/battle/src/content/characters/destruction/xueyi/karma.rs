//! 4.8.0（1d1c113d0） Avatar_Xueyi / GridFight_S2_Xueyi 的 Passive_AddCount 和 PassiveAtk_Insert02。
use super::{apply, growth, n, remove, Rules, BASIC, SKILL, TECHNIQUE, ULTIMATE};
use crate::{
    content::characters::attack_damage,
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AllEnemies, ContextTarget, SelfUnit};

const KARMA: VariableKey = VariableKey::new(0, "xueyi.karma");
const OVERFLOW: VariableKey = VariableKey::new(1, "xueyi.karma_overflow");
const FOLLOW: ActionKey = ActionKey::new("xueyi.follow_up");
const E1: ModifierKey = ModifierKey::new("xueyi.follow_up_bonus");

fn var(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn full(cap: f64) -> Condition {
    Condition::Compare {
        left: var(KARMA),
        comparison: Comparison::GreaterEqual,
        right: n(cap),
    }
}

fn ready(cap: f64) -> Effect {
    when(
        Condition::All {
            conditions: vec![full(cap), Condition::HasSelectableEnemy],
        },
        vec![Effect::RequestUniqueFollowUp {
            action: FOLLOW.into(),
            inherit_primary: false,
        }],
    )
}

/// 排队期间仍可收到其他攻击。先用原层数求溢出，追击真正执行时才扣层。
fn gain(amount: Expr, cap: f64, b3: bool) -> Vec<Effect> {
    let sum = Expr::Add {
        left: var(KARMA).into(),
        right: amount.into(),
    };
    let mut effects = vec![];
    if b3 {
        let excess = Expr::Maximum {
            left: n(0.).into(),
            right: Expr::Subtract {
                left: sum.clone().into(),
                right: n(cap).into(),
            }
            .into(),
        };
        effects.push(set(
            OVERFLOW,
            Expr::Minimum {
                left: n(6.).into(),
                right: Expr::Add {
                    left: var(OVERFLOW).into(),
                    right: excess.into(),
                }
                .into(),
            },
        ));
    }
    effects.push(set(
        KARMA,
        Expr::Minimum {
            left: sum.into(),
            right: n(cap).into(),
        },
    ));
    effects
}

/// 自身按整次攻击累计的实际削韧计层，队友按是否削韧分档。
fn on_attack(rules: &Rules, cap: f64, b3: bool) -> (Effect, Effect) {
    let loss = Expr::Event {
        field: EventValue::ToughnessLoss,
    };
    let reduced = Condition::Compare {
        left: loss.clone(),
        comparison: Comparison::Greater,
        right: n(0.),
    };
    // 原表每 30 点对应战斗面板 10 点。正削韧保底一层，跨目标合计后取整。
    let own = Expr::Maximum {
        left: n(1.).into(),
        right: Expr::Floor {
            value: Expr::Divide {
                left: loss.into(),
                right: n(10.).into(),
            }
            .into(),
        }
        .into(),
    };
    let ally = Effect::Conditional {
        condition: reduced.clone(),
        then_effects: gain(n(rules.ally_toughness_gain), cap, b3),
        else_effects: rules
            .ally_hit_gain
            .map_or_else(Vec::new, |value| gain(n(value), cap, b3)),
    };
    let teammate = Condition::All {
        conditions: vec![
            Condition::EventSourceInTeam,
            Condition::EventSourceIsTeammate,
        ],
    };
    (
        when(reduced, gain(own, cap, b3)),
        when(teammate, vec![ally, ready(cap)]),
    )
}

/// 追击开始时清空恶报，完成全部命中后再把第三行迹保留的溢出转回恶报。
fn follow_up(input: &CharacterBuild, rules: &Rules) -> Action {
    // AvatarSkillConfig 121404。
    let level = input.levels.talent + 2 * u8::from(input.eidolons >= 5);
    let factor = 1. + 0.1 * growth(level);
    let hit = |target, ratio: f64| {
        let mut effects = vec![attack_damage(
            Element::Quantum,
            target,
            AttackType::Insert,
            n(ratio * factor),
        )];
        if let Some(break_damage) = input.break_damage {
            effects.push(Effect::ElementalToughness {
                amount: rules.follow_up_toughness,
                element: Element::Quantum,
                ignore_weakness: if input.eidolons >= 2 {
                    1.
                } else {
                    rules.ignore_weakness
                },
                efficiency: rules.follow_up_efficiency,
                super_break: None,
                break_damage,
                target,
            });
        }
        // SPBase 2 × SPHitRatio 1。每次弹射执行一次，收尾群攻共用一次。
        effects.push(Effect::RegenerateEnergy {
            amount: n(2.),
            target: SelfUnit,
        });
        effects
    };
    let mut effects = vec![set(KARMA, n(0.))];
    if input.eidolons >= 2 {
        effects.push(Effect::Heal {
            scale: Scale::MaxHp,
            ratio: 0.05,
            flat: 0.,
            target: SelfUnit,
        });
    }
    if input.eidolons >= 1 {
        effects.push(apply(E1));
    }
    let mut attack = vec![Effect::DynamicBounce {
        hits: n(f64::from(rules.bounce_hits)),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: hit(ContextTarget, rules.bounce_ratio),
    }];
    if let Some(ratio) = rules.finisher_ratio {
        attack.push(when(Condition::HasSelectableEnemy, hit(AllEnemies, ratio)));
    }
    effects.push(Effect::AttackInstance { effects: attack });
    if input.eidolons >= 1 {
        effects.push(remove(E1));
    }
    if input.traces.b3 {
        effects.extend([set(KARMA, var(OVERFLOW)), set(OVERFLOW, n(0.))]);
    }
    Action {
        id: FOLLOW.into(),
        kind: ActionKind::FollowUp,
        effects,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
    }
}

/// 登记恶报与溢出槽，恢复可选目标或行动权限后复查满层追击。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    rules: &Rules,
) -> Result<(), String> {
    let cap = if input.eidolons >= 6 { 6. } else { 8. };
    let action = follow_up(input, rules);
    scene.set_variable(KARMA, 0.)?;
    scene.set_variable(OVERFLOW, 0.)?;
    if input.eidolons >= 1 {
        scene
            .register_modifier(
                E1.name(),
                ModifierDefinition {
                    properties: vec![PropertyChange {
                        property: Property::InsertDamageBonus,
                        value: n(0.4),
                    }],
                    lifetime: None,
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: 1,
                },
                None,
            )
            .map_err(|id| format!("conflicting Xueyi modifier {id:?}"))?;
    }
    let owner = scene.owner().to_owned();
    let trigger = |event, effects| Trigger {
        owner: owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    let (own, ally) = on_attack(rules, cap, input.traces.b3);
    // 秘技也使用追击队列，按动作 ID 区分秘技和天赋。
    for id in [BASIC, SKILL, ULTIMATE]
        .into_iter()
        .chain(input.technique.then_some(TECHNIQUE))
    {
        scene.add_trigger(Trigger {
            subject: Some(owner.clone()),
            action: Some(id.into()),
            ..trigger(BattleEvent::AttackCompleted, vec![own.clone(), ready(cap)])
        });
    }
    // 换波和补位的即时申请保留与其他开场动作的先后，持续监听负责补偿遗漏。
    scene.add_triggers([
        trigger(BattleEvent::AttackCompleted, vec![ally]),
        trigger(BattleEvent::WaveStart, vec![ready(cap)]),
        trigger(BattleEvent::EnemyReinforced, vec![ready(cap)]),
    ]);
    scene.add_persistent_listener(
        full(cap),
        PersistentResponse::FollowUp {
            action: FOLLOW.into(),
        },
    );
    scene.add_action(action);
    scene.set_insert_ability_priority(FOLLOW.name(), InsertAbilityPriority::Attack);
    Ok(())
}
