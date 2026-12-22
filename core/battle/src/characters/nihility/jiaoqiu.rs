//! 椒丘 1218。4.7 dfdfe3337，AvatarSkillConfig、AvatarRankConfig、
//! AvatarSkillTreeConfig 1218101–03 与 Avatar_Jiaoqiu_00_Ability。
use crate::{
    characters::skill_growth_steps as growth,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const ROAST: &str = "jiaoqiu/ashen_roast";
const ZONE: &str = "jiaoqiu/zone";
const AURA: &str = "jiaoqiu/zone_enemy";
const USES: &str = "jiaoqiu/zone_uses";
const PENDING: &str = "jiaoqiu/zone_pending";
const COOLDOWN: &str = "jiaoqiu/zone_cooldown";
const HIGH: &str = "jiaoqiu/highest";
const LOW: &str = "jiaoqiu/lowest";
const TRACE: &str = "jiaoqiu/hearth";

pub(crate) struct Talent {
    pub step: f64,
    pub burn: f64,
    pub dot_step: f64,
    pub opening_energy: f64,
    pub turn_start: Option<Effect>,
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

pub(crate) fn stacks(target: Target) -> Expr {
    Expr::ModifierStacks {
        id: ROAST.into(),
        target,
    }
}

fn read(key: &str) -> Expr {
    Expr::TargetVariable {
        target: SelfUnit,
        key: key.into(),
        default: 0.,
    }
}

fn set(target: Target, key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: key.into(),
        value,
    }
}

fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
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

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn apply(id: &str, target: Target, stacks: Expr) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks,
    }
}

