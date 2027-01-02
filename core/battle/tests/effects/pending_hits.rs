//! 回调中复活时，待结算的命中和分摊仍属于先前的生命。
mod group_marks;
mod guard_payment;

use crate::common::*;
use battle_core::{
    elements::{DamageElement, Element, ElementProfile},
    engine::simulate,
    expression::Expression,
    model::*,
};

const HERO: UnitId = UnitId(0);
const OWNER: UnitId = UnitId(1);
const PART: UnitId = UnitId(2);

fn empty_hp() -> Effect {
    Effect::ConsumeHp {
        cost: HpCost::Max { ratio: 1. },
        minimum_hp: 0.,
        target: Target::EventTarget,
    }
}

fn reward(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

fn summon(reserve: usize, position: EnemyPlacement) -> Trigger {
    Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::SummonEnemyAt {
            reserve,
            position,
            inherit_hp: false,
            delay_ratio: 1.,
        }],
    )
}

fn record(key: &str, field: EventValue) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: Expression::Event { field },
        target: Target::SelfUnit,
    }
}

fn scene(shared: bool, effects: Vec<Effect>) -> Scenario {
    let mut hero = unit(HERO, 100.);
    hero.actions = vec![action("strike", effects)];
    let mut owner = unit(OWNER, 1.);
    owner.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let mut s = scenario(vec![hero], vec![vec![owner, unit(PART, 1.)]]);
    s.max_actions = 1;
    s.mechanics.enemy_reserves.insert(PART, OWNER);
    if shared {
        s.mechanics.shared_hp_reserves.insert(PART);
    }
    s.mechanics
        .register_trigger(summon(0, EnemyPlacement::BeforeCaster));
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::AttackCompleted,
        vec![
            record("hits", EventValue::HitIndex),
            record("targets", EventValue::TargetCount),
        ],
    ));
    s.mechanics.register_trigger(Trigger::new(
        PART,
        BattleEvent::AfterBeingAttacked,
        vec![reward(1.)],
    ));
    s
}

fn assert_attack(r: &BattleResult, hits: f64, targets: f64) {
    let values = &state(r, HERO).dynamic_values;
    close(values[&"hits".into()], hits);
    close(values[&"targets".into()], targets);
}

fn strike_part(effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot: 0,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects,
    }
}

/// 生命池由召唤者持有，收尾名单和标记仍属于两次受击的部位。
#[test]
fn after_attack_visits_the_marked_shared_part_once_while_its_owner_is_pending() {
    let target = Target::ContextTarget;
    let mut s = scene(
        true,
        vec![Effect::DeferDeathSettlement {
            effects: vec![Effect::AttackInstance {
                effects: vec![strike_part(vec![damage(10., target), damage(5., target)])],
            }],
        }],
    );
    s.waves[0][0].initial_hp = 5.;
    s.waves[0][0].revival = None;
    let mark = war_buff(&mut s, "part", &[]);
    s.mechanics.register_trigger(Trigger::new(
        PART,
        BattleEvent::BeforeBeingAttacked,
        vec![mark],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::AfterAttack,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                area: TargetArea::AttackTargetsIncludingPendingDeath,
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![Effect::Conditional {
                condition: Condition::HasModifier {
                    id: "part".into(),
                    target,
                },
                then_effects: vec![reward(1.)],
                else_effects: vec![reward(10.)],
            }],
        }],
    ));

    let r = simulate(&s, 42).unwrap();
    assert_attack(&r, 2., 1.);
    close(state(&r, HERO).energy, 1.);
}

/// 同层伤害可以追击归零者，批量拉条只移动仍存活的单位。复活保留原行动距离。
#[test]
fn selected_advance_skips_pending_targets_inside_deferred_damage() {
    let mut s = scene(
        false,
        vec![Effect::DeferDeathSettlement {
            effects: vec![
                damage(10., Target::EnemyLowestHp),
                Effect::WithTargets {
                    selection: TargetSelection {
                        area: TargetArea::AllIncludingPendingDeath {
                            include_unselectable: false,
                        },
                        ..TargetSelection::new(TargetSide::Opposing)
                    },
                    effects: vec![Effect::Advance {
                        fraction: 1.,
                        target: Target::ContextTarget,
                    }],
                },
            ],
        }],
    );
    s.waves[0][0].initial_hp = 5.;

    let r = simulate(&s, 42).unwrap();
    close(state(&r, OWNER).hp, 500.);
    // 施放者首次行动经过 100 AV，速度为 1 的召唤者从标准距离走了 100。
    close(state(&r, OWNER).remaining_distance, 9900.);
    close(state(&r, PART).remaining_distance, 0.);
}

