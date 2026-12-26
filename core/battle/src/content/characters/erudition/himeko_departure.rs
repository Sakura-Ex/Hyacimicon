//! 姬子·启行 1510。4.7 Avatar_HimekoNova_00_Ability、AvatarSkillConfig、
//! AvatarRankConfig、AvatarSkillTreeConfig 1510004（助战与协议随天赋升级）。
pub(crate) mod ultimate;

use crate::{
    content::characters::{attack_damage, skill_growth_steps as growth},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const BASIC: &str = "himeko_departure.basic";
const SKILL: &str = "himeko_departure.skill";
const ASSIST: &str = "himeko_departure.assist";
const CHARGES: VariableKey = VariableKey::new(0, "himeko_departure.charges");
const SELF_USE: VariableKey = VariableKey::new(1, "himeko_departure.self_use");
const PARTNER: VariableKey = VariableKey::new(2, "himeko_departure.partner_index");
const TURNS: VariableKey = VariableKey::new(3, "himeko_departure.flag_turns");
const FIELD: &str = "himeko_departure.field";
const FLAG: &str = "himeko_departure.flag";
const JUDGMENT: &str = "himeko_departure.judgment";
const ANNIHILATION: &str = "himeko_departure.annihilation";
const PROGRESS: VariableKey = VariableKey::new(4, "himeko_departure.progress");
const USED: VariableKey = VariableKey::new(5, "himeko_departure.extra_used");
const BEAMS: VariableKey = VariableKey::new(6, "himeko_departure.beams");
const SOURCE: VariableKey = VariableKey::new(7, "himeko_departure.source");
const DRIVE: &str = "himeko_departure.co_drive";
const PEN: &str = "himeko_departure.penetration";
const E6: &str = "himeko_departure.e6";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn add(key: VariableKey, amount: Expr) -> Expr {
    Expr::Add {
        left: key.read_or(0.).into(),
        right: amount.into(),
    }
}

fn increment(key: VariableKey, cap: f64) -> Effect {
    key.set(Expr::Minimum {
        left: add(key, n(1.)).into(),
        right: n(cap).into(),
    })
}

pub(crate) fn extra_beam(cap: f64) -> Effect {
    increment(BEAMS, cap)
}

pub(crate) fn reset_beams() -> Effect {
    BEAMS.set(n(0.))
}

fn check(key: VariableKey, comparison: Comparison, threshold: f64) -> Condition {
    Condition::Compare {
        left: key.read_or(0.),
        comparison,
        right: n(threshold),
    }
}

fn has(id: &str) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target: SelfUnit,
    }
}

fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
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

fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        subject: own.then(|| scene.owner().into()),
        event,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

fn hit(b: &CharacterBuild, target: Target, ty: AttackType, ratio: f64, stance: f64) -> Vec<Effect> {
    let mut effects = vec![attack_damage(Element::Fire, target, ty, n(ratio))];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        let toughness = |ignore_weakness| Effect::ElementalToughness {
            amount: stance / 3.,
            element: Element::Fire,
            ignore_weakness,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        };
        effects.push(Effect::Conditional {
            condition: has(DRIVE),
            then_effects: vec![toughness(1.)],
            else_effects: vec![toughness(0.)],
        });
    }
    effects
}

fn assist_hits(
    b: &CharacterBuild,
    growth: f64,
    own: bool,
    alias: Option<AttackType>,
) -> Vec<Effect> {
    let (area, count, bounce) = if own {
        (
            1. + 0.1 * growth,
            if b.eidolons >= 1 { 5. } else { 4. },
            0.18 + 0.014 * growth,
        )
    } else {
        (0.8 + 0.08 * growth, 3., 0.12 + 0.012 * growth)
    };
    let factor = if b.eidolons >= 2 { 1.3 } else { 1. };
    let mut hits = hit(b, AllEnemies, AttackType::Direct, area * factor, 30.);
    hits.push(Effect::Repeat {
        count: n(count),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: hit(b, ContextTarget, AttackType::Direct, bounce * factor, 15.),
        }],
    });
    if let Some(regarded_as) = alias {
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Direct,
            regarded_as,
            effects: hits,
        }]
    } else {
        hits
    }
}

fn assist(b: &CharacterBuild, growth: f64, alias: Option<AttackType>) -> Action {
    // 6195–6282，Skill51/52/53 在命中前重挂 CoDrive_Base，持续到施加者死亡。
    let mut effects = vec![
        apply(DRIVE, SelfUnit),
        apply(PEN, if b.eidolons >= 4 { AllAllies } else { SelfUnit }),
    ];
    if b.eidolons >= 6 {
        effects.extend([increment(SOURCE, 6.), apply(E6, SelfUnit)]);
    }
    effects.push(Effect::Conditional {
        condition: check(SELF_USE, Comparison::Equal, 1.),
        then_effects: assist_hits(b, growth, true, alias),
        else_effects: assist_hits(b, growth, false, alias),
    });
    effects.push(Effect::AttackFinish);
    if b.eidolons >= 6 {
        effects.push(remove(E6, SelfUnit));
    }
    Action {
        id: ASSIST.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_gain: 18.,
        energy_cost: 0.,
        effects,
    }
}

