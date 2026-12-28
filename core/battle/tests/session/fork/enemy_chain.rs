//! 合成三名敌人的连续行动，验证分叉分别持有各自的状态和来源快照。
use super::*;
use battle_core::{
    elements::{Element, ElementProfile},
    mechanics::attributes::{Attribute, Read},
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};

fn setup() -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 10.), unit(UnitId(1), 10.)],
        vec![vec![
            unit(UnitId(2), 180.),
            unit(UnitId(3), 160.),
            unit(UnitId(4), 140.),
        ]],
    );
    s.max_actions = 3;
    for ally in &mut s.allies {
        ally.stats.max_hp = 2_000_000.;
        ally.initial_hp = ally.stats.max_hp;
    }
    for owner in 0..=4 {
        s.mechanics.element_profiles.insert(
            UnitId(owner),
            ElementProfile {
                damage_bonus: [(Element::Physical, 0.)].into(),
                resistance: [(Element::Physical, 0.)].into(),
            },
        );
    }
    let constant = |value| Expression::Constant { value };
    s.mechanics.modifier_definitions.insert(
        "bleed".into(),
        ModifierDefinition {
            stack_mode: StackMode::AddBySource,
            max_stacks: 4,
            lifetime: Some(Lifetime {
                event: BattleEvent::NormalTurnStartEnd,
                unit: TickUnit::Owner,
                ticks: 2,
            }),
            properties: vec![PropertyChange {
                property: Property::TotalCappedBleed {
                    source_hp_percent: 10_000,
                },
                value: constant(0.025),
            }],
        },
    );
    s.waves[0][0].actions = vec![action(
        "bleed",
        vec![Effect::AddModifier {
            id: "bleed".into(),
            stacks: constant(4.),
            target: Target::AllEnemies,
        }],
    )];

    let dream = timed_status(
        &mut s,
        "dream",
        StatusKind::Control,
        2,
        &[],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/dream")
        .unwrap()
        .stack_mode = StackMode::ReplaceGroup(7);
    s.waves[0][1].actions = vec![action("sleep", vec![dream])];
    let bonus = timed_status(
        &mut s,
        "bonus",
        StatusKind::Buff,
        2,
        &[Property::AttackAddedRatio],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics
        .modifier_definitions
        .get_mut("cw/status/bonus")
        .unwrap()
        .properties[0]
        .value = Expression::Multiply {
        left: Box::new(constant(0.15)),
        right: Box::new(Expression::ModifierGroupCount {
            group: 7,
            side: TargetSide::Opposing,
            row: BattleRow::Front,
        }),
    };
    for (event, condition) in [
        (
            BattleEvent::DebuffApplied,
            Condition::AppliedModifierGroup { group: 7 },
        ),
        (
            BattleEvent::ModifierRemoved,
            Condition::RemovedModifierGroup { group: 7 },
        ),
    ] {
        s.mechanics.register_trigger(Trigger::new(
            UnitId(3),
            event,
            vec![Effect::Conditional {
                condition,
                then_effects: vec![bonus.clone()],
                else_effects: vec![],
            }],
        ));
    }
    // 每次消耗裂伤时读取另一名敌人此刻的攻击力，能量用作读数。
    s.mechanics.register_trigger(Trigger::new(
        UnitId(3),
        BattleEvent::ModifierRemoved,
        vec![Effect::Conditional {
            condition: Condition::RemovedModifier { id: "bleed".into() },
            then_effects: vec![Effect::DynamicEnergy {
                amount: Expression::Attribute {
                    stat: Attribute::Attack,
                    read: Read::Total,
                },
                target: Target::SelfUnit,
            }],
            else_effects: vec![],
        }],
    ));
    let burst = Effect::WithTargets {
        selection: TargetSelection::new(TargetSide::Opposing),
        effects: vec![
            Effect::Detonate {
                target: Target::ContextTarget,
                ratio: 1.25,
                element: None,
            },
            Effect::RemoveDots {
                target: Target::ContextTarget,
            },
        ],
    };
    s.waves[0][2].actions = vec![
        action("burst", vec![burst.clone()]),
        action(
            "wake_then_burst",
            vec![
                Effect::RemoveModifier {
                    id: "cw/status/dream".into(),
                    from_any_source: true,
                    target: Target::EnemyLowestHp,
                },
                burst,
            ],
        ),
    ];
    s
}

#[test]
fn fork_before_detonation_keeps_source_caps_and_separate_group_bonuses() {
    let s = setup();
    let mut root = BattleSession::new(&s, 42).unwrap();
    for actor in [2, 3] {
        let d = turn_decision(&mut root);
        assert_eq!(d.legal[0].actor, actor);
        root.submit(d.id, Some(d.legal[0].clone())).unwrap();
    }
    let turn = turn_decision(&mut root);
    assert_eq!(turn.legal.len(), 2);
    for (mut branch, choice, remaining, attack) in
        [(root.fork().unwrap(), 1, 1, 11.5), (root, 0, 2, 13.)]
    {
        let operation = turn
            .legal
            .iter()
            .find(|op| op.actor == 4 && op.action == choice)
            .unwrap()
            .clone();
        branch.submit(turn.id, Some(operation)).unwrap();
        let result = finish(branch);
        let mut dreams = 0;
        for i in [UnitId(0), UnitId(1)] {
            let ally = state(&result, i);
            // 每人四层共 20 万，来源生命上限把总量截到 10 万，再引爆 125%。
            close(ally.hp, 1_875_000.);
            assert!(ally.modifiers.iter().all(|m| m.id == "cw/status/dream"));
            dreams += ally.modifiers.len();
        }
        assert_eq!(dreams, remaining);
        close(state(&result, UnitId(3)).energy, 2. * attack);
    }
}
