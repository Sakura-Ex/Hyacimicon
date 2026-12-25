//! 万敌（1404）。依据 4.8.0@1d1c113d0 的 AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 和 Avatar_Mydeimos_00_Ability 结算血仇与两种强化战技。

use crate::{
    content::characters::{
        n, skill_growth_steps as growth,
        support::{grant as apply, has, revoke, when},
    },
    content::prelude::*,
    elements::{DamageElement, Element::Imaginary},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("mydei.basic");
const SKILL: ActionKey = ActionKey::new("mydei.skill");
const ULT: ActionKey = ActionKey::new("mydei.ultimate");
const ENTER: ActionKey = ActionKey::new("mydei.enter");
const KING: ActionKey = ActionKey::new("mydei.kingslayer");
const GOD: ActionKey = ActionKey::new("mydei.godslayer");
const FORM: ModifierKey = ModifierKey::new("mydei.vendetta");
const MARK: ModifierKey = ModifierKey::new("mydei.priority");
const TAUNT: ModifierKey = ModifierKey::new("mydei.taunt");
const OPENING: ModifierKey = ModifierKey::new("mydei.technique_taunt");
const TRACE: ModifierKey = ModifierKey::new("mydei.trace");
const CHARGE: VariableKey = VariableKey::new(0, "mydei.charge");
const SAVES: VariableKey = VariableKey::new(1, "mydei.saves");
const HEAL: VariableKey = VariableKey::new(2, "mydei.heal_charge");
const LOCK: VariableKey = VariableKey::new(3, "mydei.lock");
const TURN: VariableKey = VariableKey::new(4, "mydei.turn");
const HIT: VariableKey = VariableKey::new(5, "mydei.hit_bonus");

/// 后台只装两种强化战技，沿用本体的充能上限和额外回合调度。
pub(crate) struct Back {
    /// 弑王主目标倍率，邻位取一半。
    pub king: f64,
    /// 弑神主目标倍率，一魂在此基础上加三十个百分点。
    pub god: f64,
    /// 弑神收尾治疗比例，含四魂修正。
    pub recovery: f64,
    /// 每损失百分之一生命上限获得的充能点数。
    pub loss_rate: f64,
    /// 后台血仇直接提供的暴击率。
    pub crit: f64,
}

/// 玩法传入开场受击加成和弑神登神出手前的生命增益。
#[derive(Default)]
pub(crate) struct Rules {
    pub back: Option<Back>,
    pub hit_bonus: Option<Expr>,
    pub before_god: Vec<Effect>,
}

fn read(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}
fn write(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn plus(l: Expr, r: Expr) -> Expr {
    Expr::Add {
        left: l.into(),
        right: r.into(),
    }
}
fn mul(l: Expr, r: Expr) -> Expr {
    Expr::Multiply {
        left: l.into(),
        right: r.into(),
    }
}
fn min(l: Expr, r: Expr) -> Expr {
    Expr::Minimum {
        left: l.into(),
        right: r.into(),
    }
}
fn compare(key: VariableKey, comparison: Comparison, value: f64) -> Condition {
    Condition::Compare {
        left: read(key),
        comparison,
        right: n(value),
    }
}
fn form() -> Condition {
    has(FORM, SelfUnit)
}
fn not(c: Condition) -> Condition {
    Condition::Not {
        condition: c.into(),
    }
}
fn all(conditions: Vec<Condition>) -> Condition {
    Condition::All { conditions }
}
fn heal(ratio: f64) -> Effect {
    Effect::Heal {
        scale: Scale::MaxHp,
        ratio,
        flat: 0.,
        target: SelfUnit,
    }
}
fn prop(property: Property, value: Expr) -> PropertyChange {
    PropertyChange { property, value }
}

/// 状态仅在持有者回合末计时。终结技与秘技分别施加两回合和一回合嘲讽。
fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<PropertyChange>,
    turns: u32,
) -> Result<(), String> {
    let status = (turns > 0).then_some(StatusRule {
        kind: StatusKind::Control,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties,
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: 1,
                lifetime: (turns > 0).then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: turns,
                }),
            },
            status,
        )
        .map_err(|key| format!("conflicting Mydei modifier {key:?}"))
}

