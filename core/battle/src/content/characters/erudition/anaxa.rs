//! 那刻夏的弱点植入、质性揭露和升华。
use crate::{
    content::{
        characters::{
            attack_damage, attack_hit, n, skill_growth_steps,
            support::{change, grant, revoke, when},
        },
        prelude::*,
    },
    dynamic_scope::DynamicScope,
    elements::Element::{self, Wind},
    expression::{Expression as Expr, TargetContextField},
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
    variables::VariableId,
};
use Target::{AbilityTarget, AllEnemies, ContextTarget, EventTarget, SelfUnit};

const BASIC: ActionKey = ActionKey::new("anaxa.basic");
pub(crate) const SKILL: ActionKey = ActionKey::new("anaxa.skill");
const ULTIMATE: ActionKey = ActionKey::new("anaxa.ultimate");
const TALENT: ModifierKey = ModifierKey::new("anaxa.talent");
const TEAM: ModifierKey = ModifierKey::new("anaxa.erudition");
const BONUS: ModifierKey = ModifierKey::new("anaxa.skill_bonus");
const SUBLIMATION: ModifierKey = ModifierKey::new("anaxa.sublimation");
const CONTROL: ModifierKey = ModifierKey::new("anaxa.control");
const DEFENSE: ModifierKey = ModifierKey::new("anaxa.defense_down");
const RESISTANCE: ModifierKey = ModifierKey::new("anaxa.resistance_down");
const ATTACK: ModifierKey = ModifierKey::new("anaxa.attack");
const IMPLANTS: [(Element, ModifierKey); 7] = [
    (Element::Physical, ModifierKey::new("anaxa.physical")),
    (Wind, ModifierKey::new("anaxa.wind")),
    (Element::Fire, ModifierKey::new("anaxa.fire")),
    (Element::Thunder, ModifierKey::new("anaxa.thunder")),
    (Element::Ice, ModifierKey::new("anaxa.ice")),
    (Element::Quantum, ModifierKey::new("anaxa.quantum")),
    (Element::Imaginary, ModifierKey::new("anaxa.imaginary")),
];

fn define(
    scene: &mut CharacterSetup<'_>,
    key: ModifierKey,
    max_stacks: u32,
    turns: Option<(BattleEvent, u32)>,
    kind: Option<StatusKind>,
    properties: Vec<PropertyChange>,
) -> Result<(), String> {
    let definition = ModifierDefinition {
        properties,
        max_stacks,
        stack_mode: if max_stacks > 1 {
            StackMode::AddBySource
        } else {
            StackMode::ReplaceBySource
        },
        lifetime: turns.map(|(event, ticks)| Lifetime {
            event,
            ticks,
            unit: TickUnit::Owner,
        }),
    };
    let status = kind.map(|kind| StatusRule {
        kind,
        dispellable: true,
        chance: None,
    });
    scene
        .register_modifier(key.name(), definition, status)
        .map_err(|id| format!("conflicting Anaxa modifier {id}"))
}

/// 命中结算后植入一个非天然弱点。缺失属性的权重约为已有临时属性的一百万倍。
fn implant(target: Target) -> Effect {
    Effect::ImplantRandomWeakness {
        target,
        modifiers: IMPLANTS.iter().map(|&(_, key)| key.into()).collect(),
        missing_weight: 1_000_000,
        attached_weight: 1,
    }
}

fn qualified(target: Target) -> Condition {
    Condition::Compare {
        left: Expr::WeaknessCount { target },
        comparison: Comparison::GreaterEqual,
        right: n(5.),
    }
}

/// 按施放前主目标的弱点数申请额外战技。引擎负责处理原目标死亡和防止递归。
fn extra_skill() -> Effect {
    when(
        qualified(AbilityTarget),
        vec![Effect::Request {
            kind: RequestKind::ExtraSkill,
            action: Some(SKILL.into()),
            target: SelfUnit,
        }],
    )
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

/// 本人回合开始时检查全场，所有可选敌人均未揭露时回复能量。
fn turn_energy(scene: &mut CharacterSetup<'_>) {
    let id = VariableId::new(0);
    let save = |value| Effect::SetScopedDynamicValue {
        scope: DynamicScope::Ability,
        id,
        value: n(value),
    };
    let owner = scene.owner();
    scene.add_trigger(Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(
            owner,
            BattleEvent::TurnStart,
            vec![Effect::WithDynamicScope {
                scope: DynamicScope::Ability,
                effects: vec![
                    save(0.),
                    Effect::WithEnemyTargets {
                        selection: EnemyTargetSelection::All,
                        effects: vec![when(qualified(ContextTarget), vec![save(1.)])],
                    },
                    when(
                        Condition::Compare {
                            left: Expr::ScopedVariable {
                                scope: DynamicScope::Ability,
                                id,
                            },
                            comparison: Comparison::Equal,
                            right: n(0.),
                        },
                        vec![energy(30.)],
                    ),
                ],
            }],
        )
    });
}

