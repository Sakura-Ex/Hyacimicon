//! AvatarSkillConfig 150601..29, Avatar_SilverWolf999_00_Ability (4.7).
pub(crate) mod assembly;
use crate::{
    characters::{n, skill_growth_steps as steps},
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
mod damage;
mod rules;
pub(crate) const BASIC: &str = "silver_wolf_999/basic";
pub(crate) const SKILL: &str = "silver_wolf_999/skill";
pub(crate) const ULT: &str = "silver_wolf_999/ultimate";
pub(crate) const TECH: &str = "silver_wolf_999/technique";
pub(crate) const ELATION: &str = "silver_wolf_999/elation";
pub(crate) const ENHANCED_ELATION: &str = "silver_wolf_999/enhanced_elation";
pub(crate) const ENHANCED_BASIC: &str = "silver_wolf_999/enhanced_basic";
pub(crate) const BOX: &str = "silver_wolf_999/box";
pub(crate) const SCORE: &str = "silver_wolf_999/score";
pub(crate) const ULT_THRESHOLD: f64 = 60.;
pub(crate) const REMAIN: &str = "silver_wolf_999/remain";
pub(crate) const CHANCE: &str = "silver_wolf_999/chance";
pub(crate) const HITS: &str = "silver_wolf_999/hits";
pub(crate) const BOXES: &str = "silver_wolf_999/boxes";
pub(crate) const FIREWALL: &str = "silver_wolf_999/firewall";
const SPEED: &str = "silver_wolf_999/speed";

#[derive(Clone, Copy, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(deny_unknown_fields)
)]
pub struct SilverWolf999 {
    pub(crate) rank: u8,
    pub(crate) break_damage: Option<BreakDamage>,
    pub(crate) b3: bool,
    b1: bool,
    b2: bool,
    pub(crate) war: bool,
    pub(crate) box_ratio: f64,
    pub(crate) hit_ratio: f64,
    pub(crate) final_ratio: f64,
    talent: f64,
    basic: f64,
    skill: f64,
    performance: f64,
    pub(crate) borrow: f64,
    pub(crate) tier: f64,
    pub(crate) max_tier: f64,
    pub(crate) speed: f64,
    pub(crate) damage: f64,
    pub(crate) lucky_damage: f64,
    pub(crate) front: f64,
    pub(crate) elation: f64,
    pub(crate) merrymaking: f64,
    pub(crate) vulnerable: f64,
    pub(crate) weaken: f64,
    pub(crate) takeover: bool,
}
impl SilverWolf999 {
    pub(crate) const ACTION_RULES: ActionRules = ActionRules {
        allows: |id, values| match id {
            ULT => {
                !Self::transformed(values)
                    && values
                        .get(SCORE)
                        .is_some_and(|&score| score >= ULT_THRESHOLD)
            }
            BASIC | SKILL => !Self::transformed(values),
            ENHANCED_BASIC => Self::transformed(values),
            _ => true,
        },
        moment: Some(&MomentReplacement {
            base: ELATION,
            enhanced: ENHANCED_ELATION,
            when: Self::transformed,
            missing: "missing enhanced Silver Wolf performance",
        }),
    };

    /// 即使施放强化欢愉技，获得「好活当赏」的奖励仍归于原欢愉技。
    pub(crate) fn banger_action(self, amount: f64) -> (&'static str, Vec<Effect>) {
        (ELATION, self.on_banger(amount))
    }

