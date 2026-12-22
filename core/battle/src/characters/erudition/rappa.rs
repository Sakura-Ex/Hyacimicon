//! 4.7 Avatar_Rappa_00_Ability，131701–04、07、08、10、12、18。
use crate::characters::skill_growth_steps as growth;
use crate::{
    elements::{DamageElement, Element::Imaginary},
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

pub(crate) const CHARGE: &str = "rappa_charge";
pub(crate) const SEAL: &str = "rappa.sealform";
const INK: &str = "rappa_ink";
const SPENT: &str = "rappa.spent";
const TEAM: &str = "rappa.speed";
const VULN: &str = "rappa.break_vulnerability";
const BASIC: &str = "rappa.basic";
const SKILL: &str = "rappa.skill";
const ULT: &str = "rappa.ultimate";
const ENHANCED: &str = "rappa_enhanced_basic";

pub(crate) fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

pub(crate) fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

pub(crate) fn add(left: Expr, right: Expr) -> Expr {
    Expr::Add {
        left: left.into(),
        right: right.into(),
    }
}

pub(crate) fn mul(left: Expr, factor: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(factor).into(),
    }
}

pub(crate) fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target: SelfUnit,
        key: key.into(),
        value,
    }
}

pub(crate) fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}

fn remove(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}

pub(crate) fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

pub(crate) fn define(
    m: &mut Mechanics,
    id: &str,
    changes: Vec<(Property, Expr)>,
    turns: Option<u32>,
) -> Result<(), String> {
    let def = ModifierDefinition {
        properties: changes
            .into_iter()
            .map(|(property, value)| PropertyChange { property, value })
            .collect(),
        stack_mode: StackMode::ReplaceBySource,
        max_stacks: 1,
        lifetime: turns.map(|ticks| Lifetime {
            event: BattleEvent::TurnEnd,
            unit: TickUnit::Owner,
            ticks,
        }),
        burn_ratio: None,
    };
    if m.status_rules.contains_key(id) || m.modifier_definitions.insert(id.into(), def).is_some() {
        return Err(format!("conflicting Rappa modifier {id}"));
    }
    Ok(())
}

pub(crate) fn listen(
    m: &mut Mechanics,
    b: &CharacterBuild,
    event: BattleEvent,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        event,
        subject: None,
        action: None,
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    });
}

pub(crate) fn initialize(
    m: &mut Mechanics,
    b: &CharacterBuild,
    initial: f64,
    vulnerability: Option<Expr>,
    event: BattleEvent,
) -> Result<(), String> {
    let vars = m.dynamic_values.entry(b.owner.clone()).or_default();
    for (key, value) in [(CHARGE, initial), (INK, 0.), (SPENT, 0.)] {
        if vars.insert(key.into(), value).is_some() {
            return Err(format!("conflicting Rappa variable {key}"));
        }
    }
    if b.eidolons >= 4 {
        define(m, TEAM, vec![(Property::SpeedAddedRatio, n(0.12))], None)?;
    }
    if let Some(value) = vulnerability {
        define(
            m,
            VULN,
            vec![(Property::BreakVulnerability, value)],
            Some(2),
        )?;
        m.status_rules.insert(
            VULN.into(),
            StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: None,
            },
        );
        listen(m, b, event, vec![apply(VULN, Target::EventTarget)]);
    }
    Ok(())
}

