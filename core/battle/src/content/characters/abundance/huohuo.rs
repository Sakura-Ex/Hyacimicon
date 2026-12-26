//! 藿藿。4.8.0 TurnBasedGameData 1d1c113d0，AvatarSkillConfig 1121701–04/07、
//! AvatarRankConfig、AvatarSkillTreeConfig 和 Avatar_Advanced_Huohuo_00_Ability。
use super::healing;
use crate::{
    content::prelude::*,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit,
};

const BASIC: ActionKey = ActionKey::new("huohuo.basic");
const SKILL: ActionKey = ActionKey::new("huohuo.skill");
const ULT: ActionKey = ActionKey::new("huohuo.ultimate");
const HOLD_SKILL: ModifierKey = ModifierKey::new("huohuo.hold_skill");
const TURNS: VariableKey = VariableKey::new(0, "huohuo.divine_turns");
const CLEANSES: VariableKey = VariableKey::new(1, "huohuo.cleanses");
const SAVES: VariableKey = VariableKey::new(2, "huohuo.saves");
const SPEED: ModifierKey = ModifierKey::new("huohuo.speed");
const ATTACK: ModifierKey = ModifierKey::new("huohuo.attack");
const HEALING: ModifierKey = ModifierKey::new("huohuo.healing");
const HIGH_ATTACK: ModifierKey = ModifierKey::new("huohuo.high_attack");
const DAMAGE: ModifierKey = ModifierKey::new("huohuo.damage");
const PASSIVE: ModifierKey = ModifierKey::new("huohuo.passive");
const FATIGUE: ModifierKey = ModifierKey::new("huohuo.fatigue");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(left: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(ratio).into(),
    }
}
fn spend(key: VariableKey) -> Effect {
    key.set(Expr::Subtract {
        left: key.read_or(0.).into(),
        right: n(1.).into(),
    })
}
fn available(key: VariableKey) -> Condition {
    Condition::Compare {
        left: key.read_or(0.),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}
fn when(conditions: Vec<Condition>, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition: Condition::All { conditions },
        then_effects,
        else_effects: vec![],
    }
}
fn apply(id: ModifierKey, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: ModifierKey, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target,
        from_any_source: false,
    }
}
fn dispel(target: Target) -> Effect {
    Effect::DispelLatest {
        kind: StatusKind::Debuff,
        target,
    }
}
fn heal(target: Target, ratio: f64, flat: f64) -> Effect {
    Effect::Heal {
        target,
        scale: Scale::MaxHp,
        ratio,
        flat,
    }
}

fn define(
    scene: &mut CharacterSetup<'_>,
    id: ModifierKey,
    properties: Vec<(Property, f64)>,
    timed: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.name(),
            ModifierDefinition {
                properties: properties
                    .into_iter()
                    .map(|(property, v)| PropertyChange {
                        property,
                        value: n(v),
                    })
                    .collect(),
                lifetime: timed.then_some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
                max_stacks: 1,
                stack_mode: StackMode::ReplaceBySource,
            },
            (id == FATIGUE).then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: Some(Chance::Base(1.)),
            }),
        )
        .map_err(|id| format!("conflicting Huohuo modifier {id}"))
}

fn listener(owner: UnitId, event: BattleEvent, own: bool, effects: Vec<Effect>) -> Trigger {
    Trigger {
        subject: own.then(|| owner.into()),
        ..Trigger::new(owner, event, effects)
    }
}

fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(listener(scene.owner(), event, own, effects));
}

/// 获得或刷新禳命，重置持续回合和六次驱散额度。
fn grant(b: &CharacterBuild, turns: f64) -> Vec<Effect> {
    let mut effects = vec![TURNS.set(n(turns)), CLEANSES.set(n(6.))];
    if b.eidolons >= 1 {
        effects.extend([apply(SPEED, AllAllies), apply(HEALING, SelfUnit)]);
    }
    effects
}

fn consume(b: &CharacterBuild) -> Vec<Effect> {
    let mut effects = vec![spend(TURNS)];
    if b.eidolons >= 1 {
        effects.push(when(
            vec![Condition::Not {
                condition: available(TURNS).into(),
            }],
            vec![
                Effect::RevokeModifier { id: SPEED.into() },
                remove(HEALING, SelfUnit),
            ],
        ));
    }
    effects
}

fn basic(b: &CharacterBuild) -> Action {
    let level = b.levels.basic + u8::from(b.eidolons >= 5);
    let mut effects = vec![Effect::ElementalDamage {
        scale: Scale::MaxHp,
        ratio: n(0.05 * f64::from(4 + level)),
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Wind,
        },
        attack_type: AttackType::Direct,
        can_crit: true,
        target: AbilityTarget,
    }];
    if let Some(break_damage) = b.break_damage {
        effects.push(Effect::ElementalToughness {
            amount: 10.,
            element: Element::Wind,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage,
            target: AbilityTarget,
        });
    }
    Action {
        id: BASIC.into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

/// 战技和天赋共用成长曲线，邻位为主目标的八成。
fn skill(b: &CharacterBuild) -> Action {
    let (ratio, flat) = healing(b.levels.skill + 2 * u8::from(b.eidolons >= 5), 160.);
    let mut effects = vec![
        dispel(AbilityTarget),
        heal(AbilityTarget, ratio, flat),
        Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AbilitySplash,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![heal(ContextTarget, ratio * 0.8, flat * 0.8)],
        },
    ];
    effects.extend(refresh(b));
    Action {
        id: SKILL.into(),
        kind: ActionKind::Skill,
        sp_cost: 1,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 30.,
        effects,
    }
}