fn passives(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, team: &Team) -> Result<(), String> {
    let owner = scene.owner();
    for (element, key) in IMPLANTS {
        define(
            scene,
            key,
            1,
            Some((BattleEvent::TurnEnd, 3)),
            Some(StatusKind::Debuff),
            vec![],
        )?;
        scene.register_weaknesses(key, vec![element]);
    }
    let level = b.levels.talent + 2 * u8::from(b.eidolons >= 5);
    let mut properties = vec![change(
        Property::DamageBonusAtWeaknessCount { minimum: 5 },
        0.18 + 0.012 * skill_growth_steps(level),
    )];
    if b.traces.b1 {
        turn_energy(scene);
    }
    if b.traces.b3 {
        properties.push(change(Property::DefenseIgnorePerWeakness, 0.04));
    }
    let mut opening = vec![grant(TALENT, SelfUnit)];
    if b.traces.b2 {
        let double = team
            .paths
            .values()
            .filter(|&&path| path == CharacterPath::Erudition)
            .count()
            >= 2;
        if !double || b.eidolons >= 6 {
            properties.push(change(Property::Bonus(Attribute::CritDamage), 1.4));
        }
        if double || b.eidolons >= 6 {
            define(
                scene,
                TEAM,
                1,
                None,
                None,
                vec![
                    change(Property::DamageBonus, 0.5),
                    change(Property::ExcludeFromInheritance, 1.),
                ],
            )?;
            opening.push(grant(TEAM, Target::TeamAuraRecipients));
            scene.add_trigger(Trigger::new(
                owner,
                BattleEvent::MemospriteEnter,
                vec![grant(TEAM, Target::TeamAuraRecipients)],
            ));
        }
    }
    if b.eidolons >= 6 {
        properties.push(change(
            Property::Bonus(Attribute::IndependentMultiplier),
            0.3,
        ));
    }
    define(scene, TALENT, 1, None, None, properties)?;
    if b.technique {
        let starter = team.input.initiator.unwrap_or(owner);
        let element = team
            .elements
            .get(&starter)
            .ok_or("missing Anaxa technique initiator element")?;
        let (_, key) = IMPLANTS
            .iter()
            .find(|(e, _)| e == element)
            .ok_or("missing technique weakness")?;
        opening.push(grant(*key, AllEnemies));
    }
    if b.eidolons >= 1 {
        define(
            scene,
            DEFENSE,
            1,
            Some((BattleEvent::TurnEnd, 2)),
            Some(StatusKind::Debuff),
            vec![change(Property::DefenseReductionTaken, 0.16)],
        )?;
        scene.add_trigger(Trigger {
            subject: Some(owner.into()),
            action: Some(SKILL.into()),
            uses: 1,
            ..Trigger::new(
                owner,
                BattleEvent::ActionEnd,
                vec![Effect::SkillPoints { amount: n(1.) }],
            )
        });
    }
    if b.eidolons >= 2 {
        define(
            scene,
            RESISTANCE,
            1,
            None,
            Some(StatusKind::Debuff),
            vec![change(Property::Bonus(Attribute::Resistance), -0.2)],
        )?;
        scene.add_trigger_at(
            priority::EnterBattle::CharacterBuff as i32,
            Trigger::new(
                owner,
                BattleEvent::EnemyEntered,
                vec![implant(EventTarget), grant(RESISTANCE, EventTarget)],
            ),
        );
    }
    if b.eidolons >= 4 {
        define(
            scene,
            ATTACK,
            2,
            Some((BattleEvent::TurnEnd, 2)),
            None,
            vec![change(Property::AttackAddedRatio, 0.3)],
        )?;
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    Ok(())
}

fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 3);
    let mut effects = vec![extra_skill()];
    if b.traces.b1 {
        effects.push(energy(10.));
    }
    effects.extend(attack_hit(
        Wind,
        AbilityTarget,
        AttackType::Direct,
        n(0.4 + 0.1 * f64::from(level)),
        10.,
        b.break_damage,
    ));
    effects.push(implant(AbilityTarget));
    effects.push(Effect::AttackFinish);
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        energy_cost: 0.,
        energy_gain: 20.,
        sp_cost: 0,
        sp_gain: 1,
        effects,
    }
}

