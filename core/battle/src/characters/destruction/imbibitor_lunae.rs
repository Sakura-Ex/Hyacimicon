//! 4.7 Avatar_DanHengIL_00_Ability，AvatarSkillConfig 121301–12，
//! AvatarRankConfig 121301–06，AvatarSkillTreeConfig 1213101–03。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

pub(crate) const SCALES: &str = "imbibitor_lunae.scales";
const HEART: &str = "imbibitor_lunae.heart";
const ROAR: &str = "imbibitor_lunae.roar";
const RESIST: &str = "imbibitor_lunae.control_res";
const WEAK: &str = "imbibitor_lunae.weak_crit";
const CHARGE: &str = "imbibitor_lunae.e6";
const PIERCE: &str = "imbibitor_lunae.penetration";
const SPENT: &str = "imbibitor_lunae.spent";
const EX_ATTACK: &str = "imbibitor_lunae.ex_rank";
const EX_BONUS: &str = "imbibitor_lunae.ex_bonus";
const IMG: Element = Element::Imaginary;

/// 玩法提供强化档位、基础倍率乘数和每点固定追加倍率。
pub(crate) struct Rules {
    pub extra_cap: u8,
    pub ultimate_extra: u8,
    pub extra_costs: u8,
    pub main_per_point: f64,
    pub splash_per_point: f64,
    pub enhanced_multiplier: f64,
    pub skill_multiplier: f64,
    pub opening: Vec<Effect>,
    pub triggers: Vec<Trigger>,
}

impl Default for Rules {
    fn default() -> Self {
        Self {
            extra_cap: 0,
            ultimate_extra: 0,
            extra_costs: 0,
            main_per_point: 0.,
            splash_per_point: 0.,
            enhanced_multiplier: 1.,
            skill_multiplier: 1.,
            opening: vec![],
            triggers: vec![],
        }
    }
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    f64::from(steps) + 0.25 * f64::from(steps.saturating_sub(5).min(4))
}

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn add(id: &str, stacks: f64) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(stacks),
        target: SelfUnit,
    }
}

pub(crate) fn gain_scales(amount: f64) -> Effect {
    add(SCALES, amount)
}

fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SelfUnit,
    }
}

fn charge(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: CHARGE.into(),
        value,
        target: SelfUnit,
    }
}

fn charges() -> Expr {
    Expr::Variable { key: CHARGE.into() }
}

fn conditional(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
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

fn hit(
    input: &CharacterBuild,
    target: Target,
    kind: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let mut effects = vec![];
    if input.traces.b3 {
        let weak = if target == AbilityTarget {
            Condition::AbilityTargetHasWeakness { element: IMG }
        } else {
            Condition::ContextTargetHasWeakness { element: IMG }
        };
        effects.push(conditional(weak, vec![add(WEAK, 1.)]));
    }
    effects.push(Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element: IMG },
        attack_type: kind,
        can_crit: true,
        target,
    });
    if input.traces.b3 {
        effects.push(remove(WEAK));
    }
    if let Some(break_damage) = input.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
            element: IMG,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

// 同段的主目标和扩散目标共用一次叠层时点。
fn segment(
    input: &CharacterBuild,
    effects: &mut Vec<Effect>,
    kind: AttackType,
    main: (f64, f64),
    other: (f64, f64),
    all: bool,
) {
    if all {
        effects.push(area(
            TargetArea::All,
            vec![Effect::Conditional {
                condition: Condition::Compare {
                    left: Expr::TargetContext {
                        field: TargetContextField::IsPrimary,
                    },
                    comparison: Comparison::Equal,
                    right: n(1.),
                },
                then_effects: hit(input, ContextTarget, kind, main.0, main.1),
                else_effects: hit(input, ContextTarget, kind, other.0, other.1),
            }],
        ));
    } else {
        effects.extend(hit(input, AbilityTarget, kind, main.0, main.1));
        if other.0 > 0. {
            effects.push(area(
                TargetArea::Splash,
                hit(input, ContextTarget, kind, other.0, other.1),
            ));
        }
    }
    effects.push(add(HEART, if input.eidolons >= 1 { 2. } else { 1. }));
}

