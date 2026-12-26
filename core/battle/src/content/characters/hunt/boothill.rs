//! 波提欧的绝命对峙与优势口袋。战技保留当前回合，强化普攻由对峙标记限定主目标。

use crate::{
    content::characters::{
        attack_damage, attack_hit, n, skill_growth_steps as growth,
        support::{change, grant, has, revoke, when},
    },
    content::prelude::*,
    elements::Element::Physical,
    expression::Expression as E,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, EventTarget, SelfUnit, TeamAuraRecipients};

const BASIC: ActionKey = ActionKey::new("boothill/basic");
const ENHANCED: ActionKey = ActionKey::new("boothill/enhanced_basic");
const SKILL: ActionKey = ActionKey::new("boothill/skill");
const ULT: ActionKey = ActionKey::new("boothill/ultimate");
const POCKET: VariableKey = VariableKey::new(0, "boothill/pocket");
const START: VariableKey = VariableKey::new(1, "boothill/attack_pocket");
const DUEL: ModifierKey = ModifierKey::new("boothill/duel");
const MARK: ModifierKey = ModifierKey::new("boothill/mark");
const BROKEN: ModifierKey = ModifierKey::new("boothill/broken");
const WEAK: ModifierKey = ModifierKey::new("boothill/weakness");
const DELAY: ModifierKey = ModifierKey::new("boothill/delay");
const TEAM: ModifierKey = ModifierKey::new("boothill/team_break");
const PASSIVE: ModifierKey = ModifierKey::new("boothill/passive");
const E2: ModifierKey = ModifierKey::new("boothill/break_effect");
const CD: ModifierKey = ModifierKey::new("boothill/cooldown");
const TECH: ModifierKey = ModifierKey::new("boothill/technique");

#[derive(Clone, Copy)]
/// 角色形态决定额外击破倍率、韧性上限、层数上限和队伍加成。
pub(crate) struct Talent {
    pub ratios: [f64; 3],
    pub cap: f64,
    pub team: f64,
    pub max: u8,
    pub fixed_tier: Option<u8>,
}

fn add(left: E, right: E) -> E {
    E::Add {
        left: left.into(),
        right: right.into(),
    }
}
fn mul(left: E, right: E) -> E {
    E::Multiply {
        left: left.into(),
        right: right.into(),
    }
}
fn min(left: E, right: f64) -> E {
    E::Minimum {
        left: left.into(),
        right: n(right).into(),
    }
}
fn at_least(left: E, right: f64) -> Condition {
    Condition::Compare {
        left,
        comparison: Comparison::GreaterEqual,
        right: n(right),
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: StackMode::ReplaceBySource,
                max_stacks: if key == TEAM { 99 } else { 1 },
                lifetime,
                properties,
            },
            matches!(key, WEAK | MARK).then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: key == WEAK,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Boothill modifier {id}"))
}

/// 按当前优势口袋总层数覆盖队伍的击破特攻增益。
fn refresh_team() -> Effect {
    when(
        at_least(POCKET.read(), 1.),
        vec![Effect::AddModifier {
            id: TEAM.into(),
            target: TeamAuraRecipients,
            stacks: POCKET.read(),
        }],
    )
}

/// 每次击破或击杀单独发放收益，满层时仍可触发二魂。
fn award(b: &CharacterBuild, t: Talent) -> Vec<Effect> {
    let mut effects = vec![POCKET.set(min(add(POCKET.read(), n(1.)), f64::from(t.max)))];
    if t.team > 0. {
        effects.push(refresh_team());
    }
    if b.traces.b3 {
        effects.push(Effect::RegenerateEnergy {
            amount: n(10.),
            target: SelfUnit,
        });
    }
    if b.eidolons >= 2 {
        effects.push(when(
            Condition::Not {
                condition: Box::new(has(CD, SelfUnit)),
            },
            vec![
                grant(CD, SelfUnit),
                grant(E2, SelfUnit),
                Effect::SkillPoints { amount: n(1.) },
            ],
        ));
    }
    effects
}

