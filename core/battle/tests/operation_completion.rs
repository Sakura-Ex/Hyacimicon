//! 以回调读数和下一次决策核对同一次结算的结果。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    elements::Element,
    engine::{simulate, BattleSession, BattleStep},
    expression::Expression as E,
    mechanics::attributes::Attribute::Speed,
    model::*,
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

const HERO: UnitId = UnitId(0);
const FOE: UnitId = UnitId(1);
const FORM: UnitId = UnitId(2);
const SEED: u64 = 42;

fn save(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        target: Target::SelfUnit,
        key: key.into(),
        value,
    }
}

fn duel() -> Scenario {
    scenario(vec![unit(HERO, 100.)], vec![vec![unit(FOE, 1.)]])
}

/// 两个场景都只有一次合法输入，清敌后应直接返回战果。
fn submit_once(s: &Scenario, point: DecisionPoint, target: Option<UnitId>) -> BattleResult {
    let mut player = BattleSession::new_player(s, SEED).unwrap();
    let BattleStep::Decision(d) = player.advance().unwrap() else {
        panic!("缺少 {point:?} 决策")
    };
    assert_eq!(d.point, point);
    let [op] = d.legal.as_slice() else {
        panic!("预期只有一个候选，实际为 {:?}", d.legal)
    };
    let (id, op) = (d.id, op.clone());
    match target {
        Some(target) => player.submit_targeted(id, op, target),
        None => player.submit(id, Some(op)),
    }
    .unwrap();
    if let BattleStep::Decision(d) = player.advance().unwrap() {
        panic!(
            "出现多余的 {:?} 决策，候选 {:?}，敌方生命 {}",
            d.point, d.legal, d.observation.units[1].hp
        );
    }
    player.into_result().unwrap()
}

/// 变身首回合先扣次数，再触发开场。战斗仍在继续时，次数耗尽就收尾，否则选招。
fn opening(turns: u8, observe: bool) -> Scenario {
    let mut s = duel();
    s.max_av = 50.; // 在首个自然回合之前截止，避免普攻干扰开场结果。
    s.allies[0].initial_energy = 100.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        energy_cost: 100.,
        ..action("enter", vec![])
    });

    // 笑点等量转为速度。100 → 200 → 120 跨过两次门槛，只有首次到账时上限为 1500。
    s.mechanics.modifier_definitions.insert(
        "pace".into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![
                PropertyChange {
                    property: Property::conversion(Speed),
                    value: Resource::Punchlines.read(ResourceField::Amount),
                },
                PropertyChange {
                    property: Property::MaxHpRatioAboveSpeed { threshold: 150 },
                    value: E::Constant { value: 0.5 },
                },
            ],
        },
    );
    s.mechanics.transformations.insert(
        HERO,
        Transformation {
            entity_id: FORM,
            entity_actions: vec![
                idle(),
                Action {
                    kind: ActionKind::FollowUp,
                    ..action("finish", vec![damage(1., Target::AllEnemies)])
                },
            ],
            enter_effects: vec![Effect::AddModifier {
                id: "pace".into(),
                target: Target::SelfUnit,
                stacks: E::Constant { value: 1. },
            }],
            returned_values: vec![],
            turns,
            speed: 100.,
            speed_increment: 0.,
            speed_cap: 100.,
            speed_bonus_ratio: 0.,
            weakness: Element::Physical,
            actions: vec![("wait".into(), vec![])],
            required: Default::default(),
            finisher: "finish".into(),
            end_effects: vec![],
            renew_after_finisher: None,
            remaining_resource: "remaining".into(),
        },
    );
    if observe {
        s.mechanics
            .register_trigger(Trigger::new(FORM, BattleEvent::PunchlinesGained, vec![]));
    }
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(FORM, BattleEvent::ExtraTurnStart, vec![opening_credit()])
    });
    s
}

