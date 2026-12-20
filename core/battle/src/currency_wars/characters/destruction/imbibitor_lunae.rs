//! 4.7 S2 GridFightRoleStar 121302，GridFightFrontSkill 12130202/08/10/12/14/98/99。
//! Avatar_GridFight_S2_DanHengIL_00_Ability 的回合、战技点和受击回调。
use crate::{
    characters::destruction::imbibitor_lunae::{gain_scales, install_with, Rules},
    currency_wars::twin_dragons,
    elements::{DamageElement, Element},
    expression::{Expression as Expr, TargetContextField},
    model::*,
};
use std::collections::BTreeMap;

const RECEIVED: &str = "imbibitor_lunae.attacks_received";
const COUNTER: &str = "imbibitor_lunae.counter";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn value(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: Target::SelfUnit,
    }
}
fn when(condition: Condition, effect: Effect) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![effect],
        else_effects: vec![],
    }
}
fn listen(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: owner.into(),
        subject: (!matches!(event, BattleEvent::ActionEnd | BattleEvent::AttackCompleted))
            .then(|| owner.into()),
        event,
        effects,
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
    }
}

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
    team: &TeamBuild,
    elements: &mut BTreeMap<String, Element>,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Imbibitor Lunae requires 1 to 3 stars".into()),
    };
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Imbibitor Lunae panel")?;
    panel.front.base = [200., 320., 2000.][i];
    panel.base_correction = 2.25;
    panel.correction_per_eidolon = 0.1;
    let owner = &input.owner;
    let maximum = &mut scene.ally_skill_points.maximum;
    let mut natural = vec![];
    if input.stars == 3 {
        *maximum = maximum
            .checked_add(5)
            .ok_or("skill point maximum overflow")?;
        natural.push(Effect::SkillPoints { amount: n(5.) });
    }
    natural.push(gain_scales([2., 2., 3.][i]));
    let mut triggers = vec![
        listen(owner, BattleEvent::TurnStart, natural),
        listen(
            owner,
            BattleEvent::ExtraTurnStart,
            vec![gain_scales([3., 3., 6.][i])],
        ),
        listen(
            owner,
            BattleEvent::ActionEnd,
            vec![when(
                Condition::EventSourceInTeam,
                Effect::Chance {
                    chance: Chance::Fixed([0.06, 0.08, 0.12][i]),
                    target: Target::SelfUnit,
                    effects: vec![gain_scales(1.)],
                },
            )],
        ),
    ];
    let path = team.imbibitor_lunae;
    // 三星直接加入全部四个羁绊，见 match.md 的羁绊选择规则。
    let counter_enabled = input.stars == 3 || path == ImbibitorLunaePath::Counter;
    let mut register = |key: &str, trigger: Trigger| -> Result<(), String> {
        let values = scene
            .mechanics
            .dynamic_values
            .entry(owner.clone())
            .or_default();
        if values.insert(key.into(), 0.).is_some() {
            return Err(format!("conflicting {key} for {owner:?}"));
        }
        triggers.push(trigger);
        Ok(())
    };
    if input.stars == 3 || path == ImbibitorLunaePath::Combo {
        register(
            CURRENCY_WARS_COMBO_RATE,
            combo(owner, [0.04, 0.06, 0.10][i]),
        )?;
    }
    if counter_enabled {
        register(RECEIVED, counter_trigger(owner))?;
    }
    // 逆鳞上限八层，额外星魂再加一层。前三档已由基础角色提供。
    let extra_costs = maximum
        .checked_add(8 + u8::from(input.ex_rank))
        .ok_or("too many enhanced basic tiers")?
        - 3;
    let rules = Rules {
        extra_cap: 5,
        ultimate_extra: 1,
        extra_costs,
        enhanced_multiplier: [1., 1.25, 10.][i],
        skill_multiplier: [1., 4. / 3., 2.][i],
        main_per_point: [0.9, 1.125, 9.][i],
        splash_per_point: [0.45, 0.5625, 4.5][i],
        triggers,
        ..Rules::default()
    };
    install_with(scene, index, input, rules)?;
    if counter_enabled {
        scene.allies[index]
            .actions
            .push(counter([6.4, 8., 64.][i], [2.4, 3., 24.][i]));
    }
    twin_dragons::install(
        scene,
        index,
        input,
        path,
        team.twin_dragons.as_ref(),
        elements,
        &team.scores,
    )
}

fn combo(owner: &str, per_point: f64) -> Trigger {
    // OnListenBpChange 读取本人实际支出的共享点数。
    let increase = Expr::Multiply {
        left: Box::new(Expr::Event {
            field: EventValue::ResourceAmount,
        }),
        right: Box::new(n(per_point)),
    };
    let total = Expr::Add {
        left: Box::new(value(CURRENCY_WARS_COMBO_RATE)),
        right: Box::new(increase),
    };
    listen(
        owner,
        BattleEvent::SkillPointsSpent,
        vec![set(
            CURRENCY_WARS_COMBO_RATE,
            Expr::Minimum {
                left: Box::new(total),
                right: Box::new(n(1.)),
            },
        )],
    )
}

fn counter_trigger(owner: &str) -> Trigger {
    // 用攻击实例去重。成功排队时预扣五次，后续攻击可继续积累下一组。
    listen(
        owner,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![Condition::EnemyAttackHitFront, Condition::AttackHitSelf],
            },
            else_effects: vec![],
            then_effects: vec![
                set(
                    RECEIVED,
                    Expr::Add {
                        left: Box::new(value(RECEIVED)),
                        right: Box::new(n(1.)),
                    },
                ),
                when(
                    Condition::Compare {
                        left: value(RECEIVED),
                        comparison: Comparison::GreaterEqual,
                        right: n(5.),
                    },
                    Effect::RequestFrontCounterOnAllyAttacked {
                        action: COUNTER.into(),
                        on_invalid: CounterFallback::Cancel,
                        on_queued: vec![set(
                            RECEIVED,
                            Expr::Subtract {
                                left: Box::new(value(RECEIVED)),
                                right: Box::new(n(5.)),
                            },
                        )],
                    },
                ),
            ],
        }],
    )
}

fn counter(main: f64, other: f64) -> Action {
    let hit = |target, ratio| Effect::DynamicElementalDamage {
        scale: Scale::Attack,
        ratio,
        hits: 1,
        flat: n(0.),
        element: DamageElement::Fixed {
            element: Element::Imaginary,
        },
        attack_type: AttackType::Insert,
        can_crit: true,
        target,
    };
    // Counter_Phase02 主目标按七段分摊，副目标四次均有 HitSplitRatio 0.25。
    let mut effects = vec![];
    for segment in 1..=7 {
        let primary = main * if segment == 7 { 0.148 } else { 0.142 };
        if segment < 4 {
            effects.push(hit(Target::AbilityTarget, n(primary)));
        } else {
            // 一段遍历全体，段结束事件只发一次。
            let secondary = other * 0.25;
            let ratio = Expr::Add {
                left: Box::new(n(secondary)),
                right: Box::new(Expr::Multiply {
                    left: Box::new(n(primary - secondary)),
                    right: Box::new(Expr::TargetContext {
                        field: TargetContextField::IsPrimary,
                    }),
                }),
            };
            effects.push(hit(Target::AllEnemies, ratio));
        }
    }
    Action {
        id: COUNTER.into(),
        kind: ActionKind::FollowUp,
        effects,
        sp_cost: 0,
        sp_gain: 0,
        energy_cost: 0.,
        energy_gain: 0.,
    }
}
