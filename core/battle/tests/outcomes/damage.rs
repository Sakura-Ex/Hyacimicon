//! 直接伤害按段和原目标登记，保留回调前的生命与扣盾扣血快照。
use crate::common::*;
use battle_core::{engine::simulate, expression::Expression, model::*};

const HERO: UnitId = UnitId(0);
const ENEMY: UnitId = UnitId(1);

fn save(target: Target, key: &str, field: OutcomeField) -> Effect {
    Effect::SetDynamicValue {
        target,
        key: key.into(),
        value: field.read(),
    }
}

fn scene(hit: Effect) -> Scenario {
    use OutcomeField::*;
    let effect = Effect::WithResult {
        effect: Box::new(hit),
        on_each: vec![
            save(Target::ContextTarget, "loss", Actual),
            save(Target::ContextTarget, "shield", Absorbed),
            save(Target::ContextTarget, "amount", Requested),
        ],
        on_complete: vec![
            save(Target::SelfUnit, "count", Count),
            save(Target::SelfUnit, "success", SuccessCount),
            save(Target::SelfUnit, "actual", TotalActual),
            save(Target::SelfUnit, "absorbed", TotalAbsorbed),
            save(Target::SelfUnit, "overflow", TotalOverflow),
            save(
                Target::SelfUnit,
                "interrupted",
                StatusCount {
                    status: EffectStatus::Interrupted,
                },
            ),
        ],
    };
    let mut hero = unit(HERO, 100.);
    hero.actions = vec![action("strike", vec![effect])];
    let mut s = scenario(vec![hero], vec![vec![unit(ENEMY, 1.)]]);
    s.max_actions = 1;
    s
}

fn read(r: &BattleResult, id: UnitId, key: &str) -> f64 {
    state(r, id).dynamic_values[&key.into()]
}

#[test]
fn each_segment_commits_its_own_shield_and_hp_loss() {
    for hits in [1, 2] {
        let mut s = scene(Effect::DynamicDamage {
            scale: Scale::Attack,
            ratio: Expression::Constant { value: 0. },
            flat: Expression::Constant { value: 30. },
            hits,
            can_crit: false,
            target: Target::AllEnemies,
        });
        s.waves[0].push(unit(UnitId(2), 1.));
        s.mechanics.register_trigger(Trigger::new(
            ENEMY,
            BattleEvent::BattleStart,
            vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 30.,
                max_total: 30.,
                duration_turns: 1,
                target: Target::SelfUnit,
            }],
        ));
        let r = simulate(&s, 42).unwrap();
        close(read(&r, HERO, "count"), 2. * f64::from(hits));
        close(read(&r, HERO, "success"), 2. * f64::from(hits));
        close(read(&r, HERO, "actual"), 60. * f64::from(hits) - 30.);
        close(read(&r, HERO, "absorbed"), 30.);
        close(read(&r, ENEMY, "loss"), if hits == 1 { 0. } else { 30. });
        close(read(&r, ENEMY, "shield"), if hits == 1 { 30. } else { 0. });
        close(read(&r, UnitId(2), "loss"), 30.);
    }
}

#[test]
fn shares_do_not_create_direct_receipts() {
    for hit in [
        damage(40., Target::AllEnemies),
        formula(
            AttackType::Direct,
            FinalFormulaType::ByBaseDamage,
            40.,
            true,
        ),
        formula(AttackType::Dot, FinalFormulaType::Default, 40., false),
    ] {
        check_shared_hit(hit);
    }
}

fn check_shared_hit(hit: Effect) {
    let mut s = scene(hit);
    let guard = UnitId(2);
    s.waves[0].push(unit(guard, 1.));
    fire_profiles(&mut s);
    let share = timed_status(
        &mut s,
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
        .register_trigger(Trigger::new(guard, BattleEvent::BattleStart, vec![share]));
    let r = simulate(&s, 42).unwrap();
    close(read(&r, HERO, "count"), 2.);
    close(read(&r, HERO, "actual"), 60.);
    close(read(&r, ENEMY, "amount"), 20.);
    close(read(&r, guard, "loss"), 40.);
    close(state(&r, guard).hp, 940.);
}

#[test]
fn revival_before_and_after_commit_keep_the_original_life() {
    for before in [true, false] {
        let mut s = scene(damage(1200., Target::AllEnemies));
        s.waves[0][0].revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
        if before {
            s.mechanics.register_trigger(Trigger {
                subject: Some(HERO.into()),
                ..Trigger::new(
                    ENEMY,
                    BattleEvent::BeforeFirstHit,
                    vec![Effect::ConsumeHp {
                        cost: HpCost::Max { ratio: 1. },
                        minimum_hp: 0.,
                        target: Target::EventTarget,
                    }],
                )
            });
        }
        let r = simulate(&s, 42).unwrap();
        close(state(&r, ENEMY).hp, 500.);
        assert!(!state(&r, ENEMY).dynamic_values.contains_key(&"loss".into()));
        close(read(&r, HERO, "count"), 1.);
        close(read(&r, HERO, "interrupted"), if before { 1. } else { 0. });
        close(read(&r, HERO, "success"), if before { 0. } else { 1. });
        close(read(&r, HERO, "actual"), if before { 0. } else { 1000. });
        close(read(&r, HERO, "overflow"), if before { 0. } else { 200. });
    }
}

#[test]
fn nested_hit_is_excluded_from_the_outer_snapshot() {
    let mut s = scene(damage(30., Target::AllEnemies));
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        subject: Some(HERO.into()),
        ..Trigger::new(
            HERO,
            BattleEvent::DamageResolved,
            vec![damage(7., Target::AllEnemies)],
        )
    });
    let r = simulate(&s, 42).unwrap();
    close(state(&r, ENEMY).hp, 963.);
    close(read(&r, HERO, "count"), 1.);
    close(read(&r, HERO, "actual"), 30.);
}