#[test]
fn pre_hit_revival_stops_later_callbacks_until_the_next_hit() {
    use BattleEvent::*;
    for shared in [false, true] {
        for (event, before) in [
            (BeforeGroupHit, 1.),
            (BeforeFirstHit, 3.),
            (BeforeBeingAttacked, 7.),
        ] {
            let hit = damage(100., Target::ContextTarget);
            let mut s = scene(shared, vec![strike_part(vec![hit.clone()])]);
            if !shared {
                s.waves[0][1].revival = s.waves[0][0].revival.clone();
            }
            // 为每个回调分配独立的能量值，完整命中应依次收到全部五个回调。
            for (callback, amount) in [
                (BeforeGroupHit, 1.),
                (BeforeFirstHit, 2.),
                (BeforeBeingAttacked, 4.),
                (BeforeDamage, 8.),
                (DamageResolved, 16.),
            ] {
                s.mechanics.register_trigger(Trigger::new(
                    PART,
                    callback,
                    vec![Effect::Energy {
                        target: Target::EventSource,
                        amount,
                    }],
                ));
            }
            s.mechanics.register_trigger(Trigger {
                uses: 1,
                ..Trigger::new(PART, event, vec![empty_hp()])
            });
            let r = simulate(&s, 0).unwrap();
            close(state(&r, PART).hp, 500.);
            close(state(&r, PART).energy, 0.);
            close(state(&r, HERO).energy, before);
            assert_attack(&r, 0., 0.);

            // 同次攻击的下一击重新取得生命和首次命中资格。
            s.allies[0].actions[0].effects = vec![strike_part(vec![hit.clone(), hit])];
            let r = simulate(&s, 0).unwrap();
            close(state(&r, PART).hp, 400.);
            close(state(&r, PART).energy, 1.);
            close(state(&r, HERO).energy, before + 31.);
            assert_attack(&r, 1., 1.);
        }
    }
}

fn check_true_damage_guard(hit: Effect, first_hp: f64) {
    let (first, guarded, attacker) = (UnitId(0), UnitId(1), UnitId(2));
    let mut enemy = unit(attacker, 200.);
    enemy.actions = vec![action("sweep", vec![hit])];
    let mut s = scenario(vec![unit(first, 1.), unit(guarded, 1.)], vec![vec![enemy]]);
    s.max_actions = 1;
    s.mechanics.ally_positions = [0, 1]
        .map(|slot| BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        })
        .into();
    // 第二人血量最低，护卫回调应能看到第一人已结算的命中。
    s.allies[1].initial_hp = 60.;
    s.mechanics.register_trigger(Trigger::new(
        guarded,
        BattleEvent::BeforeFrontCharacterDamage,
        vec![record("prior_hits", EventValue::HitIndex)],
    ));
    s.mechanics.register_trigger(Trigger::new(
        attacker,
        BattleEvent::AttackCompleted,
        vec![
            record("hits", EventValue::HitIndex),
            record("targets", EventValue::TargetCount),
        ],
    ));
    for (revive, hp, hits) in [(false, 0., 2.), (true, 500., 1.)] {
        if revive {
            s.allies[1].revival = Some(Revival {
                charges: 1,
                hp_fraction: 0.5,
                av_penalty: 0.,
            });
            s.mechanics.register_trigger(Trigger::new(
                guarded,
                BattleEvent::BeforeFrontCharacterDamage,
                vec![Effect::ForceDefeatSelf],
            ));
        }
        let r = simulate(&s, 42).unwrap();
        let target = state(&r, guarded);
        let values = &state(&r, attacker).dynamic_values;
        close(state(&r, first).hp, first_hp);
        close(target.dynamic_values[&"prior_hits".into()], 1.);
        assert_eq!(target.revivals_left, 0);
        close(target.hp, hp);
        close(values[&"hits".into()], hits);
        close(values[&"targets".into()], hits);
    }
}

