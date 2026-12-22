//! 4.7 dfdfe3337 Avatar_Tribbie_00_Ability。结界在终结技命中前生效。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, SelfUnit};

pub(crate) const SKILL: &str = "tribbie.skill";
pub(crate) const ULT: &str = "tribbie.ultimate";
pub(crate) const FOLLOW: &str = "tribbie.follow";
const REVELATION: &str = "tribbie.revelation";
const E4: &str = "tribbie.e4";
const TEAM: &str = "tribbie.team";
const ZONE: &str = "tribbie.zone";
const VULNERABLE: &str = "tribbie.vulnerable";
const USED: &str = "tribbie.used";
const DAMAGE: &str = "tribbie.b1";
const QUANTUM: DamageElement = DamageElement::Fixed {
    element: Element::Quantum,
};

pub(crate) struct Rules {
    pub(crate) penetration: f64,
    pub(crate) skill_extra: Vec<PropertyChange>,
    pub(crate) follow_ratio: f64,
    pub(crate) follow_extra: Vec<Effect>,
    pub(crate) ultimate_extra: Vec<Effect>,
    pub(crate) ultimate_ratio: f64,
    pub(crate) vulnerability: f64,
    pub(crate) additional_ratio: f64,
    pub(crate) back: bool,
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    1. + 0.1 * f64::from(steps) + 0.025 * f64::from(steps.saturating_sub(5).min(4))
}

pub(crate) fn base_rules(input: &CharacterBuild) -> Rules {
    let e5 = 2 * u8::from(input.eidolons >= 5);
    let ult = growth(input.levels.ultimate + 2 * u8::from(input.eidolons >= 3));
    Rules {
        penetration: 0.12 * growth(input.levels.skill + e5),
        skill_extra: vec![],
        follow_ratio: 0.09 * growth(input.levels.talent + e5),
        follow_extra: vec![],
        ultimate_extra: vec![],
        ultimate_ratio: 0.15 * ult,
        vulnerability: 0.15 * ult,
        additional_ratio: 0.06 * ult,
        back: false,
    }
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(left: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(factor).into(),
    }
}
fn add(left: Expr, amount: f64) -> Expr {
    Expr::Add {
        left: left.into(),
        right: n(amount).into(),
    }
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn bonus(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}
fn listen(
    m: &mut Mechanics,
    input: &CharacterBuild,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: input.owner.clone(),
        subject: own.then(|| input.owner.clone()),
        action: None,
        event,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

fn status(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
    max_stacks: u32,
) -> Result<(), String> {
    if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
        return Err(format!("conflicting Tribbie modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            properties,
            stack_mode: if max_stacks > 1 {
                StackMode::AddBySource
            } else {
                StackMode::ReplaceBySource
            },
            max_stacks,
            burn_ratio: None,
            lifetime: ticks.map(|ticks| Lifetime {
                event: BattleEvent::TurnStart,
                unit: TickUnit::Source,
                ticks,
            }),
        },
    );
    Ok(())
}

pub(crate) fn hit(
    input: &CharacterBuild,
    target: Target,
    ratio: f64,
    toughness: f64,
    attack_type: AttackType,
) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(ratio),
        flat: n(0.),
        element: QUANTUM,
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage.filter(|_| toughness > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: toughness,
            element: Element::Quantum,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn basic(input: &CharacterBuild) -> Action {
    let ratio = 0.12 + 0.03 * f64::from(input.levels.basic + u8::from(input.eidolons >= 3));
    let mut effects = hit(input, AbilityTarget, ratio, 10., AttackType::Direct);
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Splash,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: hit(input, ContextTarget, ratio * 0.5, 5., AttackType::Direct),
    });
    effects.push(Effect::AttackFinish);
    Action {
        id: "tribbie.basic".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

fn count() -> Expr {
    Expr::Event {
        field: EventValue::TargetCount,
    }
}

fn zone_damage(input: &CharacterBuild, rules: &Rules) -> Effect {
    let e2 = input.eidolons >= 2;
    let hit = Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::MaxHp,
        ratio: n(rules.additional_ratio * if e2 { 1.2 } else { 1. }),
        flat: n(0.),
        element: QUANTUM,
        attack_type: AttackType::Pursued,
        can_crit: true,
        target: ContextTarget,
        counts_as_hit: false,
    };
    // 1141515 只为缇宝本人的追击多结算一次，复用结界锁定的目标。
    let mut effects = vec![
        Effect::Repeat {
            count: if e2 { add(count(), 1.) } else { count() },
            effects: vec![hit.clone()],
        },
        when(
            Condition::All {
                conditions: vec![
                    has("cyrene.tribbie", SelfUnit),
                    Condition::EventFlag {
                        flag: EventFlag::SourceIsSelf,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::FollowUp,
                    },
                ],
            },
            vec![hit],
        ),
    ];
    if input.eidolons >= 1 {
        effects.push(Effect::TrueDamage {
            amount: mul(
                Expr::Event {
                    field: EventValue::AttackDamage,
                },
                0.24,
            ),
            target: ContextTarget,
        });
    }
    // 先锁定一个目标，所有附伤和一魂共用；命中人数包括本次击倒的敌人。
    when(
        has(ZONE, SelfUnit),
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AttackTargets,
                order: TargetOrder::HighestHp,
                count: Some(1),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects,
        }],
    )
}

