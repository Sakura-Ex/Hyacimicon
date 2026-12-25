//! 4.8.0（1d1c113d0）S2 GridFightRoleStar 121302，GridFightFrontSkill 12130202/08/10/12/14/98/99。
//! Avatar_GridFight_S2_DanHengIL_00_Ability 的回合、战技点和受击回调。
use crate::{
    content::characters::destruction::imbibitor_lunae::{
        gain_scales, install_with, segment_hits, Rules,
    },
    content::prelude::*,
    expression::Expression as Expr,
};

/// 槽 0、1 留给本体的六魂和额外星魂。连击沿用玩法公共名称，便于跨角色增减。
const RECEIVED: VariableKey = VariableKey::new(2, "imbibitor_lunae.attacks_received");
const COMBO: VariableKey = VariableKey::new(3, CURRENCY_WARS_COMBO_RATE);
const COUNTER: ActionKey = ActionKey::new("imbibitor_lunae.counter");
const COUNTER_COST: u32 = 5;

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}
fn value(key: VariableKey) -> Expr {
    Expr::Variable { key: key.into() }
}
fn set(key: VariableKey, value: Expr) -> Effect {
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

/// 三星饮月提高全队上限，并在自身自然回合开始时恢复同样数量的战技点。
pub(crate) fn skill_point_bonus(input: &CharacterBuild) -> u8 {
    if input.stars == 3 {
        5
    } else {
        0
    }
}

/// 按运营传入的星级与赋能安装前台饮月。腾荒与龙灵由双龙吟的组装流程处理。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &TeamBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Imbibitor Lunae requires 1 to 3 stars".into()),
    };
    scene.set_panel_base(Some([200., 320., 2000.][i]), None, 1.25, 0.1)?;
    let owner = scene.owner().to_owned();
    let extra = skill_point_bonus(input);
    let maximum = scene.skill_point_maximum();
    let mut natural = vec![];
    if extra > 0 {
        natural.push(Effect::SkillPoints {
            amount: n(f64::from(extra)),
        });
    }
    natural.push(gain_scales([2., 2., 3.][i]));
    let mut triggers = vec![
        listen(&owner, BattleEvent::TurnStart, natural),
        listen(
            &owner,
            BattleEvent::ExtraTurnStart,
            vec![gain_scales([3., 3., 6.][i])],
        ),
        listen(
            &owner,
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
    let paths = &team.imbibitor_lunae;
    let counter_enabled = paths.contains(&ImbibitorLunaePath::Counter);
    if paths.contains(&ImbibitorLunaePath::Combo) {
        scene.set_variable(COMBO, 0.)?;
        triggers.push(combo(&owner, [0.04, 0.06, 0.10][i]));
    }
    if counter_enabled {
        scene.set_variable(RECEIVED, 0.)?;
        triggers.push(counter_trigger(&owner));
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
    };
    install_with(scene, input, rules)?;
    if counter_enabled {
        scene.set_insert_ability_priority(COUNTER.name(), InsertAbilityPriority::Attack);
        scene.add_action(counter(input, [6.4, 8., 64.][i], [2.4, 3., 24.][i]));
    }
    Ok(())
}

/// 连击只累计本人实际支付的共享战技点，逆鳞抵扣和预览强化均不计入。
fn combo(owner: &str, per_point: f64) -> Trigger {
    let increase = Expr::Multiply {
        left: Box::new(Expr::Event {
            field: EventValue::ResourceAmount,
        }),
        right: Box::new(n(per_point)),
    };
    let total = Expr::Add {
        left: Box::new(value(COMBO)),
        right: Box::new(increase),
    };
    listen(
        owner,
        BattleEvent::SkillPointsSpent,
        vec![set(
            COMBO,
            Expr::Minimum {
                left: Box::new(total),
                right: Box::new(n(1.)),
            },
        )],
    )
}

/// 每次完整攻击计数一次，受控时保留计数，排队时为同名追击预留额度。
fn counter_trigger(owner: &str) -> Trigger {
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
                    Condition::All {
                        conditions: vec![
                            Condition::CanFollowUp,
                            Condition::CanFundFollowUp {
                                action: COUNTER.into(),
                                available: value(RECEIVED),
                                cost: COUNTER_COST,
                            },
                        ],
                    },
                    Effect::RequestFrontCounterOnAllyAttacked {
                        action: COUNTER.into(),
                        on_invalid: CounterFallback::Cancel,
                        on_queued: vec![],
                    },
                ),
            ],
        }],
    )
}

/// Counter_Phase01 在实际出手时扣次数。Phase02 沿用七段分配和虚数弱点行迹，
/// 反击没有写入 Flag_AttackCount，因而不叠加亢心。
fn counter(input: &CharacterBuild, main: f64, other: f64) -> Action {
    let mut effects = vec![set(
        RECEIVED,
        Expr::Subtract {
            left: Box::new(value(RECEIVED)),
            right: Box::new(n(f64::from(COUNTER_COST))),
        },
    )];
    for segment in 1..=7 {
        let primary = main * if segment == 7 { 0.148 } else { 0.142 };
        let secondary = if segment >= 4 { other * 0.25 } else { 0. };
        effects.push(segment_hits(
            input,
            AttackType::Insert,
            (primary, 0.),
            (secondary, 0.),
            segment >= 4,
        ));
    }
    effects.push(Effect::AttackFinish);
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
