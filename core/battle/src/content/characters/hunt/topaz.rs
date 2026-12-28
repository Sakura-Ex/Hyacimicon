//! 托帕提供战技和终结技，账账持有独立行动轴。两种攻击入口共用负债证明和强化次数。
mod generated_ai;
// 4.8.0 @1d1c113d0，Avatar_Topaz_00_Ability 与 GridFight/4.7 同名技能及战斗事件。
use crate::{
    content::characters::{attack_hit, n, skill_growth_steps as growth, support::*},
    content::prelude::*,
    elements::Element,
    expression::Expression as Expr,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("topaz.basic");
const SKILL: ActionKey = ActionKey::new("topaz.skill");
const ULTIMATE: ActionKey = ActionKey::new("topaz.ultimate");
const NUMBY: ActionKey = ActionKey::new("topaz.numby");
const DEBT: ModifierKey = ModifierKey::new("topaz.debt");
const ENFORCED: ModifierKey = ModifierKey::new("topaz.enforced");
const ENHANCED: ModifierKey = ModifierKey::new("topaz.enhanced");
const PASSIVE: ModifierKey = ModifierKey::new("topaz.passive");
const TECHNIQUE: ModifierKey = ModifierKey::new("topaz.technique");
const CHARGES: VariableKey = VariableKey::new(0, "topaz.charges");

/// 按技能等级和站位确定的倍率。溅射倍率按单个相邻目标计算。
pub(crate) struct Rates {
    pub(crate) basic: f64,
    pub(crate) skill: f64,
    pub(crate) talent: f64,
    pub(crate) ultimate: f64,
    pub(crate) crit: f64,
    pub(crate) splash: f64,
    pub(crate) vulnerability: f64,
    pub(crate) follow_up: f64,
    pub(crate) speed: f64,
}

impl Rates {
    pub(crate) fn new(b: &CharacterBuild) -> Self {
        let e3 = u8::from(b.eidolons >= 3);
        let e5 = u8::from(b.eidolons >= 5);
        let skill = growth(b.levels.skill + 2 * e3);
        let ult = growth(b.levels.ultimate + 2 * e5);
        Self {
            basic: 0.5 + 0.1 * f64::from(b.levels.basic + e3 - 1),
            skill: 0.75 + 0.075 * skill,
            talent: 0.75 + 0.075 * growth(b.levels.talent + 2 * e5),
            ultimate: 0.75 + 0.075 * ult,
            crit: 0.125 + 0.0125 * ult,
            splash: 0.,
            vulnerability: 0.,
            follow_up: 0.25 + 0.025 * skill,
            speed: 80.,
        }
    }
}

fn owned(target: Target) -> Condition {
    Condition::OwnerHasModifier {
        id: DEBT.into(),
        target,
    }
}

fn not(condition: Condition) -> Condition {
    Condition::Not {
        condition: Box::new(condition),
    }
}

fn charged() -> Condition {
    Condition::Compare {
        left: CHARGES.read(),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

/// 切换负债证明时清除旧目标的被执行层数，再次选择原目标则保留层数。
fn mark(b: &CharacterBuild, target: Target) -> Effect {
    let mut effects = vec![revoke(DEBT)];
    if b.eidolons >= 1 {
        effects.push(revoke(ENFORCED));
    }
    effects.push(grant(DEBT, target));
    // 重新命中原目标保留被执行层数。换目标或补标时按施加者撤销旧标记。
    when(
        not(owned(if target == AbilityTarget {
            AbilityTarget
        } else {
            AllEnemies
        })),
        effects,
    )
}

fn register(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    properties: Vec<PropertyChange>,
    debuff: bool,
) -> Result<(), String> {
    let stack = key == ENFORCED;
    scene
        .register_modifier(
            key.name(),
            ModifierDefinition {
                stack_mode: if stack {
                    StackMode::AddBySource
                } else {
                    StackMode::ReplaceBySource
                },
                max_stacks: if stack { 2 } else { 1 },
                lifetime: None,
                properties,
            },
            debuff.then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: false,
                chance: None,
            }),
        )
        .map_err(|id| format!("conflicting Topaz modifier {id}"))
}

fn advance() -> Effect {
    Effect::AdvanceAxes {
        target: SelfUnit,
        scope: AxisScope::Summons,
        fraction: 0.5,
    }
}

/// 在波次开始、队友回合或行动开始时补标。按攻击组分别结算追击和强化期间的额外拉条。
fn debt(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: &Rates,
    back: bool,
) -> Result<(), String> {
    let mut properties = vec![change(Property::InsertVulnerability, r.follow_up)];
    if r.vulnerability > 0. {
        properties.push(change(Property::Vulnerability, r.vulnerability));
    }
    register(scene, DEBT, properties, true)?;
    let mut cleanup = vec![revoke(DEBT)];
    if b.eidolons >= 1 {
        register(
            scene,
            ENFORCED,
            vec![change(Property::InsertCritDamageTaken, 0.25)],
            true,
        )?;
        cleanup.push(revoke(ENFORCED));
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::BeforeGroupHit,
            vec![when(
                Condition::All {
                    conditions: vec![Condition::IncomingFollowUp, owned(EventTarget)],
                },
                vec![grant(ENFORCED, EventTarget)],
            )],
        ));
    }
    scene.add_trigger(Trigger {
        subject: Some(b.owner.into()),
        ..Trigger::new(b.owner, BattleEvent::Death, cleanup)
    });
    let refill = when(
        Condition::HasSelectableEnemy,
        vec![mark(b, Target::EnemyRandomUniform)],
    );
    scene.add_wave_opening(priority::EnterBattle::CharacterBuff, vec![refill.clone()]);
    for event in [BattleEvent::TurnStart, BattleEvent::ActionStart] {
        scene.add_trigger(Trigger::new(
            b.owner,
            event,
            vec![when(
                Condition::AlliedSource { row: None },
                vec![refill.clone()],
            )],
        ));
    }
    // 两个命中标志独立清算。强化战技和解锁第一行迹的普攻可同时推进两次。
    let hit = |follow_up| Condition::GroupHitOwnedModifier {
        id: DEBT.into(),
        follow_up,
    };
    let mut after = vec![when(hit(true), vec![advance()])];
    if !back {
        after.push(when(
            Condition::All {
                conditions: vec![charged(), hit(false)],
            },
            vec![advance()],
        ));
    }
    scene.add_trigger(Trigger::new(
        b.owner,
        BattleEvent::AfterAttack,
        vec![when(not(Condition::OwnSummonTurn), after)],
    ));
    if b.eidolons >= 4 {
        scene.add_trigger(Trigger::new(
            b.owner,
            BattleEvent::TurnStart,
            vec![when(
                Condition::OwnSummonTurn,
                vec![Effect::AdvanceAxes {
                    target: SelfUnit,
                    scope: AxisScope::Primary,
                    fraction: 0.2,
                }],
            )],
        ));
    }
    Ok(())
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        target: SelfUnit,
        amount: n(amount),
    }
}

