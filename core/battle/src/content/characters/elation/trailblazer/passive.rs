//! 开拓者·欢愉的天赋、行迹、星魂与秘技。
//!
//! 天赋按完整攻击结算。行迹三在队伍成员施放欢愉技后留下标记，
//! 下一次战技消耗标记。秘技为整队共用一次随机结果。

use super::*;

/// 本体行迹属性，同时用于自动战斗的战技点保留规则。
const PASSIVE: ModifierKey = ModifierKey::new("trailblazer_elation/passive");

/// 秘技获得忍俊不禁时使用的欢愉度加成。
const SMALL: ModifierKey = ModifierKey::new("trailblazer_elation/small");

/// 秘技获得开怀大笑时使用的欢愉度加成。
const BIG: ModifierKey = ModifierKey::new("trailblazer_elation/big");

/// 开场秘技抽取的整数结果，供战斗状态与回放核对。
const ROLL: VariableKey = VariableKey::new(0, "trailblazer_elation/roll");

fn prop(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

/// 登记状态的属性、叠层和持续时间。
///
/// 一魂按施加者叠加至三层，其余状态由同一施加者刷新。
/// 有限持续时间按受益者或受击者的自然回合结束扣减。
fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if key == E1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks: if key == E1 { 3 } else { 1 },
                lifetime: ticks.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties,
            },
            None,
        )
        .map_err(|name| format!("duplicate Elation Trailblazer modifier {name}"))
}

/// 行迹一将攻击力基本区转化为欢愉度。
///
/// 超过 1000 点攻击力后，每完整增加 200 点攻击力提高 10% 欢愉度，
/// 最多提高 60%。实时读取基本区，排除其他属性转化带来的攻击力。
fn conversion() -> PropertyChange {
    let extra = Expr::Subtract {
        left: Expr::Attribute {
            stat: Attribute::Attack,
            read: Read::Basic,
        }
        .into(),
        right: n(1000.).into(),
    };

    let steps = Expr::Floor {
        value: Expr::Divide {
            left: extra.into(),
            right: n(200.).into(),
        }
        .into(),
    };

    let capped = Expr::Minimum {
        left: n(6.).into(),
        right: Expr::Maximum {
            left: n(0.).into(),
            right: steps.into(),
        }
        .into(),
    };

    PropertyChange {
        property: Property::Conversion {
            target: Attribute::Elation,
            layer: Layer::Extra,
        },
        value: Expr::Multiply {
            left: capped.into(),
            right: n(0.1).into(),
        },
    }
}

/// 燃起来了！
///
/// 按 LocalPlayer_PlayerBoy_40_Ability 的冒险抽取分支为本场取得一种结果。
/// 全队共用一次抽取，每位受益者分别计算三回合持续时间。
/// 随机事件按键写入开拓者的掷点结果，随后由本人按槽读取。
fn technique(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    scene.set_variable(ROLL, 0.)?;

    for (key, rate) in [(SMALL, 0.2), (BIG, 0.3)] {
        define(
            scene,
            key,
            vec![prop(Property::Bonus(Attribute::Elation), rate)],
            Some(3),
        )?;
    }

    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![
            Effect::RandomInteger {
                key: ROLL.into(),
                min: 0,
                max: 99,
            },
            Effect::Conditional {
                condition: Condition::Compare {
                    left: ROLL.read(),
                    comparison: Comparison::GreaterEqual,
                    right: n(60.),
                },
                then_effects: vec![apply(BIG, AllAllies)],
                else_effects: vec![apply(SMALL, AllAllies)],
            },
        ],
    );

    Ok(())
}

/// 登记终结技和星魂使用的状态。
///
/// 本体与货币战争前台采用角色养成数值。
/// 后台二魂和四魂使用独立的玩法倍率。
fn statuses(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, k: &Kit) -> Result<(), String> {
    define(
        scene,
        CRIT,
        vec![prop(Property::CritDamage, k.crit)],
        Some(3),
    )?;

    let promoted_crit = if k.enhanced_manifold { 0.3 } else { 0.2 };
    define(
        scene,
        PROMOTED,
        vec![prop(Property::CritDamage, promoted_crit)],
        Some(3),
    )?;

    if b.eidolons >= 1 {
        define(scene, E1, Vec::new(), None)?;
    }

    if b.eidolons >= 2 {
        let ratio = if k.back { 0.2 } else { 0.12 };

        define(
            scene,
            E2,
            vec![prop(Property::Bonus(Attribute::Elation), ratio)],
            Some(2),
        )?;
    }

    if b.eidolons >= 4 {
        let ratio = if k.back { 0.25 } else { 0.1 };

        define(
            scene,
            E4,
            vec![prop(Property::Vulnerability, ratio)],
            Some(2),
        )?;
    }

    if b.eidolons >= 6 {
        define(scene, E6, vec![prop(Property::CritDamage, 1.)], Some(3))?;
    }

    Ok(())
}

/// 英雄一笑，生死难料。
///
/// 普攻、战技和欢愉技每次完整攻击结束时固定恢复十点能量，
/// 并按当前技能配置获得笑点。多段攻击只产生一次天赋收益。
fn attack_income(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, k: &Kit) {
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::AfterAttack,
            vec![
                Effect::Energy {
                    amount: 10.,
                    target: SelfUnit,
                },
                Effect::GainPunchlines { amount: k.points },
            ],
        )
    });
}

/// 安装本体和前台的三项行迹。
///
/// 行迹二增加暴击率，在终结技结束后恢复一个战技点。
/// 行迹三按所有我方欢愉技的施放完成事件刷新同一个标记，
/// 连续施放多次欢愉技仍只为下一次战技额外提供两点好活当赏。
fn traces(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let mut properties = Vec::new();

    if b.traces.b1 {
        properties.push(conversion());
    }

    if b.traces.b2 {
        properties.push(prop(Property::Bonus(Attribute::CritRate), 0.15));

        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            action: Some(ULTIMATE.into()),
            ..Trigger::new(
                b.owner,
                BattleEvent::ActionEnd,
                vec![Effect::SkillPoints { amount: n(1.) }],
            )
        });
    }

    if b.traces.b3 {
        define(scene, BONUS, Vec::new(), None)?;

        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::ActionEnd,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventSourceInTeam,
                        Condition::ActionKind {
                            kind: ActionKind::Elation,
                        },
                    ],
                },
                vec![apply(BONUS, SelfUnit)],
            )],
        ));
    }

    define(scene, PASSIVE, properties, None)?;

    scene.add_opening(
        priority::EnterBattle::CharacterBuff,
        vec![apply(PASSIVE, SelfUnit)],
    );

    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::Revive, vec![apply(PASSIVE, SelfUnit)])
    });

    // Skill02_Player_40_Check 在自动战斗时保留一个战技点。
    // 手动战斗仍可在剩余一个战技点时选择战技。
    scene.auto_skip_with_modifier(SKILL.name(), PASSIVE.name());
    scene.auto_skip_below_sp(SKILL, 2);

    Ok(())
}

/// 安装各站位共用的天赋和星魂，并按技能配置决定是否启用本体行迹与秘技。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    k: &Kit,
) -> Result<(), String> {
    statuses(scene, b, k)?;
    attack_income(scene, b, k);

    if !k.back {
        traces(scene, b)?;

        if b.technique {
            technique(scene)?;
        }
    }

    Ok(())
}