fn finish(_build: &CharacterBuild) -> Vec<Effect> {
    vec![USED.set(n(0.))]
}

pub(crate) fn switch(judgment: bool) -> Vec<Effect> {
    let (active, old, target) = if judgment {
        (JUDGMENT, ANNIHILATION, SelfUnit)
    } else {
        (ANNIHILATION, JUDGMENT, AllAllies)
    };
    vec![when(
        Condition::Not {
            condition: has(active).into(),
        },
        vec![
            Effect::RevokeModifier { id: old.into() },
            PROGRESS.set(n(0.)),
            apply(active, target),
        ],
    )]
}

fn protocol(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, annihilation: bool) {
    let cap = if b.eidolons >= 1 { 3. } else { 2. };
    let advance = |state: &str, amount: Expr, threshold: f64| {
        when(
            Condition::All {
                conditions: vec![has(state), check(USED, Comparison::Less, cap)],
            },
            vec![
                PROGRESS.set(add(PROGRESS, amount)),
                when(
                    check(PROGRESS, Comparison::GreaterEqual, threshold),
                    vec![
                        PROGRESS.set(n(0.)),
                        increment(USED, cap),
                        Effect::Request {
                            kind: RequestKind::ExtraSkill,
                            action: Some(ASSIST.into()),
                            target: SelfUnit,
                        },
                    ],
                ),
            ],
        )
    };
    // Model01.OnListenBeforeSkillUse 按施放者计数，包含固定队友。
    listen(
        scene,
        BattleEvent::BeforeSkillUse,
        false,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::EventSourceIsTeammate,
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                    Condition::HasSelectableEnemy,
                ],
            },
            vec![advance(
                JUDGMENT,
                n(1.),
                if b.eidolons >= 1 { 1. } else { 2. },
            )],
        )],
    );
    if annihilation {
        let charge = advance(
            ANNIHILATION,
            Expr::Event {
                field: EventValue::TargetCount,
            },
            if b.eidolons >= 1 { 6. } else { 9. },
        );
        listen(
            scene,
            BattleEvent::AttackCompleted,
            false,
            vec![when(
                Condition::All {
                    conditions: vec![
                        Condition::EventSourceInTeam,
                        Condition::Not {
                            condition: Condition::All {
                                conditions: vec![
                                    Condition::ExtraSkill,
                                    Condition::HasModifier {
                                        id: FIELD.into(),
                                        target: Target::EventSource,
                                    },
                                ],
                            }
                            .into(),
                        },
                    ],
                },
                vec![charge],
            )],
        );
    }
}

// GameCoreConstValue AstralExpress_Model_01 / 02。
pub(crate) fn partner_judgment(id: u32) -> Option<bool> {
    match id {
        8001..=8010 | 1313 | 1002 | 1213 | 1414 => Some(true),
        1001 | 1224 | 1413 | 1004 | 1003 => Some(false),
        _ => None,
    }
}

pub(crate) struct AssistRules {
    pub skill: AssistSkill,
    pub attack_alias: Option<AttackType>,
    pub annihilation: bool,
    pub turn_start: Vec<Effect>,
}

pub(crate) fn registration(b: &CharacterBuild) -> AssistSkill {
    AssistSkill {
        action: ASSIST.into(),
        refresh_action: SKILL.into(),
        charges: CHARGES.into(),
        flag_turns: TURNS.into(),
        self_use: SELF_USE.into(),
        partner_index: PARTNER.into(),
        partners: vec![],
        self_free: b.traces.b1,
        extra_turn: b.traces.b2,
        all_extra: b.eidolons >= 2,
        user_energy: 4.,
        self_effects: vec![],
        other_effects: vec![],
        partner_effects: vec![],
    }
}

fn partner_skill(b: &CharacterBuild, team: &Team) -> AssistSkill {
    let mut skill = registration(b);
    for (&unit, &id) in team.base_ids() {
        let Some(judgment) = partner_judgment(id) else {
            continue;
        };
        skill.partners.push(unit);
        skill.partner_effects.push(when(
            check(PARTNER, Comparison::Equal, skill.partners.len() as f64),
            switch(judgment),
        ));
    }
    skill
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    entries: &[(Property, f64)],
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                properties: entries
                    .iter()
                    .map(|&(property, value)| PropertyChange {
                        property,
                        value: n(value),
                    })
                    .collect(),
                lifetime: Some(Lifetime {
                    event: BattleEvent::Death,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
            },
            None,
        )
        .map_err(|id| format!("conflicting Himeko Nova modifier {id}"))
}