/// 把对峙绑定到施放者与敌人。同一动作内击破后再击杀可分别获得一层。
fn duel(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, t: Talent) -> Result<(), String> {
    let owner = scene.owner();
    let steps = growth(b.levels.skill + 2 * u8::from(b.eidolons >= 5));
    let rank = if b.eidolons >= 4 { 0.12 } else { 0. };
    let duration = Some(Lifetime {
        event: BattleEvent::TurnStart,
        unit: TickUnit::Source,
        ticks: 2,
    });
    let vulnerability = change(
        Property::VulnerabilityFromSource,
        0.15 + 0.015 * steps + rank,
    );
    define(
        scene,
        DUEL,
        if b.traces.b2 {
            vec![change(Property::ReductionOutsideTaunt, 0.3)]
        } else {
            vec![]
        },
        duration.clone(),
    )?;
    define(
        scene,
        MARK,
        vec![
            change(Property::ForcedTaunt, 1.),
            vulnerability.clone(),
            change(Property::VulnerabilityToSource, 0.15 - rank),
        ],
        duration,
    )?;
    define(scene, BROKEN, vec![vulnerability], None)?;
    let marked = |key: ModifierKey| Condition::OwnerHasModifier {
        id: key.into(),
        target: EventTarget,
    };
    let end = vec![revoke(DUEL), revoke(MARK)];
    let mut on_break = end.clone();
    on_break.push(grant(BROKEN, EventTarget));
    on_break.extend(award(b, t));
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::Break,
        vec![when(marked(MARK), on_break)],
    ));
    let mut defeated = end;
    defeated.push(revoke(BROKEN));
    defeated.extend(award(b, t));
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::EnemyDefeated,
        vec![when(
            Condition::Any {
                conditions: vec![marked(MARK), marked(BROKEN)],
            },
            defeated,
        )],
    ));
    for event in [BattleEvent::ActionEnd, BattleEvent::ActionStart] {
        scene.add_trigger(Trigger::new(owner, event, vec![revoke(BROKEN)]));
    }
    scene.add_trigger(Trigger::new(
        owner,
        BattleEvent::EnemyPhaseChanged,
        vec![when(
            Condition::All {
                conditions: vec![
                    has(DUEL, SelfUnit),
                    Condition::Not {
                        condition: Box::new(Condition::OwnerHasModifier {
                            id: MARK.into(),
                            target: Target::EnemyAuraRecipients,
                        }),
                    },
                ],
            },
            vec![revoke(DUEL)],
        )],
    ));
    for event in [BattleEvent::Death, BattleEvent::Revive] {
        scene.add_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(
                owner,
                event,
                vec![revoke(DUEL), revoke(MARK), revoke(BROKEN)],
            )
        });
    }
    for key in [BASIC, SKILL, ENHANCED] {
        if !scene.require_action_modifier(key.name(), DUEL.name(), key == ENHANCED) {
            return Err(format!("conflicting Boothill action {}", key.name()));
        }
    }
    scene.require_enemy_mark(ENHANCED, MARK);
    Ok(())
}

/// 以主目标的韧性上限计算物理击破伤害，六魂相邻伤害沿用主目标的基数。
fn extra(profile: BreakDamage, t: Talent, e6: bool) -> Effect {
    let gauge = |target| E::TargetMaxToughness { target };
    let base = 2. * profile.stance_unit;
    let scale = E::Divide {
        left: add(n(base), min(gauge(AbilityTarget), t.cap)).into(),
        right: add(n(base), gauge(ContextTarget)).into(),
    };
    let [first, second, third] = t.ratios;
    let step = |threshold: f64| {
        min(
            E::Maximum {
                left: n(0.).into(),
                right: add(START.read(), n(-threshold)).into(),
            },
            1.,
        )
    };
    let ratio = add(
        n(first),
        add(
            mul(n(second - first), step(1.)),
            mul(n(third - second), step(2.)),
        ),
    );
    let damage = |target, factor| Effect::AdditionalBreakDamage {
        element: Physical,
        ratio: mul(mul(scale.clone(), ratio.clone()), n(factor)),
        break_damage: profile,
        target,
    };
    let mut effects = vec![];
    for share in [0.2, 0.2, 0.6] {
        effects.push(damage(AbilityTarget, share));
        if e6 {
            effects.push(damage(AbilityTarget, share * 0.4));
            effects.push(Effect::WithTargets {
                selection: TargetSelection {
                    area: TargetArea::Splash,
                    ..TargetSelection::new(TargetSide::Opposing)
                },
                effects: vec![damage(ContextTarget, share * 0.7)],
            });
        }
    }
    when(
        Condition::All {
            conditions: vec![
                Condition::ToughnessBroken {
                    target: AbilityTarget,
                },
                at_least(START.read(), 1.),
            ],
        },
        effects,
    )
}

/// 开枪时记录优势口袋，六段射击共用这一层数。
fn enhanced(b: &CharacterBuild, t: Talent, ratio: f64) -> Vec<Effect> {
    let tier = t
        .fixed_tier
        .map_or_else(|| POCKET.read(), |v| n(f64::from(v)));
    let mut effects = vec![START.set(tier)];
    let stance = add(n(20.), mul(n(10.), START.read()));
    for _ in 0..6 {
        effects.push(attack_damage(
            Physical,
            AbilityTarget,
            AttackType::Direct,
            n(ratio / 6.),
        ));
        if let Some(break_damage) = b.break_damage {
            effects.push(Effect::DynamicElementalToughness {
                amount: mul(stance.clone(), n(1. / 6.)),
                hits: 1,
                element: Physical,
                ignore_weakness: 0.,
                efficiency: 0.,
                super_break: None,
                break_damage,
                target: AbilityTarget,
            });
        }
    }
    if let Some(profile) = b.break_damage {
        effects.push(extra(profile, t, b.eidolons >= 6));
    }
    effects
}