pub(crate) fn seal(
    m: &mut Mechanics,
    b: &CharacterBuild,
    effect: f64,
) -> Result<Vec<Effect>, String> {
    let mut properties = vec![
        (Property::BreakEfficiency, n(0.5)),
        (Property::Bonus(Attribute::BreakEffect), n(effect)),
    ];
    if b.eidolons >= 1 {
        properties.push((Property::Bonus(Attribute::DefenseIgnore), n(0.15)));
    }
    define(m, SEAL, properties, None)?;
    let mut enter = vec![apply(SEAL, SelfUnit)];
    if b.eidolons >= 4 {
        enter.push(apply(TEAM, AllAllies));
    }
    Ok(enter)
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

fn damage(target: Target, ratio: f64) -> Effect {
    Effect::ElementalDamage {
        scale: Scale::Attack,
        ratio: n(ratio),
        flat: n(0.),
        element: DamageElement::Fixed { element: Imaginary },
        attack_type: AttackType::Direct,
        can_crit: true,
        target,
    }
}

fn toughness(
    break_damage: BreakDamage,
    target: Target,
    amount: Expr,
    ignore_weakness: f64,
    efficiency: f64,
    super_break: Option<f64>,
) -> Effect {
    Effect::DynamicElementalToughness {
        amount,
        hits: 1,
        element: Imaginary,
        ignore_weakness,
        efficiency,
        super_break,
        break_damage,
        target,
    }
}

fn extra(break_damage: BreakDamage, target: Target, ratio: Expr) -> Effect {
    Effect::AdditionalBreakDamage {
        element: Imaginary,
        ratio,
        target,
        break_damage,
    }
}

pub(crate) struct Petalblade {
    pub ratio: f64,
    pub main: f64,
    pub splash: f64,
    pub super_break: Option<f64>,
    pub base: f64,
    pub per_charge: f64,
    pub extra_stance: Expr,
    pub reset: Vec<Effect>,
}

pub(crate) fn spent() -> Expr {
    var(SPENT)
}

pub(crate) fn enhanced(b: &CharacterBuild, spec: Petalblade, back: bool) -> Action {
    let mut effects = Vec::new();
    for segment in 0..2 {
        if segment == 1 {
            effects.push(Effect::SelectNextEnemy {
                target: Target::EnemyLowestHp,
            });
        }
        effects.push(damage(AbilityTarget, spec.ratio));
        let mut splash = vec![damage(ContextTarget, spec.ratio * 0.5)];
        if let Some(profile) = b.break_damage {
            // 本体二魂乘 StanceValue，后台 Rank02_StanceUp 加到本击的击破效率。
            let main = spec.main * if !back && b.eidolons >= 2 { 1.5 } else { 1. };
            effects.push(toughness(
                profile,
                AbilityTarget,
                n(main),
                0.5,
                if back && b.eidolons >= 2 { 0.5 } else { 0. },
                spec.super_break,
            ));
            splash.push(toughness(
                profile,
                ContextTarget,
                n(spec.splash),
                0.5,
                0.,
                spec.super_break,
            ));
        }
        effects.push(area(TargetArea::Splash, splash));
        if !back {
            effects.push(energy(5.));
        }
    }
    // Skill12 收尾锁定本次倍率。Skill13 自身造成的击破留给下一次。
    effects.push(set(SPENT, var(CHARGE)));
    effects.push(set(CHARGE, n(0.)));
    effects.push(damage(AllEnemies, spec.ratio));
    if let Some(profile) = b.break_damage {
        effects.push(toughness(
            profile,
            AllEnemies,
            n(5.),
            0.5,
            0.,
            spec.super_break,
        ));
        effects.push(extra(
            profile,
            AllEnemies,
            add(n(spec.base), mul(spent(), spec.per_charge)),
        ));
        effects.push(toughness(
            profile,
            AllEnemies,
            spec.extra_stance,
            1.,
            0.,
            spec.super_break,
        ));
    }
    effects.push(Effect::AttackFinish);
    effects.extend(spec.reset);
    Action {
        id: ENHANCED.into(),
        kind: ActionKind::Basic,
        sp_gain: 0,
        sp_cost: 0,
        energy_cost: 0.,
        energy_gain: if back { 0. } else { 10. },
        effects,
    }
}

fn ordinary(b: &CharacterBuild, skill: bool, ratio: f64) -> Action {
    let target = if skill { AllEnemies } else { AbilityTarget };
    let mut effects = Vec::new();
    for _ in 0..2 {
        effects.push(damage(target, ratio * 0.5));
        if let Some(profile) = b.break_damage {
            effects.push(toughness(profile, target, n(5.), 0., 0., None));
        }
    }
    effects.push(Effect::AttackFinish);
    Action {
        id: if skill { SKILL } else { BASIC }.into(),
        kind: if skill {
            ActionKind::Skill
        } else {
            ActionKind::Basic
        },
        sp_gain: if skill { 0 } else { 1 },
        sp_cost: if skill { 1 } else { 0 },
        energy_cost: 0.,
        energy_gain: if skill { 30. } else { 20. },
        effects,
    }
}

fn vulnerability() -> Expr {
    let attack = Expr::Attribute {
        stat: Attribute::Attack,
        read: Read::Total,
    };
    let steps = Expr::Floor {
        value: mul(add(attack, n(-2400.)), 0.01).into(),
    };
    let positive = Expr::Maximum {
        left: n(0.).into(),
        right: steps.into(),
    };
    let capped = Expr::Minimum {
        left: n(8.).into(),
        right: positive.into(),
    };
    add(n(0.02), mul(capped, 0.01))
}

fn technique(profile: BreakDamage) -> Vec<Effect> {
    vec![
        energy(10.),
        toughness(profile, AllEnemies, n(30.), 1., 0., None),
        area(
            TargetArea::All,
            vec![
                extra(profile, ContextTarget, n(2.)),
                area(
                    TargetArea::ContextSplash,
                    vec![extra(profile, ContextTarget, n(1.8))],
                ),
            ],
        ),
    ]
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
) -> Result<(), String> {
    let m = &mut scene.mechanics;
    let e6 = b.eidolons >= 6;
    let cap = if e6 { 15. } else { 10. };
    let gain = |amount| {
        set(
            CHARGE,
            Expr::Minimum {
                left: n(cap).into(),
                right: add(var(CHARGE), n(amount)).into(),
            },
        )
    };
    initialize(
        m,
        b,
        if e6 { 5. } else { 0. },
        b.traces.b3.then(vulnerability),
        BattleEvent::BeforeBreak,
    )?;
    let mut on_break = vec![gain(1.)];
    if b.traces.b1 {
        on_break.push(when(
            Condition::EventTargetElite,
            vec![gain(1.), energy(10.)],
        ));
    }
    listen(m, b, BattleEvent::Break, on_break);
    if b.technique {
        let opening = b
            .break_damage
            .map(technique)
            .unwrap_or_else(|| vec![energy(10.)]);
        listen(m, b, BattleEvent::BattleStart, opening);
    }
    let requirements = m
        .action_modifier_requirements
        .entry(b.owner.clone())
        .or_default();
    for id in [BASIC, SKILL, ULT, ENHANCED] {
        if requirements
            .insert(id.into(), (SEAL.into(), id == ENHANCED))
            .is_some()
        {
            return Err(format!("conflicting Rappa action {id}"));
        }
    }
    let e3 = 2 * u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let basic = f64::from(b.levels.basic + e5 - 1);
    let skill = growth(b.levels.skill + e3);
    let talent = growth(b.levels.talent + e3);
    let ult = growth(b.levels.ultimate + 2 * e5);
    let mut enter = seal(m, b, 0.1 + 0.02 * ult)?;
    enter.push(set(INK, n(3.)));
    enter.push(Effect::Request {
        kind: RequestKind::ExtraTurn,
        action: None,
        target: SelfUnit,
    });
    let ultimate = Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        sp_gain: 0,
        sp_cost: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects: enter,
    };
    let mut exit = vec![remove(SEAL, SelfUnit)];
    if b.eidolons >= 1 {
        exit.push(energy(20.));
    }
    if b.eidolons >= 4 {
        exit.push(remove(TEAM, AllAllies));
    }
    let mut reset = Vec::new();
    if e6 {
        reset.push(gain(5.));
    }
    reset.push(set(INK, add(var(INK), n(-1.))));
    reset.push(when(
        Condition::Compare {
            left: var(INK),
            comparison: Comparison::Equal,
            right: n(0.),
        },
        exit,
    ));
    let blade = enhanced(
        b,
        Petalblade {
            ratio: 0.6 + 0.08 * basic,
            main: 10.,
            splash: 5.,
            super_break: b.traces.b2.then_some(0.6),
            base: 0.3 + 0.03 * talent,
            per_charge: 0.25 + 0.025 * talent,
            extra_stance: add(n(2.), spent()),
            reset,
        },
        false,
    );
    scene.allies[index].actions = vec![
        ordinary(b, true, 0.6 + 0.06 * skill),
        ultimate,
        blade,
        ordinary(b, false, 0.5 + 0.1 * basic),
    ];
    Ok(())
}