fn passives(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    talent: f64,
    skill: f64,
) -> Result<(), String> {
    let penetration = Property::Bonus(Attribute::ResistancePenetration);
    let mut field = vec![];
    let mut drive = vec![(Property::CritDamage, 0.4 * talent)];
    if b.eidolons >= 4 {
        drive.push((penetration, 0.1));
    }
    define(scene, DRIVE, &drive)?;
    if b.eidolons >= 6 {
        field.push((Property::ElementResistancePenetration(Element::Fire), 0.2));
        define(scene, E6, &[(Property::DamageBonus, 0.75)])?;
    }
    define(scene, FIELD, &field)?;
    define(scene, PEN, &[(penetration, 0.1 * talent)])?;
    define(scene, FLAG, &[(Property::DamageBonus, 0.1 * skill)])?;
    let bonus = 0.5 * talent;
    define(
        scene,
        JUDGMENT,
        &[
            (Property::DamageBonus, bonus),
            (Property::UltimateDamageBonus, bonus),
        ],
    )?;
    define(
        scene,
        ANNIHILATION,
        &[
            (Property::CritDamage, bonus),
            (Property::SkillCritDamage, bonus),
        ],
    )?;
    let enter = vec![
        apply(FIELD, SelfUnit),
        CHARGES.set(n(if b.eidolons >= 2 { 2. } else { 1. })),
        SOURCE.set(n(0.)),
        reset_beams(),
        SELF_USE.set(n(0.)),
        PARTNER.set(n(0.)),
        TURNS.set(n(0.)),
        PROGRESS.set(n(0.)),
        ultimate::REMAINING.set(n(0.)),
        ultimate::SPENT.set(n(0.)),
    ];
    let mut opening = enter.clone();
    opening.push(USED.set(n(0.)));
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    listen(scene, BattleEvent::Revive, true, enter);
    listen(
        scene,
        BattleEvent::Death,
        true,
        vec![TURNS.set(n(0.)), PROGRESS.set(n(0.)), CHARGES.set(n(0.))],
    );
    let mut refresh = vec![
        when(has(FLAG), vec![apply(FLAG, AllAllies)]),
        when(has(ANNIHILATION), vec![apply(ANNIHILATION, AllAllies)]),
    ];
    if b.eidolons >= 4 {
        refresh.push(when(has(DRIVE), vec![apply(PEN, AllAllies)]));
    }
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        listen(scene, event, false, refresh.clone());
    }
    Ok(())
}

fn turns(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, cap: f64) {
    listen(
        scene,
        BattleEvent::TurnStart,
        true,
        vec![when(
            check(TURNS, Comparison::Greater, 0.),
            vec![
                TURNS.set(add(TURNS, n(-1.))),
                when(
                    check(TURNS, Comparison::Equal, 0.),
                    vec![Effect::RevokeModifier { id: FLAG.into() }],
                ),
            ],
        )],
    );
    listen(
        scene,
        BattleEvent::TurnStart,
        false,
        vec![when(has(FLAG), vec![CHARGES.set(n(cap))])],
    );
    if b.traces.b1 {
        listen(
            scene,
            BattleEvent::TurnStart,
            true,
            vec![when(
                check(CHARGES, Comparison::GreaterEqual, cap),
                vec![Effect::RegenerateEnergy {
                    amount: n(5.),
                    target: SelfUnit,
                }],
            )],
        );
    }
    if b.technique {
        scene.add_wave_opening(
            priority::EnterBattle::CharacterInsert,
            vec![Effect::RequestAreaSkill {
                action: SKILL.into(),
            }],
        );
    }
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let rules = AssistRules {
        skill: partner_skill(b, team),
        attack_alias: None,
        annihilation: true,
        turn_start: vec![],
    };
    install_actions(scene, b, rules)?;
    ultimate::install(scene, b)
}

pub(crate) fn install_actions(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    rules: AssistRules,
) -> Result<(), String> {
    let cap = if b.eidolons >= 2 { 2. } else { 1. };
    let bonus = 2 * u8::from(b.eidolons >= 5);
    let talent = growth(b.levels.talent + bonus);
    let skill = growth(b.levels.skill + bonus);
    let basic = b.levels.basic + u8::from(b.eidolons >= 3);
    // 助战效果由姬子执行。助战和分段操作通过共享键访问姬子本人的槽位。
    for key in [
        CHARGES,
        SELF_USE,
        PARTNER,
        TURNS,
        PROGRESS,
        USED,
        BEAMS,
        SOURCE,
        ultimate::REMAINING,
        ultimate::SPENT,
    ] {
        scene.declare_variable(key)?;
    }
    passives(scene, b, 1. + 0.1 * talent, 1. + 0.1 * skill)?;
    turns(scene, b, cap);
    if !rules.turn_start.is_empty() {
        listen(scene, BattleEvent::TurnStart, true, rules.turn_start);
    }
    protocol(scene, b, rules.annihilation);
    scene.set_insert_action_priority(
        RequestKind::ExtraSkill,
        ASSIST,
        InsertActionPriority::Assist,
    );
    scene.register_assist_skill(rules.skill)?;
    scene.set_actions(vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_gain: 30.,
            energy_cost: 0.,
            effects: vec![
                CHARGES.set(n(cap)),
                TURNS.set(n(3.)),
                apply(FLAG, AllAllies),
            ],
        },
        Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_gain: 20.,
            energy_cost: 0.,
            effects: hit(
                b,
                AbilityTarget,
                AttackType::Direct,
                0.5 + 0.1 * f64::from(basic - 1),
                30.,
            ),
        },
        assist(b, talent, rules.attack_alias),
    ]);
    Ok(())
}
