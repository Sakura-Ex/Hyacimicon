//! 强化瓦尔特的基础动作、减速附伤与失重。每名敌人独立记录失重推条次数。
mod generated_ai;
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("welt.basic");
const SKILL: ActionKey = ActionKey::new("welt.skill");
const ULTIMATE: ActionKey = ActionKey::new("welt.ultimate");
const SLOW: ModifierKey = ModifierKey::new("welt.slow");
const PRISON_DELAY: VariableKey = VariableKey::new(0, "welt.imprisonment_delay");
const PRISON: ModifierKey = ModifierKey::new("welt.imprisonment");
const WEIGHTLESS: ModifierKey = ModifierKey::new("welt.weightless");
const DELAYS: ModifierKey = ModifierKey::new("welt.delays");
const BOOST: ModifierKey = ModifierKey::new("welt.boost");
const PASSIVE: ModifierKey = ModifierKey::new("welt.passive");
const TRACE_HIT: ModifierKey = ModifierKey::new("welt.trace_hit");
const RANK_HIT: ModifierKey = ModifierKey::new("welt.rank_hit");

/// 当前形态的技能倍率、减速概率、禁锢推条比例和失重减防比例。
pub(crate) struct Rates {
    pub(crate) basic: f64,
    pub(crate) skill: f64,
    pub(crate) chance: f64,
    pub(crate) ultimate: f64,
    pub(crate) delay: f64,
    pub(crate) talent: f64,
    pub(crate) defense: f64,
}

impl Rates {
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let skill = growth(b.levels.skill + 2 * e3);
        let ultimate = growth(b.levels.ultimate + 2 * e5);
        Self {
            basic: 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1),
            skill: 0.36 + 0.036 * skill,
            chance: 0.65 + 0.01 * skill,
            ultimate: 0.9 + 0.06 * ultimate,
            delay: 0.06 + 0.006 * ultimate,
            talent: 0.5 + 0.05 * growth(b.levels.talent + 2 * e5),
            defense: 0.4,
        }
    }
}

fn additional(target: Target, ratio: f64) -> Effect {
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Imaginary,
        },
        attack_type: AttackType::Pursued,
        can_crit: true,
        target,
        counts_as_hit: false,
    }
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

fn actions(b: &CharacterBuild, r: &Rates, wars: bool, back: bool) -> Vec<Action> {
    let hit = |target, kind, ratio, stance| {
        attack_hit(
            Element::Imaginary,
            target,
            kind,
            n(ratio),
            stance,
            b.break_damage.filter(|_| stance > 0.),
        )
    };
    let mut skill = if wars {
        hit(
            AllEnemies,
            AttackType::Direct,
            r.skill,
            if back { 0. } else { 10. },
        )
    } else {
        hit(AbilityTarget, AttackType::Direct, r.skill, 10.)
    };
    let mut bounce = hit(
        ContextTarget,
        AttackType::Direct,
        r.skill,
        if wars && !back { 5. } else { 10. },
    );
    if !back {
        skill.push(energy(6.));
        bounce.push(energy(6.));
    }
    skill.push(Effect::DynamicBounce {
        hits: n(4.),
        selection: BounceSelection::Random,
        repeat_factor: 1.,
        effects: bounce,
    });
    if back {
        skill.push(additional(AllEnemies, r.skill * 1.2));
    }
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if back { 30. } else { 0. },
        effects: skill,
    }];
    if !back {
        actions.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: hit(AbilityTarget, AttackType::Direct, r.basic, 10.),
        });
    }
    let mut ultimate = Vec::new();
    if b.traces.b3 && !back {
        ultimate.push(energy(5.));
    }
    for fraction in [0.1, 0.9] {
        ultimate.extend(hit(
            AllEnemies,
            AttackType::Ultimate,
            r.ultimate * fraction,
            20. * fraction,
        ));
    }
    ultimate.push(Effect::AttackFinish);
    ultimate.push(grant(PRISON, AllEnemies));
    actions.push(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 120.,
        energy_gain: 5.,
        effects: ultimate,
    });
    actions
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    lifetime: Option<Lifetime>,
    max_stacks: u32,
    status: Option<StatusRule>,
) -> Result<(), String> {
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if max_stacks > 1 {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks,
                properties,
                lifetime,
            },
            status,
        )
        .map_err(|id| format!("conflicting Welt modifier {id}"))
}