#[test]
fn max_hp_true_damage_skips_the_life_revived_during_guard() {
    check_true_damage_guard(
        Effect::MaxHpTrueDamage {
            ratio: 0.1,
            target: Target::AllEnemies,
        },
        900.,
    );
}

#[test]
fn fixed_damage_skips_the_life_revived_during_guard() {
    check_true_damage_guard(
        Effect::FixedDamage {
            target: Target::AllEnemies,
        },
        0.,
    );
}

fn formula_hit(final_formula: FinalFormulaType, attack_type: AttackType, target: Target) -> Effect {
    Effect::FormulaDamage {
        nonlethal: false,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 10. },
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type,
        final_formula,
        can_crit: false,
        target,
    }
}

fn sharing_attack(shared: bool, final_formula: FinalFormulaType) -> Scenario {
    let mut s = scene(
        shared,
        vec![
            Effect::SetHiddenWeakness {
                target: Target::AllEnemies,
                element: Some(Element::Ice),
            },
            formula_hit(final_formula, AttackType::Pursued, Target::AllEnemies),
        ],
    );
    for id in [HERO, OWNER, PART] {
        s.mechanics.element_profiles.insert(
            id,
            ElementProfile {
                damage_bonus: [(Element::Ice, 0.)].into(),
                resistance: [(Element::Ice, 0.)].into(),
            },
        );
    }
    for id in [OWNER, PART] {
        s.mechanics
            .natural_weaknesses
            .insert(id, vec![Element::Fire]);
    }
    war_buff(&mut s, "share", &[]);
    s.mechanics.damage_shares.insert("share".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "share".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllAllies,
        }],
    ));
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::DamageResolved,
        vec![
            Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::SharedDamage,
                },
                then_effects: vec![reward(10.)],
                else_effects: vec![reward(1.)],
            },
            record("resolved", EventValue::HitIndex),
        ],
    ));
    s
}

fn revive_owner(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger {
        subject: Some(HERO.into()),
        ..Trigger::new(
            OWNER,
            BattleEvent::BeforeDamage,
            vec![Effect::Conditional {
                condition: Condition::EventFlag {
                    flag: EventFlag::TargetIsSelf,
                },
                then_effects: vec![empty_hp()],
                else_effects: vec![],
            }],
        )
    });
}

fn ice_visible(r: &BattleResult, id: UnitId) -> bool {
    state(r, id)
        .weaknesses
        .as_ref()
        .unwrap()
        .all
        .contains(&Element::Ice)
}

#[test]
fn later_target_revival_cancels_only_shares_from_the_old_life() {
    use FinalFormulaType::*;
    for formula in [Default, ByBaseDamage, ByPureDamage] {
        for shared in [false, true] {
            let mut s = sharing_attack(shared, formula);
            let control = simulate(&s, 0).unwrap();
            close(state(&control, OWNER).hp, if shared { 980. } else { 985. });
            close(state(&control, PART).hp, if shared { 980. } else { 995. });
            close(state(&control, HERO).energy, 12.);
            assert_attack(&control, 2., 2.);
            assert!(ice_visible(&control, PART) && ice_visible(&control, OWNER));

            revive_owner(&mut s);
            let r = simulate(&s, 0).unwrap();
            // 独立生命的部位保留自己的 5 点。共生部位的两份伤害一起取消。
            let valid = if shared { 0. } else { 1. };
            close(state(&r, OWNER).hp, 500.);
            close(state(&r, PART).hp, if shared { 500. } else { 995. });
            close(state(&r, HERO).energy, valid);
            close(state(&r, PART).energy, valid);
            assert_attack(&r, valid, valid);
            assert_eq!(ice_visible(&r, PART), !shared);
            assert!(!ice_visible(&r, OWNER));
        }
    }
}

#[test]
fn reviving_the_original_target_also_cancels_its_independent_guards_share() {
    let mut s = sharing_attack(false, FinalFormulaType::Default);
    s.waves[0][1].revival = s.waves[0][0].revival.clone();
    s.mechanics.register_trigger(Trigger::new(
        PART,
        BattleEvent::BeforeDamage,
        vec![Effect::Conditional {
            condition: Condition::EventFlag {
                flag: EventFlag::TargetIsSelf,
            },
            then_effects: vec![],
            else_effects: vec![Effect::ForceDefeatSelf],
        }],
    ));
    let r = simulate(&s, 0).unwrap();
    close(state(&r, PART).hp, 500.);
    close(state(&r, OWNER).hp, 990.);
    close(state(&r, HERO).energy, 1.);
    assert_attack(&r, 1., 1.);
    assert!(!ice_visible(&r, PART));
    assert!(ice_visible(&r, OWNER));
}

