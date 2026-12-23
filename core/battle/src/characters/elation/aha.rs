//! 4.7.0 dfdfe3337，AvatarSkillConfig 151101..104、151129，AvatarSkillTreeConfig
//! 1511101..103，Avatar_Nihilux_10_Ability 的 Skill21、PointB2 和 PointB3。
//! GridFight 覆写保留普通招式。151121 用作 Skill21 独立追击的本地动作 ID。
pub(crate) mod assembly;
use crate::{
    elements::Element,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

pub(crate) mod debt;
mod rules;

use std::collections::BTreeMap;
pub const AHA_EMANATOR: &str = "aha.emanator";
pub const AHA_MANIFOLD: &str = "aha.manifold";
pub const AHA_THRESHOLD: &str = "aha.threshold";
pub const AHA_CRIT: &str = "aha.crit";
pub const AHA_BASIC: &str = "151101";
pub const AHA_SKILL: &str = "151102";
pub const AHA_ULTIMATE: &str = "151103";
pub const AHA_FOLLOW_UP: &str = "151121";

/// 3701511 试用等级，三行迹，零星魂。基础伤害沿用 AhaMoment 中的组装值。
#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct AhaBuild {
    pub basic_level: u8,
    pub elation_level: u8,
    pub skill_level: u8,
    pub ultimate_level: u8,
    pub talent_level: u8,
    pub initial_wish: f64,
    pub initial_punchlines: f64,
    pub point_b1: bool,
    pub point_b2: bool,
    pub point_b3: bool,
    pub ally_elements: BTreeMap<String, Element>,
    /// 组装方提供含装备修正的 DamageCarry 权重，同权重按编队顺序。
    pub carry_weights: BTreeMap<String, f64>,
    /// 启用韧性时传入我方击破面板，削韧按显示单位。
    pub break_damage: Option<BreakDamage>,
}

