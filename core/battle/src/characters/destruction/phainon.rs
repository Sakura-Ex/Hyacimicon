//! 4.7 Avatar_Phainon_00_Ability、AvatarSkillConfig 140801–11、AvatarRankConfig 140801–06。
//! 专属终结技资源负责火种扣费和溢出保留。
mod actions;
mod khaslana;
mod talent;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

pub(crate) const BURNING: &str = "phainon.burning";
const OVERFLOW: &str = "phainon.cyrene_overflow";
const CYRENE_RENEWAL: &str = "phainon.cyrene_renewal";
const FORM: &str = "phainon.form";
const SCOURGE: &str = "phainon.scourge";
const SPENT: &str = "phainon.spent";
const B2_USED: &str = "phainon.b2_used";
const REMAINING: &str = "phainon.remaining";
const ENEMIES: &str = "phainon.enemies";
const STACKS: &str = "phainon.fury";
const ATTACKED: &str = "phainon.attacked";
const GUARD: &str = "phainon.guard";
const RAIN: &str = "phainon.rain";
const TOTAL: &str = "phainon.rain_damage";
const BASIC: &str = "phainon.enhanced_basic";
const FINISHER: &str = "phainon.finisher";
const COUNTER: &str = "phainon.counter";
const TECHNIQUE: &str = "phainon.technique";
const SPEED: &str = "phainon.speed";
const CRIT: &str = "phainon.talent";
const E1: &str = "phainon.e1";
const B2: &str = "phainon.b2";
const B3: &str = "phainon.b3";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn add(a: Expr, b: Expr) -> Expr {
    Expr::Add {
        left: a.into(),
        right: b.into(),
    }
}
fn mul(a: Expr, b: Expr) -> Expr {
    Expr::Multiply {
        left: a.into(),
        right: b.into(),
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn gain(amount: Expr) -> Effect {
    set(
        SCOURGE,
        Expr::Minimum {
            left: n(7.).into(),
            right: add(var(SCOURGE), amount).into(),
        },
    )
}
fn flame(points: f64) -> Effect {
    Effect::UltimateResource {
        amount: n(points),
        target: SelfUnit,
    }
}
fn apply(id: &str) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target: SelfUnit,
    }
}
fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SelfUnit,
    }
}
fn has(id: &str) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target: SelfUnit,
    }
}
fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: condition.into(),
    }
}
fn at_least(key: &str, value: f64) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison: Comparison::GreaterEqual,
        right: n(value),
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn request(action: &str) -> Effect {
    Effect::Request {
        kind: RequestKind::FollowUp,
        action: Some(action.into()),
        target: SelfUnit,
    }
}
fn count_enemies() -> Vec<Effect> {
    vec![
        set(ENEMIES, n(0.)),
        Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![set(ENEMIES, add(var(ENEMIES), n(1.)))],
        },
    ]
}

fn growth(level: u8) -> f64 {
    let steps = level - 1;
    1. + 0.1 * f64::from(steps) + 0.025 * f64::from(steps.saturating_sub(5).min(4))
}

pub(crate) fn form_speed_ratio(input: &CharacterBuild) -> f64 {
    if input.eidolons >= 1 {
        0.66
    } else {
        0.60
    }
}

/// 额外速度的继承比例由形态入口指定，基础速度仍按星魂计算。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    speed_bonus_ratio: f64,
) -> Result<(), String> {
    // 变身结束的团队加速按每位接受者自己的速度白值计算。
    let base = scene.ensure_base_speed(94.);
    scene.prepare_ally_speeds(false);
    scene.prepare_memosprite_speeds();
    if scene.has_ultimate_resource() || scene.has_transformation() {
        return Err(format!(
            "conflicting Phainon resources for {:?}",
            scene.owner()
        ));
    }
    for key in [
        SCOURGE,
        SPENT,
        REMAINING,
        ENEMIES,
        STACKS,
        TOTAL,
        B2_USED,
        ATTACKED,
        CYRENE_RENEWAL,
    ] {
        if scene.set_value(key.into(), 0.).is_some() {
            return Err(format!("conflicting Phainon variable {key:?}"));
        }
    }
    scene.register_resource(ResourceDefinition::paid(
        scene.unit().initial_energy,
        if input.eidolons >= 6 { f64::MAX } else { 15. },
        12.,
    ))?;
    scene.set_initial_energy(0.);
    talent::install(scene, input)?;
    scene.set_actions(actions::build(input));
    khaslana::install(scene, input, base, speed_bonus_ratio)
}