fn additional_insert(counts_as_hit: bool) -> Effect {
    Effect::AdditionalDamage {
        from_context: false,
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: 10. },
        element: DamageElement::Fixed {
            element: Element::Ice,
        },
        attack_type: AttackType::Insert,
        can_crit: false,
        target: Target::AllEnemies,
        counts_as_hit,
    }
}

fn reward_follow_up(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::AttackCompleted,
        vec![Effect::Conditional {
            condition: Condition::AttackIncludesFollowUp,
            then_effects: vec![reward(50.)],
            else_effects: vec![],
        }],
    ));
}

#[test]
fn formula_follow_up_counts_on_its_own_and_after_a_cancelled_additional_hit() {
    use FinalFormulaType::*;
    for formula in [Default, ByBaseDamage, ByPureDamage] {
        for first in [
            formula_hit(formula, AttackType::Insert, Target::ContextTarget),
            Effect::WithAttackTypeAlias {
                original: AttackType::Direct,
                regarded_as: AttackType::Insert,
                effects: vec![formula_hit(
                    formula,
                    AttackType::Direct,
                    Target::ContextTarget,
                )],
            },
        ] {
            let mut s = sharing_attack(true, formula);
            s.allies[0].actions[0].effects = vec![strike_part(vec![first])];
            reward_follow_up(&mut s);
            let single = simulate(&s, 0).unwrap();
            assert_attack(&single, 1., 1.);
            close(state(&single, OWNER).hp, 990.);
            // 原命中和分摊分别回能 1、10，整次攻击的追击奖励只发一次。
            close(state(&single, HERO).energy, 61.);

            s.allies[0].actions[0].effects.push(additional_insert(true));
            revive_owner(&mut s);
            let cancelled = simulate(&s, 0).unwrap();
            assert_attack(&cancelled, 1., 1.);
            close(state(&cancelled, OWNER).hp, 500.);
            close(state(&cancelled, HERO).energy, 61.);
        }
    }
}

#[test]
fn dot_and_derived_damage_aliases_do_not_grant_the_attack_follow_up_reward() {
    use FinalFormulaType::*;
    for final_formula in [Default, ByBaseDamage, ByPureDamage] {
        let mut s = sharing_attack(true, final_formula);
        s.mechanics
            .battle_profiles
            .insert(HERO, BattleProfile::new(1, None, Element::Ice));
        for profile in s.mechanics.element_profiles.values_mut() {
            profile.damage_bonus.insert(Element::Wind, 0.);
            profile.resistance.insert(Element::Wind, 0.);
        }
        s.allies[0].actions[0].effects = vec![strike_part(vec![
            Effect::WithAttackTypeAlias {
                original: AttackType::Dot,
                regarded_as: AttackType::Insert,
                effects: vec![Effect::DotAttack {
                    element: Element::Wind,
                    ratio: 1.,
                    target: Target::ContextTarget,
                }],
            },
            Effect::WithAttackTypeAlias {
                original: AttackType::Pursued,
                regarded_as: AttackType::Insert,
                effects: vec![Effect::DerivedDamage {
                    source: Target::SelfUnit,
                    amount: Expression::Constant { value: 10. },
                    final_formula,
                    target: Target::ContextTarget,
                }],
            },
        ])];
        reward_follow_up(&mut s);
        let r = simulate(&s, 0).unwrap();
        // 主动持续伤害登记一次命中。两笔伤害均分摊，但都不贡献整次攻击的追击奖励。
        assert_attack(&r, 1., 1.);
        close(state(&r, OWNER).hp, 980.);
        close(state(&r, HERO).energy, 22.);
    }
}

