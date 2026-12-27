//! 椒丘的烬煨与结界。层数、有效期和移交按施加者区分。
mod generated_ai;
use crate::{
    content::characters::{
        attack_hit, n, skill_growth_steps as growth,
        support::{change, grant, revoke, when},
    },
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const ULTIMATE: ActionKey = ActionKey::new("jiaoqiu.ultimate");
const SKILL: ActionKey = ActionKey::new("jiaoqiu.skill");
const BASIC: ActionKey = ActionKey::new("jiaoqiu.basic");
const ROAST: ModifierKey = ModifierKey::new("jiaoqiu/ashen_roast");
const ZONE: ModifierKey = ModifierKey::new("jiaoqiu/zone");
const AURA: ModifierKey = ModifierKey::new("jiaoqiu/zone_enemy");
const USES: VariableKey = VariableKey::new(0, "jiaoqiu/zone_uses");
const PENDING: VariableKey = VariableKey::new(1, "jiaoqiu/zone_pending");
const COOLDOWN: ModifierKey = ModifierKey::new("jiaoqiu/zone_cooldown");
const HIGH: VariableKey = VariableKey::new(2, "jiaoqiu/highest");
const LOW: VariableKey = VariableKey::new(3, "jiaoqiu/lowest");
const TRACE: ModifierKey = ModifierKey::new("jiaoqiu/hearth");

pub(crate) struct Talent {
    pub step: f64,
    pub burn: f64,
    pub dot_step: f64,
    pub opening_energy: f64,
    pub turn_start: Option<Effect>,
}

/// 读取当前椒丘施加的烬煨层数，无对应状态时返回零。
pub(crate) fn stacks(target: Target) -> Expr {
    Expr::ModifierStacks {
        id: ROAST.into(),
        target,
    }
}

fn has_own(id: ModifierKey, target: Target) -> Condition {
    Condition::OwnerHasModifier {
        id: id.into(),
        target,
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn positive(left: Expr) -> Condition {
    Condition::Compare {
        left,
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

fn apply(id: ModifierKey, target: Target, stacks: Expr) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks,
    }
}

fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

fn each(effects: Vec<Effect>) -> Effect {
    Effect::WithEnemyTargets {
        selection: EnemyTargetSelection::All,
        effects,
    }
}

fn roll(target: Target, amount: f64) -> Effect {
    Effect::Chance {
        chance: Chance::Base(1.),
        target,
        effects: vec![apply(ROAST, ContextTarget, n(amount))],
    }
}

// 先遍历全场，再补差值。新敌入场时仅为未持有结界标记的目标补层。
/// 先查找最高层数，再补足差值。入场同步至少保留一层。
fn equalize(entry: bool) -> Vec<Effect> {
    let difference = Expr::Subtract {
        left: HIGH.read_or(0.).into(),
        right: stacks(ContextTarget).into(),
    };
    let fill = when(
        positive(difference.clone()),
        vec![apply(ROAST, ContextTarget, difference)],
    );
    vec![
        HIGH.set(if entry {
            Expr::Maximum {
                left: HIGH.read_or(0.).into(),
                right: n(1.).into(),
            }
        } else {
            n(0.)
        }),
        each(vec![HIGH.set(Expr::Maximum {
            left: HIGH.read_or(0.).into(),
            right: stacks(ContextTarget).into(),
        })]),
        each(vec![if entry {
            when(not(has_own(AURA, ContextTarget)), vec![fill])
        } else {
            fill
        }]),
    ]
}

// Rank06_Sub 随机遍历，在最低层数并列时等概率取第一个。移交后关闭本次选择。
/// 六魂在目标被我方击倒后，将其烬煨移交给当前层数最低的可选敌人。
fn transfer() -> Effect {
    when(
        Condition::All {
            conditions: vec![
                Condition::HasSelectableEnemy,
                Condition::EventSourceInTeam,
                positive(stacks(EventTarget)),
            ],
        },
        vec![
            LOW.set(n(9.)),
            each(vec![LOW.set(Expr::Minimum {
                left: LOW.read_or(0.).into(),
                right: stacks(ContextTarget).into(),
            })]),
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::Random,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![when(
                    Condition::Compare {
                        left: stacks(ContextTarget),
                        comparison: Comparison::Equal,
                        right: LOW.read_or(0.),
                    },
                    vec![
                        LOW.set(n(-1.)),
                        apply(ROAST, ContextTarget, stacks(EventTarget)),
                    ],
                )],
            },
        ],
    )
}

fn hit(
    b: &CharacterBuild,
    target: Target,
    attack_type: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    attack_hit(
        Element::Fire,
        target,
        attack_type,
        n(ratio),
        stance,
        b.break_damage.filter(|_| stance > 0.),
    )
}

fn actions(b: &CharacterBuild, ultimate: f64) -> Vec<Action> {
    let e3 = u8::from(b.eidolons >= 3);
    let basic = 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1);
    let skill = 1. + 0.1 * growth(b.levels.skill + 2 * e3);
    let layers = if b.eidolons >= 1 { 2. } else { 1. };
    let mut normal = vec![roll(AbilityTarget, layers)];
    normal.extend(hit(b, AbilityTarget, AttackType::Direct, basic, 10.));

    // Skill02 先对扩散范围判定天赋，伤害结束后单独判定战技的主目标一层。
    let mut blast = vec![Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Blast,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![roll(ContextTarget, layers)],
    }];
    blast.extend(hit(b, AbilityTarget, AttackType::Direct, 0.75 * skill, 20.));
    blast.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(b, ContextTarget, AttackType::Direct, 0.45 * skill, 10.),
    });
    blast.push(roll(AbilityTarget, 1.));

    let mut zone = equalize(false);
    zone.extend([
        grant(ZONE, SelfUnit),
        grant(AURA, Target::EnemyAuraRecipients),
        USES.set(n(6.)),
        roll(AllEnemies, layers),
    ]);
    zone.extend(hit(
        b,
        AllEnemies,
        AttackType::Ultimate,
        0.6 + 0.04 * ultimate,
        20.,
    ));
    vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 30.,
            effects: blast,
        },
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
            energy_cost: 100.,
            energy_gain: 5.,
            effects: zone,
        },
    ]
}

