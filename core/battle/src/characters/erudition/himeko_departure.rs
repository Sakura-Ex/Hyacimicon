//! 姬子·启行 1510。4.7 Avatar_HimekoNova_00_Ability、AvatarSkillConfig、
//! AvatarRankConfig、AvatarSkillTreeConfig 1510004（助战与协议随天赋升级）。
mod ultimate;

use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

const BASIC: &str = "himeko_departure.basic";
const SKILL: &str = "himeko_departure.skill";
const ASSIST: &str = "himeko_departure.assist";
const CHARGES: &str = "himeko_departure.charges";
const SELF_USE: &str = "himeko_departure.self_use";
const PARTNER: &str = "himeko_departure.partner_index";
const TURNS: &str = "himeko_departure.flag_turns";
const FIELD: &str = "himeko_departure.field";
const FLAG: &str = "himeko_departure.flag";
const JUDGMENT: &str = "himeko_departure.judgment";
const ANNIHILATION: &str = "himeko_departure.annihilation";
const PROGRESS: &str = "himeko_departure.progress";
const USED: &str = "himeko_departure.extra_used";
const BEAMS: &str = "himeko_departure.beams";
const SOURCE: &str = "himeko_departure.source";
const DRIVE: &str = "himeko_departure.co_drive";
const PEN: &str = "himeko_departure.penetration";
const E6: &str = "himeko_departure.e6";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn read(key: &str) -> Expr {
    Expr::TargetVariable {
        target: SelfUnit,
        key: key.into(),
        default: 0.,
    }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target: SelfUnit,
        key: key.into(),
        value,
    }
}

fn add(key: &str, amount: Expr) -> Expr {
    Expr::Add {
        left: read(key).into(),
        right: amount.into(),
    }
}

fn increment(key: &str, cap: f64) -> Effect {
    set(
        key,
        Expr::Minimum {
            left: add(key, n(1.)).into(),
            right: n(cap).into(),
        },
    )
}

fn check(key: &str, comparison: Comparison, threshold: f64) -> Condition {
    Condition::Compare {
        left: read(key),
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

fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    subject: Option<String>,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        subject,
        event,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    });
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

fn hit(b: &CharacterBuild, target: Target, ty: AttackType, ratio: f64, stance: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type: ty,
        can_crit: true,
        target,
    }];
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

fn assist_hits(b: &CharacterBuild, growth: f64, own: bool, s2: bool) -> Vec<Effect> {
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
    if s2 {
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Direct,
            regarded_as: AttackType::Ultimate,
            effects: hits,
        }]
    } else {
        hits
    }
}

fn assist(b: &CharacterBuild, growth: f64, s2: bool) -> Action {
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
        then_effects: assist_hits(b, growth, true, s2),
        else_effects: assist_hits(b, growth, false, s2),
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
    vec![set(USED, n(0.))]
}

fn switch(judgment: bool) -> Vec<Effect> {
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
            remove(old, AllAllies),
            set(PROGRESS, n(0.)),
            apply(active, target),
        ],
    )]
}