#[test]
fn follow_up_reward_requires_a_surviving_counted_hit() {
    for counts_as_hit in [true, false] {
        for (shared, revive, prior_insert, hp, energy) in [
            (true, true, false, 500., 11.),
            (true, true, true, 500., 11.),
            (true, false, false, 976., 23.),
            (false, true, false, 500., 12.),
        ] {
            let mut s = sharing_attack(shared, FinalFormulaType::Default);
            let mut first = strike_part(vec![damage(4., Target::ContextTarget)]);
            if prior_insert {
                first = Effect::WithAttackTypeAlias {
                    original: AttackType::Direct,
                    regarded_as: AttackType::Insert,
                    effects: vec![first],
                };
            }
            s.allies[0].actions[0].effects = vec![first, additional_insert(counts_as_hit)];
            if revive {
                revive_owner(&mut s);
            }
            reward_follow_up(&mut s);
            let r = simulate(&s, 0).unwrap();
            assert_attack(&r, 1., 1.);
            close(state(&r, OWNER).hp, hp);
            // 共生主体复活时整段取消。独立部位仍然承担自己的 5 点伤害。
            let valid = !shared || !revive;
            let bonus = if prior_insert || (valid && counts_as_hit) {
                50.
            } else {
                0.
            };
            close(state(&r, HERO).energy, energy + bonus);
        }
    }
}

fn add_other(s: &mut Scenario, position: EnemyPlacement) -> UnitId {
    let other = UnitId(3);
    s.waves[0].push(unit(other, 1.));
    s.mechanics.enemy_reserves.insert(other, OWNER);
    s.mechanics.register_trigger(summon(1, position));
    let profile = s.mechanics.element_profiles[&PART].clone();
    s.mechanics.element_profiles.insert(other, profile);
    other
}

fn record_damage_preview(s: &mut Scenario) {
    s.mechanics.register_trigger(Trigger::new(
        HERO,
        BattleEvent::BeforeDamage,
        vec![
            record("preview_hit", EventValue::HitIndex),
            record("preview_targets", EventValue::TargetCount),
            Effect::DynamicEnergy {
                amount: Expression::Event {
                    field: EventValue::HitIndex,
                },
                target: Target::SelfUnit,
            },
        ],
    ));
}

fn assert_preview(r: &BattleResult, hits: f64) {
    let values = &state(r, HERO).dynamic_values;
    close(values[&"preview_hit".into()], hits);
    close(values[&"preview_targets".into()], hits);
    close(values[&"resolved".into()], hits);
    assert_attack(r, hits, hits);
}

#[test]
fn rebinding_the_previous_target_updates_the_next_damage_preview() {
    use FinalFormulaType::*;
    for formula in [Some(Default), Some(ByBaseDamage), Some(ByPureDamage), None] {
        for prebound in [true, false] {
            let mut s = sharing_attack(false, formula.unwrap_or(Default));
            s.waves[0][0].revival = None;
            if formula.is_none() {
                for profile in s.mechanics.element_profiles.values_mut() {
                    profile.damage_bonus.insert(Element::Wind, 0.);
                    profile.resistance.insert(Element::Wind, 0.);
                }
                s.allies[0].actions[0].effects = vec![Effect::DotAttack {
                    element: Element::Wind,
                    ratio: 1.,
                    target: Target::AllEnemies,
                }];
            }
            let bind = Effect::ShareHp {
                target: Target::AllAllies,
            };
            if prebound {
                s.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    BattleEvent::BattleStart,
                    vec![bind.clone()],
                ));
            }
            s.mechanics.register_trigger(Trigger {
                subject: Some(OWNER.into()),
                ..Trigger::new(OWNER, BattleEvent::BeforeBeingAttacked, vec![bind])
            });
            record_damage_preview(&mut s);

            let r = simulate(&s, 0).unwrap();
            // 已经共生时重复绑定保留首击。首次改绑会让首击及分摊一起失效。
            let hits = if prebound { 2. } else { 1. };
            assert_preview(&r, hits);
            close(state(&r, OWNER).hp, 1000. - hits * 10.);
            close(state(&r, PART).hp, state(&r, OWNER).hp);
            // 两次预览按各自的序号回能，另加原命中和分摊的结算奖励。
            close(state(&r, HERO).energy, if prebound { 15. } else { 3. });
        }
    }
}

