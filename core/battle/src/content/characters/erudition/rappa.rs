//! 乱破（1317）。结印期间以一次强化普攻完成两段独立选敌和末段群攻。
mod generated_ai;
use crate::{
    content::characters::{
        attack_damage, n, skill_growth_steps as growth,
        support::{grant, revoke, when},
    },
    content::prelude::*,
    elements::Element::Imaginary,
    expression::Expression as Expr,
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{AbilityTarget, AllAllies, AllEnemies, ContextTarget, SelfUnit};

pub(crate) const CHARGE: VariableKey = VariableKey::new(0, "rappa_charge");
pub(crate) const SEAL: ModifierKey = ModifierKey::new("rappa.sealform");
const INK: VariableKey = VariableKey::new(1, "rappa_ink");
const SPENT: VariableKey = VariableKey::new(2, "rappa.spent");
const TEAM: ModifierKey = ModifierKey::new("rappa.speed");
const VULN: ModifierKey = ModifierKey::new("rappa.break_vulnerability");
const BASIC: ActionKey = ActionKey::new("rappa.basic");
const SKILL: ActionKey = ActionKey::new("rappa.skill");
const ULT: ActionKey = ActionKey::new("rappa.ultimate");
const ENHANCED: ActionKey = ActionKey::new("rappa_enhanced_basic");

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

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

pub(crate) fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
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
    };
    let status = (id == VULN).then_some(StatusRule {
        kind: StatusKind::Debuff,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(id.name(), def, status)
        .map_err(|id| format!("conflicting Rappa modifier {id}"))
}

pub(crate) fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, effects: Vec<Effect>) {
    scene.add_trigger(Trigger::new(scene.owner(), event, effects));
}

/// 初始化充能、墨点和本次消耗量，按指定事件登记击破易伤。
pub(crate) fn initialize(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    initial: f64,
    vulnerability: Option<Expr>,
    event: BattleEvent,
) -> Result<(), String> {
    // 前后台共用这三个槽。强化普攻在清空充能前记录消耗量，供后续各段读取。
    for (key, value) in [(CHARGE, initial), (INK, 0.), (SPENT, 0.)] {
        scene.set_variable(key, value)?;
    }
    if b.eidolons >= 4 {
        scene.prepare_ally_speeds();
        define(
            scene,
            TEAM,
            vec![(Property::SpeedAddedRatio, n(0.12))],
            None,
        )?;
    }
    if let Some(value) = vulnerability {
        define(
            scene,
            VULN,
            vec![(Property::BreakVulnerability, value)],
            Some(2),
        )?;
        listen(scene, event, vec![grant(VULN, Target::EventTarget)]);
    }
    Ok(())
}