fn opening_credit() -> Effect {
    let spend = Effect::ChangeResource {
        resource: Resource::Punchlines,
        operation: ResourceOperation::Subtract,
        amount: E::Constant { value: 80. },
        on_result: vec![
            save("spend_cap", E::MaxHp),
            save("spend_after", ResourceChangeField::After.read()),
        ],
    };
    Effect::ChangeResource {
        resource: Resource::Punchlines,
        operation: ResourceOperation::Add,
        amount: E::Constant { value: 100. },
        on_result: vec![
            save("gain_cap", E::MaxHp),
            spend,
            save("gain_after", ResourceChangeField::After.read()),
            save("live", Resource::Punchlines.read(ResourceField::Amount)),
            Effect::Conditional {
                condition: Condition::Compare {
                    left: E::Variable {
                        key: "gain_cap".into(),
                    },
                    comparison: Comparison::Equal,
                    right: E::Constant { value: 1500. },
                },
                then_effects: vec![damage(1000., Target::AllEnemies)],
                else_effects: vec![],
            },
        ],
    }
}

#[test]
fn opening_credit_and_nested_spend_settle_before_the_finisher() {
    let observed = [false, true].map(|listen| {
        let r = simulate(&opening(1, listen), SEED).unwrap();
        let v = &state(&r, FORM).dynamic_values;
        (
            ["gain_cap", "spend_cap"].map(|key| v[&key.into()]),
            ["spend_after", "gain_after", "live"].map(|key| v[&key.into()]),
            (r.termination, r.actions),
        )
    });
    // 内层扣款改变余额，外层回执保留到账数。开场清敌后只计入变身终结技。
    let expected = (
        [1500., 1000.],
        [20., 100., 20.],
        (Termination::EnemiesDefeated, 1),
    );
    assert_eq!(observed, [expected; 2]);
}

#[test]
fn opening_victory_preempts_the_next_form_choice() {
    // 同样登记空监听，让开场伤害实际生效，单独核对选招时机。
    let s = opening(2, true);
    let r = submit_once(&s, DecisionPoint::Insert, None);
    assert_eq!(
        (r.outcome, r.actions, state(&r, FOE).hp),
        (Outcome::Victory, 1, 0.)
    );
}

#[test]
fn linked_attacks_reward_each_source_and_resolve_the_target_once() {
    let sprite = UnitId(2);
    let mut s = duel();
    s.waves[0][0].initial_hp = 60.;
    s.mechanics.memosprites.push(Memosprite {
        owner: HERO,
        unit: unit(sprite, 1.),
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot: 1,
        },
        dismiss_on_owner_death: true,
        currency_wars: None,
    });
    s.allies[0].actions = vec![action(
        "pair",
        vec![
            Effect::AttackInstance {
                effects: vec![damage(10., Target::AbilityTarget)],
            },
            Effect::LinkedAttackInstance {
                memosprite: sprite,
                effects: vec![damage(20., Target::AbilityTarget)],
            },
        ],
    )];
    let listen = |event, effect| Trigger::new(HERO, event, vec![effect]);
    let event = |field| E::Event { field };
    let charge = |target, amount| Effect::DynamicEnergy { target, amount };
    let joint = E::Variable {
        key: "joint".into(),
    };
    let bonus = Effect::TrueDamage {
        target: Target::AllEnemies,
        amount: Resource::Unit {
            unit: FOE,
            kind: UnitResource::Energy,
        }
        .read(ResourceField::Amount),
    };
    s.mechanics.triggers.extend([
        listen(
            BattleEvent::BattleStart,
            Effect::SummonMemosprite { id: sprite },
        ),
        listen(
            BattleEvent::AttackCompleted,
            charge(Target::EventSource, event(EventValue::AttackDamage)),
        ),
        Trigger {
            subject: Some(sprite.into()),
            ..listen(
                BattleEvent::DamageResolved,
                save("joint", event(EventValue::TargetAttackDamage)),
            )
        },
        listen(
            BattleEvent::ActionTargetResolved,
            charge(Target::EventTarget, joint),
        ),
        listen(BattleEvent::ActionEnd, bonus),
    ]);

    // 主人和忆灵各按出手伤害回能。唯一目标收到一次合计 30 点能量，动作结束时按此值补伤。
    let manual = submit_once(&s, DecisionPoint::NormalTurn, Some(FOE));
    for r in [simulate(&s, SEED).unwrap(), manual] {
        assert_eq!((r.outcome, r.actions), (Outcome::Victory, 1));
        let hero = state(&r, HERO);
        assert_eq!((hero.energy, state(&r, sprite).energy), (10., 20.));
        assert_eq!(hero.dynamic_values[&"joint".into()], 30.);
        let foe = state(&r, FOE);
        assert_eq!((foe.energy, foe.hp), (30., 0.));
    }
}