impl Default for AhaBuild {
    fn default() -> Self {
        Self {
            basic_level: 5,
            elation_level: 10,
            skill_level: 8,
            ultimate_level: 8,
            talent_level: 8,
            initial_wish: 0.,
            initial_punchlines: 0.,
            point_b1: true,
            point_b2: true,
            point_b3: true,
            ally_elements: BTreeMap::new(),
            carry_weights: BTreeMap::new(),
            break_damage: None,
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AhaStar {
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub full: Option<AhaBuild>,
    pub owner: String,
    pub finale: String,
    pub extended_manifold: bool,

    pub emanator_elation: f64,
    pub emanator_crit_damage: f64,
}

const B2: &str = "aha.support_used";
pub(crate) struct BaseKit {
    pub actions: Vec<Action>,
    pub modifiers: Vec<(String, ModifierDefinition)>,
    pub variables: Vec<(String, f64)>,
    pub triggers: Vec<Trigger>,
}

fn value(value: f64) -> Expr {
    Expr::Constant { value }
}
fn wish() -> Effect {
    Effect::UltimateResource {
        amount: value(1.),
        target: Target::SelfUnit,
    }
}
fn support_used(n: f64) -> Effect {
    Effect::SetDynamicValue {
        key: B2.into(),
        value: value(n),
        target: Target::SelfUnit,
    }
}
fn trigger(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}
pub(crate) fn wish_after(owner: &str, id: &str) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        action: Some(id.into()),
        ..trigger(owner, BattleEvent::ActionEnd, vec![wish()])
    }
}
fn buff(
    id: &str,
    stats: &[(Attribute, f64)],
    tick: Option<BattleEvent>,
) -> (String, ModifierDefinition) {
    (
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            burn_ratio: None,
            lifetime: tick.map(|event| Lifetime {
                event,
                unit: TickUnit::Owner,
                ticks: 3,
            }),
            properties: stats
                .iter()
                .map(|&(stat, n)| PropertyChange {
                    property: Property::Bonus(stat),
                    value: value(n),
                })
                .collect(),
        },
    )
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: value(1.),
        target,
    }
}
fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}
fn segment(build: &AhaBuild, ratio: f64, amount: f64, target: Target) -> Vec<Effect> {
    let element = Element::Quantum;
    let mut effects = vec![Effect::ElationDamage {
        element,
        ratio,
        target,
    }];
    if let Some(break_damage) = build.break_damage {
        effects.push(Effect::ElementalToughness {
            amount,
            element,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    effects
}

fn growth(level: u8) -> f64 {
    [
        20., 22., 24., 26., 28., 30., 32.5, 35., 37.5, 40., 42., 44., 46., 48., 50.,
    ][usize::from(level - 1)]
        / 100.
}

pub(crate) fn base_finale(level: u8) -> Result<Action, String> {
    if !(1..=15).contains(&level) {
        return Err("invalid elation level".into());
    }
    Ok(finale("151120".into(), 1.5 * growth(level), 0.2))
}
pub(crate) fn finale(id: String, ratio: f64, share: f64) -> Action {
    Action {
        id,
        kind: ActionKind::Elation,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects: vec![
            Effect::ElationDamage {
                element: Element::Quantum,
                ratio,
                target: Target::AllEnemies,
            },
            Effect::SplitMomentDamage { ratio: share },
        ],
    }
}
pub(crate) fn base(owner: &str, b: &AhaBuild) -> Result<BaseKit, String> {
    if !(1..=10).contains(&b.basic_level)
        || [b.skill_level, b.ultimate_level, b.talent_level]
            .iter()
            .any(|x| !(1..=15).contains(x))
    {
        return Err("invalid Aha skill level".into());
    }
    // 天赋暴伤、战技和终结技的各级参数可用同一张成长表换算。
    let skill = growth(b.skill_level);
    let ult = 0.4 + growth(b.ultimate_level) * 4.;
    let basic = action(
        AHA_BASIC,
        ActionKind::Basic,
        segment(
            b,
            (20. + 5. * f64::from(b.basic_level)) / 100.,
            10.,
            Target::AbilityTarget,
        ),
    );
    let cast = action(
        AHA_SKILL,
        ActionKind::Skill,
        vec![
            Effect::RemoveModifier {
                id: AHA_EMANATOR.into(),
                target: Target::AllAllies,
                from_any_source: true,
            },
            apply(AHA_EMANATOR, Target::AbilityTarget),
            Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(AHA_FOLLOW_UP.into()),
                target: Target::SelfUnit,
            },
        ],
    );
    let mut hit = segment(b, skill * 1.25, 10., Target::AllEnemies);
    if b.point_b1 {
        hit.push(Effect::EmanatorDamage { ratio: 0.2 });
        hit.push(Effect::SkillPoints { amount: value(1.) });
    }
    let follow = action(
        AHA_FOLLOW_UP,
        ActionKind::FollowUp,
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Elation,
            regarded_as: AhaStar::EMANATOR_ALIAS,
            effects: hit,
        }],
    );
    let mut effects = vec![
        Effect::AdvanceMoment { fraction: 0.2 },
        apply(AHA_MANIFOLD, Target::SelfUnit),
    ];
    effects.extend(segment(b, ult, 20., Target::AllEnemies));
    effects.push(Effect::Repeat {
        count: value(5.),
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: segment(b, ult * 0.3, 5., Target::ContextTarget),
        }],
    });
    let ultimate = action(
        AHA_ULTIMATE,
        ActionKind::Ultimate,
        vec![Effect::WithAttackTypeAlias {
            original: AttackType::Elation,
            regarded_as: AttackType::Ultimate,
            effects,
        }],
    );
    let mut triggers = vec![
        wish_after(owner, AHA_BASIC),
        wish_after(owner, AHA_SKILL),
        trigger(
            owner,
            BattleEvent::TurnStart,
            vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: AHA_EMANATOR.into(),
                    target: Target::EventSource,
                },
                then_effects: vec![wish()],
                else_effects: vec![],
            }],
        ),
    ];
    let mut opening = vec![Effect::GainPunchlines {
        amount: b.initial_punchlines,
    }];
    if b.point_b3 {
        opening.push(Effect::Advance {
            fraction: 0.3,
            target: Target::SelfUnit,
        });
    }
    triggers.push(trigger(owner, BattleEvent::BattleStart, opening));
    if b.point_b2 {
        for event in [BattleEvent::Heal, BattleEvent::ShieldGained] {
            triggers.push(trigger(
                owner,
                event,
                vec![Effect::Conditional {
                    condition: Condition::All {
                        conditions: vec![
                            Condition::EventFlag {
                                flag: EventFlag::TargetIsSelf,
                            },
                            Condition::EventSourceIsTeammate,
                            Condition::Compare {
                                left: Expr::Variable { key: B2.into() },
                                comparison: Comparison::Equal,
                                right: value(0.),
                            },
                        ],
                    },
                    then_effects: vec![support_used(1.), wish()],
                    else_effects: vec![],
                }],
            ));
        }
        triggers.push(Trigger {
            subject: Some(owner.into()),
            action: Some(AHA_ULTIMATE.into()),
            ..trigger(owner, BattleEvent::ActionEnd, vec![support_used(0.)])
        });
    }
    Ok(BaseKit {
        actions: vec![cast, basic, ultimate, follow],
        modifiers: vec![
            buff(AHA_EMANATOR, &[(Attribute::Elation, skill * 0.5)], None),
            buff(
                AHA_MANIFOLD,
                &[
                    (Attribute::CritRate, 0.12),
                    (Attribute::DefenseIgnore, 0.30),
                ],
                Some(BattleEvent::TurnStart),
            ),
            buff(
                AHA_CRIT,
                &[(Attribute::CritDamage, growth(b.talent_level))],
                Some(BattleEvent::TurnEnd),
            ),
        ],
        variables: vec![(AHA_THRESHOLD.into(), 0.), (B2.into(), 0.)],
        triggers,
    })
}