fn protocol(m: &mut Mechanics, b: &CharacterBuild, s2: bool) {
    let cap = if b.eidolons >= 1 { 3. } else { 2. };
    let advance = |state: &str, amount: Expr, threshold: f64| {
        when(
            Condition::All {
                conditions: vec![has(state), check(USED, Comparison::Less, cap)],
            },
            vec![
                set(PROGRESS, add(PROGRESS, amount)),
                when(
                    check(PROGRESS, Comparison::GreaterEqual, threshold),
                    vec![
                        set(PROGRESS, n(0.)),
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
        m,
        b,
        BattleEvent::BeforeSkillUse,
        None,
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
    if !s2 {
        let charge = advance(
            ANNIHILATION,
            Expr::Event {
                field: EventValue::TargetCount,
            },
            if b.eidolons >= 1 { 6. } else { 9. },
        );
        listen(
            m,
            b,
            BattleEvent::AttackCompleted,
            None,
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

fn registration(b: &CharacterBuild, team: &Team, s2: bool) -> AssistSkill {
    let mut skill = AssistSkill {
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
    };
    if s2 {
        skill.other_effects.push(increment(BEAMS, 6.));
        return skill;
    }
    for (unit, &id) in &team.base_ids {
        let Some(judgment) = partner_judgment(id) else {
            continue;
        };
        skill.partners.push(unit.clone());
        skill.partner_effects.push(when(
            check(PARTNER, Comparison::Equal, skill.partners.len() as f64),
            switch(judgment),
        ));
    }
    skill
}

fn define(m: &mut Mechanics, id: &str, entries: &[(Property, f64)]) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("conflicting Himeko Nova modifier {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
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
            burn_ratio: None,
            max_stacks: 1,
            stack_mode: StackMode::ReplaceBySource,
        },
    );
    Ok(())
}

fn passives(m: &mut Mechanics, b: &CharacterBuild, talent: f64, skill: f64) -> Result<(), String> {
    let penetration = Property::Bonus(Attribute::ResistancePenetration);
    let mut field = vec![];
    let mut drive = vec![(Property::CritDamage, 0.4 * talent)];
    if b.eidolons >= 4 {
        drive.push((penetration, 0.1));
    }
    define(m, DRIVE, &drive)?;
    if b.eidolons >= 6 {
        field.push((Property::ElementResistancePenetration(Element::Fire), 0.2));
        define(m, E6, &[(Property::DamageBonus, 0.75)])?;
    }
    define(m, FIELD, &field)?;
    define(m, PEN, &[(penetration, 0.1 * talent)])?;
    define(m, FLAG, &[(Property::DamageBonus, 0.1 * skill)])?;
    let bonus = 0.5 * talent;
    define(
        m,
        JUDGMENT,
        &[
            (Property::DamageBonus, bonus),
            (Property::UltimateDamageBonus, bonus),
        ],
    )?;
    define(
        m,
        ANNIHILATION,
        &[
            (Property::CritDamage, bonus),
            (Property::SkillCritDamage, bonus),
        ],
    )?;
    let enter = vec![
        apply(FIELD, SelfUnit),
        set(CHARGES, n(if b.eidolons >= 2 { 2. } else { 1. })),
        set(SOURCE, n(0.)),
        set(BEAMS, n(0.)),
        set(SELF_USE, n(0.)),
        set(PARTNER, n(0.)),
        set(TURNS, n(0.)),
        set(PROGRESS, n(0.)),
        set("himeko_departure.remaining", n(0.)),
        set("himeko_departure.spent", n(0.)),
    ];
    let mut opening = enter.clone();
    opening.push(set(USED, n(0.)));
    listen(m, b, BattleEvent::BattleStart, None, opening);
    listen(m, b, BattleEvent::Revive, Some(b.owner.clone()), enter);
    listen(
        m,
        b,
        BattleEvent::Death,
        Some(b.owner.clone()),
        vec![set(TURNS, n(0.)), set(PROGRESS, n(0.)), set(CHARGES, n(0.))],
    );
    let mut refresh = vec![
        when(has(FLAG), vec![apply(FLAG, AllAllies)]),
        when(has(ANNIHILATION), vec![apply(ANNIHILATION, AllAllies)]),
    ];
    if b.eidolons >= 4 {
        refresh.push(when(has(DRIVE), vec![apply(PEN, AllAllies)]));
    }
    for event in [BattleEvent::Revive, BattleEvent::MemospriteEnter] {
        listen(m, b, event, None, refresh.clone());
    }
    Ok(())
}

fn turns(m: &mut Mechanics, b: &CharacterBuild, cap: f64) {
    listen(
        m,
        b,
        BattleEvent::TurnStart,
        Some(b.owner.clone()),
        vec![when(
            check(TURNS, Comparison::Greater, 0.),
            vec![
                set(TURNS, add(TURNS, n(-1.))),
                when(
                    check(TURNS, Comparison::Equal, 0.),
                    vec![remove(FLAG, AllAllies)],
                ),
            ],
        )],
    );
    listen(
        m,
        b,
        BattleEvent::TurnStart,
        None,
        vec![when(has(FLAG), vec![set(CHARGES, n(cap))])],
    );
    if b.traces.b1 {
        listen(
            m,
            b,
            BattleEvent::TurnStart,
            Some(b.owner.clone()),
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
        listen(
            m,
            b,
            BattleEvent::WaveStart,
            None,
            vec![Effect::RequestAreaSkill {
                action: SKILL.into(),
            }],
        );
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &mut Team,
) -> Result<(), String> {
    let s2 = reg.form == CharacterForm::FrontTalent;
    let cap = if b.eidolons >= 2 { 2. } else { 1. };
    let bonus = 2 * u8::from(b.eidolons >= 5);
    let talent = growth(b.levels.talent + bonus);
    let skill = growth(b.levels.skill + bonus);
    let basic = b.levels.basic + u8::from(b.eidolons >= 3);
    let m = &mut scene.mechanics;
    passives(m, b, 1. + 0.1 * talent, 1. + 0.1 * skill)?;
    turns(m, b, cap);
    if s2 {
        // S2 AssistBonus.OnPhase1 每次清除上回合累计的附加次数。
        listen(
            m,
            b,
            BattleEvent::TurnStart,
            Some(b.owner.clone()),
            vec![set(BEAMS, n(0.))],
        );
    }
    protocol(m, b, s2);
    if m.assist_skills
        .insert(b.owner.clone(), registration(b, team, s2))
        .is_some()
    {
        return Err(format!("conflicting assist skill for {}", b.owner));
    }
    scene.allies[index].actions = vec![
        Action {
            id: SKILL.into(),
            kind: ActionKind::Skill,
            sp_cost: 1,
            sp_gain: 0,
            energy_gain: 30.,
            energy_cost: 0.,
            effects: vec![
                set(CHARGES, n(cap)),
                set(TURNS, n(3.)),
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
        assist(b, talent, s2),
    ];
    if s2 {
        crate::currency_wars::characters::himeko_departure::install(scene, b, team, switch(true))?;
    }
    ultimate::install(scene, index, b)
}