#[test]
fn pre_hit_revival_of_a_previous_target_updates_the_current_preview() {
    for event in [BattleEvent::BeforeGroupHit, BattleEvent::BeforeFirstHit] {
        let mut s = sharing_attack(false, FinalFormulaType::Default);
        s.waves[0][1].revival = s.waves[0][0].revival.clone();
        s.mechanics.register_trigger(Trigger {
            subject: Some(HERO.into()),
            ..Trigger::new(
                PART,
                event,
                vec![Effect::Conditional {
                    condition: Condition::EventFlag {
                        flag: EventFlag::TargetIsSelf,
                    },
                    then_effects: vec![],
                    else_effects: vec![Effect::ForceDefeatSelf],
                }],
            )
        });
        // 本人受击响应只看到已命中的目标。固定回能 1 点用于确认回调确实触发。
        let prior = |field| Effect::DynamicEnergy {
            target: Target::SelfUnit,
            amount: Expression::Event { field },
        };
        s.mechanics.register_trigger(Trigger {
            subject: Some(OWNER.into()),
            ..Trigger::new(
                OWNER,
                BattleEvent::BeforeBeingAttacked,
                vec![
                    reward(1.),
                    prior(EventValue::HitIndex),
                    prior(EventValue::TargetCount),
                ],
            )
        });
        record_damage_preview(&mut s);
        let r = simulate(&s, 0).unwrap();
        close(state(&r, OWNER).energy, 1.);
        assert_preview(&r, 1.);
        close(state(&r, PART).hp, 500.);
        close(state(&r, OWNER).hp, 990.);
        close(state(&r, HERO).energy, 3.);
    }
}

#[test]
fn later_damage_previews_skip_cancelled_hits_and_targets() {
    use FinalFormulaType::*;
    for formula in [Default, ByBaseDamage, ByPureDamage] {
        let mut s = sharing_attack(true, formula);
        let other = add_other(&mut s, EnemyPlacement::Last);
        s.mechanics.shared_hp_reserves.insert(other);
        revive_owner(&mut s);
        record_damage_preview(&mut s);
        let r = simulate(&s, 0).unwrap();
        // 第二个目标复活使首击失效，第三个目标在预览和实际结算时都应是第一击。
        assert_preview(&r, 1.);
    }
}

#[test]
fn cancelled_batch_keeps_earlier_hits_and_renumbers_the_survivor() {
    for previous in [false, true] {
        let mut s = sharing_attack(true, FinalFormulaType::Default);
        let other = add_other(&mut s, EnemyPlacement::Last);
        s.mechanics.shared_hp_reserves.insert(other);
        if previous {
            s.allies[0].actions[0]
                .effects
                .insert(0, strike_part(vec![damage(4., Target::ContextTarget)]));
        }
        revive_owner(&mut s);
        let r = simulate(&s, 0).unwrap();
        // 后一个部位命中新生命，前一段已结算的命中仍计入收尾。
        close(state(&r, OWNER).hp, 490.);
        let hits = if previous { 2. } else { 1. };
        assert_attack(&r, hits, hits);
        close(state(&r, HERO).dynamic_values[&"resolved".into()], hits);
        close(state(&r, PART).energy, if previous { 1. } else { 0. });
        assert!(!ice_visible(&r, PART));
    }
}

#[cfg(feature = "diagnostics")]
#[test]
fn player_events_keep_the_nested_hit_but_drop_the_cancelled_one() {
    use battle_core::engine::{BattleSession, BattleStep};
    let mut s = sharing_attack(true, FinalFormulaType::Default);
    let other = add_other(&mut s, EnemyPlacement::Last);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            HERO,
            BattleEvent::BeforeDamage,
            vec![Effect::AttackInstance {
                effects: vec![damage(1., Target::EventTarget)],
            }],
        )
    });
    revive_owner(&mut s);
    let mut session = BattleSession::new_player(&s, 0).unwrap();
    let BattleStep::Decision(d) = session.advance().unwrap() else {
        panic!("expected attack")
    };
    let (id, op) = (d.id, d.legal[0].clone());
    session.submit(id, Some(op)).unwrap();
    assert!(matches!(
        session.advance().unwrap(),
        BattleStep::Finished(_)
    ));
    let events = session.interval_events().unwrap();
    let targets: Vec<_> = events
        .iter()
        .filter(|e| e.kind == "hit_target")
        .map(|e| e.target.clone())
        .collect();
    assert_eq!(targets, [Some(PART.into()), Some(other.into())]);
    assert!(events
        .iter()
        .enumerate()
        .all(|(i, e)| e.index as usize == i));
}

