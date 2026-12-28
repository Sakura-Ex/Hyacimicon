//! 4.8.0（1d1c113d0）Avatar_Phainon_00_Ability、AvatarSkillConfig 140801–11、AvatarRankConfig 140801–06。
//! 专属终结技资源负责火种扣费和溢出保留。
mod actions;
mod generated_ai;
mod khaslana;
mod talent;
use crate::{
    content::characters::n,
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

const BURNING_KEY: ModifierKey = ModifierKey::new("phainon.burning");
/// 昔涟装配接口按场景名称登记祝福。
pub(crate) const BURNING: &str = BURNING_KEY.name();
const OVERFLOW: VariableKey = VariableKey::new(9, "phainon.cyrene_overflow");
const CYRENE_RENEWAL: VariableKey = VariableKey::new(8, "phainon.cyrene_renewal");
const FORM: ModifierKey = ModifierKey::new("phainon.form");
const SCOURGE: VariableKey = VariableKey::new(0, "phainon.scourge");
const SPENT: VariableKey = VariableKey::new(1, "phainon.spent");
const B2_USED: VariableKey = VariableKey::new(6, "phainon.b2_used");
const REMAINING: VariableKey = VariableKey::new(2, "phainon.remaining");
const ENEMIES: VariableKey = VariableKey::new(3, "phainon.enemies");
const STACKS: VariableKey = VariableKey::new(4, "phainon.fury");
const ATTACKED: VariableKey = VariableKey::new(7, "phainon.attacked");
const GUARD: ModifierKey = ModifierKey::new("phainon.guard");
const RAIN: ActionKey = ActionKey::new("phainon.rain");
const TOTAL: VariableKey = VariableKey::new(5, "phainon.rain_damage");
const BASIC: ActionKey = ActionKey::new("phainon.enhanced_basic");
const FINISHER: ActionKey = ActionKey::new("phainon.finisher");
const COUNTER: ActionKey = ActionKey::new("phainon.counter");
const TECHNIQUE: ActionKey = ActionKey::new("phainon.technique");
const SPEED: ModifierKey = ModifierKey::new("phainon.speed");
const CRIT: ModifierKey = ModifierKey::new("phainon.talent");
const E1: ModifierKey = ModifierKey::new("phainon.e1");
const B2: ModifierKey = ModifierKey::new("phainon.b2");
const B3: ModifierKey = ModifierKey::new("phainon.b3");

/// 只写入临时实体。致命退场与昔涟的自然续期互斥。
const LIMBO: VariableKey = VariableKey::new(12, "phainon.limbo");
const NORMAL: ActionKey = ActionKey::new("phainon.basic");
const SKILL: ActionKey = ActionKey::new("phainon.skill");
pub(crate) const ULTIMATE: ActionKey = ActionKey::new("phainon.ultimate");
const GUARD_ACTION: ActionKey = ActionKey::new("phainon.guard");
/// 队友一次施技内首次回能才额外提供火种。
const ENERGY_READY: VariableKey = VariableKey::new(10, "phainon.energy_ready");

/// 临时形态按实体 ID 建场，继承本体的变量值。形态动作和共用祝福按名称访问这些值。
fn var(key: VariableKey) -> Expr {
    key.read()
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
fn set(key: VariableKey, value: Expr) -> Effect {
    key.set(value)
}
fn scourge_after_gain(current: Expr, amount: Expr) -> Expr {
    Expr::Minimum {
        left: n(7.).into(),
        right: add(current, amount).into(),
    }
}
fn gain(amount: Expr) -> Effect {
    set(SCOURGE, scourge_after_gain(var(SCOURGE), amount))
}
fn flame(points: f64) -> Effect {
    Effect::UltimateResource {
        amount: n(points),
        target: SelfUnit,
    }
}
fn apply(id: ModifierKey) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: n(1.),
        target: SelfUnit,
    }
}
fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SelfUnit,
    }
}
fn has(id: ModifierKey) -> Condition {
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
fn at_least(left: Expr, value: f64) -> Condition {
    Condition::Compare {
        left,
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
fn request(action: ActionKey) -> Effect {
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
    1. + 0.1 * crate::content::characters::skill_growth_steps(level)
}

/// 倒计时基础速度比例，一魂的击杀加速由变身规则另外计算。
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
    scene.prepare_ally_speeds();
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
        OVERFLOW,
        ENERGY_READY,
        LIMBO,
    ] {
        scene.set_form_variable(key, 0.)?;
    }
    scene.register_resource(ResourceDefinition::paid(
        scene.unit().initial_energy,
        if input.eidolons >= 6 { f64::MAX } else { 15. },
        12.,
    ))?;
    scene.set_initial_energy(0.);
    talent::install(scene, input)?;
    generated_ai::install(scene, NORMAL, SKILL, Element::Physical);
    scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    scene.set_actions(actions::build(input));
    khaslana::install(scene, input, base, speed_bonus_ratio)
}

/// 双方组装后把祝福绑定到变身入场。自然续期沿用同一实体及其增益。
pub(crate) fn link_blessing(links: &mut TeamLinkSetup<'_>) {
    if !links.has_modifier(BURNING) {
        return;
    }
    links.on_transformation_with_value(CYRENE_RENEWAL.name(), || {
        when(at_least(var(CYRENE_RENEWAL), 1.), vec![apply(BURNING_KEY)])
    });
}

/// 祝福由本体或变身实体执行。装配端按实际受祝福者绑定监听和事件主体。
pub(crate) struct BlessingTrigger {
    pub(crate) transformed: bool,
    pub(crate) event: BattleEvent,
    pub(crate) action: Option<&'static str>,
    pub(crate) effects: Vec<Effect>,
}

/// 1141521。变身实体继承本体变量，扣费后的火种余额即为本次溢出。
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
    };
    let listen = |transformed, event, action: Option<ActionKey>, effects| {
        let renewal = if transformed {
            var(CYRENE_RENEWAL)
        } else {
            CYRENE_RENEWAL.read()
        };
        BlessingTrigger {
            transformed,
            event,
            action: action.map(ActionKey::name),
            effects: vec![when(at_least(renewal, 1.), effects)],
        }
    };
    let overflow = listen(
        false,
        BattleEvent::ActionStart,
        Some(ULTIMATE),
        vec![OVERFLOW.set(Expr::Minimum {
            left: n(6.).into(),
            right: Expr::TargetUltimateResource { target: SelfUnit }.into(),
        })],
    );
    // 自然耗尽时，最终一击的 ActionEnd 早于引擎续期判定。
    let finisher = listen(
        true,
        BattleEvent::ActionEnd,
        Some(FINISHER),
        vec![when(
            talent::all(vec![
                not(at_least(var(REMAINING), 1.)),
                not(at_least(var(LIMBO), 1.)),
            ]),
            vec![gain(n(4.))],
        )],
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
