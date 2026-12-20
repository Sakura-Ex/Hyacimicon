//! 4.7 Avatar_Klara_00_Ability，AvatarSkillConfig 110701–04/07，
//! AvatarRankConfig 110701–06，AvatarSkillTreeConfig 1107101–03。
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventSource, SelfUnit};

const MARK: &str = "clara.mark";
const CHARGE: &str = "clara.charge";
const RECEIVED: &str = "clara.received";
const GUARD: &str = "clara.guard";
const TALENT: &str = "clara.talent";
const TECHNIQUE: &str = "clara.technique";
const ATTACK: &str = "clara.e2";
const REDUCTION: &str = "clara.e4";
const SKILL: &str = "clara.skill";

pub(crate) struct Parameters {
    pub basic: f64,
    pub skill: f64,
    pub talent: f64,
    pub ultimate: f64,
    pub charges: f64,
    pub volley: bool,
    pub before_counter: Vec<Effect>,
    pub after_skill: Vec<Effect>,
}

#[derive(Default)]
pub(crate) struct Upgrades {
    pub(crate) counter_bonus: f64,
    pub(crate) coordinated: f64,
    pub(crate) extra: f64,
    pub(crate) auto_skill: bool,
    pub(crate) luck: f64,
    pub(crate) energy: f64,
    pub(crate) vulnerability: f64,
    pub(crate) defense: f64,
    pub(crate) ultra: bool,
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}

fn positive(key: &str) -> Condition {
    Condition::Compare {
        left: Expr::Variable { key: key.into() },
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

pub(crate) fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

pub(crate) fn change(property: Property, value: f64) -> PropertyChange {
    PropertyChange {
        property,
        value: n(value),
    }
}

pub(crate) fn status(properties: Vec<PropertyChange>, turns: Option<u32>) -> ModifierDefinition {
    ModifierDefinition {
        properties,
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        burn_ratio: None,
    }
}

fn action(id: &str, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        effects,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain,
    }
}

fn hit(
    input: &CharacterBuild,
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
            element: Element::Physical,
        },
        attack_type,
        can_crit: true,
        target,
    }];
    if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: Element::Physical,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn area(area: TargetArea, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

fn skill(input: &CharacterBuild, p: &Parameters, upgrades: &Upgrades) -> Action {
    let level = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    let ratio = p.skill * (1. + growth(level) * 0.1);
    let mut effects = Vec::new();
    let missiles = 4. + upgrades.extra;
    if p.volley {
        // 改造增加群攻弹数，削韧仍按原始四发分摊。标记弹固定四发。
        effects.push(Effect::Repeat {
            count: n(missiles),
            effects: hit(input, AllEnemies, AttackType::Direct, ratio, 2.5),
        });
    }
    let marked = ratio * if p.volley { missiles } else { 1. } / 4.;
    effects.push(Effect::Repeat {
        count: n(4.),
        effects: vec![area(
            TargetArea::All,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: MARK.into(),
                    target: ContextTarget,
                },
                then_effects: hit(input, ContextTarget, AttackType::Direct, marked, 0.),
                else_effects: vec![],
            }],
        )],
    });
    if !p.volley {
        effects.extend(hit(input, AllEnemies, AttackType::Direct, ratio, 10.));
    }
    effects.push(Effect::AttackFinish);
    effects.extend_from_slice(&p.after_skill);
    if input.eidolons == 0 {
        effects.push(Effect::RemoveModifier {
            id: MARK.into(),
            target: AllEnemies,
            from_any_source: false,
        });
    }
    Action {
        sp_cost: 1,
        ..action(SKILL, ActionKind::Skill, 30., effects)
    }
}