fn as_follow_up(effects: Vec<Effect>) -> Effect {
    Effect::WithAttackTypeAlias {
        original: AttackType::Direct,
        regarded_as: AttackType::Insert,
        effects,
    }
}

fn hits(b: &CharacterBuild, r: &Rates, summon: bool, enhanced: bool, back: bool) -> Vec<Effect> {
    let main = if summon { r.talent } else { r.skill } + if enhanced { r.ultimate } else { 0. };
    let kind = if summon {
        AttackType::Insert
    } else {
        AttackType::Direct
    };
    let center = if summon { ContextTarget } else { AbilityTarget };
    let mut effects = vec![];
    let split = back || enhanced;
    let count = if split { 8 } else { 7 };
    for i in 0..count {
        let fraction = if !split {
            1. / 7.
        } else if i == 7 {
            0.3
        } else {
            0.1
        };
        let hit = |target, ratio: f64, stance: f64| {
            attack_hit(
                Element::Fire,
                target,
                kind,
                n(ratio * fraction),
                stance * fraction,
                b.break_damage,
            )
        };
        effects.extend(hit(center, main, 20.));
        if split && r.splash > 0. {
            let mut selection = TargetSelection::new(TargetSide::Opposing);
            selection.area = if summon {
                TargetArea::ContextSplash
            } else {
                TargetArea::Splash
            };
            effects.push(Effect::WithTargets {
                selection,
                effects: hit(ContextTarget, r.splash, 10.),
            });
        }
    }
    if summon {
        vec![Effect::WithTargets {
            selection: TargetSelection::new(TargetSide::Opposing),
            effects: vec![when(owned(ContextTarget), effects)],
        }]
    } else {
        vec![as_follow_up(effects)]
    }
}

/// 构造战技或账账独立行动。攻击结束时先结算拉条，再消耗一次强化并回复能量。
fn numby(b: &CharacterBuild, r: &Rates, summon: bool, back: bool) -> Vec<Effect> {
    let mut effects = vec![];
    if !summon {
        effects.push(mark(b, AbilityTarget));
    }
    let ordinary = hits(b, r, summon, false, back);
    if back {
        effects.extend(ordinary);
        return effects;
    }
    let mut boosted = vec![grant(ENHANCED, SelfUnit)];
    boosted.extend(hits(b, r, summon, true, false));
    effects.push(Effect::Conditional {
        condition: charged(),
        then_effects: boosted,
        else_effects: ordinary,
    });
    effects.push(Effect::AttackFinish);
    let mut consume = vec![
        revoke(ENHANCED),
        CHARGES.set(Expr::Add {
            left: Box::new(CHARGES.read()),
            right: Box::new(n(-1.)),
        }),
    ];
    if b.traces.b3 {
        consume.push(energy(10.));
    }
    if summon && b.eidolons >= 2 {
        effects.push(energy(5.));
    }
    effects.push(when(charged(), consume));
    if b.technique {
        effects.push(when(
            has(TECHNIQUE, SelfUnit),
            vec![energy(60.), revoke(TECHNIQUE)],
        ));
    }
    effects
}