fn ultimate(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<Action, String> {
    let i = usize::from(b.levels.ultimate + 2 * u8::from(b.eidolons >= 3) - 1);
    let energy = [
        0.15, 0.155, 0.16, 0.165, 0.17, 0.175, 0.18125, 0.1875, 0.19375, 0.2, 0.205, 0.21,
    ][i];
    let atk = [
        0.24, 0.256, 0.272, 0.288, 0.304, 0.32, 0.34, 0.36, 0.38, 0.4, 0.416, 0.432,
    ][i];
    define(scene, ATTACK, vec![(Property::AttackAddedRatio, atk)], true)?;

    let attack = if b.traces.b2 {
        define(
            scene,
            HIGH_ATTACK,
            vec![(Property::AttackAddedRatio, atk + 0.24)],
            true,
        )?;
        Effect::Conditional {
            condition: Condition::Compare {
                left: Expr::TargetMaxEnergy {
                    target: ContextTarget,
                },
                comparison: Comparison::GreaterEqual,
                right: n(160.),
            },
            then_effects: vec![apply(HIGH_ATTACK, ContextTarget)],
            else_effects: vec![apply(ATTACK, ContextTarget)],
        }
    } else {
        apply(ATTACK, ContextTarget)
    };
    let teammates = || TargetSelection {
        exclude_self: true,
        ..TargetSelection::new(TargetSide::Friendly)
    };
    // AllTeammateOnlyAddSPOnceForServant 先按角色回能，再向包括忆灵在内的队友加攻。
    let mut effects = vec![
        Effect::WithTargets {
            selection: teammates(),
            effects: vec![when(
                vec![Condition::ContextTargetIsCharacter],
                vec![Effect::DynamicEnergy {
                    amount: mul(
                        Expr::TargetMaxEnergy {
                            target: ContextTarget,
                        },
                        energy,
                    ),
                    target: ContextTarget,
                }],
            )],
        },
        Effect::WithTargets {
            selection: teammates(),
            effects: vec![attack],
        },
    ];
    effects.extend(refresh(b));
    Ok(Action {
        id: ULT.into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    })
}

fn refresh(b: &CharacterBuild) -> Vec<Effect> {
    grant(b, if b.eidolons >= 1 { 4. } else { 3. })
}

fn energy(amount: f64) -> Effect {
    Effect::RegenerateEnergy {
        amount: n(amount),
        target: SelfUnit,
    }
}

fn provision(b: &CharacterBuild, target: Target) -> Vec<Effect> {
    let (ratio, flat) = healing(b.levels.talent + 2 * u8::from(b.eidolons >= 3), 30.);
    let mut effects = vec![];
    if b.traces.b3 {
        effects.push(energy(1.));
    }
    effects.push(when(
        vec![
            available(CLEANSES),
            Condition::HasDispellableDebuff { target },
        ],
        vec![dispel(target), spend(CLEANSES)],
    ));
    effects.push(heal(target, ratio, flat));
    effects
}

fn talent(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) {
    // 每轮重新选人。行动者和最低血量者治疗后仍在半血线内时，可再次接受治疗。
    let mut effects = provision(b, EventSource);
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::LowestHpRatio,
            count: Some(1),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: provision(b, ContextTarget),
    });
    let health = |field| Expr::TargetHealth {
        target: ContextTarget,
        field,
    };
    effects.push(Effect::WithTargets {
        selection: TargetSelection {
            order: TargetOrder::LowestHp,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![when(
            vec![Condition::Compare {
                left: health(TargetHealthField::Hp),
                comparison: Comparison::LessEqual,
                right: mul(health(TargetHealthField::MaxHp), 0.5),
            }],
            provision(b, ContextTarget),
        )],
    });
    for event in [BattleEvent::TurnStart, BattleEvent::BeforeSkillUse] {
        let mut conditions = vec![Condition::EventSourceInTeam, available(TURNS)];
        if event == BattleEvent::BeforeSkillUse {
            conditions.push(Condition::ActionKind {
                kind: ActionKind::Ultimate,
            });
        }
        listen(scene, event, false, vec![when(conditions, effects.clone())]);
    }
    // ModifierPhase1End 在本次回合开始治疗之后扣减。
    // Advanced/Avatar_Advanced_Huohuo_00_ComplexSkillAI 的 HotCount 和 LowHP。
    // 禳命仍有效且全队都高于半血时，自动行动保留战技点。
    listen(
        scene,
        BattleEvent::TurnStart,
        true,
        vec![
            when(vec![available(TURNS)], consume(b)),
            when(
                vec![available(TURNS)],
                vec![Effect::WithTargets {
                    selection: TargetSelection {
                        order: TargetOrder::LowestHpRatio,
                        count: Some(1),
                        ..TargetSelection::new(TargetSide::Friendly)
                    },
                    effects: vec![when(
                        vec![Condition::Compare {
                            left: health(TargetHealthField::Hp),
                            comparison: Comparison::Greater,
                            right: mul(health(TargetHealthField::MaxHp), 0.5),
                        }],
                        vec![apply(HOLD_SKILL, SelfUnit)],
                    )],
                }],
            ),
        ],
    );
    listen(
        scene,
        BattleEvent::TurnEnd,
        true,
        vec![remove(HOLD_SKILL, SelfUnit)],
    );
}