/// 以万敌为监听者，按事件主体区分本人响应和全场监听。
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    let mut trigger = Trigger::new(scene.owner(), event, effects);
    if own {
        trigger.subject = Some(scene.owner().to_owned());
    }
    scene.add_trigger(trigger);
}

/// 先按实际损血或本次原始治疗折算成生命上限百分比，再套用各自的充能系数。
fn percent(field: EventValue) -> Expr {
    Expr::Divide {
        left: mul(Expr::Event { field }, n(100.)).into(),
        right: Expr::MaxHp.into(),
    }
}
/// 充能在每次增加后封顶，达到施放条件时由持续监听申请行动。
fn gain(amount: Expr) -> Effect {
    write(CHARGE, min(n(200.), plus(read(CHARGE), amount)))
}

/// 二魂按本次行动累计转化，超出四十点的部分直接丢弃。包含过量治疗。
fn healing_charge(scene: &mut CharacterSetup<'_>) {
    let amount = min(
        plus(n(40.), mul(read(HEAL), n(-1.))),
        mul(percent(EventValue::Healing), n(0.4)),
    );
    listen(
        scene,
        BattleEvent::Heal,
        false,
        vec![when(
            all(vec![
                form(),
                Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
                compare(LOCK, Comparison::Equal, 0.),
            ]),
            vec![gain(amount.clone()), write(HEAL, plus(read(HEAL), amount))],
        )],
    );
    for event in [BattleEvent::ActionEnd, BattleEvent::InsertEffectsFinish] {
        listen(scene, event, false, vec![write(HEAL, n(0.))]);
    }
}

/// 行迹保留血仇时保留充能。次数耗尽后按退态前上限自救，再清空充能和血仇。
fn rescue(scene: &mut CharacterSetup<'_>) {
    let save = Effect::PreventDeathHeal { fraction: 0.5 };
    let effect = Effect::Conditional {
        condition: compare(SAVES, Comparison::Greater, 0.),
        then_effects: vec![write(SAVES, plus(read(SAVES), n(-1.))), save.clone()],
        else_effects: vec![
            save,
            Effect::RemoveModifier {
                id: FORM.into(),
                target: SelfUnit,
                from_any_source: false,
            },
            write(CHARGE, n(0.)),
            write(HEAL, n(0.)),
        ],
    };
    let mut trigger = Trigger::new(
        scene.owner(),
        BattleEvent::BeforeIncapacitation,
        vec![when(form(), vec![effect])],
    );
    trigger.subject = Some(scene.owner().to_owned());
    scene.add_trigger_at(priority::FatalRescue::SelfRescue as i32, trigger);
}

/// 第三行迹按开场生命每满一百点计一档，最多四十档。额外受击充能只放大敌方损血。
fn trace(scene: &mut CharacterSetup<'_>, enabled: bool, extra: Option<Expr>) -> Result<(), String> {
    let mut effects = vec![];
    let mut bonus = extra.unwrap_or_else(|| n(0.));
    if enabled {
        let steps = Expr::Floor {
            value: mul(
                min(
                    n(4000.),
                    Expr::Maximum {
                        left: n(0.).into(),
                        right: plus(Expr::MaxHp, n(-4000.)).into(),
                    },
                ),
                n(0.01),
            )
            .into(),
        };
        define(
            scene,
            TRACE,
            vec![
                prop(
                    Property::Bonus(Attribute::CritRate),
                    mul(steps.clone(), n(0.012)),
                ),
                prop(
                    Property::Bonus(Attribute::IncomingHealingBonus),
                    mul(steps.clone(), n(0.0075)),
                ),
            ],
            0,
        )?;
        effects.push(apply(TRACE, SelfUnit));
        bonus = plus(bonus, mul(steps, n(0.025)));
    }
    effects.push(write(HIT, bonus));
    scene.add_opening(priority::EnterBattle::CharacterBuff, effects);
    Ok(())
}

