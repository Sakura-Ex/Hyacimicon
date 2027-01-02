//! 回合开始时由状态触发的非击破持续伤害。
use super::*;
use battle_core::elements::DamageElement;

#[test]
fn turn_start_formula_dot_uses_attack_snapshot_and_leaves_one_hp() {
    let mut s = scene();
    let caster = UnitId(0);
    let victim = UnitId(3);
    // 施加者、状态持有者、补刀者依次行动。
    s.waves[0][0].stats.speed = 190.;
    s.waves[0][0].initial_hp = 12.;
    s.mechanics
        .element_profiles
        .get_mut(&victim)
        .unwrap()
        .resistance
        .insert(Quantum, 0.2);
    s.mechanics.base_attack.insert(caster, 10.);
    let buff = timed_status(
        &mut s,
        "attack",
        StatusKind::Buff,
        2,
        &[Property::AttackAddedRatio],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    let id = "quantum_dot";
    s.mechanics.modifier_definitions.insert(
        id.into(),
        ModifierDefinition {
            stack_mode: StackMode::ReplaceBySource,
            max_stacks: 1,
            lifetime: None,
            properties: vec![],
        },
    );
    s.mechanics
        .modifier_damage_snapshots
        .insert(id.into(), Quantum);
    s.mechanics.modifier_triggers.insert(
        id.into(),
        vec![ModifierTrigger {
            event: BattleEvent::TurnStart,
            effects: vec![Effect::FormulaDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 2. },
                flat: Expression::Constant { value: 0. },
                attack_type: AttackType::Dot,
                can_crit: false,
                final_formula: FinalFormulaType::Default,
                element: DamageElement::Fixed { element: Quantum },
                nonlethal: true,
                target: Target::EventSource,
            }],
        }],
    );
    s.allies[0].actions[0].effects = vec![apply(id), buff];
    s.allies[1].actions[0].effects = vec![damage(1., Target::AllEnemies)];
    s.mechanics.register_trigger(Trigger::new(
        caster,
        BattleEvent::DamageResolved,
        vec![Effect::Conditional {
            condition: Condition::All {
                conditions: vec![
                    Condition::HitAttackType {
                        attack_type: AttackType::Dot,
                    },
                    Condition::Not {
                        condition: Box::new(Condition::EventFlag {
                            flag: EventFlag::BreakDamage,
                        }),
                    },
                ],
            },
            then_effects: vec![Effect::DynamicEnergy {
                amount: Expression::Event {
                    field: EventValue::Damage,
                },
                target: Target::EventSource,
            }],
            else_effects: vec![],
        }],
    ));

    // 先挂状态再加攻，事件保留 10 × 2 × 0.8 的完整伤害。
    s.max_actions = 2;
    let tick = simulate(&s, 1).unwrap();
    close(state(&tick, caster).energy, 16.);
    close(state(&tick, victim).hp, 1.);
    assert!(state(&tick, victim).alive);

    // 同一场景多走一次行动，1 点普通伤害可致死。
    s.max_actions = 3;
    let finish = simulate(&s, 1).unwrap();
    assert!(!state(&finish, victim).alive);

    // 只对调加攻和挂状态的顺序，跳伤时攻击力仍为 20，快照从 10 变为 20。
    s.allies[0].actions[0].effects.swap(0, 1);
    let boosted = simulate(&s, 1).unwrap();
    close(state(&boosted, caster).energy, 32.);
}
