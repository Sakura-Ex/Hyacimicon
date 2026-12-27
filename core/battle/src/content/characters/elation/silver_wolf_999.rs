//! 银狼 LV.999 的动作与规则。隐藏分、变身回合和跨波续射进度分别绑定到参演者。
pub(crate) mod assembly;
mod generated_ai;
use crate::{
    content::characters::{attack_damage, attack_toughness, n, skill_growth_steps as steps},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
mod damage;
mod rules;
mod runtime;

#[derive(Clone, Copy, PartialEq, Eq)]
/// 决定本次开盒所用的伤害倍率与抽奖方式。
enum BoxSource {
    Technique,
    EnhancedBasic,
    FollowUp,
}

#[derive(Clone, Copy, PartialEq, Eq)]
/// 按当前战技点与隐藏分加权抽取的单次奖励。
enum BoxReward {
    TrueDamage,
    SkillPoints,
    Punchlines,
}

pub(crate) const BASIC: ActionKey = ActionKey::new("silver_wolf_999/basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("silver_wolf_999/skill");
pub(crate) const ULT: ActionKey = ActionKey::new("silver_wolf_999/ultimate");
pub(crate) const TECH: ActionKey = ActionKey::new("silver_wolf_999/technique");
pub(crate) const ELATION: ActionKey = ActionKey::new("silver_wolf_999/elation");
pub(crate) const ENHANCED_ELATION: ActionKey = ActionKey::new("silver_wolf_999/enhanced_elation");
pub(crate) const ENHANCED_BASIC: ActionKey = ActionKey::new("silver_wolf_999/enhanced_basic");
pub(crate) const BOX: ActionKey = ActionKey::new("silver_wolf_999/box");
pub(crate) const SCORE: &str = "silver_wolf_999/score";
pub(crate) const ULT_THRESHOLD: f64 = 60.;
pub(crate) const REMAIN: &str = "silver_wolf_999/remain";
pub(crate) const CHANCE: &str = "silver_wolf_999/chance";
pub(crate) const HITS: &str = "silver_wolf_999/hits";
pub(crate) const BOXES: &str = "silver_wolf_999/boxes";
pub(crate) const RESUME: &str = "silver_wolf_999/resume";
pub(crate) const FIREWALL: ModifierKey = ModifierKey::new("silver_wolf_999/firewall");
const SPEED: ModifierKey = ModifierKey::new("silver_wolf_999/speed");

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
    pub(crate) preserve_extra_turns: bool,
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
fn action(id: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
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
        attack_damage(element, target, AttackType::Direct, n(ratio))
    }];
    if let Some(break_damage) = b.break_damage.filter(|_| stance > 0.) {
        effects.push(attack_toughness(element, target, stance, break_damage));
    }
    effects
}
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    kit: SilverWolf999,
    opening_score: Option<f64>,
) -> Result<(), String> {
    scene.register_resource(ResourceDefinition {
        initial: 0.,
        maximum: 300.,
        promoted_maximum: Some(360.),
        threshold: ULT_THRESHOLD,
        cost: None,
        dynamic_key: Some(SCORE.into()),
    })?;
    scene.register_silver_wolf_999(kit)?;
    scene.ensure_base_speed(110.);

    let firewall = ModifierDefinition {
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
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
    scene
        .register_modifier(FIREWALL.name(), firewall, None)
        .map_err(|id| format!("duplicate modifier {id}"))?;
    scene.add_wave_opening(
        priority::EnterBattle::GlobalBuff,
        vec![rules::arm_firewall()],
    );
    let mut start = vec![];
    if kit.speed > 0. {
        let def = ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![PropertyChange {
                property: Property::SpeedAddedRatio,
                value: n(kit.speed),
            }],
        };
        scene
            .register_modifier(SPEED.name(), def, None)
            .map_err(|id| format!("duplicate modifier {id}"))?;
        start.push(Effect::AddModifier {
            id: SPEED.into(),
            stacks: n(1.),
            target: Target::SelfUnit,
        });
    }
    if let Some(score) = opening_score {
        start.push(rules::gain(score));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, start);
    // Skill02 一点时为 55 + 50，已超过普攻固定的 100 分。
    let basic = BASIC;
    generated_ai::install(scene, basic, SKILL, Element::Imaginary);

    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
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
        action(ULT, ActionKind::Ultimate, rules::Transformation::enter(kit)),
        action(
            ENHANCED_BASIC,
            ActionKind::Basic,
            vec![Effect::PerformerSequence],
        ),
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
            vec![Effect::PerformerArea { technique: false }],
        ),
    ];
    if b.technique {
        actions.push(action(
            TECH,
            ActionKind::FollowUp,
            vec![Effect::PerformerArea { technique: true }],
        ));
        scene.add_wave_opening(
            priority::EnterBattle::CharacterInsert,
            vec![Effect::Request {
                kind: RequestKind::FollowUp,
                action: Some(TECH.into()),
                target: Target::SelfUnit,
            }],
        );
        scene.set_insert_ability_priority(TECH.name(), InsertAbilityPriority::Attack);
    }
    scene.set_actions(actions);
    scene.set_insert_ability_priority(BOX.name(), InsertAbilityPriority::Attack);
    scene.register_performer(ELATION.name(), 999)
}
