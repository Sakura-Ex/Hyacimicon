//! 分摊段中的每次原命中独立贡献普通标记和追击标记。
use super::*;
use battle_core::modifiers::{Property, PropertyChange};

fn add(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: Expression::Constant { value: 1. },
        target,
    }
}

fn watch_marks(s: &mut Scenario, source: UnitId, id: &str) {
    let award = |follow_up, amount| Effect::Conditional {
        condition: Condition::GroupHitOwnedModifier {
            id: id.into(),
            follow_up,
        },
        then_effects: vec![reward(amount)],
        else_effects: vec![],
    };
    s.mechanics.register_trigger(Trigger::new(
        source,
        BattleEvent::AfterAttack,
        vec![award(false, 1.), award(true, 10.)],
    ));
}

fn marked_attack(formula: FinalFormulaType) -> Scenario {
    let mut s = sharing_attack(false, formula);
    s.allies[0].actions[0].effects = vec![formula_hit(
        formula,
        AttackType::Ultimate,
        Target::AllEnemies,
    )];
    let alias = war_buff(&mut s, "alias", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("alias")
        .unwrap()
        .properties
        .push(PropertyChange {
            property: Property::UltimateAsFollowUp,
            value: Expression::Constant { value: 1. },
        });
    s.mechanics
        .register_trigger(Trigger::new(HERO, BattleEvent::BattleStart, vec![alias]));
    watch_marks(&mut s, OWNER, "share");
    reward_follow_up(&mut s);
    s
}

fn on_target(s: &mut Scenario, target: UnitId, event: BattleEvent, effects: Vec<Effect>) {
    s.mechanics.register_trigger(Trigger::new(
        target,
        event,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            then_effects: effects,
            else_effects: vec![],
        }],
    ));
}

fn remove_alias() -> Effect {
    Effect::RemoveModifier {
        id: "alias".into(),
        target: Target::EventSource,
        from_any_source: true,
    }
}

#[test]
fn rebinding_keeps_only_the_surviving_hits_mark_categories() {
    use FinalFormulaType::*;
    for formula in [Default, ByBaseDamage, ByPureDamage] {
        for event in [BattleEvent::BeforeBeingAttacked, BattleEvent::BeforeDamage] {
            for (remove, bind, hits, energy, marks) in [
                (false, true, 1., 51., 11.),
                (true, false, 2., 62., 11.),
                (true, true, 1., 1., 1.),
            ] {
                let mut s = marked_attack(formula);
                let mut effects = Vec::new();
                if remove {
                    effects.push(remove_alias());
                }
                if bind {
                    effects.push(Effect::ShareHp {
                        target: Target::AllAllies,
                    });
                }
                on_target(&mut s, OWNER, event, effects);
                let r = simulate(&s, 0).unwrap();
                assert_attack(&r, hits, hits);
                close(state(&r, HERO).energy, energy);
                close(state(&r, OWNER).energy, marks);
            }
        }
    }
}

#[test]
fn conditional_share_and_team_split_keep_only_the_final_regular_hit() {
    let mut s = marked_attack(FinalFormulaType::Default);
    s.mechanics
        .attack_damage_shares
        .insert("share".into(), AttackShareRecipient::AliveOrPendingZero);
    war_buff(&mut s, "team", &[]);
    s.mechanics.team_damage_shares.insert("team".into(), None);
    s.mechanics.register_trigger(Trigger::new(
        PART,
        BattleEvent::BattleStart,
        vec![add("team", Target::AllAllies)],
    ));
    watch_marks(&mut s, PART, "team");
    on_target(
        &mut s,
        OWNER,
        BattleEvent::BeforeDamage,
        vec![
            remove_alias(),
            Effect::ShareHp {
                target: Target::AllAllies,
            },
        ],
    );

    let r = simulate(&s, 0).unwrap();
    // 部位的原命中与限定分摊一起取消。主体的普通命中仍由两人均摊。
    assert_attack(&r, 1., 1.);
    close(state(&r, OWNER).hp, 990.);
    close(state(&r, HERO).energy, 11.);
    close(state(&r, OWNER).energy, 1.);
    close(state(&r, PART).energy, 1.);
}

#[test]
fn cancelling_a_repeated_target_keeps_marks_from_the_settled_segment() {
    let formula = FinalFormulaType::ByPureDamage;
    let mut s = marked_attack(formula);
    s.mechanics
        .attack_damage_shares
        .insert("share".into(), AttackShareRecipient::Alive);
    s.allies[0].actions[0].effects.insert(
        0,
        strike_part(vec![formula_hit(
            formula,
            AttackType::Ultimate,
            Target::ContextTarget,
        )]),
    );
    on_target(
        &mut s,
        OWNER,
        BattleEvent::BeforeDamage,
        vec![
            remove_alias(),
            Effect::ShareHp {
                target: Target::AllAllies,
            },
        ],
    );
    let r = simulate(&s, 0).unwrap();
    // 首段命中部位。群攻对部位的追击被取消，只留下对主体的普通命中。
    assert_attack(&r, 2., 2.);
    close(state(&r, OWNER).hp, 985.);
    close(state(&r, HERO).energy, 62.);
    close(state(&r, OWNER).energy, 11.);
}