fn request() -> Effect {
    Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some(FOLLOW.into()),
        target: SelfUnit,
    }
}

fn talent(m: &mut Mechanics, input: &CharacterBuild) -> Result<(), String> {
    status(m, USED, vec![], None, 1)?;
    let other = Condition::All {
        conditions: vec![
            Condition::EventSourceIsTeammate,
            Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: true,
            },
            Condition::Not {
                condition: has(USED, EventSource).into(),
            },
        ],
    };
    listen(
        m,
        input,
        BattleEvent::ActionEnd,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                    Condition::CanFollowUp,
                    other,
                ],
            },
            vec![apply(USED, EventSource), request()],
        )],
    );
    if input.eidolons >= 6 {
        listen(
            m,
            input,
            BattleEvent::ActionEnd,
            true,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::ActionKind {
                            kind: ActionKind::Ultimate,
                        },
                        Condition::CanFollowUp,
                    ],
                },
                vec![request()],
            )],
        );
    }
    Ok(())
}

fn attack_listener(m: &mut Mechanics, input: &CharacterBuild, rules: &Rules) {
    let mut effects = vec![zone_damage(input, rules)];
    if rules.back || input.traces.b3 {
        let amount = if rules.back {
            add(count(), 2.)
        } else {
            mul(count(), 1.5)
        };
        let mut conditions = vec![Condition::AllyAttackHitEnemy];
        if input.id != 1403 {
            conditions.push(Condition::EventSourceOnRow {
                row: BattleRow::Front,
                roster_only: false,
            });
        }
        effects.push(when(
            Condition::All { conditions },
            vec![Effect::RegenerateEnergy {
                amount,
                target: SelfUnit,
            }],
        ));
    }
    listen(
        m,
        input,
        BattleEvent::AttackCompleted,
        false,
        vec![when(Condition::EventSourceInTeam, effects)],
    );
}

