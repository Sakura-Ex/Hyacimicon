//! 藿藿。4.7 TurnBasedGameData dfdfe3337，AvatarSkillConfig 1121701–04/07、
//! AvatarRankConfig、AvatarSkillTreeConfig 和 Avatar_Advanced_Huohuo_00_Ability。
use crate::{
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetHealthField},
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{
    AbilityTarget, AllAllies, AllEnemies, ContextTarget, EventSource, EventTarget, SelfUnit,
};

const HOLD_SKILL: &str = "huohuo.hold_skill";
const SKILL: &str = "huohuo.skill";
const TURNS: &str = "huohuo.divine_turns";
const CLEANSES: &str = "huohuo.cleanses";
const SAVES: &str = "huohuo.saves";
const SPEED: &str = "huohuo.speed";
const ATTACK: &str = "huohuo.attack";
const DAMAGE: &str = "huohuo.damage";
const PASSIVE: &str = "huohuo.passive";
const FATIGUE: &str = "huohuo.fatigue";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn mul(left: Expr, ratio: f64) -> Expr {
    Expr::Multiply {
        left: left.into(),
        right: n(ratio).into(),
    }
}
fn read(key: &str) -> Expr {
    Expr::VariableOrDefault {
        key: key.into(),
        default: 0.,
    }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}
fn spend(key: &str) -> Effect {
    set(
        key,
        Expr::Subtract {
            left: read(key).into(),
            right: n(1.).into(),
        },
    )
}
fn available(key: &str) -> Condition {
    Condition::Compare {
        left: read(key),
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
fn apply(id: &str, target: Target) -> Effect {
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
    id: &str,
    properties: Vec<(Property, f64)>,
    timed: bool,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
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
                burn_ratio: None,
            },
            (id == FATIGUE).then_some(StatusRule {
                kind: StatusKind::Debuff,
                dispellable: true,
                chance: Some(Chance::Base(1.)),
            }),
        )
        .map_err(|id| format!("conflicting Huohuo modifier {id}"))
}

fn listener(
    scene: &CharacterSetup<'_>,
    event: BattleEvent,
    own: bool,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: scene.owner().into(),
        event,
        subject: own.then(|| scene.owner().into()),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects,
    }
}

fn listen(scene: &mut CharacterSetup<'_>, event: BattleEvent, own: bool, effects: Vec<Effect>) {
    scene.add_trigger(listener(scene, event, own, effects));
}

fn grant(b: &CharacterBuild, turns: f64) -> Vec<Effect> {
    let mut effects = vec![set(TURNS, n(turns)), set(CLEANSES, n(6.))];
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
            vec![remove(SPEED, AllAllies), remove(HEALING, SelfUnit)],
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
        id: "huohuo.basic".into(),
        kind: ActionKind::Basic,
        sp_cost: 0,
        sp_gain: 1,
        energy_cost: 0.,
        energy_gain: 20.,
        effects,
    }
}

// 战技和天赋共用成长曲线，邻位为主目标的八成。
fn healing(level: u8, base: f64) -> (f64, f64) {
    let i = usize::from(level - 1);
    let ratio = [
        1., 1.0625, 1.125, 1.1875, 1.25, 1.3, 1.35, 1.4, 1.45, 1.5, 1.55, 1.6,
    ][i];
    let flat = [
        1., 1.6, 2.05, 2.5, 2.8, 3.1, 3.325, 3.55, 3.775, 4., 4.225, 4.45,
    ][i];
    (base * ratio / 1000., base * flat)
}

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
    let mut effects = vec![Effect::WithTargets {
        selection: TargetSelection {
            exclude_self: true,
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects: vec![
            Effect::DynamicEnergy {
                amount: mul(
                    Expr::TargetMaxEnergy {
                        target: ContextTarget,
                    },
                    energy,
                ),
                target: ContextTarget,
            },
            attack,
        ],
    }];
    effects.extend(refresh(b));
    Ok(Action {
        id: "huohuo.ultimate".into(),
        kind: ActionKind::Ultimate,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 140.,
        energy_gain: 5.,
        effects,
    })
}

const HEALING: &str = "huohuo.healing";
const HIGH_ATTACK: &str = "huohuo.high_attack";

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
        opening.push(set(SAVES, n(2.)));
        let mut save = consume(b);
        save.extend([spend(SAVES), Effect::PreventDeathHeal { fraction: 0.5 }]);
        // 濒死目标尚未进入全队选人范围，保命完成后补清最后一回合的加速。
        save.push(when(
            vec![Condition::Not {
                condition: available(TURNS).into(),
            }],
            vec![remove(SPEED, EventTarget)],
        ));
        scene.add_trigger_at(
            -70,
            listener(
                scene,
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
    if !opening.is_empty() {
        let start = listener(scene, BattleEvent::BattleStart, false, opening);
        if b.traces.b1 && b.eidolons >= 1 {
            scene.add_speed_aura(start);
        } else {
            scene.add_trigger(start);
        }
    }
    if b.eidolons >= 1 {
        listen(
            scene,
            BattleEvent::Death,
            true,
            vec![remove(SPEED, AllAllies)],
        );
    }
    let mut reset = vec![set(TURNS, n(0.)), remove(HOLD_SKILL, SelfUnit)];
    if b.eidolons >= 1 {
        reset.extend([remove(SPEED, SelfUnit), remove(HEALING, SelfUnit)]);
    }
    listen(scene, BattleEvent::Revive, true, reset);
    define(scene, HOLD_SKILL, vec![], false)?;
    scene.auto_skip_with_modifier(SKILL, HOLD_SKILL);
    talent(scene, b);
    Ok(())
}

pub(crate) fn install_front(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
) -> Result<(), String> {
    if b.eidolons >= 1 {
        scene.prepare_ally_speeds();
    }
    scene.set_ally_target(SKILL, None);
    let actions = vec![skill(b), basic(b), ultimate(scene, b)?];
    scene.set_actions(actions);
    passives(scene, b)
}
