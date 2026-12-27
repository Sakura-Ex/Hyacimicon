//! 桂乃芬（1210）。普攻、战技和秘技按命中目标施加状态，终结技结算全体伤害并引爆灼烧。
mod generated_ai;
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    dynamic_scope::DynamicScope,
    elements::Element::Fire,
    expression::{Expression as Expr, TargetContextField},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
    variables::VariableId,
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("guinaifen.basic");
const SKILL: ActionKey = ActionKey::new("guinaifen.skill");
const ULTIMATE: ActionKey = ActionKey::new("guinaifen.ultimate");
const BURN: ModifierKey = ModifierKey::new("guinaifen.burn");
const FIREKISS: ModifierKey = ModifierKey::new("guinaifen.firekiss");
const RES_DOWN: ModifierKey = ModifierKey::new("guinaifen.effect_res_down");
const TRACE: ModifierKey = ModifierKey::new("guinaifen.trace_b3");
const RATIO: VariableId = VariableId::new(0);

/// 一次灼烧施加使用的修饰器、每层攻击倍率及二魂判定开关。
pub(crate) struct Burn {
    pub key: ModifierKey,
    pub ratio: f64,
    pub conditional_bonus: bool,
}

impl Burn {
    /// 按每个目标施加前的灼烧状态选择倍率，临时值仅在本次施加内有效。
    pub(crate) fn apply(&self, target: Target, chance: f64) -> Effect {
        let apply = grant(self.key, ContextTarget);
        let effect = if self.conditional_bonus {
            let scope = DynamicScope::TaskTemplate;
            let ratio = |value| Effect::SetScopedDynamicValue {
                scope,
                id: RATIO,
                value: n(value),
            };
            let choose = Effect::Conditional {
                condition: Condition::HasDot {
                    element: Fire,
                    target: ContextTarget,
                },
                then_effects: vec![ratio(self.ratio + 0.4)],
                else_effects: vec![ratio(self.ratio)],
            };
            Effect::WithDynamicScope {
                scope,
                effects: vec![choose, apply],
            }
        } else {
            apply
        };
        Effect::Chance {
            chance: Chance::Base(chance),
            target,
            effects: vec![effect],
        }
    }
}

/// 按施加来源登记状态。有期限的状态可被驱散，持续时间按持有者的事件计数。
pub(crate) fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    property: PropertyChange,
    max_stacks: u32,
    duration: Option<(BattleEvent, u32)>,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties: vec![property],
        stack_mode: if max_stacks > 1 {
            StackMode::AddBySource
        } else {
            StackMode::ReplaceBySource
        },
        max_stacks,
        lifetime: duration.map(|(event, ticks)| Lifetime {
            event,
            unit: TickUnit::Owner,
            ticks,
        }),
    };
    let status = duration.map(|_| StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(key.name(), definition, status)
        .map_err(|id| format!("conflicting Guinaifen modifier {id}"))
}

/// 按指定顺序遍历敌方区域，将每名入选敌人依次绑定为上下文目标。
pub(crate) fn area(area: TargetArea, order: TargetOrder, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            order,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn roll(key: ModifierKey, target: Target) -> Effect {
    Effect::Chance {
        chance: Chance::Base(1.),
        target,
        effects: vec![grant(key, ContextTarget)],
    }
}

/// 构造一次主目标和相邻目标攻击，可选地在伤害前施加战技灼烧。
pub(crate) fn blast(
    b: &CharacterBuild,
    center: Target,
    main: f64,
    adjacent: f64,
    burn: Option<&Burn>,
) -> Vec<Effect> {
    let splash = if center == ContextTarget {
        TargetArea::ContextSplash
    } else {
        TargetArea::Splash
    };
    let mut effects = vec![];
    if b.eidolons >= 1 {
        effects.push(roll(RES_DOWN, center));
        effects.push(area(
            splash,
            TargetOrder::Formation,
            vec![roll(RES_DOWN, ContextTarget)],
        ));
    }
    if let Some(burn) = burn {
        effects.push(area(
            TargetArea::Blast,
            TargetOrder::Random,
            vec![burn.apply(ContextTarget, 1.)],
        ));
    }
    effects.extend(attack_hit(
        Fire,
        center,
        AttackType::Direct,
        n(main),
        20.,
        b.break_damage,
    ));
    effects.push(area(
        splash,
        TargetOrder::Formation,
        attack_hit(
            Fire,
            ContextTarget,
            AttackType::Direct,
            n(adjacent),
            10.,
            b.break_damage,
        ),
    ));
    effects
}

fn technique() -> Vec<Effect> {
    let mut effects = attack_hit(Fire, ContextTarget, AttackType::Maze, n(0.5), 0., None);
    effects.push(when(
        Condition::Compare {
            left: Expr::TargetContext {
                field: TargetContextField::BounceIndex,
            },
            comparison: Comparison::Equal,
            right: n(4.),
        },
        vec![Effect::AttackFinish],
    ));
    effects.push(roll(FIREKISS, ContextTarget));
    vec![Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects,
    }]
}

fn front_actions(b: &CharacterBuild, burn: &Burn) -> [Action; 2] {
    let basic = 0.5 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3) - 1);
    let mut normal = vec![];
    if b.traces.b1 {
        normal.push(burn.apply(AbilityTarget, 0.8));
    }
    normal.extend(attack_hit(
        Fire,
        AbilityTarget,
        AttackType::Direct,
        n(basic),
        10.,
        b.break_damage,
    ));
    normal.push(Effect::AttackFinish);
    let step = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
    let mut ultimate = attack_hit(
        Fire,
        AllEnemies,
        AttackType::Ultimate,
        n(0.72 + 0.048 * step),
        20.,
        b.break_damage,
    );
    ultimate.push(Effect::Detonate {
        ratio: 0.72 + 0.02 * step,
        element: Some(Fire),
        target: AllEnemies,
    });
    ultimate.push(Effect::AttackFinish);
    [
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: normal,
        },
        Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 120.,
            energy_gain: 5.,
            effects: ultimate,
        },
    ]
}

