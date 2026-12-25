//! 死龙玻吕刻斯。依据 4.8 Servant_CastoriceServant_00_Ability 与
//! AvatarServantSkillConfig 1140701 至 1140706。死龙独立行动，伤害基数取主人生命上限。
use super::*;
use crate::content::currency_wars::characters::remembrance::castorice::storm;
use Target::MemospriteOwner;

mod damage;

const CLAW: ActionKey = ActionKey::new("castorice.dragon.claw");
const BREATH: ActionKey = ActionKey::new("castorice.dragon.breath");
const WINGS: ActionKey = ActionKey::new("castorice.dragon.wings");
const ARDOR: VariableKey = VariableKey::new(21, "castorice/ardor");
const BREATHS: VariableKey = VariableKey::new(22, "castorice/breaths");
const TURNS: VariableKey = VariableKey::new(23, "castorice/dragon_turns");
const AURA: ModifierKey = ModifierKey::new("castorice.dragon.aura");
const IMMUNITY: ModifierKey = ModifierKey::new("castorice.dragon.immunity");
const FLAME: ModifierKey = ModifierKey::new("castorice.dragon.flame");
const SPEED: ModifierKey = ModifierKey::new("castorice.dragon.speed");
const PENETRATION: ModifierKey = ModifierKey::new("castorice.dragon.penetration");
const COST: f64 = 0.25;
const TURN_LIMIT: u8 = 3;

/// 连携的第二个攻击实例由死龙执行，沿用主人战技提供的等级倍率。
pub(super) fn linked(b: &CharacterBuild, ratio: f64) -> Vec<Effect> {
    vec![damage::area(b, n(ratio))]
}

/// 所有计数存放在主人身上，死龙每次入场重置。
fn owner(key: VariableKey) -> Expr {
    Expr::TargetVariable {
        target: MemospriteOwner,
        key: key.into(),
        default: 0.,
    }
}

fn write(key: VariableKey, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        target: MemospriteOwner,
        key: key.into(),
        value,
    }
}

fn action(key: ActionKey, kind: ActionKind, effects: Vec<Effect>) -> Action {
    Action {
        id: key.into(),
        kind,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
        effects,
    }
}

/// 炽意优先抵扣生命消耗。吐息档位持续到死龙离场，行迹增伤仅在本回合叠加。
fn breath(b: &CharacterBuild, skill: f64) -> Vec<Effect> {
    let mut effects = vec![Effect::Conditional {
        condition: Condition::Compare {
            left: owner(ARDOR),
            comparison: Comparison::Greater,
            right: n(0.),
        },
        then_effects: vec![write(ARDOR, sub(var(ARDOR.name()), n(1.)))],
        else_effects: vec![Effect::ConsumeHp {
            cost: HpCost::Max { ratio: COST },
            minimum_hp: 1.,
            target: SelfUnit,
        }],
    }];
    if b.traces.b3 {
        effects.push(apply(FLAME, SelfUnit));
    }
    let count = owner(BREATHS);
    let rate = add(
        n(0.12),
        sub(mul(n(0.03), count.clone()), mul(n(0.01), min(count, n(1.)))),
    );
    effects.push(damage::area(b, mul(n(skill), rate)));
    effects.push(write(BREATHS, min(n(2.), add(var(BREATHS.name()), n(1.)))));
    if b.traces.b2 {
        effects.push(when(
            not(Condition::HasSelectableEnemy),
            vec![apply(SPEED, SelfUnit)],
        ));
    }
    effects
}

/// 先结算晦翼全部弹射，再治疗队友。退场事件负责主人境界和新蕊返还。
fn depart(id: &str, b: &CharacterBuild, power: f64) -> Vec<Effect> {
    let talent = 0.2 * f64::from(4 + b.levels.memosprite_talent + u8::from(b.eidolons >= 3));
    vec![
        Effect::AttackInstance {
            effects: vec![damage::wings(b, talent, power)],
        },
        Effect::DynamicHeal {
            amount: add(
                mul(damage::maximum(MemospriteOwner), n(0.03 * talent)),
                n(400. * talent),
            ),
            target: Target::AllAllies,
        },
        Effect::DismissMemosprite { id: id.into() },
    ]
}

/// 最后一回合由连续战技强制吐息。如果中途失去可选敌人，在回合末收尾。
/// 代队友承担致命伤害时先保留一点生命供晦翼结算。
fn triggers(id: &str, b: &CharacterBuild, exit: Vec<Effect>) -> Vec<Trigger> {
    let listen = |event, effects| Trigger {
        subject: Some(id.into()),
        ..Trigger::new(id, event, effects)
    };
    let mut enter = vec![
        apply(IMMUNITY, SelfUnit),
        Effect::Advance {
            fraction: 1.,
            target: SelfUnit,
        },
        Effect::WithTargets {
            selection: TargetSelection {
                exclude_self: true,
                ..TargetSelection::new(TargetSide::Friendly)
            },
            effects: vec![apply(AURA, ContextTarget)],
        },
    ];
    if b.eidolons >= 6 {
        enter.push(apply(PENETRATION, SelfUnit));
    }
    let mut end = vec![
        write(TURNS, add(var(TURNS.name()), n(1.))),
        when(
            Condition::Compare {
                left: owner(TURNS),
                comparison: Comparison::GreaterEqual,
                right: n(f64::from(TURN_LIMIT)),
            },
            exit.clone(),
        ),
    ];
    if b.traces.b3 {
        end.push(remove(FLAME, SelfUnit));
    }
    let mut lethal = vec![Effect::RestoreEventHpPoints { amount: 1. }];
    lethal.extend(exit);
    vec![
        listen(BattleEvent::MemospriteEnter, enter),
        listen(BattleEvent::TurnEnd, end),
        listen(BattleEvent::BeforeIncapacitation, lethal),
    ]
}

