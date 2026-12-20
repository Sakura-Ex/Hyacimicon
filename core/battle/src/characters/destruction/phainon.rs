//! 4.7 Avatar_Phainon_00_Ability、AvatarSkillConfig 140801–11、AvatarRankConfig 140801–06。
//! 1408029901–04 替换玩法被动。专属终结技资源负责火种扣费和溢出保留。
mod actions;
mod talent;
use crate::{
    elements::{DamageElement, Element},
    expression::Expression as Expr,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, ContextTarget, SelfUnit};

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

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    war: bool,
) -> Result<(), String> {
    let m = &mut scene.mechanics;
    let owner = &input.owner;
    // 变身结束的团队加速按每位接受者自己的速度白值计算。
    let base = *m.base_speed.entry(owner.clone()).or_insert(94.);
    for ally in scene
        .allies
        .iter()
        .chain(m.memosprites.iter().map(|s| &s.unit))
    {
        m.base_speed
            .entry(ally.id.clone())
            .or_insert(ally.stats.speed);
    }
    let unit = &mut scene.allies[index];
    if m.ultimate_resources.contains_key(owner) || m.transformations.contains_key(owner) {
        return Err(format!("conflicting Phainon resources for {owner:?}"));
    }
    let vars = m.dynamic_values.entry(owner.clone()).or_default();
    for key in [
        SCOURGE, SPENT, REMAINING, ENEMIES, STACKS, TOTAL, B2_USED, ATTACKED,
    ] {
        if vars.insert(key.into(), 0.).is_some() {
            return Err(format!("conflicting Phainon variable {key:?}"));
        }
    }
    m.ultimate_resources.insert(
        owner.clone(),
        UltimateResource {
            initial: unit.initial_energy,
            maximum: if input.eidolons >= 6 { f64::MAX } else { 15. },
            cost: 12.,
        },
    );
    unit.initial_energy = 0.;
    talent::install(m, input)?;
    unit.actions = actions::build(input);
    let mut end_effects = vec![
        remove(GUARD),
        remove(FORM),
        set(STACKS, n(0.)),
        Effect::AddModifier {
            id: SPEED.into(),
            stacks: n(1.),
            target: Target::AllAllies,
        },
    ];
    if input.traces.b1 {
        end_effects.push(flame(3.));
    }
    if input.traces.b3 {
        end_effects.push(apply(B3));
    }
    // AvatarPromotionConfig 1408。玩法被动还会继承速度增幅。
    let e1 = input.eidolons >= 1;
    let ratio = if e1 { 0.66 } else { 0.60 };
    m.transformations.insert(
        owner.clone(),
        Transformation {
            modifier: FORM.into(),
            turns: 8,
            speed: base * ratio,
            speed_increment: if e1 { base * 0.015 } else { 0. },
            speed_cap: if e1 { base * 0.84 } else { base * ratio },
            speed_bonus_ratio: if war { ratio } else { 0. },
            weakness: Element::Physical,
            actions: vec![
                (RAIN.into(), vec![at_least(SCOURGE, 4.)]),
                (GUARD.into(), vec![at_least(ENEMIES, 3.)]),
                (BASIC.into(), vec![]),
            ],
            required: [(RAIN.into(), vec![at_least(SCOURGE, 1.)])].into(),
            finisher: FINISHER.into(),
            end_effects,
            lethal_heal: 0.25,
            remaining_resource: REMAINING.into(),
        },
    );
    Ok(())
}