/// 安装托帕及账账的共用规则。后台托帕自动施放战技，账账仍按自己的速度行动。
pub(crate) fn install_kit(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    r: Rates,
    back: bool,
) -> Result<(), String> {
    let mut opening = vec![];
    let mut passive = vec![];
    if !back {
        scene.set_variable(CHARGES, 0.)?;
        let mut boosted = vec![change(Property::CritDamage, r.crit)];
        if b.eidolons >= 6 {
            boosted.push(change(
                Property::ElementResistancePenetration(Element::Fire),
                0.1,
            ));
        }
        register(scene, ENHANCED, boosted, false)?;
        if b.technique {
            register(scene, TECHNIQUE, vec![], false)?;
            opening.push(grant(TECHNIQUE, SelfUnit));
        }
        if b.traces.b2 {
            passive.push(change(
                Property::DamageBonusAgainstWeakness(Element::Fire),
                0.15,
            ));
        }
    } else {
        if b.eidolons >= 2 {
            passive.push(change(Property::SummonSpeedAddedRatio, 0.2));
        }
        if b.eidolons >= 6 {
            passive.push(change(
                Property::ElementResistancePenetration(Element::Fire),
                0.2,
            ));
        }
    }
    if !passive.is_empty() {
        register(scene, PASSIVE, passive, false)?;
        opening.push(grant(PASSIVE, SelfUnit));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    debt(scene, b, &r, back)?;
    scene.add_summon(TraditionalSummon {
        id: NUMBY.into(),
        owner: b.owner,
        speed: r.speed,
        action: Action {
            id: NUMBY.into(),
            kind: ActionKind::FollowUp,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 0.,
            energy_gain: 0.,
            effects: numby(b, &r, true, back),
        },
    })?;
    let mut actions = vec![Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: u8::from(!back),
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: if back { 0. } else { 30. },
        effects: numby(b, &r, false, back),
    }];
    scene.prefer_enemy(SKILL.name(), DEBT.name());
    scene.register_blast(
        SKILL,
        Element::Fire,
        generated_ai::SKILL_WEIGHTS,
        back,
        SingleAttackScoring::HealthWithMark {
            points: generated_ai::SKILL_MARK,
        },
    );
    if back {
        scene.auto_precheck(&[], &[SKILL], false);
    }
    if !back {
        let basic = attack_hit(
            Element::Fire,
            AbilityTarget,
            AttackType::Direct,
            n(r.basic),
            10.,
            b.break_damage,
        );
        actions.push(Action {
            id: BASIC.into(),
            kind: ActionKind::Basic,
            sp_cost: 0,
            sp_gain: 1,
            energy_cost: 0.,
            energy_gain: 20.,
            effects: if b.traces.b1 {
                vec![as_follow_up(basic)]
            } else {
                basic
            },
        });
        actions.push(Action {
            id: ULTIMATE.into(),
            kind: ActionKind::Ultimate,
            sp_cost: 0,
            sp_gain: 0,
            energy_cost: 130.,
            energy_gain: 5.,
            effects: vec![CHARGES.set(n(if b.eidolons >= 6 { 3. } else { 2. }))],
        });
        scene.prefer_enemy(BASIC.name(), DEBT.name());
        generated_ai::install(scene, BASIC, SKILL);
        scene.register_blast(
            BASIC,
            Element::Fire,
            generated_ai::BASIC_WEIGHTS,
            false,
            SingleAttackScoring::HealthWithMark {
                points: generated_ai::BASIC_MARK,
            },
        );
        let score = |fixed, weights| BlastScoring {
            element: Element::Fire,
            weights,
            prefer_lowest_hp: false,
            single: SingleAttackScoring::HealthWithBase { fixed },
        };
        scene.auto_blast_attack(
            SKILL,
            AutoBlastAttack {
                attack: BASIC.into(),
                precheck: Some([
                    score(generated_ai::BASIC_FIXED, generated_ai::BASIC_PRE),
                    score(0, generated_ai::SKILL_PRE),
                ]),
                by_sp: generated_ai::BY_SP.to_vec(),
            },
        );
        scene.set_auto_ultimate_priority(generated_ai::PRIORITY);
    }
    scene.set_actions(actions);
    Ok(())
}

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_kit(scene, b, Rates::new(b), false)
}