fn definition(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
    }
}

fn definitions(
    b: &CharacterBuild,
    talent: &Talent,
    ultimate: f64,
) -> Vec<(ModifierKey, ModifierDefinition)> {
    let rate = 1. + 0.1 * growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
    let step = talent.step * rate;
    let burn = talent.burn * rate + if b.eidolons >= 2 { 3. } else { 0. };
    let mut properties = vec![
        change(Property::UnscaledDot(Element::Fire), burn),
        change(Property::VulnerabilityOnce, 2. * step),
        change(Property::Vulnerability, step),
    ];
    if talent.dot_step > 0. {
        properties.extend([
            change(Property::DotVulnerabilityOnce, 2. * talent.dot_step * rate),
            change(Property::DotVulnerability, talent.dot_step * rate),
        ]);
    }
    if b.eidolons >= 1 {
        properties.push(change(Property::DamageBonusTaken, 0.4));
    }
    if b.eidolons >= 6 {
        properties.push(change(Property::Bonus(Attribute::Resistance), -0.03));
    }
    let roast = ModifierDefinition {
        properties,
        stack_mode: StackMode::AddBySource,
        max_stacks: if b.eidolons >= 6 { 9 } else { 5 },
        lifetime: Some(Lifetime {
            event: BattleEvent::NormalTurnStartEnd,
            unit: TickUnit::Owner,
            ticks: 2,
        }),
    };
    let mut aura = vec![change(
        Property::UltimateVulnerability,
        0.09 + 0.006 * ultimate,
    )];
    if b.eidolons >= 4 {
        aura.push(change(Property::AttackAddedRatio, -0.15));
    }
    let mut zone = definition(vec![]);
    zone.lifetime = Some(Lifetime {
        event: BattleEvent::NormalTurnStartEnd,
        unit: TickUnit::Owner,
        ticks: 3,
    });
    let mut result = vec![
        (ROAST, roast),
        (AURA, definition(aura)),
        (ZONE, zone),
        (COOLDOWN, definition(vec![])),
    ];
    if b.traces.b2 {
        let bonuses = (95..=140)
            .step_by(15)
            .map(|threshold_percent| {
                change(Property::AttackBonusIfEffectHit { threshold_percent }, 0.6)
            })
            .collect();
        result.push((TRACE, definition(bonuses)));
    }
    result
}

