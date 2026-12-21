//! 4.7 dfdfe3337 后台 12170204、12170299，按 S2 Huohuo 的 Passive01 和 PC01 结算。
use super::{apply, bonus, define, n, product, trigger, when, ULT};
use crate::{
    expression::{Expression as Expr, TargetHealthField},
    model::*,
    modifiers::Property,
};
use Target::{ContextTarget, SelfUnit};

const CHARMS: &str = "huohuo.back.charms";
const GRANTED: &str = "huohuo.back.granted";
const CLEANSES: &str = "huohuo.back.cleanses";
const REVIVES: &str = "huohuo.back.revives";
const RANK4: &str = "huohuo.back.rank4";

fn var(key: &str) -> Expr {
    Expr::Variable { key: key.into() }
}

fn set(key: &str, value: Expr) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SelfUnit,
    }
}

fn change(key: &str, delta: f64) -> Effect {
    set(
        key,
        Expr::Add {
            left: var(key).into(),
            right: n(delta).into(),
        },
    )
}

fn available(key: &str) -> Condition {
    Condition::Compare {
        left: var(key),
        comparison: Comparison::Greater,
        right: n(0.),
    }
}

// Save_Count 记录全场累计发放，救援消耗仅影响当前层数。
pub(super) fn ultimate(input: &CharacterBuild) -> Vec<Effect> {
    vec![when(
        Condition::Compare {
            left: var(GRANTED),
            comparison: Comparison::Less,
            right: n(f64::from(input.stars) + 1.),
        },
        vec![change(GRANTED, 1.), change(CHARMS, 1.)],
    )]
}

fn group_heal(area: TargetArea, heal: Effect) -> Effect {
    let mut selection = TargetSelection::new(TargetSide::Friendly);
    selection.area = area;
    Effect::WithTargets {
        selection,
        effects: vec![
            when(
                Condition::All {
                    conditions: vec![
                        available(CLEANSES),
                        Condition::HasDispellableDebuff {
                            target: ContextTarget,
                        },
                    ],
                },
                vec![
                    Effect::DispelLatest {
                        kind: StatusKind::Debuff,
                        target: ContextTarget,
                    },
                    change(CLEANSES, -1.),
                ],
            ),
            heal,
        ],
    }
}

fn health(field: TargetHealthField) -> Expr {
    Expr::TargetHealth {
        target: ContextTarget,
        field,
    }
}

fn rescue(i: usize) -> Effect {
    let area = TargetArea::RosterRow(BattleRow::Front);
    let mut selection = TargetSelection::new(TargetSide::Friendly);
    selection.area = area;
    selection.order = TargetOrder::LowestHpRatio;
    selection.count = Some(1);
    let lost = Expr::Subtract {
        left: health(TargetHealthField::MaxHp).into(),
        right: health(TargetHealthField::Hp).into(),
    };
    let heal = Effect::DynamicHeal {
        amount: product(lost, n([0.7, 0.8, 0.9][i])),
        target: ContextTarget,
    };
    when(
        Condition::All {
            conditions: vec![available(CHARMS), Condition::HasSelectableEnemy],
        },
        vec![Effect::WithTargets {
            selection,
            effects: vec![when(
                Condition::Compare {
                    left: health(TargetHealthField::Hp),
                    comparison: Comparison::LessEqual,
                    right: product(health(TargetHealthField::MaxHp), n(0.3)),
                },
                vec![change(CHARMS, -1.), group_heal(area, heal)],
            )],
        }],
    )
}

fn front_character() -> Condition {
    Condition::All {
        conditions: vec![
            Condition::EventTargetInTeam,
            Condition::EventTargetOnRow {
                row: BattleRow::Front,
            },
            Condition::EventTargetIsCharacter,
        ],
    }
}

fn protect(key: &str, effects: Vec<Effect>) -> Effect {
    when(
        Condition::All {
            conditions: vec![
                front_character(),
                Condition::Not {
                    condition: Condition::EventFlag {
                        flag: EventFlag::HpConsumption,
                    }
                    .into(),
                },
                available(key),
            ],
        },
        effects,
    )
}

pub(super) fn install(
    m: &mut Mechanics,
    input: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Huohuo requires 1 to 3 stars".into()),
    };
    let initial = [1., 1., 2.][i];
    let rank2 = input.eidolons >= 2;
    let vars = m.dynamic_values.entry(input.owner.clone()).or_default();
    for (key, value) in [
        (CHARMS, initial),
        (GRANTED, initial),
        (CLEANSES, 6.),
        (REVIVES, if rank2 { 2. } else { 0. }),
    ] {
        if vars.insert(key.into(), value).is_some() {
            return Err(format!("conflicting Huohuo variable {key}"));
        }
    }
    let mut opening = vec![];
    if input.eidolons >= 4 {
        define(
            m,
            RANK4,
            vec![bonus(Property::HealingBonusPerMissingHpRatio, 0.8)],
            1,
            None,
        )?;
        opening.push(apply(RANK4, SelfUnit));
    }
    let mut reset = trigger(input, BattleEvent::ActionEnd, vec![set(CLEANSES, n(6.))]);
    reset.subject = Some(input.owner.clone());
    reset.action = Some(ULT.into());
    m.triggers.push(reset);
    let mut listen = |event, effects| m.triggers.push(trigger(input, event, effects));
    opening.push(rescue(i));
    listen(BattleEvent::BattleStart, opening);
    listen(
        BattleEvent::UnitHpLost,
        vec![protect(
            CHARMS,
            vec![Effect::RestoreEventHp { fraction: 0.0001 }],
        )],
    );
    if rank2 {
        listen(
            BattleEvent::BeforeIncapacitation,
            vec![protect(
                REVIVES,
                vec![
                    change(REVIVES, -1.),
                    Effect::PreventDeathHeal { fraction: 0.5 },
                ],
            )],
        );
    }
    // 等同一攻击的目标全部结算后再消耗护灵符。非攻击损血在动作或回合开场阶段结束时补查。
    listen(
        BattleEvent::UnitAttacked,
        vec![when(front_character(), vec![rescue(i)])],
    );
    for event in [
        BattleEvent::ActionEnd,
        BattleEvent::WaveStart,
        BattleEvent::NormalTurnStartEnd,
    ] {
        listen(event, vec![rescue(i)]);
    }
    let front = || Condition::EventSourceOnRow {
        row: BattleRow::Front,
        roster_only: false,
    };
    let heal = group_heal(
        TargetArea::Row(BattleRow::Front),
        Effect::Heal {
            scale: Scale::MaxHp,
            ratio: [0.045, 0.0675, 0.09][i],
            flat: [120., 180., 240.][i],
            target: ContextTarget,
        },
    );
    // RecoverSP 的 Skill03 参数 5 同时挂在前台目标和后台队员身上。
    listen(
        BattleEvent::TurnStart,
        vec![when(
            Condition::EventSourceInTeam,
            vec![
                when(front(), vec![heal.clone()]),
                Effect::RegenerateEnergy {
                    amount: n(3.),
                    target: SelfUnit,
                },
            ],
        )],
    );
    listen(
        BattleEvent::BeforeSkillUse,
        vec![when(
            Condition::All {
                conditions: vec![
                    Condition::EventSourceInTeam,
                    front(),
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                ],
            },
            vec![heal],
        )],
    );
    Ok(())
}