fn counter(input: &CharacterBuild, p: &Parameters, upgrades: &Upgrades, enhanced: bool) -> Action {
    let levels = input.levels;
    let bonus = 2 * u8::from(input.eidolons >= 5);
    let mut ratio = p.talent * (1. + growth(levels.talent + bonus) * 0.1);
    if enhanced {
        ratio += p.ultimate * (1. + growth(levels.ultimate + bonus) / 15.);
    }
    let mut effects = p.before_counter.clone();
    effects.extend(hit(
        input,
        AbilityTarget,
        AttackType::Insert,
        ratio + upgrades.coordinated,
        10.,
    ));
    if enhanced || upgrades.coordinated > 0. {
        let splash = if enhanced { ratio * 0.5 } else { 0. } + upgrades.coordinated;
        let mut adjacent = hit(input, ContextTarget, AttackType::Insert, splash, 10.);
        if enhanced && upgrades.coordinated > 0. {
            adjacent.extend(hit(
                input,
                ContextTarget,
                AttackType::Insert,
                upgrades.coordinated,
                10.,
            ));
            adjacent.push(area(
                TargetArea::ContextSplash,
                hit(
                    input,
                    ContextTarget,
                    AttackType::Insert,
                    upgrades.coordinated,
                    10.,
                ),
            ));
        }
        effects.push(area(TargetArea::Splash, adjacent));
    }
    let id = if enhanced {
        "clara.enhanced"
    } else {
        "clara.counter"
    };
    action(id, ActionKind::FollowUp, 5., effects)
}

fn reactions(input: &CharacterBuild) -> Vec<Effect> {
    let normal = Effect::RequestFrontCounterOnAllyAttacked {
        action: "clara.counter".into(),
        on_invalid: CounterFallback::Cancel,
        on_queued: vec![],
    };
    let enhanced = Effect::RequestFrontCounterOnAllyAttacked {
        action: "clara.enhanced".into(),
        on_invalid: CounterFallback::Cancel,
        on_queued: vec![set(
            CHARGE,
            Expr::Add {
                left: Box::new(Expr::Variable { key: CHARGE.into() }),
                right: Box::new(n(-1.)),
            },
        )],
    };
    let mut ally = Vec::new();
    let mut effects = Vec::new();
    if input.eidolons >= 6 {
        // Rank06_ListenBeHit 先挂标，再判定是否反击。
        effects.push(Effect::Conditional {
            condition: positive(RECEIVED),
            then_effects: vec![],
            else_effects: vec![apply(MARK, EventSource)],
        });
        ally.push(Effect::Chance {
            chance: Chance::Fixed(0.5),
            target: SelfUnit,
            effects: vec![normal.clone()],
        });
    }
    effects.push(Effect::Conditional {
        condition: Condition::All {
            conditions: vec![
                Condition::HasModifier {
                    id: GUARD.into(),
                    target: SelfUnit,
                },
                positive(CHARGE),
            ],
        },
        then_effects: vec![enhanced],
        else_effects: vec![Effect::Conditional {
            condition: positive(RECEIVED),
            then_effects: vec![normal],
            else_effects: ally,
        }],
    });
    effects.push(set(RECEIVED, n(0.)));
    effects
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let p = Parameters {
        basic: 0.5,
        skill: 0.6,
        talent: 0.8,
        ultimate: 0.96,
        charges: 2.,
        volley: false,
        before_counter: vec![],
        after_skill: vec![],
    };
    install_with(scene, index, input, &p, &Upgrades::default())
}

