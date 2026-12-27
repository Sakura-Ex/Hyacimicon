//! 防御转欢愉、低生命减伤、致命保护与回合资源。
use super::*;
use crate::{
    expression::TargetHealthField,
    mechanics::attributes::{Layer, Read},
};
use Target::{ContextTarget, EventTarget, SelfUnit};

const TURN_BANGER: VariableKey = VariableKey::new(2, "pearl.turn_banger");

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    scene.register_modifier(
        key.name(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties,
        },
        None,
    )?;
    Ok(())
}

fn product(left: Expr, value: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(value).into(),
    }
}

fn defense_elation() -> Expr {
    let defense = |read| Expr::Attribute {
        stat: Attribute::Defense,
        read,
    };
    let threshold = Expr::Minimum {
        left: n(1.).into(),
        right: Expr::Floor {
            value: Expr::Divide {
                left: defense(Read::Total).into(),
                right: n(bonus::DEFENSE_THRESHOLD).into(),
            }
            .into(),
        }
        .into(),
    };
    let excess = Expr::Subtract {
        left: defense(Read::Basic).into(),
        right: n(bonus::DEFENSE_THRESHOLD).into(),
    };
    let capped = Expr::Minimum {
        left: n(bonus::EXCESS_DEFENSE_CAP).into(),
        right: Expr::Maximum {
            left: n(0.).into(),
            right: excess.into(),
        }
        .into(),
    };
    let steps = Expr::Floor {
        value: Expr::Divide {
            left: capped.into(),
            right: n(bonus::DEFENSE_STEP).into(),
        }
        .into(),
    };
    Expr::Add {
        left: product(threshold, bonus::BASE_ELATION).into(),
        right: product(steps, bonus::ELATION_PER_STEP).into(),
    }
}

fn trace_one(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    let elation = Expr::attribute(Attribute::Elation);
    for (key, stat, value) in [
        (DEFENSE_ELATION, Attribute::Elation, defense_elation()),
        (
            DEFENSE_HEALING,
            Attribute::HealingBonus,
            product(elation, bonus::HEALING_PER_ELATION),
        ),
    ] {
        let property = Property::Conversion {
            target: stat,
            layer: Layer::Basic,
        };
        define(scene, key, vec![PropertyChange { property, value }])?;
    }
    let effects = vec![
        grant(DEFENSE_ELATION, SelfUnit),
        grant(DEFENSE_HEALING, SelfUnit),
    ];
    scene.add_opening(priority::EnterBattle::BeforeBattle, effects.clone());
    listen(scene, BattleEvent::Revive, Some(scene.owner()), effects);
    Ok(())
}

fn low_hp_condition(kit: &Kit, target: Target) -> Condition {
    let hp = |field| Expr::TargetHealth { target, field };
    Condition::Compare {
        left: hp(TargetHealthField::Hp),
        comparison: Comparison::LessEqual,
        right: product(hp(TargetHealthField::MaxHp), kit.p.low_hp_threshold),
    }
}

fn protect(kit: &Kit, target: Target) -> Effect {
    when(
        all(vec![
            low_hp_condition(kit, target),
            Condition::Compare {
                left: Expr::ModifierStacks {
                    id: LOW_HP_GUARD.into(),
                    target,
                },
                comparison: Comparison::Equal,
                right: n(0.),
            },
        ]),
        vec![grant(LOW_HP_GUARD, target)],
    )
}

/// 低血减伤与一魂救援共用的前台范围。按事件发生时的站位判断，包括暂时不可选的单位。
fn protection_target() -> Condition {
    all(vec![
        Condition::EventTargetInTeam,
        Condition::EventTargetOnRow {
            row: BattleRow::Front,
        },
    ])
}

/// 前台真珠在每波开始和自己从零血恢复时复查前排。后台真珠检查损血或刚从零血恢复的前台目标。
fn low_hp(scene: &mut CharacterSetup<'_>, kit: &Kit) -> Result<(), String> {
    define(
        scene,
        LOW_HP_GUARD,
        vec![change(Property::DamageReduction, kit.p.low_hp_reduction)],
    )?;
    let check = when(protection_target(), vec![protect(kit, EventTarget)]);
    let recovered = Condition::EventFlag {
        flag: EventFlag::RecoveredFromZero,
    };
    let on_change = if kit.back {
        listen(scene, BattleEvent::UnitHpLost, None, vec![check.clone()]);
        when(recovered, vec![check])
    } else {
        // 真珠暂时归零时可能错过同段队友的生命变化，恢复后按当前前台重新检查。
        let front = each(
            TargetArea::RowIncludingUnselectable(BattleRow::Front),
            vec![protect(kit, ContextTarget)],
        );
        scene.add_wave_opening(priority::EnterBattle::BeforeBattle, vec![front.clone()]);
        Effect::Conditional {
            condition: all(vec![
                recovered,
                Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
            ]),
            then_effects: vec![front],
            else_effects: vec![check],
        }
    };
    listen(scene, BattleEvent::HpChanged, None, vec![on_change]);
    scene.add_modifier_trigger(
        LOW_HP_GUARD.name(),
        ModifierTrigger {
            event: BattleEvent::HpChanged,
            effects: vec![when(
                not(low_hp_condition(kit, EventTarget)),
                vec![remove(LOW_HP_GUARD, EventTarget)],
            )],
        },
    )?;
    if !kit.back {
        listen(
            scene,
            BattleEvent::Death,
            Some(scene.owner()),
            vec![revoke(LOW_HP_GUARD)],
        );
    }
    Ok(())
}