#[test]
fn elemental_hits_share_direct_receipts_across_panel_sources() {
    use battle_core::elements::{DamageElement, Element};
    let element = DamageElement::Fixed {
        element: Element::Fire,
    };
    let attack_type = AttackType::Direct;
    let scale = Scale::Attack;
    let target = Target::AbilityTarget;
    let can_crit = false;
    let ratio = Expression::Constant { value: 0. };
    let flat = Expression::Constant { value: 25. };
    for (effect, hits) in [
        (
            Effect::ElementalDamage {
                element,
                attack_type,
                scale,
                target,
                can_crit,
                ratio: ratio.clone(),
                flat: flat.clone(),
            },
            1.,
        ),
        (
            Effect::ElementalDamageBy {
                panel: Target::AbilityTarget,
                element,
                attack_type,
                scale,
                target,
                can_crit,
                ratio: ratio.clone(),
                flat: flat.clone(),
            },
            1.,
        ),
        (
            Effect::DynamicElementalDamage {
                hits: 2,
                element,
                attack_type,
                scale,
                target,
                can_crit,
                ratio,
                flat,
            },
            2.,
        ),
    ] {
        let mut s = scene(effect);
        fire_profiles(&mut s);
        let r = simulate(&s, 42).unwrap();
        close(read(&r, HERO, "success"), hits);
        close(read(&r, HERO, "actual"), 25. * hits);
        close(read(&r, ENEMY, "loss"), 25.);
    }
}

fn formula(kind: AttackType, mode: FinalFormulaType, amount: f64, nonlethal: bool) -> Effect {
    use battle_core::elements::{DamageElement, Element};
    Effect::FormulaDamage {
        scale: Scale::Attack,
        ratio: Expression::Constant { value: 0. },
        flat: Expression::Constant { value: amount },
        element: DamageElement::Fixed {
            element: Element::Fire,
        },
        attack_type: kind,
        final_formula: mode,
        can_crit: false,
        nonlethal,
        target: Target::AllEnemies,
    }
}

fn fire_profiles(s: &mut Scenario) {
    use battle_core::elements::{Element, ElementProfile};
    for unit in s.allies.iter().chain(&s.waves[0]) {
        s.mechanics.element_profiles.insert(
            unit.id,
            ElementProfile {
                damage_bonus: [(Element::Fire, 0.)].into(),
                resistance: [(Element::Fire, 0.)].into(),
            },
        );
    }
}

fn each_branch(s: &mut Scenario) -> &mut Vec<Effect> {
    let Effect::WithResult { on_each, .. } = &mut s.allies[0].actions[0].effects[0] else {
        panic!("expected a wrapped hit");
    };
    on_each
}

#[test]
fn nonlethal_formula_records_shield_hp_floor_and_original_selection() {
    use battle_core::expression::TargetContextField;
    use AttackType::*;
    use FinalFormulaType::*;
    for (kind, mode) in [
        (Direct, ByBaseDamage),
        (Pursued, ByPureDamage),
        (Insert, Default),
        (Maze, Default),
        (Ultimate, Default),
        (Dot, Default),
    ] {
        let mut s = scene(formula(kind, mode, 40., true));
        s.waves[0][0].initial_hp = 11.;
        let mut second = unit(UnitId(2), 1.);
        second.initial_hp = 1.;
        s.waves[0].push(second);
        fire_profiles(&mut s);
        s.mechanics.register_trigger(Trigger::new(
            ENEMY,
            BattleEvent::BattleStart,
            vec![Effect::Shield {
                scale: Scale::Attack,
                ratio: 0.,
                flat: 12.,
                max_total: 12.,
                duration_turns: 1,
                target: Target::SelfUnit,
            }],
        ));
        for (key, field) in [
            ("index", TargetContextField::TargetIndex),
            ("size", TargetContextField::SelectionCount),
        ] {
            each_branch(&mut s).push(Effect::SetDynamicValue {
                key: key.into(),
                target: Target::ContextTarget,
                value: Expression::TargetContext { field },
            });
        }
        let r = simulate(&s, 42).unwrap();
        for (id, index, loss, shield) in [(ENEMY, 1., 10., 12.), (UnitId(2), 2., 0., 0.)] {
            close(state(&r, id).hp, 1.);
            close(read(&r, id, "index"), index);
            close(read(&r, id, "size"), 2.);
            close(read(&r, id, "amount"), 40.);
            close(read(&r, id, "loss"), loss);
            close(read(&r, id, "shield"), shield);
        }
        close(read(&r, HERO, "count"), 2.);
        close(read(&r, HERO, "success"), 2.);
        close(read(&r, HERO, "actual"), 10.);
        close(read(&r, HERO, "absorbed"), 12.);
        close(read(&r, HERO, "overflow"), 58.);
    }
}