/// 构造战技、强化普攻、普通攻击和终结技。秘技只作用于本场首次对峙。
fn actions(b: &CharacterBuild, t: Talent, ult_steps: f64) -> Vec<Action> {
    let basic = 0.5 + 0.1 * f64::from(b.levels.basic + u8::from(b.eidolons >= 3) - 1);
    let direct = |ratio: f64, stance: f64, parts: [f64; 2]| {
        parts
            .into_iter()
            .flat_map(move |share| {
                attack_hit(
                    Physical,
                    AbilityTarget,
                    AttackType::Direct,
                    n(ratio * share),
                    stance * share,
                    b.break_damage,
                )
            })
            .collect::<Vec<_>>()
    };
    let mut skill = vec![
        grant(MARK, AbilityTarget),
        when(
            Condition::OwnerHasModifier {
                id: MARK.into(),
                target: AbilityTarget,
            },
            vec![grant(DUEL, SelfUnit)],
        ),
    ];
    if b.technique {
        skill.push(when(
            has(TECH, SelfUnit),
            vec![revoke(TECH), grant(WEAK, AbilityTarget)],
        ));
    }
    skill.push(Effect::ContinueTurn);
    let mut ult = vec![grant(WEAK, AbilityTarget)];
    ult.extend(direct(2.4 + 0.16 * ult_steps, 30., [0.2, 0.8]));
    ult.push(grant(DELAY, AbilityTarget));
    let action = |key: ActionKey, kind, energy_gain, effects| Action {
        id: key.into(),
        kind,
        sp_cost: u8::from(key == SKILL),
        sp_gain: u8::from(key == BASIC),
        energy_cost: if key == ULT { 115. } else { 0. },
        energy_gain,
        effects,
    };
    vec![
        action(SKILL, ActionKind::Skill, 0., skill),
        action(
            ENHANCED,
            ActionKind::Basic,
            30.,
            enhanced(b, t, basic * 2.2),
        ),
        action(
            BASIC,
            ActionKind::Basic,
            20.,
            direct(basic, 10., [0.3, 0.7]),
        ),
        action(ULT, ActionKind::Ultimate, 5., ult),
    ]
}

/// 安装技能与天赋。传入的层数为本场开战前已持有的总量，超出当前形态上限时返回错误。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    initial: u8,
    override_talent: Option<Talent>,
) -> Result<(), String> {
    let factor = 1. + 0.1 * growth(b.levels.talent + 2 * u8::from(b.eidolons >= 5));
    let mut t = override_talent.unwrap_or(Talent {
        ratios: [0.35, 0.6, 0.85],
        cap: 160.,
        team: 0.,
        max: 3,
        fixed_tier: None,
    });
    t.ratios = t.ratios.map(|r| r * factor);
    if initial > t.max {
        return Err("Boothill pocket exceeds the form limit".into());
    }
    let stacks = (initial + u8::from(b.eidolons >= 1)).min(t.max);
    scene.set_variable(POCKET, f64::from(stacks))?;
    scene.set_variable(START, 0.)?;
    let mut opening = vec![];
    if t.team > 0. {
        define(
            scene,
            TEAM,
            vec![change(Property::Bonus(Attribute::BreakEffect), t.team)],
            None,
        )?;
        opening.push(refresh_team());
        for event in [BattleEvent::MemospriteEnter, BattleEvent::Revive] {
            scene.add_trigger(Trigger::new(scene.owner(), event, vec![refresh_team()]));
        }
    }
    let mut passive = vec![];
    if b.eidolons >= 1 {
        passive.push(change(Property::Bonus(Attribute::DefenseIgnore), 0.16));
    }
    if b.traces.b1 {
        let effect = min(
            add(
                n(b.break_damage.map_or(0., |p| p.break_effect)),
                E::Attribute {
                    stat: Attribute::BreakEffect,
                    read: Read::Basic,
                },
            ),
            3.,
        );
        for (stat, ratio) in [(Attribute::CritRate, 0.1), (Attribute::CritDamage, 0.5)] {
            passive.push(PropertyChange {
                property: Property::conversion(stat),
                value: mul(effect.clone(), n(ratio)),
            });
        }
    }
    if !passive.is_empty() {
        define(scene, PASSIVE, passive, None)?;
        opening.push(grant(PASSIVE, SelfUnit));
    }
    if b.technique {
        define(scene, TECH, vec![], None)?;
        opening.push(grant(TECH, SelfUnit));
    }
    let turns = |ticks| {
        Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        })
    };
    if b.eidolons >= 2 {
        define(
            scene,
            E2,
            vec![change(Property::Bonus(Attribute::BreakEffect), 0.3)],
            turns(2),
        )?;
        define(scene, CD, vec![], None)?;
        scene.add_trigger(Trigger::new(
            scene.owner(),
            BattleEvent::TurnEnd,
            vec![revoke(CD)],
        ));
    }
    let ult_steps = growth(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3));
    define(scene, WEAK, vec![], turns(2))?;
    scene.register_weaknesses(WEAK, vec![Physical]);
    define(
        scene,
        DELAY,
        vec![change(Property::DelayOnApplication, 0.3 + 0.01 * ult_steps)],
        turns(1),
    )?;
    duel(scene, b, t)?;
    if !opening.is_empty() {
        scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    }
    scene.set_actions(actions(b, t, ult_steps));
    Ok(())
}