/// 在前台角色受到致命伤时消耗一次救援。忆灵可获得低血减伤，受到致命伤时不会触发救援。
fn rescue(scene: &mut CharacterSetup<'_>) {
    let conditions = vec![
        protection_target(),
        Condition::EventTargetIsCharacter,
        Condition::Compare {
            left: Expr::TargetHealth {
                target: EventTarget,
                field: TargetHealthField::Hp,
            },
            comparison: Comparison::LessEqual,
            right: n(0.),
        },
        Condition::Compare {
            left: RESCUES_LEFT.read(),
            comparison: Comparison::Greater,
            right: n(0.),
        },
    ];
    let spend = RESCUES_LEFT.set(Expr::Subtract {
        left: RESCUES_LEFT.read().into(),
        right: n(1.).into(),
    });
    scene.add_trigger_at(
        priority::FatalRescue::AllyRescue as i32,
        Trigger::new(
            scene.owner(),
            BattleEvent::BeforeIncapacitation,
            vec![when(
                all(conditions),
                vec![
                    spend,
                    Effect::PreventDeathHeal {
                        fraction: bonus::E1_RESCUE_HP_RATIO,
                    },
                ],
            )],
        ),
    );
}

fn banger_resistance(ratio: f64) -> PropertyChange {
    let negative = Expr::Negate {
        value: Expr::TargetBanger { target: SelfUnit }.into(),
    };
    let positive = Expr::Negate {
        value: Expr::Floor {
            value: negative.into(),
        }
        .into(),
    };
    PropertyChange {
        property: Property::Conversion {
            target: Attribute::EffectRes,
            layer: Layer::Basic,
        },
        value: product(
            Expr::Minimum {
                left: n(1.).into(),
                right: positive.into(),
            },
            ratio,
        ),
    }
}

fn turn_income(scene: &mut CharacterSetup<'_>, kit: &Kit) -> Result<(), String> {
    scene.set_variable(TURN_BANGER, 0.)?;
    let gain = when(
        all(vec![
            Condition::EventSourceInTeam,
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            },
            Condition::Compare {
                left: TURN_BANGER.read(),
                comparison: Comparison::Less,
                right: n(bonus::TURN_BANGER_CAP),
            },
        ]),
        vec![
            TURN_BANGER.set(Expr::Add {
                left: TURN_BANGER.read().into(),
                right: n(bonus::TURN_BANGER).into(),
            }),
            Effect::GainBanger {
                amount: bonus::TURN_BANGER,
            },
        ],
    );
    for event in [BattleEvent::TurnStart, BattleEvent::ExtraTurnStart] {
        listen(
            scene,
            event,
            Some(scene.owner()),
            vec![TURN_BANGER.set(n(0.))],
        );
        listen(scene, event, None, vec![gain.clone()]);
    }
    if !kit.back {
        define(
            scene,
            EFFECT_RESISTANCE,
            vec![banger_resistance(bonus::EFFECT_RESISTANCE)],
        )?;
        let refresh = front_aura(EFFECT_RESISTANCE);
        scene.add_opening(priority::EnterBattle::LateBuff, refresh.clone());
        listen(scene, BattleEvent::Revive, None, refresh);
        listen(
            scene,
            BattleEvent::MemospriteEnter,
            None,
            vec![when(
                kit.aura_recipient(),
                vec![grant(EFFECT_RESISTANCE, EventTarget)],
            )],
        );
        listen(
            scene,
            BattleEvent::Death,
            Some(scene.owner()),
            vec![revoke(EFFECT_RESISTANCE)],
        );
    }
    Ok(())
}

/// 登记保护、治疗与回合触发所需的状态和次数。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: &Kit,
) -> Result<(), String> {
    for marker in [DEEP_LEARNING, MODEL, ELATION_MODEL, NEXT_ATTACK] {
        define(scene, marker, vec![])?;
    }
    if kit.refund > 0. {
        define(scene, ENERGY_REFUND, vec![])?;
    }
    if kit.rank >= 6 {
        define(
            scene,
            RES_PEN,
            vec![change(
                Property::Bonus(Attribute::ResistancePenetration),
                bonus::E6_PEN,
            )],
        )?;
    }
    if kit.rank >= 1 {
        scene.set_variable(RESCUES_LEFT, bonus::E1_RESCUES)?;
        rescue(scene);
    }
    if !kit.back {
        for marker in [OTHER_MODEL, MODEL_BONUS_DAMAGE] {
            define(scene, marker, vec![])?;
        }
        if b.traces.b1 {
            trace_one(scene)?;
        }
    }
    if kit.cleanse {
        turn_income(scene, kit)?;
    }
    low_hp(scene, kit)
}