fn turns(ticks: u32) -> Option<Lifetime> {
    Some(Lifetime {
        event: BattleEvent::TurnEnd,
        unit: TickUnit::Owner,
        ticks,
    })
}

fn owned(key: ModifierKey) -> Condition {
    Condition::OwnerHasModifier {
        id: key.into(),
        target: EventTarget,
    }
}

fn once(key: ModifierKey, ratio: f64) -> Effect {
    when(
        Condition::Not {
            condition: Box::new(owned(key)),
        },
        vec![grant(key, EventTarget), additional(EventTarget, ratio)],
    )
}

/// 按直接命中结算战技减速和附伤。附伤本身不再触发天赋。
fn hits(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    wars: bool,
    back: bool,
) -> Result<(), String> {
    let trace = b.traces.b2 && !back;
    let rank = b.eidolons >= 1;
    for (enabled, key) in [(trace, TRACE_HIT), (rank, RANK_HIT)] {
        if enabled {
            register(
                scene,
                key,
                vec![],
                Some(Lifetime {
                    event: BattleEvent::ActionEnd,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                1,
                None,
            )?;
        }
    }
    let mut talent = vec![if wars {
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![when(
                Condition::Slowed {
                    target: ContextTarget,
                },
                vec![additional(ContextTarget, r.talent)],
            )],
        }
    } else {
        additional(EventTarget, r.talent)
    }];
    if b.eidolons >= 2 && !back {
        talent.push(energy(3.));
    }
    let mut effects = vec![when(
        Condition::ActionKind {
            kind: ActionKind::Skill,
        },
        vec![grant(SLOW, EventTarget)],
    )];
    if rank {
        effects.push(when(
            Condition::All {
                conditions: vec![
                    Condition::Any {
                        conditions: vec![
                            Condition::ActionKind {
                                kind: ActionKind::Skill,
                            },
                            Condition::ActionKind {
                                kind: ActionKind::Ultimate,
                            },
                        ],
                    },
                    owned(WEIGHTLESS),
                ],
            },
            vec![once(RANK_HIT, 0.4 * r.ultimate)],
        ));
    }
    effects.push(when(
        Condition::Slowed {
            target: EventTarget,
        },
        talent,
    ));
    if trace {
        for (kind, ratio) in [
            (ActionKind::Basic, r.basic * 0.8),
            (ActionKind::Skill, r.skill * 1.2),
        ] {
            effects.push(when(
                Condition::ActionKind { kind },
                vec![once(TRACE_HIT, ratio)],
            ));
        }
    }
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::Hit,
            vec![when(
                Condition::Any {
                    conditions: [AttackType::Direct, AttackType::Ultimate]
                        .into_iter()
                        .map(|attack_type| Condition::HitAttackType { attack_type })
                        .collect(),
                },
                effects,
            )],
        )
    });
    if back && b.eidolons >= 2 {
        scene.add_trigger(Trigger {
            subject: Some(b.owner.into()),
            ..Trigger::new(b.owner, BattleEvent::AfterAttack, vec![energy(12.)])
        });
    }
    Ok(())
}

