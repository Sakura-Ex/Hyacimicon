//! 4.8.0 S2 刃 120502。TurnBasedGameData 1d1c113d0，GridFightRoleStar、
//! GridFightFrontSkill 03/04/98/99 和 Avatar_GridFight_S2_Ren_00_Ability。

use crate::{
    content::characters::{
        destruction::blade as base,
        n as number,
        support::{grant, revoke, when},
    },
    content::prelude::{
        priority, Action, ActionKey, ActionKind, AttackType, BattleEvent, BattleRow,
        CharacterBuild, CharacterSetup, Comparison, Condition, Effect, HpStepBonus, LimitScope,
        ModifierKey, RequestKind, SupportCost, Target, Trigger, VariableKey,
    },
    expression::{Expression as Expr, TargetHealthField},
    mechanics::attributes::{Attribute, Layer, Read},
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

use base::CHARGE;

const CHARGE_LIMIT_KEY: u32 = 12050204;
const LEFT: VariableKey = VariableKey::new(2, "blade.extra_remaining");
const EXHAUSTED: ModifierKey = ModifierKey::new("blade.extra_exhausted");
const EXTRA: ActionKey = ActionKey::new("blade.extra");
const NORMAL: ActionKey = ActionKey::new("blade.charged");

fn change(key: VariableKey, delta: f64) -> Effect {
    key.set(Expr::Add {
        left: Box::new(key.read()),
        right: Box::new(number(delta)),
    })
}
fn compare(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: key.read(),
        comparison,
        right: number(value),
    }
}
fn request(id: ActionKey) -> Effect {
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

fn recovery(buff: &str, restore: Effect) -> Vec<Effect> {
    vec![
        restore,
        Effect::AddModifier {
            id: buff.into(),
            target: Target::SelfUnit,
            stacks: number(1.),
        },
        when(
            Condition::All {
                conditions: vec![
                    compare(LEFT, Comparison::Greater, 0.),
                    Condition::HasLivingEnemy,
                ],
            },
            vec![request(EXTRA)],
        ),
    ]
}

/// 在波次或回合开始时复查剩余生命，沿用本回合的免费追击次数。
fn retry_recovery(buff: &str) -> Effect {
    when(
        Condition::Compare {
            left: Expr::TargetHealth {
                target: Target::SelfUnit,
                field: TargetHealthField::Hp,
            },
            comparison: Comparison::LessEqual,
            right: Expr::Multiply {
                left: Expr::MaxHp.into(),
                right: number(0.0101).into(),
            },
        },
        recovery(
            buff,
            Effect::SetHpFraction {
                fraction: 1.,
                target: Target::SelfUnit,
            },
        ),
    )
}

fn charge(limit: f64) -> Effect {
    charge_once(vec![when(
        compare(CHARGE, Comparison::Less, limit),
        vec![
            change(CHARGE, 1.0),
            base::request_charged_follow(limit, NORMAL),
        ],
    )])
}

pub(crate) struct BladeFront {
    pub(crate) support: SupportCost,
    pub(crate) damage_id: String,
    pub(crate) damage: ModifierDefinition,
    pub(crate) actions: [Action; 2],
    pub(crate) triggers: [Trigger; 4],
    pub(crate) charged: (Condition, crate::content::prelude::PersistentResponse),
}

fn build_front(input: &CharacterBuild) -> Result<BladeFront, String> {
    let owner = input.owner;
    let limit = charge_limit(input);
    let (bonus, ratio) = match input.stars {
        1 => (0.10, 1.30),
        2 => (0.15, 1.625),
        3 => (0.20, 2.34),
        _ => return Err("Blade requires 1 to 3 stars".into()),
    };
    let damage_id = format!("cw/blade/{owner}/damage");
    let trigger = |event, effects| Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, effects)
    };
    let retry = retry_recovery(&damage_id);
    let low_hp = when(
        Condition::EventHpBelow { fraction: 0.01 },
        recovery(&damage_id, Effect::RestoreEventHp { fraction: 1. }),
    );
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
        // 两项计数都由角色装配时登记，天赋包沿用装配接口的空表。
        damage: ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: u32::MAX,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::DamageBonus,
                value: number(bonus),
            }],
        },
        actions: {
            let level = input.levels.talent + 2 * u8::from(input.eidolons >= 3);
            // Free 两组 DamagePercentage（4782、4868）均为 AQABAQQR，
            // 即 SkillPC01[3] × SkillP01[1]。Normal（4408、4493）仅读后者。
            // S2 六魂分支（2852–2884）调整充能上限，追击公式未读取 Rank06。
            let talent = ratio * (0.5 + 0.05 * base::growth(level));
            [
                pursuit(input, EXTRA, ratio * talent),
                pursuit(input, NORMAL, talent),
            ]
        },
        triggers: [
            trigger(
                BattleEvent::TurnStart,
                vec![LEFT.set(number(2.0)), revoke(EXHAUSTED)],
            ),
            trigger(BattleEvent::HpLost, vec![low_hp, charge(limit)]),
            Trigger::new(owner, BattleEvent::TurnStart, vec![retry.clone()]),
            Trigger::new(owner, BattleEvent::WaveStart, vec![retry]),
        ],
        charged: base::charged_watch(limit, NORMAL),
        damage_id,
    })
}

