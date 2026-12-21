//! 4.7 AvatarSkillConfig 151301..04, 151307, 151320..21 and Avatar_AventurineW_00_Ability.
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

mod rules;
pub(crate) use rules::*;
pub(crate) const TRIAL_ELATION: u8 = 8;
pub(crate) const HEAT: &str = "aventurine_sp/heat";
pub(crate) const USED: &str = "aventurine_sp/old_dream";
pub(crate) const CASTS: &str = "aventurine_sp/casts";
pub(crate) const READY: &str = "aventurine_sp/ready";
pub(crate) const PENDING: &str = "aventurine_sp/pending";
pub(crate) const SPENT: &str = "aventurine_sp/spent";
pub(crate) const SKILL: &str = "aventurine_sp/skill";
pub(crate) const ULT: &str = "aventurine_sp/ultimate";
pub(crate) const ELATION: &str = "aventurine_sp/elation";
pub(crate) const ALL_IN: &str = "aventurine_sp/all_in";
pub(crate) const TECH: &str = "aventurine_sp/technique";
const SPEED: &str = "aventurine_sp/speed";
const CRIT: &str = "aventurine_sp/crit";
const IGNORE: &str = "aventurine_sp/ignore";

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AventurineSp {
    pub(crate) rank: u8,
    pub(crate) speed_trace: bool,
    pub(crate) solo: bool,
    pub(crate) pair: bool,
    pub(crate) dream: bool,
    pub(crate) war: bool,
    pub(crate) team_elation: f64,
    pub(crate) own_elation: f64,
    pub(crate) banger: f64,
    pub(crate) punchlines: f64,
    pub(crate) axis_speed: f64,
}

impl AventurineSp {
    pub(crate) fn base(b: &CharacterBuild, count: usize) -> Self {
        let multi = b.traces.b2 && count > 1;
        Self {
            rank: b.eidolons,
            speed_trace: b.traces.b1,
            solo: b.traces.b2 && count == 1,
            pair: b.traces.b2 && count == 2,
            dream: b.traces.b3,
            team_elation: if multi { 0.2 } else { 0. },
            own_elation: if multi { 0.8 } else { 0. },
            ..Default::default()
        }
    }
    pub(crate) fn promotion(self, promoted: bool) -> bool {
        promoted && (self.war || self.pair)
    }
    pub(crate) fn speed_elation(self, speed: f64) -> f64 {
        if self.speed_trace && speed >= 140. {
            0.3 + (speed - 140.).min(200.).floor() * 0.01
        } else {
            0.
        }
    }
    pub(crate) fn thresholds(self, heat: f64) -> f64 {
        (heat / 10.).floor().min(match self.rank {
            0 => 1.,
            1 => 3.,
            _ => 5.,
        })
    }
    pub(crate) fn cap(self) -> f64 {
        if self.rank >= 2 {
            50.
        } else {
            30.
        }
    }
}
fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn steps(level: u8) -> f64 {
    let k = level - 1;
    f64::from(k) + 0.25 * f64::from(k.saturating_sub(5).min(4))
}
fn buff(property: Property, value: f64, ticks: u32) -> ModifierDefinition {
    ModifierDefinition {
        stack_mode: StackMode::ReplaceGlobal,
        max_stacks: 1,
        burn_ratio: None,
        lifetime: Some(Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        properties: vec![PropertyChange {
            property,
            value: n(value),
        }],
    }
}
fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target,
    }
}
pub(crate) fn dream_buff() -> Effect {
    apply(CRIT, Target::AllAllies)
}
fn action(id: &str, kind: ActionKind, energy_gain: f64, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(kind == ActionKind::Basic),
        energy_cost: if kind == ActionKind::Ultimate {
            130.
        } else {
            0.
        },
        effects,
    }
}
fn hit(
    b: &CharacterBuild,
    target: Target,
    kind: AttackType,
    ratio: f64,
    stance: f64,
) -> Vec<Effect> {
    let element = Element::Quantum;
    let mut hits = vec![if kind == AttackType::Elation {
        Effect::ElationDamage {
            element,
            ratio,
            target,
        }
    } else {
        Effect::ElementalDamage {
            scale: Scale::Attack,
            ratio: n(ratio),
            flat: n(0.),
            element: DamageElement::Fixed { element },
            attack_type: kind,
            can_crit: true,
            target,
        }
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        hits.push(Effect::ElementalToughness {
            amount: stance,
            element,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target,
        });
    }
    hits
}
fn performance(b: &CharacterBuild, kit: AventurineSp, ratio: f64, enhanced: bool) -> Action {
    let parts = if enhanced { 5 } else { 2 };
    let stance = if enhanced { 20. } else { 10. };
    let group = hit(
        b,
        Target::AllEnemies,
        AttackType::Elation,
        ratio / f64::from(parts),
        stance / f64::from(parts),
    );
    let bounce = |count, scale, amount| Effect::Repeat {
        count,
        effects: vec![Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::RandomUniform,
            effects: hit(
                b,
                Target::ContextTarget,
                AttackType::Elation,
                ratio * scale,
                amount,
            ),
        }],
    };
    let mut effects = group.clone();
    effects.push(bounce(n(10.), 0.3, if enhanced { 5. } else { 10. / 3. }));
    if enhanced {
        effects.push(bounce(Expr::Variable { key: SPENT.into() }, 0.35, 0.));
    }
    for _ in 1..parts {
        effects.extend(group.clone());
    }
    let alias = Effect::WithAttackTypeAlias {
        original: AttackType::Elation,
        regarded_as: AttackType::Insert,
        effects: effects.clone(),
    };
    if kit.war || kit.solo {
        effects = vec![alias];
    } else if kit.pair {
        effects = vec![Effect::Conditional {
            condition: Condition::ElationPromoted,
            then_effects: vec![alias],
            else_effects: effects,
        }];
    }
    action(
        if enhanced { ALL_IN } else { ELATION },
        ActionKind::Elation,
        5.,
        effects,
    )
}

