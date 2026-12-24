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

pub(crate) enum RankFour {
    Revelation,
    Aura,
    None,
}

/// 有自然回合的施放者按自己的回合扣除结界寿命，常驻结界在开场施放。
#[derive(Clone, Copy)]
pub(crate) struct Durations {
    pub revelation: u32,
    pub zone: u32,
}

pub(crate) struct Rules {
    pub(crate) penetration: f64,
    pub(crate) skill_extra: Vec<PropertyChange>,
    pub(crate) follow_ratio: f64,
    pub(crate) follow_extra: Vec<Effect>,
    pub(crate) ultimate_extra: Vec<Effect>,
    pub(crate) ultimate_ratio: f64,
    pub(crate) vulnerability: f64,
    pub(crate) additional_ratio: f64,
    pub(crate) durations: Option<Durations>,
    pub(crate) rank_four: RankFour,
    pub(crate) attack_energy: Option<Expr>,
    pub(crate) attack_row: Option<BattleRow>,
    pub(crate) hp_conversion: Option<f64>,
    pub(crate) follow_bonus: bool,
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
        durations: Some(Durations {
            revelation: 3,
            zone: 2,
        }),
        rank_four: RankFour::Revelation,
        attack_energy: input.traces.b3.then(|| mul(count(), 1.5)),
        attack_row: None,
        hp_conversion: input.traces.b2.then_some(0.09),
        follow_bonus: input.traces.b1,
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
pub(crate) fn add(left: Expr, amount: f64) -> Expr {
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
fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        subject: own.then(|| scene.owner().into()),
        action: None,
        event,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<PropertyChange>,
    ticks: Option<u32>,
    max_stacks: u32,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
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
            None,
        )
        .map_err(|id| format!("conflicting Tribbie modifier {id}"))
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

pub(crate) fn count() -> Expr {
    Expr::Event {
        field: EventValue::TargetCount,
    }
}

fn zone_damage(input: &CharacterBuild, additional_ratio: f64) -> Effect {
    let e2 = input.eidolons >= 2;
    let hit = Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::MaxHp,
        ratio: n(additional_ratio * if e2 { 1.2 } else { 1. }),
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

fn talent(scene: &mut CharacterSetup<'_>, input: &CharacterBuild) -> Result<(), String> {
    status(scene, USED, vec![], None, 1)?;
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
        scene,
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
            scene,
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

fn attack_listener(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    energy: Option<Expr>,
    source_row: Option<BattleRow>,
    additional_ratio: f64,
) {
    let mut effects = vec![zone_damage(input, additional_ratio)];
    if let Some(amount) = energy {
        let mut conditions = vec![Condition::AllyAttackHitEnemy];
        if let Some(row) = source_row {
            conditions.push(Condition::EventSourceOnRow {
                row,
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
        scene,
        BattleEvent::AttackCompleted,
        false,
        vec![when(Condition::EventSourceInTeam, effects)],
    );
}

pub(crate) fn common(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _team: &TeamBuild,
    rules: Rules,
) -> Result<(), String> {
    let mut properties = rules.skill_extra;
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
        match rules.rank_four {
            RankFour::Aura => {
                status(scene, E4, vec![ignore], None, 1)?;
                opening.push(apply(E4, AllAllies));
                entering.push(apply(E4, AllAllies));
                cleanup.push(remove(E4, AllAllies));
            }
            RankFour::Revelation => properties.push(ignore),
            RankFour::None => {}
        }
    }
    status(
        scene,
        REVELATION,
        vec![],
        rules.durations.map(|d| d.revelation),
        1,
    )?;
    status(scene, TEAM, properties, None, 1)?;
    let mut zone = vec![];
    if let Some(ratio) = rules.hp_conversion {
        zone.push(bonus(Property::TeamMaxHpConversion, ratio));
    }
    if input.eidolons >= 6 {
        status(
            scene,
            "tribbie.e6",
            vec![bonus(Property::InsertDamageBonus, 7.29)],
            None,
            1,
        )?;
    }
    status(scene, ZONE, zone, rules.durations.map(|d| d.zone), 1)?;
    status(
        scene,
        VULNERABLE,
        vec![bonus(Property::Vulnerability, rules.vulnerability)],
        None,
        1,
    )?;
    talent(scene, input)?;
    attack_listener(
        scene,
        input,
        rules.attack_energy,
        rules.attack_row,
        rules.additional_ratio,
    );
    // 光环新成员沿用施放者的剩余时长，统一由施放者回合开始移除。
    for event in [
        BattleEvent::WaveStart,
        BattleEvent::EnemyReinforced,
        BattleEvent::EnemyPhaseChanged,
    ] {
        listen(
            scene,
            event,
            false,
            vec![when(
                has(ZONE, SelfUnit),
                vec![apply(VULNERABLE, AllEnemies)],
            )],
        );
    }
    listen(scene, BattleEvent::Death, true, cleanup);
    listen(scene, BattleEvent::MemospriteEnter, false, entering.clone());
    entering.push(when(
        has(ZONE, SelfUnit),
        vec![apply(VULNERABLE, AllEnemies)],
    ));
    listen(scene, BattleEvent::Revive, false, entering);
    let skill = vec![apply(REVELATION, SelfUnit), apply(TEAM, AllAllies)];
    let (skill_cost, normal) = if rules.durations.is_none() {
        scene.set_inactive_turns();
        opening.push(Effect::RequestAreaSkill {
            action: SKILL.into(),
        });
        (0, None)
    } else {
        scene.auto_skip_with_modifier(SKILL, REVELATION);
        listen(
            scene,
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
        (1, Some(basic(input)))
    };
    if input.eidolons >= 6 {
        opening.push(apply("tribbie.e6", SelfUnit));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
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
    if rules.follow_bonus {
        status(
            scene,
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
        sp_cost: skill_cost,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects: skill,
    }];
    actions.extend(normal);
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
    scene.set_actions(actions);
    scene.set_insert_ability_priority(FOLLOW, InsertAbilityPriority::Attack);
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    common(scene, input, team, base_rules(input))
}