fn charge_limit(input: &CharacterBuild) -> f64 {
    if input.eidolons >= 6 {
        4.
    } else {
        5.
    }
}

fn pursuit(input: &CharacterBuild, id: ActionKey, ratio: f64) -> Action {
    // 4.8.0 Free 在首段前扣血，Normal 在攻击结束、移除充能后扣血。
    // 两种追击的自耗仍按录像约定占用本行动充能次数。
    let mut effects = vec![charge_once(vec![])];
    if id == EXTRA {
        // Free_Phase01 在执行时扣次。最后一次先关闭后续排队动作，再处理自身耗血。
        effects.extend([
            change(LEFT, -1.),
            when(
                compare(LEFT, Comparison::Equal, 0.),
                vec![grant(EXHAUSTED, Target::SelfUnit)],
            ),
            base::consume(0.1),
        ]);
    }
    for share in [0.33, 0.33, 0.34] {
        effects.extend(base::hit(
            input,
            Target::AllEnemies,
            AttackType::Insert,
            ratio * share,
            number(0.),
            10. * share,
        ));
    }
    effects.push(Effect::AttackFinish);
    if id == NORMAL {
        effects.extend([CHARGE.set(number(0.)), base::consume(0.1)]);
    }
    // S2 两个追击分支仅挂载 B3 增伤，均无常规强化版的 ModifySPNew 额外回能。
    Action {
        id: id.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 10.,
        effects,
    }
}

fn ultimate(input: &CharacterBuild, multiplier: f64) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 3);
    let ratio = (0.9 + 0.06 * base::growth(level)) * multiplier;
    let lost = Expr::Minimum {
        left: base::loss().into(),
        right: Expr::Multiply {
            left: Expr::MaxHp.into(),
            right: number(ratio * 0.6).into(),
        }
        .into(),
    };
    let flat = |rate: f64| Expr::Multiply {
        left: lost.clone().into(),
        right: number(rate).into(),
    };
    let rank = if input.eidolons >= 1 { 1.5 } else { 0. };
    let mut effects = vec![base::consume(0.2)];
    effects.extend(base::hit(
        input,
        Target::AbilityTarget,
        AttackType::Ultimate,
        ratio,
        flat(ratio * 0.8 + rank),
        20.,
    ));
    effects.push(base::splash(base::hit(
        input,
        Target::ContextTarget,
        AttackType::Ultimate,
        ratio * 0.4,
        flat(ratio * 0.4),
        20.,
    )));
    // Skill03_Phase02 在 DamagePerformFinish 前清空两个生命损失记录。
    effects.push(base::reset_loss());
    effects.push(Effect::ResetHpLoss {
        target: Target::SelfUnit,
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: base::ULT.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 130.,
        energy_gain: 5.,
        effects,
    }
}

/// 按阵位安装刃。前台的两种追击共用本人的天赋等级和星魂配置。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
) -> Result<(), String> {
    if scene.row() == BattleRow::Back {
        return super::blade_back::install(scene, input);
    }
    let (strength, multiplier) = match input.stars {
        1 => (175., 1.),
        2 => (245., 1.25),
        3 => (400., 1.8),
        _ => return Err("Blade requires 1 to 3 stars".into()),
    };
    let owner = scene.owner();
    // 减伤转化在开场增益档生效，秘技在后续伤害档读取。
    install_reduction(scene)?;
    base::install(scene, input, true)?;
    scene.set_variable(LEFT, 2.)?;
    let kit = build_front(input)?;
    scene.install_blade_front_talents(kit)?;
    base::register(scene, EXHAUSTED, vec![], 1, None)?;
    if !scene.require_action_modifier(EXTRA.name(), EXHAUSTED.name(), false) {
        return Err(format!(
            "conflicting Blade extra attack requirement for {owner:?}"
        ));
    }
    scene.add_action(ultimate(input, multiplier));
    scene.set_panel_base(Some(strength), None, 0.5, 0.05)?;
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            owner,
            BattleEvent::AfterBeingAttacked,
            vec![charge(charge_limit(input))],
        )
    });
    Ok(())
}

fn install_reduction(scene: &mut CharacterSetup<'_>) -> Result<(), String> {
    let owner = scene.owner();
    let id = format!("cw/blade/{owner}/reduction");
    scene
        .register_modifier(
            &id,
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: None,
                properties: vec![
                    PropertyChange {
                        property: Property::DisableDamageReduction,
                        value: number(1.),
                    },
                    PropertyChange {
                        property: Property::Conversion {
                            target: Attribute::DamageBonus,
                            layer: Layer::Extra,
                        },
                        value: Expr::Attribute {
                            stat: Attribute::DamageReduction,
                            read: Read::Total,
                        },
                    },
                ],
            },
            None,
        )
        .map_err(|id| format!("conflicting Blade modifier {id}"))?;
    let effects = vec![Effect::AddModifier {
        id,
        target: Target::SelfUnit,
        stacks: number(1.),
    }];
    scene.add_opening(priority::EnterBattle::CharacterBuff, effects.clone());
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, BattleEvent::Revive, effects)
    });
    Ok(())
}