#[test]
fn formula_dot_reentry_keeps_interrupted_and_committed_lives_separate() {
    let mut s = scene(formula(
        AttackType::Dot,
        FinalFormulaType::Default,
        1200.,
        false,
    ));
    s.waves[0].push(unit(UnitId(2), 1.));
    for enemy in &mut s.waves[0] {
        enemy.revival = Some(Revival {
            charges: 1,
            hp_fraction: 0.5,
            av_penalty: 0.,
        });
    }
    fire_profiles(&mut s);
    s.mechanics.register_trigger(Trigger {
        uses: 1,
        ..Trigger::new(
            HERO,
            BattleEvent::BeforeDotHit,
            vec![damage(1200., Target::EventTarget)],
        )
    });
    let r = simulate(&s, 42).unwrap();
    for id in [ENEMY, UnitId(2)] {
        close(state(&r, id).hp, 500.);
        assert!(!state(&r, id).dynamic_values.contains_key(&"loss".into()));
    }
    close(read(&r, HERO, "count"), 2.);
    close(read(&r, HERO, "interrupted"), 1.);
    close(read(&r, HERO, "success"), 1.);
    close(read(&r, HERO, "actual"), 1000.);
    close(read(&r, HERO, "overflow"), 200.);
}

#[test]
fn formula_follow_up_reduces_toughness_inside_the_same_segment_once() {
    use battle_core::elements::Element;
    use BattleEvent::*;
    let mut s = scene(formula(
        AttackType::Pursued,
        FinalFormulaType::ByBaseDamage,
        40.,
        true,
    ));
    fire_profiles(&mut s);
    s.waves[0][0].stats.toughness_broken = false;
    s.mechanics.toughness.insert(ENEMY, 30.);
    s.mechanics.max_toughness.insert(ENEMY, 30.);
    s.mechanics
        .natural_weaknesses
        .insert(ENEMY, vec![Element::Fire]);
    each_branch(&mut s).push(Effect::ElementalToughness {
        amount: 10.,
        element: Element::Fire,
        ignore_weakness: 0.,
        efficiency: 0.,
        super_break: None,
        break_damage: BreakDamage {
            level_multiplier: 100.,
            stance_unit: 10.,
            break_effect: 0.,
        },
        target: Target::ContextTarget,
    });
    let effects = std::mem::take(&mut s.allies[0].actions[0].effects);
    s.allies[0].actions[0].effects = vec![Effect::AttackSegment { effects }];
    for (event, key) in [(AttackSegmentEnd, "segment"), (AttackCompleted, "attack")] {
        s.mechanics.register_trigger(Trigger::new(
            HERO,
            event,
            vec![Effect::SetDynamicValue {
                key: key.into(),
                target: Target::SelfUnit,
                value: Expression::Event {
                    field: EventValue::ToughnessLoss,
                },
            }],
        ));
    }
    for event in [
        AttackStart.into(),
        BeforeAttackHit.into(),
        Hit.into(),
        DamageResolved.into(),
        AttackSegmentEnd.into(),
        AttackCompleted.into(),
        EffectKind::FormulaDamage.on_start(),
        EffectKind::FormulaDamage.on_end(),
    ] {
        let mut probe = s.clone();
        let label = format!("{event:?}");
        probe.mechanics.register_trigger(Trigger::new(
            HERO,
            event,
            vec![Effect::Energy {
                target: Target::SelfUnit,
                amount: 1.,
            }],
        ));
        let r = simulate(&probe, 42).unwrap();
        assert_eq!(r.actions, 1);
        assert_eq!(state(&r, HERO).energy, 1., "{label}");
        close(state(&r, ENEMY).hp, 960.);
        close(state(&r, ENEMY).toughness, 20.);
        close(read(&r, HERO, "segment"), 10.);
        close(read(&r, HERO, "attack"), 10.);
        close(read(&r, HERO, "actual"), 40.);
    }
}

#[test]
fn formula_receipts_preserve_invalid_classification_errors() {
    use AttackType::*;
    use FinalFormulaType::*;
    for (kind, mode, error) in [
        (Dot, ByBaseDamage, "use instant_dot or a periodic modifier"),
        (Dot, ByPureDamage, "use instant_dot or a periodic modifier"),
        (Elation, Default, "use elation_damage"),
        (
            TrueDamage,
            Default,
            "ordinary elemental damage cannot use the true damage classification",
        ),
    ] {
        let mut s = scene(formula(kind, mode, 10., false));
        fire_profiles(&mut s);
        let message = simulate(&s, 42).unwrap_err();
        assert!(message.contains(error), "{message}");
    }
}
