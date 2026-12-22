//! 4.7 AvatarSkillConfig 151301..04, 151307, 151320..21 and Avatar_AventurineW_00_Ability.
pub(crate) mod assembly;
use crate::{
    characters::{attack_damage, attack_toughness, n, skill_growth_steps as steps, var},
    elements::Element,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

mod rules;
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
    serde(rename_all = "snake_case")
)]
pub(crate) enum Activation {
    #[default]
    Never,
    Promoted,
    Always,
}

impl Activation {
    fn active(self, promoted: bool) -> bool {
        match self {
            Self::Never => false,
            Self::Promoted => promoted,
            Self::Always => true,
        }
    }
}

/// 同一参演者的追击分类、前台队友奖励与升格加速可以独立启用。
#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub(crate) struct Reactions {
    pub as_follow_up: Activation,
    pub ally_reward: Activation,
    pub promotion_bonus: bool,
    pub include_back: bool,
}

impl Reactions {
    pub(crate) fn base(solo: bool, pair: bool) -> Self {
        let trigger = if solo {
            Activation::Always
        } else if pair {
            Activation::Promoted
        } else {
            Activation::Never
        };
        Self {
            as_follow_up: trigger,
            ally_reward: trigger,
            promotion_bonus: pair,
            include_back: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct AventurineSp {
    pub(crate) rank: u8,
    pub(crate) speed_trace: bool,
    pub(crate) dream: bool,
    pub(crate) reactions: Reactions,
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
            reactions: Reactions::base(b.traces.b2 && count == 1, b.traces.b2 && count == 2),
            dream: b.traces.b3,
            team_elation: if multi { 0.2 } else { 0. },
            own_elation: if multi { 0.8 } else { 0. },
            ..Default::default()
        }
    }
    pub(crate) fn promotion(self, promoted: bool) -> bool {
        promoted && self.reactions.promotion_bonus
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
        attack_damage(element, target, kind, n(ratio))
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        hits.push(attack_toughness(element, target, stance, break_damage));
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
        effects.push(bounce(var(rules::SPENT_KEY), 0.35, 0.));
    }
    for _ in 1..parts {
        effects.extend(group.clone());
    }
    let alias = Effect::WithAttackTypeAlias {
        original: AttackType::Elation,
        regarded_as: AttackType::Insert,
        effects: effects.clone(),
    };
    effects = match kit.reactions.as_follow_up {
        Activation::Always => vec![alias],
        Activation::Promoted => vec![Effect::Conditional {
            condition: Condition::ElationPromoted,
            then_effects: vec![alias],
            else_effects: effects,
        }],
        Activation::Never => effects,
    };
    action(
        if enhanced { ALL_IN } else { ELATION },
        ActionKind::Elation,
        5.,
        effects,
    )
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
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
    scene.ensure_base_speed(107.);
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
        scene
            .register_modifier(id, def, None)
            .map_err(|id| format!("duplicate modifier {id}"))?;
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
        scene.add_trigger(Trigger {
            owner: scene.owner().into(),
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
    scene.set_actions(actions);
    Ok(())
}