/// 同一段的主目标和邻位共享攻击段，两个半段分别触发命中与削韧。
fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element: Imaginary },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Imaginary,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}
/// 主目标与相邻目标共用命中段，独立结算各自的伤害和削韧。
fn blast(b: &CharacterBuild, kind: AttackType, ratio: [f64; 2], stance: [f64; 2]) -> Effect {
    let mut effects = hit(b, AbilityTarget, kind, ratio[0], stance[0]);
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, kind, ratio[1], stance[1]),
    });
    Effect::AttackSegment { effects }
}
/// 按当前生命付费，最低保留一点生命。
fn consume(ratio: f64) -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Current { ratio },
        minimum_hp: 1.,
        target: SelfUnit,
    }
}
fn action(id: ActionKey, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain,
        energy_cost: 0.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    }
}

/// 普通战技消耗当前生命。终结技的主目标标记持续到下次弑神登神或重新指定。
fn front_actions(b: &CharacterBuild, skill: f64) -> Vec<Action> {
    let rank = u8::from(b.eidolons >= 3);
    let basic = 0.2 + 0.05 * f64::from(b.levels.basic + rank);
    let ult = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
    vec![
        action(
            SKILL,
            ActionKind::Skill,
            30.,
            vec![
                consume(0.5),
                blast(
                    b,
                    AttackType::Direct,
                    [0.45 + 0.045 * skill, 0.25 + 0.025 * skill],
                    [20., 10.],
                ),
                Effect::AttackFinish,
            ],
        ),
        Action {
            sp_gain: 1,
            ..action(
                BASIC,
                ActionKind::Basic,
                20.,
                hit(b, AbilityTarget, AttackType::Direct, basic, 10.),
            )
        },
        Action {
            energy_cost: 160.,
            ..action(
                ULT,
                ActionKind::Ultimate,
                5.,
                vec![
                    heal(0.15 + 0.005 * ult),
                    gain(n(20.)),
                    blast(
                        b,
                        AttackType::Ultimate,
                        [0.96 + 0.064 * ult, 0.6 + 0.04 * ult],
                        [20., 20.],
                    ),
                    Effect::AttackFinish,
                    Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::Blast,
                            ..TargetSelection::new(TargetSide::Opposing)
                        },
                        effects: vec![apply(TAUNT, ContextTarget)],
                    },
                    revoke(MARK),
                    apply(MARK, AbilityTarget),
                ],
            )
        },
    ]
}

/// 弑王每回合自动施放。弑神占用独立额外回合，扣费后两段各占一半倍率和削韧。
fn enhanced(b: &CharacterBuild, back: Option<Back>, skill: f64, cost: f64) -> [Action; 2] {
    let (king, god, stance, energy, recovery) = match back {
        Some(back) => (
            [back.king, back.king * 0.5],
            [back.god, back.god * 0.6],
            [20., 10.],
            [0., 0.],
            Some(back.recovery),
        ),
        None => (
            [0.55 + 0.055 * skill, 0.33 + 0.033 * skill],
            [1.4 + 0.14 * skill, 0.84 + 0.084 * skill],
            [30., 20.],
            [30., 10.],
            None,
        ),
    };
    let king = action(
        KING,
        ActionKind::Skill,
        energy[0],
        vec![
            consume(0.35),
            blast(b, AttackType::Direct, king, [20., 10.]),
            Effect::AttackFinish,
        ],
    );
    let mut effects = vec![write(CHARGE, plus(read(CHARGE), n(-cost)))];
    for _ in 0..2 {
        effects.push(if b.eidolons >= 1 {
            Effect::AttackSegment {
                effects: hit(
                    b,
                    AllEnemies,
                    AttackType::Direct,
                    (god[0] + 0.3) * 0.5,
                    stance[0] * 0.5,
                ),
            }
        } else {
            blast(
                b,
                AttackType::Direct,
                god.map(|v| v * 0.5),
                stance.map(|v| v * 0.5),
            )
        });
    }
    effects.push(Effect::AttackFinish);
    if let Some(ratio) = recovery {
        effects.push(heal(ratio));
    } else {
        effects.push(revoke(MARK));
    }
    [king, action(GOD, ActionKind::Skill, energy[1], effects)]
}