pub(crate) fn install_with(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    p: &Parameters,
    upgrades: &Upgrades,
) -> Result<(), String> {
    let unit = &mut scene.allies[index];
    let m = &mut scene.mechanics;
    let owner = &input.owner;
    let values = m.dynamic_values.entry(owner.clone()).or_default();
    if values.contains_key(CHARGE)
        || values.contains_key(RECEIVED)
        || m.ultimate_resources.contains_key(owner)
    {
        return Err(format!("conflicting Clara resources for {owner:?}"));
    }
    values.insert(CHARGE.into(), 0.);
    values.insert(RECEIVED.into(), 0.);
    let mut register = |id: &str, definition: ModifierDefinition| {
        if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
            return Err(format!("conflicting Clara modifier {id:?}"));
        }
        m.modifier_definitions.insert(id.into(), definition);
        Ok(())
    };
    let mut passive = vec![change(Property::DamageReduction, 0.1)];
    if input.traces.b2 {
        passive.push(change(Property::ControlRes, 0.35));
    }
    let counter_bonus = upgrades.counter_bonus + if input.traces.b3 { 0.3 } else { 0. };
    if counter_bonus > 0. {
        passive.push(change(Property::InsertDamageBonus, counter_bonus));
    }
    register(TALENT, status(passive, None))?;
    register(MARK, status(vec![], None))?;
    let ultimate_level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    register(
        GUARD,
        status(
            vec![
                change(Property::TauntRatio, 5.),
                change(
                    Property::DamageReduction,
                    0.15 + 0.01 * growth(ultimate_level),
                ),
            ],
            Some(2),
        ),
    )?;

    let mut opening = vec![apply(TALENT, SelfUnit)];
    if input.technique {
        register(
            TECHNIQUE,
            status(vec![change(Property::TauntRatio, 5.)], Some(2)),
        )?;
        opening.push(apply(TECHNIQUE, SelfUnit));
    }
    let mut ultimate = vec![
        apply(GUARD, SelfUnit),
        set(
            CHARGE,
            n(p.charges + if input.eidolons >= 6 { 1. } else { 0. }),
        ),
    ];
    if input.eidolons >= 2 {
        register(
            ATTACK,
            status(
                vec![change(
                    Property::Bonus(Attribute::Attack),
                    unit.stats.attack * 0.3,
                )],
                Some(2),
            ),
        )?;
        ultimate.push(apply(ATTACK, SelfUnit));
    }
    if upgrades.auto_skill {
        ultimate.push(Effect::RequestAreaSkill {
            action: SKILL.into(),
        });
    }
    let mut before = vec![apply(MARK, EventSource)];
    if input.traces.b1 {
        before.push(Effect::Chance {
            chance: Chance::Fixed(0.35),
            target: SelfUnit,
            effects: vec![Effect::DispelLatest {
                kind: StatusKind::Debuff,
                target: SelfUnit,
            }],
        });
    }
    // 群攻时前台通知的首位受击者可能是队友。本人回调先于整次攻击的前台通知。
    let mut received = vec![set(RECEIVED, n(1.))];
    if input.eidolons >= 4 {
        let mut reduction = status(vec![change(Property::DamageReduction, 0.3)], None);
        reduction.lifetime = Some(Lifetime {
            event: BattleEvent::TurnStart,
            unit: TickUnit::Owner,
            ticks: 1,
        });
        register(REDUCTION, reduction)?;
        received.push(apply(REDUCTION, SelfUnit));
    }
    let trigger = |event, subject, effects| Trigger {
        owner: owner.clone(),
        event,
        subject,
        action: None,
        uses: 0,
        effects,
        expires_on: None,
        duration: 0,
    };
    m.triggers.extend([
        trigger(BattleEvent::BattleStart, None, opening),
        trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            vec![apply(TALENT, SelfUnit), set(RECEIVED, n(0.))],
        ),
        trigger(
            BattleEvent::BeforeBeingAttacked,
            Some(owner.clone()),
            before,
        ),
        trigger(
            BattleEvent::AfterBeingAttacked,
            Some(owner.clone()),
            received,
        ),
        trigger(
            BattleEvent::AfterFrontTargetAttacked,
            None,
            reactions(input),
        ),
        trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![Effect::RemoveModifier {
                id: MARK.into(),
                target: AllEnemies,
                from_any_source: false,
            }],
        ),
    ]);
    let basic_level = input.levels.basic + u8::from(input.eidolons >= 3);
    let basic = p.basic * (1. + 0.2 * f64::from(basic_level - 1));
    unit.actions = vec![
        skill(input, p, upgrades),
        Action {
            sp_gain: 1,
            ..action(
                "clara.basic",
                ActionKind::Basic,
                20.,
                hit(input, AbilityTarget, AttackType::Direct, basic, 10.),
            )
        },
        Action {
            energy_cost: 110.,
            ..action("clara.ultimate", ActionKind::Ultimate, 5., ultimate)
        },
        counter(input, p, upgrades, false),
        counter(input, p, upgrades, true),
    ];
    Ok(())
}