#[test]
fn cancelling_a_later_hit_preserves_the_first_targets_marks() {
    let mut s = sharing_attack(true, FinalFormulaType::Default);
    let other = add_other(&mut s, EnemyPlacement::First);
    let mark = war_buff(&mut s, "marked", &[]);
    s.mechanics
        .register_trigger(Trigger::new(other, BattleEvent::BattleStart, vec![mark]));
    revive_owner(&mut s);
    s.mechanics.register_trigger(Trigger::new(
        other,
        BattleEvent::AfterAttack,
        vec![Effect::Conditional {
            condition: Condition::GroupHitOwnedModifier {
                id: "marked".into(),
                follow_up: false,
            },
            then_effects: vec![reward(1.)],
            else_effects: vec![],
        }],
    ));
    // 首个敌人的有效命中已见到标记。后续回调即使移除了它，收尾仍应看到这次命中。
    close(state(&simulate(&s, 0).unwrap(), other).energy, 1.);
    s.mechanics.register_trigger(Trigger::new(
        other,
        BattleEvent::Revive,
        vec![Effect::RemoveModifier {
            id: "marked".into(),
            target: Target::SelfUnit,
            from_any_source: true,
        }],
    ));
    let r = simulate(&s, 0).unwrap();
    assert_attack(&r, 1., 1.);
    close(state(&r, other).energy, 1.);
    assert!(!state(&r, other).modifiers.iter().any(|m| m.id == "marked"));
}

#[test]
fn nested_attack_can_hit_the_new_life_without_resuming_its_parent() {
    let mut s = scene(
        true,
        vec![strike_part(vec![damage(100., Target::ContextTarget)])],
    );
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            HERO,
            BattleEvent::BeforeFirstHit,
            vec![
                empty_hp(),
                Effect::AttackInstance {
                    effects: vec![damage(7., Target::EventTarget)],
                },
            ],
        )
    });
    let r = simulate(&s, 0).unwrap();
    close(state(&r, PART).hp, 493.);
    close(state(&r, PART).energy, 1.);
    assert_attack(&r, 0., 0.);
}

#[test]
fn retry_reads_shields_from_the_new_life() {
    let hit = damage(10., Target::ContextTarget);
    let mut s = scene(true, vec![strike_part(vec![hit.clone(), hit])]);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::TeamShield {
            key: 7,
            amount: Expression::Constant { value: 10. },
        }],
    ));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            HERO,
            BattleEvent::BeforeFirstHit,
            vec![
                Effect::TrueDamage {
                    amount: Expression::Constant { value: 10. },
                    target: Target::EventTarget,
                },
                empty_hp(),
            ],
        )
    });
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::UnitAttacked,
        vec![Effect::Conditional {
            condition: Condition::AttackedWithShield { key: 7 },
            then_effects: vec![reward(1.)],
            else_effects: vec![reward(2.)],
        }],
    ));
    let r = simulate(&s, 0).unwrap();
    close(state(&r, PART).hp, 490.);
    close(state(&r, OWNER).energy, 2.);
}

// 50 AV 量子击破部位，100 AV 群攻先选部位再选主体，145 AV 纠缠结算。
fn entangled_part() -> Scenario {
    let mut s = scene(true, vec![damage(10., Target::AllEnemies)]);
    war_buff(&mut s, "share", &[]);
    s.mechanics.damage_shares.insert("share".into(), 0.5);
    s.mechanics.register_trigger(Trigger::new(
        OWNER,
        BattleEvent::BattleStart,
        vec![Effect::AddModifier {
            id: "share".into(),
            stacks: Expression::Constant { value: 1. },
            target: Target::AllAllies,
        }],
    ));
    let part = &mut s.waves[0][1];
    part.stats.speed = 100.;
    part.stats.toughness_broken = false;
    s.mechanics
        .natural_weaknesses
        .insert(PART, vec![Element::Quantum]);
    s.mechanics.toughness.insert(PART, 10.);
    s.mechanics.max_toughness.insert(PART, 20.);
    let mut skill = action(
        "break",
        vec![strike_part(vec![Effect::ElementalToughness {
            amount: 10.,
            element: Element::Quantum,
            ignore_weakness: 0.,
            efficiency: 0.,
            super_break: None,
            break_damage: BreakDamage {
                level_multiplier: 100.,
                stance_unit: 10.,
                break_effect: 0.,
            },
            target: Target::ContextTarget,
        }])],
    );
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    let hero = &mut s.allies[0];
    hero.stats.speed = 200.;
    hero.actions.insert(0, skill);
    s.ally_skill_points.initial = 1;
    s.max_actions = 3;
    s.max_av = 101.;
    revive_owner(&mut s);
    s
}