fn remove(id: &str, target: Target) -> Effect {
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
fn equalize(entry: bool) -> Vec<Effect> {
    let difference = Expr::Subtract {
        left: read(HIGH).into(),
        right: stacks(ContextTarget).into(),
    };
    let fill = when(
        positive(difference.clone()),
        vec![apply(ROAST, ContextTarget, difference)],
    );
    vec![
        set(
            SelfUnit,
            HIGH,
            if entry {
                Expr::Maximum {
                    left: read(HIGH).into(),
                    right: n(1.).into(),
                }
            } else {
                n(0.)
            },
        ),
        each(vec![set(
            SelfUnit,
            HIGH,
            Expr::Maximum {
                left: read(HIGH).into(),
                right: stacks(ContextTarget).into(),
            },
        )]),
        each(vec![if entry {
            when(not(has(AURA, ContextTarget)), vec![fill])
        } else {
            fill
        }]),
    ]
}

// Rank06_Sub 随机遍历，在最低层数并列时等概率取第一个。移交后关闭本次选择。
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
            set(SelfUnit, LOW, n(9.)),
            each(vec![set(
                SelfUnit,
                LOW,
                Expr::Minimum {
                    left: read(LOW).into(),
                    right: stacks(ContextTarget).into(),
                },
            )]),
            Effect::WithTargets {
                selection: TargetSelection {
                    order: TargetOrder::Random,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![when(
                    Condition::Compare {
                        left: stacks(ContextTarget),
                        comparison: Comparison::Equal,
                        right: read(LOW),
                    },
                    vec![
                        set(SelfUnit, LOW, n(-1.)),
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
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Fire,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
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
        apply(ZONE, SelfUnit, n(1.)),
        apply(AURA, Target::EnemyAuraRecipients, n(1.)),
        set(SelfUnit, USES, n(6.)),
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
            id: "jiaoqiu.skill".into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 30.,
            effects: blast,
        },
        Action {
            id: "jiaoqiu.basic".into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: normal,
        },
        Action {
            id: "jiaoqiu.ultimate".into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 100.,
            energy_gain: 5.,
            effects: zone,
        },
    ]
}

fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

fn definition(properties: Vec<PropertyChange>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: None,
        burn_ratio: None,
    }
}

fn definitions(
    b: &CharacterBuild,
    talent: &Talent,
    ultimate: f64,
) -> Vec<(&'static str, ModifierDefinition)> {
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
        burn_ratio: None,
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

fn triggers(b: &CharacterBuild, talent: Talent, ultimate: f64) -> Vec<Trigger> {
    let mut result = vec![];
    let mut listen = |event, own: bool, effects: Vec<Effect>| {
        if !effects.is_empty() {
            result.push(Trigger {
                owner: b.owner.clone(),
                subject: own.then(|| b.owner.clone()),
                event,
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects,
            });
        }
    };
    let mut opening = vec![];
    if b.traces.b2 {
        opening.push(apply(TRACE, SelfUnit, n(1.)));
    }
    let energy = talent.opening_energy + if b.traces.b1 { 15. } else { 0. };
    if energy > 0. {
        opening.push(Effect::RegenerateEnergy {
            amount: n(energy),
            target: SelfUnit,
        });
    }
    listen(BattleEvent::BattleStart, false, opening);

    if let Some(extra) = talent.turn_start {
        listen(
            BattleEvent::TurnStart,
            false,
            vec![when(has(AURA, EventSource), vec![extra])],
        );
    }
    // 结界按椒丘回合开始阶段结束计时。仅成功施加才扣次数并锁定该敌人的本回合。
    let cleanup = |owner| {
        vec![
            remove(AURA, Target::EnemyAuraRecipients),
            remove(COOLDOWN, Target::EnemyAuraRecipients),
            set(owner, USES, n(0.)),
        ]
    };
    listen(
        BattleEvent::NormalTurnStartEnd,
        true,
        vec![when(not(has(ZONE, SelfUnit)), cleanup(SelfUnit))],
    );
    let mut death = cleanup(EventTarget);
    death.push(remove(ZONE, Target::DefeatedSelf));
    listen(BattleEvent::Death, true, death);
    listen(
        BattleEvent::TurnEnd,
        false,
        vec![when(
            has(COOLDOWN, EventSource),
            vec![remove(COOLDOWN, EventSource)],
        )],
    );
    listen(
        BattleEvent::BeforeSkillUse,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    has(AURA, EventSource),
                    not(has(COOLDOWN, EventSource)),
                    positive(read(USES)),
                ],
            },
            vec![Effect::Chance {
                chance: Chance::Base(0.5 + 0.01 * ultimate),
                target: EventSource,
                effects: vec![
                    set(SelfUnit, PENDING, n(1.)),
                    apply(ROAST, ContextTarget, n(1.)),
                    set(SelfUnit, PENDING, n(0.)),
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
                    positive(read(PENDING)),
                ],
            },
            vec![
                set(SelfUnit, PENDING, n(0.)),
                apply(COOLDOWN, EventTarget, n(1.)),
                set(
                    SelfUnit,
                    USES,
                    Expr::Subtract {
                        left: read(USES).into(),
                        right: n(1.).into(),
                    },
                ),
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
                        has(ZONE, SelfUnit),
                    ],
                },
                vec![set(
                    SelfUnit,
                    HIGH,
                    Expr::Maximum {
                        left: read(HIGH).into(),
                        right: stacks(EventTarget).into(),
                    },
                )],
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
        entry.push(apply(AURA, Target::EnemyAuraRecipients, n(1.)));
        listen(event, false, vec![when(has(ZONE, SelfUnit), entry)]);
    }
    if b.eidolons >= 6 {
        listen(BattleEvent::EnemyDefeated, false, vec![transfer()]);
    }
    if b.technique {
        let mut effects = hit(b, AllEnemies, AttackType::Maze, 1., 0.);
        effects.extend([Effect::AttackFinish, roll(AllEnemies, 1.)]);
        result.push(Trigger {
            owner: b.owner.clone(),
            subject: None,
            event: BattleEvent::WaveStart,
            action: None,
            uses: 1,
            expires_on: None,
            duration: 0,
            effects,
        });
    }
    result
}

pub(crate) fn install_talent(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    talent: Talent,
) -> Result<(), String> {
    let ultimate = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 5));
    let defs = definitions(b, &talent, ultimate);
    let m = &mut scene.mechanics;
    for &(id, _) in &defs {
        if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
            return Err(format!("conflicting Jiaoqiu modifier {id}"));
        }
    }
    m.modifier_definitions
        .extend(defs.into_iter().map(|(id, def)| (id.to_owned(), def)));
    m.status_rules.insert(
        ROAST.into(),
        StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: None,
        },
    );
    m.triggers.extend(triggers(b, talent, ultimate));
    scene.allies[index].actions = actions(b, ultimate);
    Ok(())
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    _reg: &CharacterRegistration,
    _team: &mut Team,
) -> Result<(), String> {
    install_talent(
        scene,
        index,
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