    pub(crate) fn base(b: &CharacterBuild) -> Self {
        let l = b.levels;
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let basic = 0.5 + 0.1 * f64::from(l.basic + e3 - 1);
        Self {
            rank: b.eidolons,
            b1: b.traces.b1,
            b2: b.traces.b2,
            break_damage: b.break_damage,
            b3: b.traces.b3,
            basic,
            hit_ratio: basic * 2.4 / 100.,
            final_ratio: basic,
            skill: 0.8 + 0.08 * steps(l.skill + 2 * e3),
            box_ratio: 0.45 + 0.045 * steps(l.ultimate + 2 * e5),
            talent: 0.2 + 0.02 * steps(l.talent + 2 * e5),
            performance: 0.45 + 0.045 * steps(l.elation + e3 + e5),
            max_tier: 2.,
            ..Self::default()
        }
    }
}
fn action(id: &str, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: id.into(),
        kind,
        energy_gain: 0.,
        energy_cost: 0.,
        sp_cost: u8::from(kind == ActionKind::Skill),
        sp_gain: u8::from(id == BASIC),
        effects,
    }
}
fn hit(b: &CharacterBuild, target: Target, ratio: f64, stance: f64, elation: bool) -> Vec<Effect> {
    let element = Element::Imaginary;
    let mut effects = vec![if elation {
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
            attack_type: AttackType::Direct,
            can_crit: true,
            target,
        }
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(Effect::ElementalToughness {
            amount: stance,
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
pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    kit: SilverWolf999,
) -> Result<(), String> {
    if kit.war {
        crate::currency_wars::characters::elation::silver_wolf_999::apply(scene, index, kit);
    }
    let m = &mut scene.mechanics;
    m.silver_wolf_999 = Some((index, kit));
    m.dynamic_ultimate_thresholds
        .insert(b.owner.clone(), (SCORE.into(), ULT_THRESHOLD));
    m.uninterruptible_extra_turns.insert(b.owner.clone());
    m.base_speed.entry(b.owner.clone()).or_insert(110.);
    let trigger = |event, effects| Trigger {
        owner: b.owner.clone(),
        event,
        subject: None,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    };
    let firewall = ModifierDefinition {
        stack_mode: StackMode::ReplaceGlobal,
        max_stacks: 1,
        burn_ratio: None,
        lifetime: Some(crate::modifiers::Lifetime {
            event: BattleEvent::TurnEnd,
            unit: crate::modifiers::TickUnit::Owner,
            ticks: 1,
        }),
        properties: vec![PropertyChange {
            property: Property::Immunity(StatusKind::Control),
            value: n(1.),
        }],
    };
    if m.modifier_definitions
        .insert(FIREWALL.into(), firewall)
        .is_some()
        || m.status_rules.contains_key(FIREWALL)
    {
        return Err(format!("duplicate modifier {FIREWALL}"));
    }
    m.triggers
        .push(trigger(BattleEvent::WaveStart, vec![rules::arm_firewall()]));
    let mut start = vec![];
    if kit.speed > 0. {
        let def = ModifierDefinition {
            stack_mode: StackMode::ReplaceGlobal,
            max_stacks: 1,
            burn_ratio: None,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::SpeedAddedRatio,
                value: n(kit.speed),
            }],
        };
        if m.modifier_definitions.insert(SPEED.into(), def).is_some()
            || m.status_rules.contains_key(SPEED)
        {
            return Err(format!("duplicate modifier {SPEED}"));
        }
        start.push(Effect::AddModifier {
            id: SPEED.into(),
            stacks: n(1.),
            target: Target::SelfUnit,
        });
    }
    if kit.war {
        start.push(rules::gain(60.));
    }
    if !start.is_empty() {
        m.triggers.push(trigger(BattleEvent::BattleStart, start));
    }
    let normal = |target, ratio| {
        let mut hits = hit(b, target, ratio, 10., false);
        hits.push(Effect::Conditional {
            condition: Condition::HasBanger,
            then_effects: hit(b, target, kit.talent, 0., true),
            else_effects: vec![],
        });
        hits
    };
    let mut cast = vec![Effect::GainPunchlines { amount: 5. }];
    cast.extend(normal(Target::AllEnemies, kit.skill));
    let mut actions = vec![
        action(SKILL, ActionKind::Skill, cast),
        action(
            BASIC,
            ActionKind::Basic,
            normal(Target::AbilityTarget, kit.basic),
        ),
        action(ULT, ActionKind::Ultimate, kit.enter()),
        action(ENHANCED_BASIC, ActionKind::Basic, vec![Effect::WolfBarrage]),
        action(ELATION, ActionKind::Elation, vec![rules::gain(15.)]),
        action(
            ENHANCED_ELATION,
            ActionKind::Elation,
            vec![
                rules::reset(),
                Effect::Repeat {
                    count: n(6.),
                    effects: vec![Effect::WithEnemyTargets {
                        selection: EnemyTargetSelection::RandomUniform,
                        effects: hit(b, Target::ContextTarget, kit.performance, 10., true),
                    }],
                },
            ],
        ),
        action(
            BOX,
            ActionKind::FollowUp,
            vec![Effect::WolfBox { technique: false }],
        ),
    ];
    if b.technique {
        actions.push(action(
            TECH,
            ActionKind::FollowUp,
            vec![Effect::WolfBox { technique: true }],
        ));
        m.triggers.push(trigger(
            BattleEvent::WaveStart,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECH.into()),
                target: Target::SelfUnit,
            }],
        ));
    }
    scene.allies[index].actions = actions;
    Ok(())
}
