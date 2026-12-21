//! 4.7 S2 刃 120502。TurnBasedGameData dfdfe3337，GridFightRoleStar、
//! GridFightFrontSkill 03/04/98/99 和 Avatar_GridFight_S2_Ren_00_Ability。
use std::collections::BTreeMap;

use crate::{
    characters::destruction::blade as base,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Layer, Read},
    model::{
        Action, ActionKind, AttackType, BattleEvent, BattleRow, CharacterBuild, Comparison,
        Condition, Effect, HpCost, HpStepBonus, LimitScope, RequestKind, Scale, Scenario,
        SupportCost, Target, Trigger,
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

fn on_loss(buff: String, limit: f64) -> Vec<Effect> {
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
        charge(limit),
    ]
}

fn charge(limit: f64) -> Effect {
    charge_once(vec![when(
        compare(CHARGE, Comparison::Less, limit),
        vec![
            change(CHARGE, 1.0),
            when(
                compare(CHARGE, Comparison::Equal, limit),
                vec![request(NORMAL)],
            ),
        ],
    )])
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
    build_front(owner, stars, None)
}

fn build_front(
    owner: &str,
    stars: u8,
    input: Option<&CharacterBuild>,
) -> Result<BladeFront, String> {
    let limit = charge_limit(input);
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
        actions: match input {
            Some(b) => {
                let level = b.levels.talent + 2 * u8::from(b.eidolons >= 3);
                // Free 两组 DamagePercentage（4782、4868）均为 AQABAQQR，
                // 即 SkillPC01[3] × SkillP01[1]。Normal（4408、4493）仅读后者。
                // S2 六魂分支（2852–2884）调整充能上限，追击公式未读取 Rank06。
                let talent = ratio * (0.5 + 0.05 * base::growth(level));
                [
                    pursuit(b, EXTRA, ratio * talent),
                    pursuit(b, NORMAL, talent),
                ]
            }
            // 旧入口只装图鉴天赋，保留合成场景使用的单段伤害和收尾耗血。
            None => [
                follow_up(EXTRA, ratio, false),
                follow_up(NORMAL, ratio, true),
            ],
        },
        triggers: [
            trigger(BattleEvent::TurnStart, vec![set(LEFT, number(2.0))]),
            trigger(BattleEvent::HpLost, on_loss(damage_id.clone(), limit)),
        ],
        damage_id,
    })
}

fn charge_limit(input: Option<&CharacterBuild>) -> f64 {
    if input.is_some_and(|b| b.eidolons >= 6) {
        4.
    } else {
        5.
    }
}

fn pursuit(input: &CharacterBuild, id: &str, ratio: f64) -> Action {
    // 4.7 Free 在首段前扣血，Normal 在攻击结束、移除充能后扣血。
    // 两种追击的自耗仍按录像约定占用本行动充能次数。
    let mut effects = vec![charge_once(vec![])];
    if id == EXTRA {
        effects.push(base::consume(0.1));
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
        effects.extend([set(CHARGE, number(0.)), base::consume(0.1)]);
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
        id: "blade.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 130.,
        energy_gain: 5.,
        effects,
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    if scene.mechanics.ally_row(index) == BattleRow::Back {
        return super::blade_back::install(scene, index, input);
    }
    let (strength, multiplier) = match input.stars {
        1 => (175., 1.),
        2 => (245., 1.25),
        3 => (400., 1.8),
        _ => return Err("Blade requires 1 to 3 stars".into()),
    };
    let owner = &input.owner;
    // 秘技也读取减伤转化，开战监听须先于本体的秘技安装。
    install_reduction(scene, owner)?;
    base::install(scene, index, input, true)?;
    let kit = build_front(owner, input.stars, Some(input))?;
    scene.install_blade_front_talents(owner, kit)?;
    scene.allies[index]
        .actions
        .push(ultimate(input, multiplier));
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Blade front panel")?;
    panel.front.base = strength;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.05;
    m.triggers.push(Trigger {
        owner: owner.clone(),
        event: BattleEvent::AfterBeingAttacked,
        subject: Some(owner.clone()),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects: vec![charge(charge_limit(Some(input)))],
    });
    Ok(())
}

fn install_reduction(scene: &mut Scenario, owner: &str) -> Result<(), String> {
    let m = &mut scene.mechanics;
    let id = format!("cw/blade/{owner}/reduction");
    if m.modifier_definitions.contains_key(&id) || m.status_rules.contains_key(&id) {
        return Err(format!("conflicting Blade modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.clone(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            burn_ratio: None,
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
    );
    for (event, subject) in [
        (BattleEvent::BattleStart, None),
        (BattleEvent::Revive, Some(owner.into())),
    ] {
        m.triggers.push(Trigger {
            owner: owner.into(),
            event,
            subject,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::AddModifier {
                id: id.clone(),
                target: Target::SelfUnit,
                stacks: number(1.),
            }],
        });
    }
    Ok(())
}
