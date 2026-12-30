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
    let mut s = scene(damage(40., Target::AllEnemies));
    let guard = UnitId(2);
    s.waves[0].push(unit(guard, 1.));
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
    use battle_core::elements::{DamageElement, Element, ElementProfile};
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
        for id in [HERO, ENEMY] {
            s.mechanics.element_profiles.insert(
                id,
                ElementProfile {
                    damage_bonus: [(Element::Fire, 0.)].into(),
                    resistance: [(Element::Fire, 0.)].into(),
                },
            );
        }
        let r = simulate(&s, 42).unwrap();
        close(read(&r, HERO, "success"), hits);
        close(read(&r, HERO, "actual"), 25. * hits);
        close(read(&r, ENEMY, "loss"), 25.);
    }
}