#[test]
fn third_target_cannot_transfer_its_follow_up_to_another_sources_mark() {
    for revive in [false, true] {
        let mut s = marked_attack(FinalFormulaType::ByBaseDamage);
        let other = add_other(&mut s, EnemyPlacement::Last);
        // 先前两人持有主体的标记，末位入场后自己施加同名标记。
        let own_mark = add("share", Target::SelfUnit);
        s.mechanics.register_trigger(Trigger::new(
            other,
            BattleEvent::BattleStart,
            vec![own_mark],
        ));
        watch_marks(&mut s, other, "share");
        on_target(
            &mut s,
            OWNER,
            BattleEvent::BeforeBeingAttacked,
            vec![remove_alias()],
        );
        let cancel = if revive {
            s.waves[0][1].revival = s.waves[0][0].revival.clone();
            Trigger {
                subject: Some(HERO.into()),
                ..Trigger::new(
                    PART,
                    BattleEvent::BeforeFirstHit,
                    vec![Effect::Conditional {
                        condition: Condition::Compare {
                            left: Expression::Event {
                                field: EventValue::HitIndex,
                            },
                            comparison: Comparison::Equal,
                            right: Expression::Constant { value: 2. },
                        },
                        then_effects: vec![Effect::ForceDefeatSelf],
                        else_effects: vec![],
                    }],
                )
            }
        } else {
            Trigger {
                subject: Some(other.into()),
                ..Trigger::new(
                    other,
                    BattleEvent::BeforeBeingAttacked,
                    vec![Effect::WithTargets {
                        selection: TargetSelection {
                            area: TargetArea::Slot {
                                row: BattleRow::Front,
                                slot: 0,
                            },
                            ..TargetSelection::new(TargetSide::Friendly)
                        },
                        effects: vec![Effect::ShareHp {
                            target: Target::ContextTarget,
                        }],
                    }],
                )
            }
        };
        s.mechanics.register_trigger(cancel);
        on_target(
            &mut s,
            other,
            BattleEvent::BeforeDamage,
            vec![add("alias", Target::EventSource)],
        );

        let r = simulate(&s, 0).unwrap();
        assert_attack(&r, 2., 2.);
        close(state(&r, PART).hp, if revive { 500. } else { 990. });
        close(state(&r, HERO).energy, 52.);
        close(state(&r, other).energy, 11.);
        close(state(&r, OWNER).energy, 1.);
    }
}

#[test]
fn active_dot_uses_its_own_alias_for_group_marks() {
    for (original, energy) in [(AttackType::Dot, 11.), (AttackType::Direct, 1.)] {
        let mut s = sharing_attack(false, FinalFormulaType::Default);
        for profile in s.mechanics.element_profiles.values_mut() {
            profile.damage_bonus.insert(Element::Wind, 0.);
            profile.resistance.insert(Element::Wind, 0.);
        }
        s.allies[0].actions[0].effects = vec![Effect::WithAttackTypeAlias {
            original,
            regarded_as: AttackType::Insert,
            effects: vec![Effect::DotAttack {
                element: Element::Wind,
                ratio: 1.,
                target: Target::AllEnemies,
            }],
        }];
        watch_marks(&mut s, OWNER, "share");
        reward_follow_up(&mut s);
        let r = simulate(&s, 42).unwrap();
        // 普攻命中标记，持续伤害别名另计 10 点。整次攻击的追击奖励仍排除主动持续伤害。
        close(state(&r, OWNER).energy, energy);
        close(state(&r, HERO).energy, 12.);
    }
}

#[test]
fn true_damage_uses_one_alias_for_hit_callbacks_and_group_marks() {
    let target = Target::AllEnemies;
    for (hit, hp) in [
        (Effect::MaxHpTrueDamage { ratio: 0.1, target }, 910.),
        (Effect::FixedDamage { target }, 10.),
    ] {
        for (original, energy) in [(AttackType::Direct, 1.), (AttackType::TrueDamage, 15.)] {
            let mut s = scenario(vec![unit(HERO, 200.)], vec![vec![unit(OWNER, 1.)]]);
            s.max_actions = 1;
            s.allies[0].actions = vec![action(
                "strike",
                vec![Effect::WithAttackTypeAlias {
                    original,
                    regarded_as: AttackType::Insert,
                    effects: vec![hit.clone()],
                }],
            )];
            // 留 10 点护盾，让按当前生命扣血的目标也能检查收尾标记。
            let mark = war_buff(&mut s, "mark", &[]);
            let shield = Effect::TeamShield {
                key: 7,
                amount: Expression::Constant { value: 10. },
            };
            s.mechanics.register_trigger(Trigger::new(
                OWNER,
                BattleEvent::BattleStart,
                vec![mark, shield],
            ));
            watch_marks(&mut s, OWNER, "mark");
            for event in [
                BattleEvent::BeforeGroupHit,
                BattleEvent::BeforeFirstHit,
                BattleEvent::BeforeBeingAttacked,
                BattleEvent::DamageResolved,
            ] {
                s.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    event,
                    vec![Effect::Conditional {
                        condition: Condition::IncomingFollowUp,
                        then_effects: vec![reward(1.)],
                        else_effects: vec![],
                    }],
                ));
            }
            let r = simulate(&s, 42).unwrap();
            // 普攻标记 1 点，真伤视作追击时另有 4 个回调和 10 点追击标记。
            close(state(&r, OWNER).hp, hp);
            close(state(&r, OWNER).energy, energy);
        }
    }
}