fn basic(input: &CharacterBuild, rules: &Rules, cost: u8) -> Action {
    let tier = cost.min(3);
    let level = input.levels.basic + u8::from(input.eidolons >= 3);
    let growth = 1. + 0.2 * f64::from(level - 1);
    let multiplier = if cost == 0 {
        1.
    } else {
        rules.enhanced_multiplier
    };
    let extra = f64::from(cost - tier);
    let mut effects = vec![];
    let pierce = input.eidolons >= 6 && tier == 3;
    if pierce {
        effects.push(add(PIERCE, 1.));
    }
    // Skill01/11 使用 HitSplitRatio，Skill12/13/14 主目标在
    // DamagePercentage 和 StanceValue 内分别乘相同的分段权重。
    let (weights, energy, stance, base, splash): (&[f64], f64, f64, f64, f64) = match tier {
        0 => (&[0.3, 0.7], 20., 10., 0.5, 0.),
        1 => (&[0.33, 0.33, 0.34], 30., 20., 1.3, 0.),
        2 => (&[0.2; 5], 35., 30., 1.9, 0.3),
        _ => (
            &[0.142, 0.142, 0.142, 0.142, 0.142, 0.142, 0.148],
            40.,
            40.,
            2.5,
            0.9,
        ),
    };
    // Skill14 在当前普攻等级的倍率上加固定值，副目标再按 HitSplitRatio 四等分。
    let main = growth * base * multiplier + extra * rules.main_per_point;
    let other = growth * splash * multiplier + extra * rules.splash_per_point;
    for (i, &weight) in weights.iter().enumerate() {
        if i >= 3 {
            effects.push(add(ROAR, 1.));
        }
        let splash = match (tier, i) {
            (2, 3..) => (other / 2., 5.),
            (3, 3..) => (other / 4., 5.),
            _ => (0., 0.),
        };
        segment(
            input,
            &mut effects,
            AttackType::Direct,
            (main * weight, stance * weight),
            splash,
            cost > 3 && i >= 3,
        );
    }
    if pierce {
        effects.push(remove(PIERCE));
        effects.push(charge(n(0.)));
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: format!("imbibitor_lunae.basic.{cost}"),
        kind: ActionKind::Basic,
        sp_cost: cost,
        sp_gain: u8::from(cost == 0),
        energy_cost: 0.,
        energy_gain: energy,
        effects,
    }
}

fn ultimate(input: &CharacterBuild, rules: &Rules) -> Action {
    let level = input.levels.ultimate + 2 * u8::from(input.eidolons >= 5);
    let factor = 1. + growth(level) / 15.;
    let mut effects = vec![];
    for weight in [0.3, 0.3, 0.4] {
        segment(
            input,
            &mut effects,
            AttackType::Ultimate,
            (1.8 * factor * weight, 20. * weight),
            (0.84 * factor * weight, 20. * weight),
            false,
        );
    }
    effects.push(Effect::AttackFinish);
    let advanced = input.eidolons >= 2;
    effects.push(gain_scales(
        2. + f64::from(rules.ultimate_extra) + if advanced { 1. } else { 0. },
    ));
    if advanced {
        effects.push(Effect::Advance {
            fraction: 1.,
            target: SelfUnit,
        });
    }
    Action {
        id: "imbibitor_lunae.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    }
}

fn spent() -> Expr {
    Expr::Variable { key: SPENT.into() }
}

fn set_spent(value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: SPENT.into(),
        target: SelfUnit,
        value,
    }
}

fn request_ex_attack() -> Effect {
    conditional(
        Condition::Compare {
            left: spent(),
            comparison: Comparison::GreaterEqual,
            right: n(5.),
        },
        vec![Effect::RequestUniqueFollowUp {
            action: EX_ATTACK.into(),
            inherit_primary: false,
        }],
    )
}