pub(crate) fn common(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    _team: &TeamBuild,
    mut rules: Rules,
) -> Result<(), String> {
    let m = &mut *scene.mechanics;
    let back = rules.back;
    let mut properties = std::mem::take(&mut rules.skill_extra);
    properties.push(bonus(
        Property::Bonus(Attribute::ResistancePenetration),
        rules.penetration,
    ));
    let mut opening = vec![];
    let mut cleanup = vec![
        remove(TEAM, AllAllies),
        remove(VULNERABLE, AllEnemies),
        remove(USED, AllAllies),
    ];
    let mut entering = vec![when(
        has(REVELATION, SelfUnit),
        vec![apply(TEAM, AllAllies)],
    )];
    if input.eidolons >= 4 {
        let ignore = bonus(Property::Bonus(Attribute::DefenseIgnore), 0.18);
        if back {
            // S2 Rank04_Aura 由被动直接安装，覆盖前后台，不依赖入场战技。
            status(m, E4, vec![ignore], None, 1)?;
            opening.push(apply(E4, AllAllies));
            entering.push(apply(E4, AllAllies));
            cleanup.push(remove(E4, AllAllies));
        } else if input.id == 1403 {
            // S2 前台替换的 DivineRevelation 没有常规 SKL02_Buff 的四魂子状态。
            properties.push(ignore);
        }
    }
    status(m, REVELATION, vec![], (!back).then_some(3), 1)?;
    status(m, TEAM, properties, None, 1)?;
    let mut zone = vec![];
    if !back && input.traces.b2 {
        zone.push(bonus(Property::TeamMaxHpConversion, 0.09));
    }
    if input.eidolons >= 6 {
        status(
            m,
            "tribbie.e6",
            vec![bonus(Property::InsertDamageBonus, 7.29)],
            None,
            1,
        )?;
    }
    status(m, ZONE, zone, (!back).then_some(2), 1)?;
    status(
        m,
        VULNERABLE,
        vec![bonus(Property::Vulnerability, rules.vulnerability)],
        None,
        1,
    )?;
    talent(m, input)?;
    attack_listener(m, input, &rules);
    // 光环新成员沿用施放者的剩余时长，统一由施放者回合开始移除。
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        listen(
            m,
            input,
            event,
            false,
            vec![when(
                has(ZONE, SelfUnit),
                vec![apply(VULNERABLE, AllEnemies)],
            )],
        );
    }
    listen(m, input, BattleEvent::Death, true, cleanup);
    listen(
        m,
        input,
        BattleEvent::MemospriteEnter,
        false,
        entering.clone(),
    );
    entering.push(when(
        has(ZONE, SelfUnit),
        vec![apply(VULNERABLE, AllEnemies)],
    ));
    listen(m, input, BattleEvent::Revive, false, entering);
    let skill = vec![apply(REVELATION, SelfUnit), apply(TEAM, AllAllies)];
    if back {
        m.inactive_turns.insert(input.owner.clone());
        opening.push(Effect::RequestAreaSkill {
            action: SKILL.into(),
        });
    } else {
        m.auto_skip_with_modifier
            .entry(input.owner.clone())
            .or_default()
            .insert(SKILL.into(), REVELATION.into());
        listen(
            m,
            input,
            BattleEvent::TurnStart,
            true,
            vec![
                when(
                    Condition::Not {
                        condition: has(REVELATION, SelfUnit).into(),
                    },
                    vec![remove(TEAM, AllAllies)],
                ),
                when(
                    Condition::Not {
                        condition: has(ZONE, SelfUnit).into(),
                    },
                    vec![remove(VULNERABLE, AllEnemies)],
                ),
            ],
        );
        if input.technique {
            opening.extend(skill.clone());
        }
        if input.traces.b3 {
            opening.push(Effect::RegenerateEnergy {
                amount: n(30.),
                target: SelfUnit,
            });
        }
    }
    if input.eidolons >= 6 {
        opening.push(apply("tribbie.e6", SelfUnit));
    }
    if !opening.is_empty() {
        listen(m, input, BattleEvent::BattleStart, false, opening);
    }
    let mut ultimate = vec![
        remove(USED, AllAllies),
        apply(ZONE, SelfUnit),
        apply(VULNERABLE, AllEnemies),
    ];
    ultimate.extend(rules.ultimate_extra);
    ultimate.extend(hit(
        input,
        AllEnemies,
        rules.ultimate_ratio,
        20.,
        AttackType::Ultimate,
    ));
    ultimate.push(Effect::AttackFinish);
    let mut follow = hit(
        input,
        AllEnemies,
        rules.follow_ratio,
        5.,
        AttackType::Insert,
    );
    follow.extend(rules.follow_extra);
    follow.push(Effect::AttackFinish);
    if !back && input.traces.b1 {
        status(
            m,
            DAMAGE,
            vec![bonus(Property::DamageBonus, 0.72)],
            Some(3),
            3,
        )?;
        follow.push(apply(DAMAGE, SelfUnit));
    }
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: skill,
    }];
    if !back {
        actions.push(basic(input));
    }
    actions.extend([
        Action {
            id: ULT.into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 120.,
            energy_gain: 5.,
            effects: ultimate,
        },
        Action {
            id: FOLLOW.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 5.,
            effects: follow,
        },
    ]);
    scene.allies[index].actions = actions;
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    common(scene, index, input, team, base_rules(input))
}
