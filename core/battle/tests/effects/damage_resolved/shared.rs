//! 分摊份额沿用所属命中的类别和攻击编号。
use super::*;
use battle_core::modifiers::Property;

fn share(s: &mut Scenario, guard: UnitId) {
    let apply = timed_status(
        s,
        "guard",
        StatusKind::Buff,
        1,
        &[],
        None,
        Target::AllAllies,
    )
    .unwrap();
    s.mechanics
        .damage_shares
        .insert("cw/status/guard".into(), 0.5);
    s.mechanics
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![apply]));
}

fn follow_up_rewards(target: Target) -> Vec<Effect> {
    let award = |condition, amount| Effect::Conditional {
        condition,
        then_effects: vec![Effect::Energy { amount, target }],
        else_effects: vec![],
    };
    vec![
        award(Condition::IncomingFollowUp, 1.),
        award(
            Condition::HitAttackType {
                attack_type: AttackType::Insert,
            },
            10.,
        ),
    ]
}

#[test]
fn each_original_hit_and_its_share_keep_their_own_follow_up_type() {
    use FinalFormulaType::*;
    let (attacker, first, guard) = (UnitId(0), UnitId(1), UnitId(2));
    for final_formula in [Default, ByBaseDamage, ByPureDamage] {
        for first_is_follow_up in [true, false] {
            let mut s = scene(vec![Effect::FormulaDamage {
                scale: Scale::Attack,
                ratio: Expression::Constant { value: 0. },
                flat: Expression::Constant { value: 10. },
                element: DamageElement::Fixed {
                    element: Element::Ice,
                },
                attack_type: AttackType::Ultimate,
                final_formula,
                can_crit: false,
                target: Target::AllEnemies,
            }]);
            s.waves[0].push(unit(guard, 1.));
            install_profiles(&mut s);
            share(&mut s, guard);
            let alias = timed_status(
                &mut s,
                "alias",
                StatusKind::Buff,
                1,
                &[Property::UltimateAsFollowUp],
                None,
                if first_is_follow_up {
                    Target::SelfUnit
                } else {
                    Target::EventSource
                },
            )
            .unwrap();
            let switch = if first_is_follow_up {
                s.mechanics.register_trigger(Trigger::new(
                    attacker,
                    BattleEvent::BattleStart,
                    vec![alias],
                ));
                Effect::RemoveModifier {
                    id: "cw/status/alias".into(),
                    target: Target::EventSource,
                    from_any_source: true,
                }
            } else {
                alias
            };
            s.mechanics.register_trigger(Trigger::new(
                guard,
                BattleEvent::BeforeBeingAttacked,
                vec![flagged(EventFlag::TargetIsSelf, vec![switch])],
            ));
            // 原命中给各自目标回能，分摊份额给施放者回能，分别检查两种追击条件。
            s.mechanics.register_trigger(listen(
                BattleEvent::DamageResolved,
                vec![Effect::Conditional {
                    condition: Condition::EventFlag {
                        flag: EventFlag::SharedDamage,
                    },
                    then_effects: follow_up_rewards(Target::SelfUnit),
                    else_effects: follow_up_rewards(Target::EventTarget),
                }],
            ));
            let r = simulate(&s, 42).unwrap();
            let (a, b) = if first_is_follow_up {
                (11., 0.)
            } else {
                (0., 11.)
            };
            close(state(&r, first).energy, a);
            close(state(&r, guard).energy, b);
            close(state(&r, attacker).energy, a);
            close(state(&r, first).hp, 995.);
            close(state(&r, guard).hp, 985.);
        }
    }
}