// 每层纠缠在部位回合开始时扣除共生主体 60 点生命。
fn assert_entanglement(mut s: Scenario, hits: f64, hp: f64, stacks: u32, after_tick: f64) {
    let r = simulate(&s, 0).unwrap();
    assert_attack(&r, hits, hits);
    close(state(&r, PART).energy, hits);
    close(state(&r, OWNER).hp, hp);
    let actual = state(&r, PART)
        .modifiers
        .iter()
        .find(|m| m.id == "break/entanglement")
        .expect("部位应保留上次行动施加的纠缠")
        .stacks;

    s.max_av = 146.;
    let end = simulate(&s, 0).unwrap();
    let remaining = state(&end, OWNER).hp;
    assert_eq!(actual, stacks, "纠缠结算后主体剩余 {remaining} 点生命");
    close(remaining, after_tick);
}

#[test]
fn cancelled_part_hit_keeps_the_original_entanglement_stack() {
    assert_entanglement(entangled_part(), 0., 500., 1, 440.);
}

#[test]
fn retry_on_the_new_life_adds_one_entanglement_stack() {
    let mut s = entangled_part();
    s.allies[0].actions[1]
        .effects
        .push(strike_part(vec![damage(10., Target::ContextTarget)]));
    assert_entanglement(s, 1., 490., 2, 370.);
}

#[test]
fn dot_attack_cancellation_drops_the_attack_registration() {
    for event in [BattleEvent::BeforeDamage, BattleEvent::BeforeDotHit] {
        let mut s = sharing_attack(true, FinalFormulaType::Default);
        for profile in s.mechanics.element_profiles.values_mut() {
            profile.damage_bonus.insert(Element::Wind, 0.);
            profile.resistance.insert(Element::Wind, 0.);
        }
        s.allies[0].actions[0].effects = vec![strike_part(vec![Effect::DotAttack {
            element: Element::Wind,
            ratio: 0.1,
            target: Target::ContextTarget,
        }])];
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            BattleEvent::BeforeDamage,
            vec![record("preview_hit", EventValue::HitIndex)],
        ));
        let valid = simulate(&s, 0).unwrap();
        assert_attack(&valid, 1., 1.);
        close(
            state(&valid, HERO).dynamic_values[&"preview_hit".into()],
            1.,
        );
        s.mechanics
            .register_trigger(Trigger::new(OWNER, event, vec![empty_hp()]));
        let r = simulate(&s, 0).unwrap();
        close(state(&r, OWNER).hp, 500.);
        assert_attack(&r, 0., 0.);
    }
}

#[test]
fn counted_follow_up_damage_from_after_attack_reaches_attack_completed() {
    for counts_as_hit in [false, true] {
        for split in [false, true] {
            let mut s = scene(false, vec![damage(5., Target::AllEnemies)]);
            for id in [HERO, OWNER, PART] {
                s.mechanics.element_profiles.insert(
                    id,
                    ElementProfile {
                        damage_bonus: [(Element::Ice, 0.)].into(),
                        resistance: [(Element::Ice, 0.)].into(),
                    },
                );
            }
            if split {
                war_buff(&mut s, "share", &[]);
                s.mechanics.damage_shares.insert("share".into(), 0.5);
                s.mechanics.register_trigger(Trigger::new(
                    OWNER,
                    BattleEvent::BattleStart,
                    vec![Effect::AddModifier {
                        id: "share".into(),
                        stacks: Expression::Constant { value: 1. },
                        target: Target::AllAllies,
                    }],
                ));
            }
            s.mechanics.register_trigger(Trigger::new(
                HERO,
                BattleEvent::AfterAttack,
                vec![additional_insert(counts_as_hit)],
            ));
            reward_follow_up(&mut s);
            let r = simulate(&s, 42).unwrap();
            close(state(&r, HERO).energy, if counts_as_hit { 50. } else { 0. });
            close(state(&r, PART).hp, if split { 992.5 } else { 985. });
            close(state(&r, OWNER).hp, if split { 977.5 } else { 985. });
        }
    }
}