/// 施放时确定敌人数增伤，首段命中指定敌人，余下四段优先弹向本次尚未命中的目标。
fn skill(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    define(
        scene,
        BONUS,
        10_000,
        None,
        None,
        vec![change(Property::DamageBonus, 0.2)],
    )?;
    let level = b.levels.skill + 2 * u8::from(b.eidolons >= 5);
    let ratio = 0.35 + 0.035 * skill_growth_steps(level);
    let mut effects = vec![
        extra_skill(),
        Effect::WithEnemyTargets {
            selection: EnemyTargetSelection::All,
            effects: vec![grant(BONUS, SelfUnit)],
        },
    ];
    if b.eidolons >= 4 {
        effects.push(grant(ATTACK, SelfUnit));
    }
    let mut hit = vec![];
    if b.eidolons >= 1 {
        hit.push(grant(DEFENSE, ContextTarget));
    }
    hit.push(attack_damage(
        Wind,
        ContextTarget,
        AttackType::Direct,
        n(ratio),
    ));
    if let Some(profile) = b.break_damage {
        let toughness = |amount| Effect::ElementalToughness {
            amount,
            element: Wind,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage: profile,
            target: ContextTarget,
        };
        hit.push(Effect::Conditional {
            condition: Condition::Compare {
                left: Expr::TargetContext {
                    field: TargetContextField::BounceIndex,
                },
                comparison: Comparison::Equal,
                right: n(1.),
            },
            then_effects: vec![toughness(10.)],
            else_effects: vec![toughness(5.)],
        });
    }
    hit.push(implant(ContextTarget));
    hit.push(energy(6.));
    effects.extend([
        Effect::DynamicBounce {
            hits: n(5.),
            selection: BounceSelection::PreferUnhit,
            repeat_factor: 1.,
            effects: hit,
        },
        revoke(BONUS),
        Effect::AttackFinish,
    ]);
    Ok(Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        energy_cost: 0.,
        energy_gain: 0.,
        sp_cost: 1,
        sp_gain: 0,
        effects,
    })
}

/// 先为全体敌人附加七种弱点和控制，再造成风属性伤害。升华在目标回合开始时到期。
fn ultimate(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let duration = Some((BattleEvent::TurnStart, 1));
    define(
        scene,
        SUBLIMATION,
        1,
        duration,
        Some(StatusKind::Debuff),
        vec![],
    )?;
    scene.register_weaknesses(SUBLIMATION, Element::ALL.to_vec());
    define(
        scene,
        CONTROL,
        1,
        duration,
        Some(StatusKind::Control),
        vec![change(Property::Restrict(Permission::Action), 1.)],
    )?;
    let level = b.levels.ultimate + 2 * u8::from(b.eidolons >= 3);
    let ratio = 0.8 + 0.08 * skill_growth_steps(level);
    let mut effects = vec![grant(SUBLIMATION, AllEnemies), grant(CONTROL, AllEnemies)];
    effects.extend(attack_hit(
        Wind,
        AllEnemies,
        AttackType::Ultimate,
        n(ratio),
        20.,
        b.break_damage,
    ));
    effects.push(Effect::ForEachAttackTarget {
        effects: vec![implant(ContextTarget)],
    });
    effects.push(Effect::AttackFinish);
    Ok(Action {
        id: ULTIMATE.into(),
        kind: ActionKind::Ultimate,
        energy_cost: 140.,
        energy_gain: 5.,
        sp_cost: 0,
        sp_gain: 0,
        effects,
    })
}

/// 为本体和前台形态登记共同的技能、行迹、星魂和选敌规则。
pub(crate) fn install_with(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    passives(scene, b, team)?;
    let skill = skill(scene, b)?;
    let ultimate = ultimate(scene, b)?;
    for key in [BASIC, SKILL] {
        scene.register_blast(
            key,
            Wind,
            [10, 10, 0],
            false,
            SingleAttackScoring::HealthWithWeaknessBonus {
                minimum: 5,
                bonus: 80,
            },
        );
    }
    scene.set_auto_ultimate_priority(priority::AutoUltimate::DamageAndBuff);
    scene.set_actions(vec![skill, basic(b), ultimate]);
    Ok(())
}