/// 入场增伤由每个受益者独立计时，死龙通过主人继承该增伤。
fn modifiers(scene: &mut CharacterSetup<'_>, b: &CharacterBuild, id: &str) -> Result<(), String> {
    let lifetime = |event, ticks| {
        Some(Lifetime {
            event,
            unit: TickUnit::Owner,
            ticks,
        })
    };
    let mut register = |key: ModifierKey, property, value, max_stacks, lifetime| {
        scene
            .register_modifier(
                key.name(),
                ModifierDefinition {
                    properties: vec![PropertyChange {
                        property,
                        value: n(value),
                    }],
                    stack_mode: if max_stacks > 1 {
                        StackMode::AddBySource
                    } else {
                        StackMode::ReplaceGlobal
                    },
                    max_stacks,
                    lifetime,
                },
                None,
            )
            .map_err(|key| format!("conflicting Castorice modifier {key}"))
    };
    // 死龙被动的 ImmuneDebuff 同时覆盖控制类负面效果。
    register(
        IMMUNITY,
        Property::Immunity(StatusKind::Debuff),
        1.,
        1,
        None,
    )?;
    register(
        AURA,
        Property::DamageBonus,
        0.1,
        1,
        lifetime(BattleEvent::TurnEnd, 3),
    )?;
    if b.traces.b2 {
        register(
            SPEED,
            Property::SpeedAddedRatio,
            1.,
            1,
            lifetime(BattleEvent::TurnStart, 1),
        )?;
    }
    if b.traces.b3 {
        register(FLAME, Property::DamageBonus, 0.3, 6, None)?;
    }
    if b.eidolons >= 6 {
        register(
            PENETRATION,
            Property::ElementResistancePenetration(Element::Quantum),
            0.2,
            1,
            None,
        )?;
    }
    for key in [ARDOR, BREATHS, TURNS] {
        scene.set_variable(key, 0.)?;
    }
    listen(
        scene,
        BattleEvent::MemospriteEnter,
        Some(id),
        vec![
            set(ARDOR.name(), n(if b.eidolons >= 2 { 2. } else { 0. })),
            set(BREATHS.name(), n(0.)),
            set(TURNS.name(), n(0.)),
        ],
    );
    Ok(())
}

/// 为本体和货币战争前台装配同一只可操控死龙。登记连续吐息及末回合强制终演规则。生命与速度固定，其余战斗属性动态继承。
pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _team: &Team,
    kit: &Kit,
) -> Result<(), String> {
    let id = format!("{}/dragon", scene.owner());
    let power = if kit.front {
        storm::install(scene, b)?
    } else {
        0.
    };
    modifiers(scene, b, &id)?;
    let skill = 0.2 * f64::from(4 + b.levels.memosprite_skill + u8::from(b.eidolons >= 5));
    let exit = depart(&id, b, power);
    let spray = breath(b, skill);
    let mut finish = spray.clone();
    finish.push(Effect::AttackFinish);
    finish.extend(exit.clone());
    let actions = vec![
        action(BREATH, ActionKind::Skill, spray),
        action(WINGS, ActionKind::Skill, finish),
        // Skill01_Phase02 清理连续吐息后仍执行龙爪群攻。
        action(
            CLAW,
            ActionKind::Basic,
            vec![damage::area(b, n(0.2 * skill))],
        ),
    ];
    let mut stats = scene.unit().stats.clone();
    stats.speed = 165.;
    stats.max_hp = kit.maximum;
    stats.taunt = 100.;
    stats.attack = 0.;
    stats.defense = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.damage_bonus = 0.;
    stats.healing_bonus = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;
    let rules = [
        InheritedStat::Attack,
        InheritedStat::Defense,
        InheritedStat::CritRate,
        InheritedStat::CritDamage,
        InheritedStat::DamageBonus,
        InheritedStat::HealingBonus,
        InheritedStat::DefenseIgnore,
        InheritedStat::ResistancePenetration,
        InheritedStat::BreakEffect,
    ]
    .into_iter()
    .map(|stat| MemospriteInheritance {
        stat,
        mode: InheritanceMode::Dynamic,
        ratio: 1.,
    })
    .collect();
    // StackCustomUnselectable 仅屏蔽 TeamDark，友方仍可选中，且不占其他忆灵的行内格。
    let position = BattlePosition::Support;
    let mut sprite = scene.register_memosprite(
        "dragon",
        stats,
        actions,
        position,
        rules,
        triggers(&id, b, exit),
    )?;
    sprite.set_supply_only();
    sprite.set_lethal_guard(5.);
    sprite.set_breath_sequence(BreathSequence {
        breath: BREATH.into(),
        claw: CLAW.into(),
        finish: WINGS.into(),
        ardor: ARDOR.into(),
        cost_fraction: COST,
        turns: TURNS.into(),
        limit: TURN_LIMIT,
    });
    Ok(())
}