// 在双方均已组装后绑定。单独启用续期条件的场景仍使用原有变身规则。
pub(crate) fn link_blessing(links: &mut TeamLinkSetup<'_>) {
    if !links.has_modifier(BURNING) {
        return;
    }
    links.on_transformation_with_value(CYRENE_RENEWAL, || {
        when(at_least(CYRENE_RENEWAL, 1.), vec![apply(BURNING)])
    });
}

/// 祝福由本体或变身实体执行。装配端按实际受祝福者绑定监听和事件主体。
pub(crate) struct BlessingTrigger {
    pub(crate) transformed: bool,
    pub(crate) event: BattleEvent,
    pub(crate) action: Option<&'static str>,
    pub(crate) effects: Vec<Effect>,
}

// 1141521。变身实体继承本体变量，扣费后的火种余额即为本次溢出。
pub(crate) fn blessing(scale: f64) -> (ModifierDefinition, [BlessingTrigger; 4]) {
    use crate::mechanics::attributes::Attribute;
    let definition = ModifierDefinition {
        stack_mode: StackMode::ReplaceGlobal,
        max_stacks: 1,
        lifetime: None,
        properties: vec![
            PropertyChange {
                property: Property::Bonus(Attribute::CritRate),
                value: n(0.08 * scale),
            },
            PropertyChange {
                property: Property::Snapshot {
                    target: Attribute::CritDamage,
                    layer: crate::mechanics::attributes::Layer::Extra,
                },
                value: mul(var(OVERFLOW), n(0.06 * scale)),
            },
        ],
        burn_ratio: None,
    };
    let listen = |transformed, event, action, effects| BlessingTrigger {
        transformed,
        event,
        action,
        effects: vec![when(at_least(CYRENE_RENEWAL, 1.), effects)],
    };
    let overflow = listen(
        false,
        BattleEvent::ActionStart,
        Some("phainon.ultimate"),
        vec![set(
            OVERFLOW,
            Expr::Minimum {
                left: n(6.).into(),
                right: Expr::TargetUltimateResource { target: SelfUnit }.into(),
            },
        )],
    );
    // 自然耗尽时，最终一击的 ActionEnd 早于引擎续期判定。
    let finisher = listen(
        true,
        BattleEvent::ActionEnd,
        Some(FINISHER),
        vec![when(not(at_least(REMAINING, 1.)), vec![gain(n(4.))])],
    );
    let extra_turn = listen(
        true,
        BattleEvent::ExtraTurnStart,
        None,
        vec![Effect::ConsumeHp {
            cost: HpCost::Current { ratio: 0.15 },
            minimum_hp: 1.,
            target: SelfUnit,
        }],
    );
    let attack = listen(
        true,
        BattleEvent::AttackCompleted,
        None,
        vec![Effect::Repeat {
            count: n(5.),
            effects: vec![Effect::AdditionalDamage {
                from_context: false,
                scale: Scale::Attack,
                ratio: n(0.05 * scale),
                flat: n(0.),
                element: DamageElement::Fixed {
                    element: Element::Fire,
                },
                attack_type: AttackType::Pursued,
                can_crit: true,
                target: Target::EnemyRandomUniform,
                counts_as_hit: false,
            }],
        }],
    );
    (definition, [overflow, finisher, extra_turn, attack])
}