fn passives(scene: &mut CharacterSetup<'_>, b: &CharacterBuild) -> Result<(), String> {
    use crate::mechanics::attributes::Attribute;
    let mut opening = vec![];
    let mut permanent = vec![];
    if b.traces.b2 {
        permanent.push((Property::ControlRes, 0.35));
    }
    if b.eidolons >= 4 {
        permanent.push((Property::HealingBonusPerMissingHpRatio, 0.8));
    }
    if !permanent.is_empty() {
        define(scene, PASSIVE, permanent, false)?;
        opening.push(apply(PASSIVE, SelfUnit));
        listen(
            scene,
            BattleEvent::Revive,
            true,
            vec![apply(PASSIVE, SelfUnit)],
        );
    }
    if b.eidolons >= 1 {
        define(scene, SPEED, vec![(Property::SpeedAddedRatio, 0.12)], false)?;
        define(
            scene,
            HEALING,
            vec![(Property::Bonus(Attribute::HealingBonus), 0.2)],
            false,
        )?;
        listen(
            scene,
            BattleEvent::MemospriteEnter,
            false,
            vec![when(
                vec![available(TURNS), Condition::EventSourceInTeam],
                vec![apply(SPEED, EventTarget)],
            )],
        );
    }
    if b.traces.b1 {
        opening.push(energy(30.));
        opening.extend(grant(b, 2.));
    }
    if b.eidolons >= 2 {
        scene.declare_variable(SAVES)?;
        opening.push(SAVES.set(n(2.)));
        let mut save = consume(b);
        save.extend([spend(SAVES), Effect::PreventDeathHeal { fraction: 0.5 }]);
        scene.add_trigger_at(
            -70,
            listener(
                scene.owner(),
                BattleEvent::BeforeIncapacitation,
                false,
                vec![when(
                    vec![
                        Condition::EventTargetInTeam,
                        Condition::EventTargetIsCharacter,
                        available(TURNS),
                        available(SAVES),
                        Condition::Not {
                            condition: Condition::EventFlag {
                                flag: EventFlag::HpConsumption,
                            }
                            .into(),
                        },
                    ],
                    save,
                )],
            ),
        );
    }
    if b.eidolons >= 6 {
        define(scene, DAMAGE, vec![(Property::DamageBonus, 0.5)], true)?;
        listen(
            scene,
            BattleEvent::Heal,
            true,
            vec![apply(DAMAGE, EventTarget)],
        );
    }
    if b.technique {
        define(
            scene,
            FATIGUE,
            vec![(Property::AttackAddedRatio, -0.25)],
            true,
        )?;
        opening.push(apply(FATIGUE, AllEnemies));
    }
    scene.add_opening(priority::EnterBattle::CharacterBuff, opening);
    if b.eidolons >= 1 {
        listen(
            scene,
            BattleEvent::Death,
            true,
            vec![Effect::RevokeModifier { id: SPEED.into() }],
        );
    }
    let mut reset = vec![TURNS.set(n(0.)), remove(HOLD_SKILL, SelfUnit)];
    if b.eidolons >= 1 {
        reset.extend([remove(SPEED, SelfUnit), remove(HEALING, SelfUnit)]);
    }
    listen(scene, BattleEvent::Revive, true, reset);
    define(scene, HOLD_SKILL, vec![], false)?;
    scene.auto_skip_with_modifier(SKILL.name(), HOLD_SKILL.name());
    talent(scene, b);
    Ok(())
}

pub(crate) fn install_front(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
) -> Result<(), String> {
    // 开场挂符前，监听器也能读取本人的回合数和净化次数。
    for key in [TURNS, CLEANSES] {
        scene.declare_variable(key)?;
    }
    if b.eidolons >= 1 {
        scene.prepare_ally_speeds();
    }
    // 普攻单攻与弱点击破权重为 0.5 和 1，选敌时同比缩放以满足百分比上限。
    scene.prefer_common_attack(BASIC, Element::Wind, [25, 50], false);
    scene.set_ally_target(SKILL.name(), None);
    scene.set_auto_ultimate_priority(priority::AutoUltimate::AddTeamSp);
    let actions = vec![skill(b), basic(b), ultimate(scene, b)?];
    scene.set_actions(actions);
    passives(scene, b)
}