/// 安装战技与吞火监听。传入后台吞火倍率时使用后台动作和触发时点。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    burn: Burn,
    mut skill: Vec<Effect>,
    back_firekiss: Option<f64>,
    stackable: bool,
) -> Result<(), String> {
    let back = back_firekiss.is_some();
    let mut dot = change(Property::Dot(Fire), burn.ratio);
    if burn.conditional_bonus {
        dot.value = Expr::ScopedVariable {
            scope: DynamicScope::TaskTemplate,
            id: RATIO,
        };
    }
    register(
        scene,
        burn.key,
        dot,
        if stackable { 5 } else { 1 },
        Some((
            BattleEvent::NormalTurnStartEnd,
            if stackable { 3 } else { 2 },
        )),
    )?;
    if b.eidolons >= 1 {
        register(
            scene,
            RES_DOWN,
            change(Property::EffectRes, -0.1),
            1,
            Some((BattleEvent::TurnEnd, 2)),
        )?;
    }
    let talent = back_firekiss
        .unwrap_or_else(|| 0.04 + 0.003 * growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5)));
    register(
        scene,
        FIREKISS,
        change(Property::Vulnerability, talent),
        3 + u32::from(b.eidolons >= 6),
        Some((BattleEvent::TurnEnd, 3)),
    )?;
    skill.push(Effect::AttackFinish);
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if back { 0. } else { 30. },
        effects: skill,
    }];
    scene.register_blast(
        SKILL,
        Fire,
        generated_ai::SKILL_WEIGHTS,
        back,
        SingleAttackScoring::HealthWithBase { fixed: 0 },
    );
    if back {
        scene.auto_precheck(&[], &[SKILL], false);
    } else {
        generated_ai::install(scene, BASIC, SKILL, Fire);
        let score = |weights, fixed| BlastScoring {
            element: Fire,
            weights,
            single: SingleAttackScoring::HealthWithBase { fixed },
            prefer_lowest_hp: false,
        };
        scene.auto_blast_attack(
            SKILL,
            AutoBlastAttack {
                attack: BASIC.into(),
                precheck: Some([
                    score(generated_ai::BASIC_PRE, generated_ai::BASIC_FIXED),
                    score(generated_ai::SKILL_PRE, generated_ai::SKILL_FIXED),
                ]),
                by_sp: generated_ai::BY_SP.to_vec(),
            },
        );
    }
    let enemy = Condition::Not {
        condition: Box::new(Condition::EventTargetInTeam),
    };
    let (event, condition) = if back {
        (
            BattleEvent::DamageResolved,
            Condition::All {
                conditions: vec![
                    enemy,
                    Condition::EventFlag {
                        flag: EventFlag::BurnDamage,
                    },
                ],
            },
        )
    } else {
        (BattleEvent::BeforeBurnDamage, enemy)
    };
    scene.add_trigger(Trigger::new(
        b.owner,
        event,
        vec![when(condition, vec![roll(FIREKISS, EventTarget)])],
    ));
    if !back {
        if b.eidolons >= 4 {
            scene.add_trigger(Trigger::new(
                b.owner,
                BattleEvent::DamageResolved,
                vec![when(
                    Condition::All {
                        conditions: vec![
                            Condition::TeamDamageToEnemy,
                            Condition::EventFlag {
                                flag: EventFlag::SourceIsSelf,
                            },
                            Condition::DotElement { element: Fire },
                            Condition::Not {
                                condition: Box::new(Condition::EventFlag {
                                    flag: EventFlag::SharedDamage,
                                }),
                            },
                        ],
                    },
                    vec![Effect::RegenerateEnergy {
                        amount: n(2.),
                        target: SelfUnit,
                    }],
                )],
            ));
        }
        let mut opening = vec![];
        if b.traces.b2 {
            opening.push(Effect::Advance {
                fraction: 0.25,
                target: SelfUnit,
            });
        }
        if b.traces.b3 {
            register(
                scene,
                TRACE,
                change(Property::DamageBonusAgainstDot(Fire), 0.2),
                1,
                None,
            )?;
            opening.push(grant(TRACE, SelfUnit));
        }
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
        if b.technique {
            scene.add_opening(priority::EnterBattle::CharacterDamage, technique());
        }
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
        actions.extend(front_actions(b, &burn));
    }
    scene.set_actions(actions);
    Ok(())
}

/// 按技能等级与星魂计算本体倍率，登记战技灼烧和终结技引爆。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let level = b.levels.skill + 2 * u8::from(b.eidolons >= 3);
    let burn = Burn {
        key: BURN,
        ratio: [
            0.83904, 0.92298, 1.00692, 1.09086, 1.1748, 1.30071, 1.46859, 1.67844, 1.93026,
            2.18208, 2.291202, 2.400324,
        ][usize::from(level - 1)],
        conditional_bonus: b.eidolons >= 2,
    };
    let main = 0.6 + 0.06 * growth(level);
    let skill = blast(b, AbilityTarget, main, main / 3., Some(&burn));
    install_kit(scene, b, burn, skill, None, false)
}