fn install_triggers(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    talent: Talent,
    ultimate: f64,
) {
    let mut result = vec![];
    let mut listen = |event, own: bool, effects: Vec<Effect>| {
        if !effects.is_empty() {
            result.push(Trigger {
                subject: own.then(|| b.owner.into()),
                ..Trigger::new(b.owner, event, effects)
            });
        }
    };
    let mut opening = vec![];
    if b.traces.b2 {
        opening.push(grant(TRACE, SelfUnit));
    }
    let energy = talent.opening_energy + if b.traces.b1 { 15. } else { 0. };
    if energy > 0. {
        opening.push(Effect::RegenerateEnergy {
            amount: n(energy),
            target: SelfUnit,
        });
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);

    if let Some(extra) = talent.turn_start {
        listen(
            BattleEvent::TurnStart,
            false,
            vec![when(has_own(AURA, EventSource), vec![extra])],
        );
    }
    // 结界按椒丘回合开始阶段结束计时。仅成功施加才扣次数并锁定该敌人的本回合。
    let cleanup = |reset| vec![revoke(AURA), revoke(COOLDOWN), reset];
    listen(
        BattleEvent::NormalTurnStartEnd,
        true,
        vec![when(not(has_own(ZONE, SelfUnit)), cleanup(USES.set(n(0.))))],
    );
    // 退场时本人已退出存活名单，通过死亡事件的目标清空结界次数。
    let mut death = cleanup(Effect::SetDynamicValue {
        target: EventTarget,
        key: USES.into(),
        value: n(0.),
    });
    death.push(remove(ZONE, Target::DefeatedSelf));
    listen(BattleEvent::Death, true, death);
    listen(
        BattleEvent::TurnEnd,
        false,
        vec![when(
            has_own(COOLDOWN, EventSource),
            vec![remove(COOLDOWN, EventSource)],
        )],
    );
    listen(
        BattleEvent::BeforeSkillUse,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    has_own(AURA, EventSource),
                    not(has_own(COOLDOWN, EventSource)),
                    positive(USES.read_or(0.)),
                ],
            },
            vec![Effect::Chance {
                chance: Chance::Base(0.5 + 0.01 * ultimate),
                target: EventSource,
                effects: vec![
                    PENDING.set(n(1.)),
                    grant(ROAST, ContextTarget),
                    PENDING.set(n(0.)),
                ],
            }],
        )],
    );
    listen(
        BattleEvent::DebuffApplied,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::EventFlag {
                        flag: EventFlag::SourceIsSelf,
                    },
                    positive(PENDING.read_or(0.)),
                ],
            },
            vec![
                PENDING.set(n(0.)),
                grant(COOLDOWN, EventTarget),
                USES.set(Expr::Subtract {
                    left: USES.read_or(0.).into(),
                    right: n(1.).into(),
                }),
            ],
        )],
    );

    // Flavor.OnStack 在本次结界内保留峰值，即使最高层目标退场或被驱散。
    if b.traces.b3 {
        listen(
            BattleEvent::DebuffApplied,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::SourceIsSelf,
                        },
                        has_own(ZONE, SelfUnit),
                    ],
                },
                vec![HIGH.set(Expr::Maximum {
                    left: HIGH.read_or(0.).into(),
                    right: stacks(EventTarget).into(),
                })],
            )],
        );
    }

    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        let mut entry = if b.traces.b3 && event != BattleEvent::EnemyPhaseChanged {
            equalize(true)
        } else {
            vec![]
        };
        entry.push(grant(AURA, Target::EnemyAuraRecipients));
        listen(event, false, vec![when(has_own(ZONE, SelfUnit), entry)]);
    }
    if b.eidolons >= 6 {
        listen(BattleEvent::EnemyDefeated, false, vec![transfer()]);
    }
    if b.technique {
        let mut effects = hit(b, AllEnemies, AttackType::Maze, 1., 0.);
        effects.extend([Effect::AttackFinish, roll(AllEnemies, 1.)]);
        scene.add_opening(priority::EnterBattle::CharacterDamage, effects);
    }
    scene.add_triggers(result);
}

pub(crate) fn install_talent(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    talent: Talent,
) -> Result<(), String> {
    let ultimate = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
    for (id, definition) in definitions(b, &talent, ultimate) {
        let status = (id == ROAST).then_some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: None,
        });
        scene
            .register_modifier(id.name(), definition, status)
            .map_err(|id| format!("conflicting Jiaoqiu modifier {id}"))?;
    }
    // 最高层数和六魂移交时的最低层数由椒丘汇总，逐个敌人读取烬煨状态。
    for key in [USES, PENDING, HIGH] {
        scene.declare_variable(key)?;
    }
    if b.eidolons >= 6 {
        scene.declare_variable(LOW)?;
    }
    install_triggers(scene, b, talent, ultimate);
    let skill = ActionKey::new("jiaoqiu.skill");
    let basic = ActionKey::new("jiaoqiu.basic");
    generated_ai::install(scene, basic, skill, Element::Fire);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.register_blast(
        skill,
        Element::Fire,
        [0, 0, 100],
        false,
        SingleAttackScoring::NeighborStrengthBreak,
    );
    scene.auto_blast_attack(
        skill,
        AutoBlastAttack {
            attack: basic.into(),
            precheck: Some(
                [generated_ai::BASIC_PRE, [0, 0, 0]].map(|weights| BlastScoring {
                    element: Element::Fire,
                    weights,
                    single: SingleAttackScoring::Health,
                    prefer_lowest_hp: false,
                }),
            ),
            // Add10_Jiaoqiu_BPPointCheck 在三点处从零跳到 150。
            by_sp: generated_ai::BY_SP.to_vec(),
        },
    );
    scene.set_actions(actions(b, ultimate));
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &Team,
) -> Result<(), String> {
    install_talent(
        scene,
        b,
        Talent {
            step: 0.025,
            burn: 0.9,
            dot_step: 0.,
            opening_energy: 0.,
            turn_start: None,
        },
    )
}