/// 血仇通过自身增益插入窗口生效。本人自然回合内入态时提前下一条行动轴。
fn entry(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, back: bool) -> Action {
    let mut effects = vec![];
    if !back {
        effects.push(write(CHARGE, plus(read(CHARGE), n(-100.))));
    }
    effects.push(apply(FORM, SelfUnit));
    if !back {
        let level = b.levels.talent + 2 * u8::from(b.eidolons >= 5);
        effects.push(heal(0.15 + 0.01 * growth(level)));
    }
    effects.push(Effect::Conditional {
        condition: compare(TURN, Comparison::Equal, 1.),
        then_effects: vec![Effect::AdvanceNext {
            fraction: 1.,
            target: SelfUnit,
        }],
        else_effects: vec![Effect::Advance {
            fraction: 1.,
            target: SelfUnit,
        }],
    });
    listen(
        scene,
        BattleEvent::TurnStart,
        true,
        vec![write(TURN, n(1.))],
    );
    listen(scene, BattleEvent::TurnEnd, true, vec![write(TURN, n(0.))]);
    let mut conditions = vec![not(form()), Condition::HasSelectableEnemy];
    if !back {
        conditions.push(compare(CHARGE, Comparison::GreaterEqual, 100.));
    }
    scene.set_insert_ability_priority(ENTER.name(), InsertAbilityPriority::BuffSelf);
    scene.add_persistent_listener(
        all(conditions),
        PersistentResponse::InsertEffects {
            action: ENTER.into(),
        },
    );
    Action::insert_effects(ENTER.name(), effects)
}

/// 本体与前台共用行迹、星魂、秘技和手动终结技。普通战技在零战技点时仍然可用。
fn front(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    extra: Option<Expr>,
) -> Result<(), String> {
    trace(scene, b.traces.b3, extra)?;
    rescue(scene);
    if b.eidolons >= 2 {
        healing_charge(scene);
    }
    if b.eidolons >= 4 {
        listen(
            scene,
            BattleEvent::AfterBeingAttacked,
            true,
            vec![when(
                all(vec![form(), not(Condition::EventSourceInTeam)]),
                vec![heal(0.1)],
            )],
        );
    }
    define(scene, MARK, vec![], 0)?;
    let taunt = || vec![prop(Property::ForcedTaunt, n(1.))];
    define(scene, TAUNT, taunt(), 2)?;
    if b.technique {
        define(scene, OPENING, taunt(), 1)?;
        let mut effects = hit(b, AllEnemies, AttackType::Maze, 0.8, 0.);
        effects.extend([
            Effect::AttackFinish,
            apply(OPENING, AllEnemies),
            gain(n(50.)),
        ]);
        scene.add_opening(priority::EnterBattle::CharacterDamage, effects);
    }
    if b.eidolons >= 6 {
        scene.add_opening(priority::EnterBattle::CharacterInsert, vec![gain(n(100.))]);
    }
    scene.prefer_enemy(GOD.name(), MARK.name());
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageBeforeHeal);
    for id in [BASIC, SKILL] {
        if !scene.require_action_modifier(id.name(), FORM.name(), false) {
            return Err(format!("duplicate Mydei action requirement {id:?}"));
        }
    }
    Ok(())
}

/// 本体入口，角色技能等级包含三魂、五魂的各自加级。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    install_with(scene, b, Rules::default())
}