/// 终结技结束后施加失重，目标开始回合时重置自己的推条计数。
fn weightless(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    back: bool,
) -> Result<(), String> {
    let mut properties = vec![
        change(Property::DefenseReductionTaken, r.defense),
        change(Property::SpeedAddedRatio, -0.05),
    ];
    if b.eidolons >= 4 {
        properties.push(change(Property::Bonus(Attribute::Resistance), -0.3));
    }
    register(
        scene,
        WEIGHTLESS,
        properties,
        turns(2),
        1,
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: None,
        }),
    )?;
    register(
        scene,
        DELAYS,
        vec![],
        Some(Lifetime {
            event: BattleEvent::TurnStart,
            unit: TickUnit::Owner,
            ticks: 1,
        }),
        8,
        None,
    )?;
    let mut before = vec![when(
        Condition::Compare {
            left: Expr::ModifierStacks {
                id: DELAYS.into(),
                target: EventTarget,
            },
            comparison: Comparison::Less,
            right: n(8.),
        },
        vec![
            grant(DELAYS, EventTarget),
            Effect::Advance {
                target: EventTarget,
                fraction: -0.04,
            },
        ],
    )];
    if b.traces.b1 || back {
        register(
            scene,
            BOOST,
            vec![change(Property::DamageBonus, 0.1)],
            turns(2),
            10,
            None,
        )?;
        before.push(when(
            Condition::AlliedSource {
                row: if back { None } else { Some(BattleRow::Front) },
            },
            vec![grant(BOOST, EventSource)],
        ));
    }
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::BeforeGroupHit,
        vec![when(owned(WEIGHTLESS), before)],
    ));
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        action: Some(ULTIMATE.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::ActionEnd,
            vec![revoke(DELAYS), grant(WEIGHTLESS, AllEnemies)],
        )
    });
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(
            b.owner,
            BattleEvent::Death,
            vec![revoke(WEIGHTLESS), revoke(DELAYS)],
        )
    });
    Ok(())
}

/// 登记当前形态的动作与事件。货币战争的附伤覆盖全部减速目标，后台使用独立回能规则。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rates,
    wars: bool,
    back: bool,
) -> Result<(), String> {
    register(
        scene,
        SLOW,
        vec![change(Property::SpeedAddedRatio, -0.1)],
        turns(2),
        1,
        Some(StatusRule {
            kind: StatusKind::Debuff,
            dispellable: true,
            chance: Some(Chance::Base(r.chance)),
        }),
    )?;
    let technique = !back && b.technique;
    let delay = if technique {
        scene.set_variable(PRISON_DELAY, 0.2)?;
        PRISON_DELAY.read()
    } else {
        n(r.delay)
    };
    register(
        scene,
        PRISON,
        vec![
            change(Property::SpeedAddedRatio, -0.1),
            PropertyChange {
                property: Property::DelayOnApplication,
                value: delay,
            },
        ],
        turns(1),
        1,
        Some(StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: Some(Chance::Base(1.)),
        }),
    )?;
    let mut opening = vec![];
    let mut passive = vec![];
    if !back && b.traces.b1 {
        opening.push(energy(30.));
    }
    if !back && b.traces.b3 {
        for threshold_percent in [50, 60, 70, 80] {
            passive.push(change(
                Property::AttackBonusIfEffectHit { threshold_percent },
                0.2,
            ));
        }
    }
    if b.eidolons >= 6 {
        passive.extend([
            change(Property::SkillOrUltimateCritRateAgainstSlowed, 0.3),
            change(Property::SkillOrUltimateCritDamageAgainstSlowed, 0.6),
        ]);
    }
    if !passive.is_empty() {
        register(scene, PASSIVE, passive, None, 1, None)?;
        opening.push(grant(PASSIVE, SelfUnit));
    }
    if technique {
        opening.push(grant(PRISON, AllEnemies));
        opening.push(PRISON_DELAY.set(n(r.delay)));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    weightless(scene, b, &r, back)?;
    hits(scene, b, &r, wars, back)?;
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    if !back {
        generated_ai::install(scene, BASIC, SKILL, Element::Imaginary);
        scene.register_blast(
            SKILL,
            Element::Imaginary,
            generated_ai::SKILL_WEIGHTS,
            false,
            SingleAttackScoring::HealthWithEnemyDpt,
        );
        scene.auto_blast_attack(
            SKILL,
            AutoBlastAttack {
                attack: BASIC.into(),
                precheck: None,
                by_sp: generated_ai::BY_SP.to_vec(),
            },
        );
    } else {
        scene.auto_precheck(&[], &[], true);
    }
    scene.set_actions(actions(b, &r, wars, back));
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_kit(scene, input, Rates::new(input), false, false)
}