/// 登记结印提供的击破加成，返回进入结印时执行的效果。
pub(crate) fn seal(
    scene: &mut CharacterSetup<'_>,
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
    define(scene, SEAL, properties, None)?;
    let mut enter = vec![grant(SEAL, SelfUnit)];
    if b.eidolons >= 4 {
        enter.push(grant(TEAM, AllAllies));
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
    attack_damage(Imaginary, target, AttackType::Direct, n(ratio))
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
    pub main_efficiency: f64,
    pub segment_energy: f64,
    pub energy_gain: f64,
    pub splash: f64,
    pub super_break: Option<f64>,
    pub base: f64,
    pub per_charge: f64,
    pub extra_stance: Expr,
    pub reset: Vec<Effect>,
}

/// 读取末段开始前记录的消耗量，末段新获得的充能留给下次攻击。
pub(crate) fn spent() -> Expr {
    SPENT.read()
}

/// 按段组装强化普攻，两次扩散各自选取主目标，群攻沿用本次消耗快照。
pub(crate) fn enhanced(b: &CharacterBuild, spec: Petalblade) -> Action {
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
            effects.push(toughness(
                profile,
                AbilityTarget,
                n(spec.main),
                0.5,
                spec.main_efficiency,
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
        if spec.segment_energy > 0. {
            effects.push(energy(spec.segment_energy));
        }
    }
    // Skill12 收尾锁定本次倍率。Skill13 自身造成的击破留给下一次。
    effects.push(SPENT.set(CHARGE.read()));
    effects.push(CHARGE.set(n(0.)));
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
        energy_gain: spec.energy_gain,
        effects,
    }
}

fn ordinary(b: &CharacterBuild, key: ActionKey, ratio: f64) -> Action {
    let skill = key == SKILL;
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
        id: key.into(),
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

pub(crate) fn automatic(scene: &mut CharacterSetup<'_>, back: bool) {
    let enhanced = ENHANCED;
    scene.register_blast(
        enhanced,
        Imaginary,
        [0, 0, 100],
        back,
        SingleAttackScoring::NeighborWeaknessStrength,
    );
    scene
        .auto_precheck(&[], &[enhanced], !back)
        .retain_segment_target = back;
    if !back {
        let basic = BASIC;
        scene.register_blast(
            basic,
            Imaginary,
            generated_ai::BASIC_WEIGHTS,
            false,
            SingleAttackScoring::WeaknessOnly,
        );
        generated_ai::install(scene, basic, SKILL);
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    }
}

/// 为本体登记动作、秘技与结印的进入和退出条件。
pub(crate) fn install(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    let e6 = b.eidolons >= 6;
    let cap = if e6 { 15. } else { 10. };
    let gain = |amount| {
        CHARGE.set(Expr::Minimum {
            left: n(cap).into(),
            right: add(CHARGE.read(), n(amount)).into(),
        })
    };
    initialize(
        scene,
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
    listen(scene, BattleEvent::Break, on_break);
    if b.technique {
        scene.add_opening(priority::EnterBattle::CharacterBuff, vec![energy(10.)]);
        if let Some(profile) = b.break_damage {
            scene.add_opening(priority::EnterBattle::CharacterDamage, technique(profile));
        }
    }
    automatic(scene, false);
    for id in [BASIC, SKILL, ULT, ENHANCED] {
        if !scene.require_action_modifier(id.name(), SEAL.name(), id == ENHANCED) {
            return Err(format!("conflicting Rappa action {}", id.name()));
        }
    }
    let e3 = 2 * u8::from(b.eidolons >= 3);
    let e5 = u8::from(b.eidolons >= 5);
    let basic = f64::from(b.levels.basic + e5 - 1);
    let skill = growth(b.levels.skill + e3);
    let talent = growth(b.levels.talent + e3);
    let ult = growth(b.levels.ultimate + 2 * e5);
    let mut enter = seal(scene, b, 0.1 + 0.02 * ult)?;
    enter.push(INK.set(n(3.)));
    enter.push(Effect::RequestExtraTurn {
        priority: InsertActionPriority::Chain,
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
    let mut exit = vec![Effect::RemoveModifier {
        id: SEAL.into(),
        target: SelfUnit,
        from_any_source: false,
    }];
    if b.eidolons >= 1 {
        exit.push(energy(20.));
    }
    if b.eidolons >= 4 {
        // 暂不可选的持有者也要在最后一段结算后失去本次强化的加速。
        exit.push(revoke(TEAM));
    }
    let mut reset = Vec::new();
    if e6 {
        reset.push(gain(5.));
    }
    reset.push(INK.set(add(INK.read(), n(-1.))));
    reset.push(when(
        Condition::Compare {
            left: INK.read(),
            comparison: Comparison::Equal,
            right: n(0.),
        },
        exit,
    ));
    let blade = enhanced(
        b,
        Petalblade {
            ratio: 0.6 + 0.08 * basic,
            // 本体二魂直接提高主目标的削韧量。
            main: if b.eidolons >= 2 { 15. } else { 10. },
            main_efficiency: 0.,
            segment_energy: 5.,
            energy_gain: 10.,
            splash: 5.,
            super_break: b.traces.b2.then_some(0.6),
            base: 0.3 + 0.03 * talent,
            per_charge: 0.25 + 0.025 * talent,
            extra_stance: add(n(2.), spent()),
            reset,
        },
    );
    scene.set_actions(vec![
        ordinary(b, SKILL, 0.6 + 0.06 * skill),
        ultimate,
        blade,
        ordinary(b, BASIC, 0.5 + 0.1 * basic),
    ]);
    Ok(())
}