/// 两种站位共用血仇、按实际损血计量的充能和弑神额外回合。后台没有退态自救。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    mut rules: Rules,
) -> Result<(), String> {
    let back = rules.back.is_some();
    let cost = if b.eidolons >= 6 { 100. } else { 150. };
    let skill = if back {
        0.
    } else {
        growth(b.levels.skill + 2 * u8::from(b.eidolons >= 3))
    };
    for key in [CHARGE, SAVES, HEAL, LOCK, TURN, HIT] {
        scene.set_variable(
            key,
            if key == SAVES && b.traces.b1 && !back {
                3.
            } else {
                0.
            },
        )?;
    }
    let mut properties = vec![
        prop(Property::MaxHpMultiplier, n(0.5)),
        prop(Property::AutomaticTurn, n(1.)),
    ];
    if b.eidolons >= 2 {
        properties.push(prop(Property::Bonus(Attribute::DefenseIgnore), n(0.15)));
    }
    if b.eidolons >= 4 {
        properties.push(prop(Property::CritDamage, n(0.3)));
    }
    let (mut actions, loss) = if let Some(data) = &rules.back {
        properties.push(prop(Property::Bonus(Attribute::CritRate), n(data.crit)));
        if b.eidolons >= 6 {
            scene.add_opening(priority::EnterBattle::CharacterBuff, vec![gain(n(100.))]);
        }
        (
            vec![],
            gain(mul(percent(EventValue::HpLoss), n(data.loss_rate))),
        )
    } else {
        properties.push(prop(Property::ZeroDefense, n(1.)));
        if b.traces.b2 {
            properties.push(prop(Property::Immunity(StatusKind::Control), n(1.)));
        }
        front(scene, b, rules.hit_bonus.take())?;
        let loss = percent(EventValue::HpLoss);
        let charge = Effect::Conditional {
            condition: Condition::EventSourceInTeam,
            then_effects: vec![gain(loss.clone())],
            else_effects: vec![gain(mul(loss, plus(n(1.), read(HIT))))],
        };
        // ComplexSkillAI 的邻位权重为 10 倍，强敌每档加 100 分。
        // 普攻的单攻、弱点和邻位同时减半，固定项不影响同招式内选敌。
        for (id, weights, strength) in [
            (SKILL, [0, 60, 10], 100),
            (BASIC, [50, 15, 5], 0),
            (ULT, [10, 20, 10], 100),
        ] {
            scene.register_blast(
                id,
                Imaginary,
                weights,
                false,
                SingleAttackScoring::HealthWithNeighborFactor { strength },
            );
        }
        (front_actions(b, skill), charge)
    };
    define(scene, FORM, properties, 0)?;
    listen(
        scene,
        BattleEvent::HpLost,
        true,
        vec![when(compare(LOCK, Comparison::Equal, 0.), vec![loss])],
    );
    for id in [KING, GOD] {
        if !scene.require_action_modifier(id.name(), FORM.name(), true) {
            return Err(format!("duplicate Mydei action requirement {id:?}"));
        }
        scene.register_blast(
            id,
            Imaginary,
            [0, 20, 10],
            back,
            SingleAttackScoring::HealthWithNeighborFactor { strength: 100 },
        );
    }
    // OnBeforeAction 与 OnAfterAction 覆盖整次弑神，包括两段伤害外的治疗和联动扣血。
    let mut start = vec![write(LOCK, n(1.))];
    start.append(&mut rules.before_god);
    for (event, effects) in [
        (BattleEvent::ActionStart, start),
        (BattleEvent::ActionEnd, vec![write(LOCK, n(0.))]),
    ] {
        let mut trigger = Trigger::new(scene.owner(), event, effects);
        trigger.subject = Some(scene.owner().to_owned());
        trigger.action = Some(GOD.into());
        scene.add_trigger(trigger);
    }
    scene.request_only(GOD);
    scene.add_persistent_listener(
        all(vec![
            form(),
            compare(CHARGE, Comparison::GreaterEqual, cost),
        ]),
        PersistentResponse::ExtraTurnSkill { action: GOD.into() },
    );
    actions.extend(enhanced(b, rules.back, skill, cost));
    actions.push(entry(scene, b, back));
    scene.set_actions(actions);
    Ok(())
}