// AvatarExRankConfig 121301。实际出手才扣累计点数，排队期间继续累计。
fn ex_attack(input: &CharacterBuild) -> Action {
    let mut hits = vec![];
    for weight in [0.16, 0.16, 0.16, 0.16, 0.16, 0.2] {
        hits.push(area(
            TargetArea::All,
            hit(
                input,
                ContextTarget,
                AttackType::Insert,
                5. * weight,
                10. * weight,
            ),
        ));
        hits.push(add(HEART, if input.eidolons >= 1 { 2. } else { 1. }));
    }
    Action {
        id: EX_ATTACK.into(),
        kind: ActionKind::FollowUp,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            set_spent(Expr::Subtract {
                left: Box::new(spent()),
                right: Box::new(n(5.)),
            }),
            add(EX_BONUS, 1.),
            Effect::WithAttackTypeAlias {
                original: AttackType::Insert,
                regarded_as: AttackType::Direct,
                effects: hits,
            },
            Effect::AttackFinish,
            gain_scales(1.),
            Effect::Energy {
                amount: 5.,
                target: SelfUnit,
            },
        ],
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    install_with(scene, index, input, Rules::default())
}

pub(crate) fn install_with(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    mut rules: Rules,
) -> Result<(), String> {
    let owner = &input.owner;
    let m = &mut scene.mechanics;
    if m.skill_point_substitutes.contains_key(owner)
        || m.ultimate_resources.contains_key(owner)
        || m.basic_enhancements.contains_key(owner)
    {
        return Err(format!(
            "conflicting Imbibitor Lunae resources for {owner:?}"
        ));
    }
    m.skill_point_substitutes
        .insert(owner.clone(), SCALES.into());
    let mut register =
        |id: &str, property: Option<(Property, Expr)>, max_stacks: u32, turns: Option<u32>| {
            if m.status_rules.contains_key(id) || m.modifier_definitions.contains_key(id) {
                return Err(format!("conflicting Imbibitor Lunae modifier {id:?}"));
            }
            m.modifier_definitions.insert(
                id.into(),
                ModifierDefinition {
                    properties: property
                        .into_iter()
                        .map(|(property, value)| PropertyChange { property, value })
                        .collect(),
                    lifetime: turns.map(|ticks| Lifetime {
                        event: BattleEvent::TurnEnd,
                        unit: TickUnit::Owner,
                        ticks,
                    }),
                    stack_mode: StackMode::AddBySource,
                    max_stacks,
                    burn_ratio: None,
                },
            );
            Ok(())
        };
    register(
        SCALES,
        None,
        3 + u32::from(rules.extra_cap) + u32::from(input.ex_rank),
        None,
    )?;
    let talent = input.levels.talent + 2 * u8::from(input.eidolons >= 5);
    let skill = input.levels.skill + 2 * u8::from(input.eidolons >= 3);
    register(
        HEART,
        Some((Property::DamageBonus, n(0.05 + 0.005 * growth(talent)))),
        if input.eidolons >= 1 { 10 } else { 6 },
        Some(1),
    )?;
    register(
        ROAR,
        Some((
            Property::CritDamage,
            n((0.06 + 0.006 * growth(skill)) * rules.skill_multiplier),
        )),
        4,
        Some(if input.eidolons >= 4 { 2 } else { 1 }),
    )?;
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
    let mut opening = vec![];
    if input.ex_rank {
        register(EX_BONUS, Some((Property::DamageBonus, n(2.4))), 1, Some(3))?;
        let values = m.dynamic_values.entry(owner.clone()).or_default();
        if values.contains_key(SPENT) {
            return Err(format!(
                "conflicting Imbibitor Lunae spend counter for {owner:?}"
            ));
        }
        values.insert(SPENT.into(), 0.);
        let payment = set_spent(Expr::Add {
            left: Box::new(spent()),
            right: Box::new(Expr::Event {
                field: EventValue::ResourceAmount,
            }),
        });
        m.triggers.push(trigger(
            BattleEvent::SkillPointsSpent,
            None,
            vec![conditional(
                Condition::Any {
                    conditions: vec![
                        Condition::EventFlag {
                            flag: EventFlag::SourceIsSelf,
                        },
                        Condition::EventSourceIsTeammate,
                    ],
                },
                vec![payment, request_ex_attack()],
            )],
        ));
        // 控制解除、跨波和单次支付超过一轮阈值时重查余量。
        for event in [
            BattleEvent::ActionEnd,
            BattleEvent::TurnStart,
            BattleEvent::WaveStart,
        ] {
            m.triggers
                .push(trigger(event, None, vec![request_ex_attack()]));
        }
        m.triggers.push(trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![set_spent(n(0.))],
        ));
    }
    if input.traces.b1 {
        opening.push(Effect::Energy {
            amount: 15.,
            target: SelfUnit,
        });
    }
    if input.traces.b2 {
        register(RESIST, Some((Property::ControlRes, n(0.35))), 1, None)?;
        opening.push(add(RESIST, 1.));
        m.triggers.push(trigger(
            BattleEvent::Revive,
            Some(owner.clone()),
            vec![add(RESIST, 1.)],
        ));
    }
    if input.traces.b3 {
        register(WEAK, Some((Property::CritDamage, n(0.24))), 1, None)?;
    }
    if input.eidolons >= 6 {
        let values = m.dynamic_values.entry(owner.clone()).or_default();
        if values.contains_key(CHARGE) {
            return Err(format!("conflicting Imbibitor Lunae charge for {owner:?}"));
        }
        values.insert(CHARGE.into(), 0.);
        register(
            PIERCE,
            Some((
                Property::ElementResistancePenetration(IMG),
                Expr::Multiply {
                    left: Box::new(n(0.2)),
                    right: Box::new(charges()),
                },
            )),
            1,
            None,
        )?;
        let next = Expr::Minimum {
            left: Box::new(n(3.)),
            right: Box::new(Expr::Add {
                left: Box::new(charges()),
                right: Box::new(n(1.)),
            }),
        };
        m.triggers.push(trigger(
            BattleEvent::ActionEnd,
            None,
            vec![conditional(
                Condition::All {
                    conditions: vec![
                        Condition::EventSourceIsTeammate,
                        Condition::ActionKind {
                            kind: ActionKind::Ultimate,
                        },
                    ],
                },
                vec![charge(next)],
            )],
        ));
        m.triggers.push(trigger(
            BattleEvent::Death,
            Some(owner.clone()),
            vec![charge(n(0.))],
        ));
    }
    if input.technique {
        opening.push(gain_scales(1.));
        opening.push(area(
            TargetArea::All,
            hit(input, ContextTarget, AttackType::Maze, 1.2, 0.),
        ));
        opening.push(Effect::AttackFinish);
    }
    let max_cost = 3u8
        .checked_add(rules.extra_costs)
        .ok_or("too many enhanced basic tiers")?;
    let selection = BasicEnhancement {
        enhance: "imbibitor_lunae.skill".into(),
        cancel: "imbibitor_lunae.cancel".into(),
    };
    let control = |id: &str| Action {
        id: id.into(),
        kind: ActionKind::Skill,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![],
    };
    // 自动优先强化，其次确认当前普攻。取消留给手动选择。
    let mut actions = vec![control(&selection.enhance)];
    actions.extend((0..=max_cost).map(|cost| basic(input, &rules, cost)));
    actions.push(control(&selection.cancel));
    m.basic_enhancements.insert(owner.clone(), selection);
    actions.push(ultimate(input, &rules));
    if input.ex_rank {
        actions.push(ex_attack(input));
    }
    scene.allies[index].actions = actions;
    opening.append(&mut rules.opening);
    if !opening.is_empty() {
        m.triggers
            .push(trigger(BattleEvent::BattleStart, None, opening));
    }
    m.triggers.append(&mut rules.triggers);
    Ok(())
}