pub(crate) fn install(
    scene: &mut Scenario,
    i: usize,
    b: &CharacterBuild,
    kit: AventurineSp,
) -> Result<(), String> {
    let l = b.levels;
    let e3 = u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let basic = 0.5 + 0.1 * f64::from(l.basic + e5 - 1);
    let skill = 1.2 + 0.12 * steps(l.skill + 2 * e3);
    let ult = steps(l.ultimate + 2 * e5);
    let talent = 0.2 + 0.02 * steps(l.talent + 2 * e3);
    let elation = 0.3 + 0.03 * steps(l.elation + e3 + e5);
    let m = &mut scene.mechanics;
    m.base_speed.entry(b.owner.clone()).or_insert(107.);
    for (id, def) in [
        (
            SPEED,
            buff(Property::SpeedAddedRatio, 0.12 + 0.018 * ult, 4),
        ),
        (CRIT, buff(Property::Bonus(Attribute::CritDamage), 0.48, 3)),
        (
            IGNORE,
            buff(Property::Bonus(Attribute::DefenseIgnore), 0.18, 3),
        ),
    ] {
        if m.modifier_definitions.insert(id.into(), def).is_some()
            || m.status_rules.contains_key(id)
        {
            return Err(format!("duplicate modifier {id}"));
        }
    }
    let extras = |ratio| Effect::Conditional {
        condition: Condition::HasBanger,
        then_effects: hit(b, Target::AllEnemies, AttackType::Elation, ratio, 0.),
        else_effects: vec![],
    };
    let mut cast = vec![];
    if kit.rank >= 4 {
        cast.push(apply(IGNORE, Target::AllAllies));
    }
    cast.extend(hit(b, Target::AllEnemies, AttackType::Direct, skill, 10.));
    cast.push(extras(talent));
    let mut finish = hit(
        b,
        Target::AllEnemies,
        AttackType::Ultimate,
        2.4 + 0.16 * ult,
        20.,
    );
    finish.push(extras(talent * 1.8));
    finish.push(apply(SPEED, Target::SelfUnit));
    let mut actions = vec![
        action(SKILL, ActionKind::Skill, 30., cast),
        action(
            "aventurine_sp/basic",
            ActionKind::Basic,
            20.,
            (0..4)
                .flat_map(|_| {
                    hit(
                        b,
                        Target::AbilityTarget,
                        AttackType::Direct,
                        basic / 4.,
                        2.5,
                    )
                })
                .collect(),
        ),
        action(ULT, ActionKind::Ultimate, 5., finish),
        performance(b, kit, elation, false),
        performance(b, kit, elation, true),
    ];
    if b.technique {
        actions.push(action(
            TECH,
            ActionKind::FollowUp,
            0.,
            hit(b, Target::AllEnemies, AttackType::Maze, 1., 20.),
        ));
        m.triggers.push(Trigger {
            owner: b.owner.clone(),
            event: BattleEvent::BattleStart,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects: vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECH.into()),
                target: Target::SelfUnit,
            }],
        });
    }
    scene.allies[i].actions = actions;
    Ok(())
}
