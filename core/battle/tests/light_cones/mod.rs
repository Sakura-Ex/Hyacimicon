//! 用独立期望值核对五档叠影、命中筛选和需要战斗输入的公式。
use battle_core::light_cones::{formulas::*, *};
use battle_core::model::LightConeId;
use battle_core::{expression::Expression, modifiers::Property};

#[test]
fn attack_filters_and_rank_params() {
    for (id, tags, first, step) in [
        (
            LightConeId::COLLAPSING_SKY,
            [true, true, false, false],
            0.20,
            0.05,
        ),
        (
            LightConeId::DATA_BANK,
            [false, false, true, false],
            0.28,
            0.07,
        ),
        (
            LightConeId::A_TRAIL_OF_BYGONE_BLOOD,
            [false, true, true, false],
            0.24,
            0.04,
        ),
        (
            LightConeId::A_DREAM_SCENTED_IN_WHEAT,
            [false, false, true, true],
            0.24,
            0.04,
        ),
        (
            LightConeId::SEE_YOU_AT_THE_END,
            [false, true, false, true],
            0.24,
            0.04,
        ),
    ] {
        for rank in 1..=5 {
            let bonus = attack_type_bonus(id, rank).unwrap();
            let [basic, skill, ultimate, insert] = tags;
            assert_eq!(
                bonus.property,
                Property::HitBonus {
                    stat: battle_core::modifiers::HitStat::Damage,
                    filter: battle_core::modifiers::HitFilter::Attacks {
                        basic,
                        skill,
                        ultimate,
                        insert,
                    }
                }
            );
            let Expression::Constant { value } = bonus.value else {
                panic!("应在生成时绑定叠影");
            };
            assert!((value - (first + f64::from(rank - 1) * step)).abs() < 1e-7);
        }
        assert!(attack_type_bonus(id, 0).is_none());
        assert!(attack_type_bonus(id, 6).is_none());
    }
    assert!(attack_type_bonus(LightConeId::IN_THE_NIGHT, 1).is_none());
}

#[test]
fn speed_threshold_and_layer_inputs() {
    assert_eq!(hunt::in_the_night::speed_threshold(1, []), Some(110.));
    assert_eq!(hunt::in_the_night::excess_speed(1, [134.]), Some(34.));
    assert_eq!(hunt::in_the_night::next_stack(1, [2.]), Some(3.));
    assert_eq!(
        hunt::in_the_night::basic_and_skill_damage(1, [3.]),
        Some(0.18)
    );
    assert_eq!(
        hunt::in_the_night::ultimate_crit_damage(1, [3.]),
        Some(0.36)
    );
    assert_eq!(
        hunt::in_the_night::basic_and_skill_damage(1, [f64::NAN]),
        None
    );
}

#[test]
fn defense_tiers_match_at_all_four_entry_points() {
    for f in [
        preservation::destinys_threads_forewoven::tiers_after_ratio_change,
        preservation::destinys_threads_forewoven::tiers_after_flat_change,
        preservation::destinys_threads_forewoven::tiers_after_conversion,
        preservation::destinys_threads_forewoven::initial_tiers,
    ] {
        for (defense, expected) in [(99.9, 0.), (100., 1.), (199.9, 1.), (200., 2.)] {
            assert_eq!(f(1, [defense]), Some(expected));
        }
    }
}

#[test]
fn spent_points_and_capped_team_counts() {
    assert_eq!(
        elation::dazzled_by_a_flowery_world::spent_points(1, [2., -2.]),
        Some(4.)
    );
    for f in [
        elation::dazzled_by_a_flowery_world::capped_allies,
        elation::dazzled_by_a_flowery_world::updated_allies,
    ] {
        assert_eq!(f(1, [4., 3., 1.]), Some(3.));
        assert_eq!(f(1, [2., 3., 1.]), Some(2.));
        assert_eq!(f(1, [2., 3., 0.]), None);
        assert_eq!(f(1, [f64::NAN, 3., 1.]), None);
    }
}

#[test]
fn energy_tiers_apply_cap_before_floor() {
    for (excess, tiers) in [
        (0., 0.),
        (9., 0.),
        (10., 1.),
        (359., 35.),
        (360., 36.),
        (370., 36.),
    ] {
        let actual =
            elation::until_the_flowers_bloom_again::extra_regeneration(1, [excess]).unwrap();
        assert!((actual - tiers * 0.003).abs() < 1e-7);
    }
    assert_eq!(
        elation::until_the_flowers_bloom_again::extra_regeneration(1, [f64::INFINITY]),
        None
    );
}

/// 输入和独立期望值来自 EquipmentSkillConfig 的五档参数及 Equip48 的变量转发。
#[test]
fn wave_hunt_and_tide_keep_the_defense_sign() {
    for level in 1..=5 {
        let i = usize::from(level - 1);
        let attack = [0.20, 0.23, 0.26, 0.29, 0.32][i];
        let ignore = [0.12, 0.14, 0.16, 0.18, 0.20][i];
        assert_eq!(
            destruction::no_shifts_on_rainy_days::snack_attack(level, []),
            Some(attack)
        );
        assert_eq!(
            destruction::no_shifts_on_rainy_days::attack_bonus(level, [attack]),
            Some(attack)
        );
        for value in [
            destruction::no_shifts_on_rainy_days::ultimate_defense_ignore,
            destruction::no_shifts_on_rainy_days::opening_defense_ignore,
            destruction::no_shifts_on_rainy_days::snack_defense_ignore,
            destruction::no_shifts_on_rainy_days::tide_defense_ignore,
        ] {
            assert_eq!(value(level, []), Some(ignore));
        }
        for hit in [
            destruction::no_shifts_on_rainy_days::hunt_defense_penalty,
            destruction::no_shifts_on_rainy_days::tide_defense_penalty,
        ] {
            assert_eq!(hit(level, [ignore]), Some(-ignore));
        }
        assert!(attack_type_bonus(LightConeId::NO_SHIFTS_ON_RAINY_DAYS, level).is_none());
    }
}

#[test]
fn action_preview_and_execution_use_opposite_signs() {
    for level in 1..=5 {
        let bonus = [0.4, 0.5, 0.6, 0.7, 0.8][usize::from(level - 1)];
        assert_eq!(
            harmony::shine_bright_like_her::team_delay_ratio(level, []),
            Some(-0.24)
        );
        assert_eq!(
            harmony::shine_bright_like_her::action_advance(level, []),
            Some(0.24)
        );
        assert_eq!(
            harmony::shine_bright_like_her::duration_turns(level, []),
            Some(4.)
        );
        assert_eq!(
            harmony::shine_bright_like_her::crit_damage_ratio(level, []),
            Some(bonus)
        );
        for value in [
            harmony::shine_bright_like_her::crit_damage_bonus,
            harmony::shine_bright_like_her::shared_crit_damage,
            harmony::shine_bright_like_her::team_crit_damage,
        ] {
            assert_eq!(value(level, [bonus]), Some(bonus));
        }
        assert!(attack_type_bonus(LightConeId::SHINE_BRIGHT_LIKE_HER, level).is_none());
    }
    assert_eq!(harmony::shine_bright_like_her::action_advance(0, []), None);
    assert_eq!(harmony::shine_bright_like_her::duration_turns(6, []), None);
}

#[test]
fn timed_rules_bind_rank_and_owner() {
    use battle_core::{
        mechanics::attributes::Attribute,
        model::{BattleEvent, UnitId},
        modifiers::{StackMode, TickUnit},
    };
    for (id, property, first, step, turns, kill) in [
        (
            LightConeId::ARROWS,
            Property::Bonus(Attribute::CritRate),
            0.12,
            0.03,
            3,
            false,
        ),
        (LightConeId::VOID, Property::EffectHit, 0.20, 0.05, 3, false),
        (
            LightConeId::DARTING_ARROW,
            Property::AttackAddedRatio,
            0.24,
            0.06,
            3,
            true,
        ),
        (
            LightConeId::ADVERSARIAL,
            Property::SpeedAddedRatio,
            0.10,
            0.02,
            2,
            true,
        ),
        (
            LightConeId::UNDER_THE_BLUE_SKY,
            Property::Bonus(Attribute::CritRate),
            0.12,
            0.03,
            3,
            true,
        ),
        (
            LightConeId::GENIUSES_REPOSE,
            Property::Bonus(Attribute::CritDamage),
            0.24,
            0.06,
            3,
            true,
        ),
    ] {
        for rank in 1..=5 {
            let rule = cone_effect(id, rank).unwrap();
            let owner = UnitId(7);
            let mut definition = None;
            let trigger = rule
                .into_trigger(owner, |_, def| {
                    definition = Some(def);
                    Ok("id".into())
                })
                .unwrap();
            assert_eq!(
                trigger.event,
                if kill {
                    BattleEvent::Kill
                } else {
                    BattleEvent::BattleStart
                }
            );
            assert_eq!(trigger.subject, kill.then_some(owner.into()));
            assert_eq!(trigger.uses, u32::from(!kill));
            let def = definition.unwrap();
            assert_eq!(def.stack_mode, StackMode::ReplaceBySource);
            assert_eq!(def.max_stacks, 1);
            let lifetime = def.lifetime.unwrap();
            assert_eq!(lifetime.unit, TickUnit::Owner);
            assert_eq!(lifetime.event, BattleEvent::TurnEnd);
            assert_eq!(lifetime.ticks, turns);
            assert_eq!(def.properties.len(), 1);
            assert_eq!(def.properties[0].property, property);
            let Expression::Constant { value } = def.properties[0].value else {
                panic!("叠影未绑定")
            };
            assert!((value - first - step * f64::from(rank - 1)).abs() < 1e-7);
        }
        assert!(cone_effect(id, 0).is_none());
        assert!(cone_effect(id, 6).is_none());
    }
    assert!(cone_effect(LightConeId::INCESSANT_RAIN, 1).is_none());
}

use crate::common;

mod combat {
    use super::common::{action, close, damage, scenario, state, unit};
    use battle_core::light_cones::cone_effect;
    use battle_core::{engine::simulate, model::*};

    fn run(id: LightConeId, kind: ActionKind, owner: UnitId, actions: u32) -> BattleResult {
        let mut hero = unit(UnitId(0), 100.);
        hero.initial_hp = if id == LightConeId::WHAT_IS_REAL {
            50.
        } else {
            100.
        };
        hero.initial_energy = 100.;
        let hit = Effect::Damage {
            scale: Scale::Attack,
            ratio: 1.,
            flat: 0.,
            hits: 1,
            can_crit: false,
            target: Target::AbilityTarget,
        };
        let heal = Effect::Heal {
            scale: Scale::MaxHp,
            ratio: 0.,
            flat: 100.,
            target: Target::SelfUnit,
        };
        let effects = if id == LightConeId::NOWHERE_TO_RUN {
            vec![damage(2000., Target::AbilityTarget)]
        } else {
            vec![hit, heal]
        };
        hero.actions = vec![Action {
            kind: if kind == ActionKind::Ultimate {
                ActionKind::Basic
            } else {
                kind
            },
            ..action("turn", effects.clone())
        }];
        if kind == ActionKind::Ultimate {
            hero.actions.push(Action {
                kind,
                energy_cost: 100.,
                ..action("ult", effects)
            });
        }
        let mut scene = scenario(
            vec![hero, unit(UnitId(1), 1.)],
            vec![vec![unit(UnitId(2), 1.), unit(UnitId(3), 1.)]],
        );
        scene.max_actions = actions;
        scene.mechanics.base_attack.insert(UnitId(0), 10.);
        scene.mechanics.base_speed.insert(UnitId(0), 100.);
        let effect = cone_effect(id, 1).unwrap();
        let priority = effect.priority;
        let trigger = effect
            .into_trigger(owner, |name, def| {
                scene
                    .mechanics
                    .modifier_definitions
                    .insert(name.into(), def);
                Ok(name.into())
            })
            .unwrap();
        scene.mechanics.register_trigger_at(priority, trigger);
        if kind == ActionKind::Ultimate {
            scene.mechanics.triggers.push(Trigger::new(
                UnitId(0),
                BattleEvent::BattleStart,
                vec![Effect::Request {
                    kind: RequestKind::Ultimate,
                    action: Some("ult".into()),
                    target: Target::SelfUnit,
                }],
            ));
        }
        simulate(&scene, 42).unwrap()
    }

    #[test]
    fn skill_window_and_owner_control_damage() {
        let dealt = |id, owner, actions| {
            let result = run(id, ActionKind::Ultimate, UnitId(owner), actions);
            2000. - state(&result, UnitId(2)).hp - state(&result, UnitId(3)).hp
        };
        close(dealt(LightConeId::SAGACITY, 0, 1), 12.4);
        close(dealt(LightConeId::SAGACITY, 1, 1), 10.);
        close(dealt(LightConeId::FOR_TOMORROWS_JOURNEY, 0, 1), 10.);
        close(dealt(LightConeId::FOR_TOMORROWS_JOURNEY, 0, 2), 21.8);
        close(dealt(LightConeId::FOR_TOMORROWS_JOURNEY, 1, 2), 20.);
    }

    #[test]
    fn skill_healing_is_scoped_and_basic_heal_has_flat_part() {
        use ActionKind::*;
        for (id, kind, hp) in [
            (LightConeId::CORNUCOPIA, Basic, 200.),
            (LightConeId::CORNUCOPIA, Skill, 212.),
            (LightConeId::CORNUCOPIA, Ultimate, 212.),
            (LightConeId::DEFENSE, Ultimate, 380.),
            (LightConeId::DEFENSE, Basic, 200.),
            (LightConeId::WHAT_IS_REAL, Basic, 970.),
            (LightConeId::WHAT_IS_REAL, Skill, 150.),
            (LightConeId::HEY_OVER_HERE, Skill, 216.),
            (LightConeId::HEY_OVER_HERE, Basic, 200.),
            (LightConeId::NOWHERE_TO_RUN, Basic, 101.2),
        ] {
            let result = run(id, kind, UnitId(0), 1);
            let hero = state(&result, UnitId(0));
            assert!((hero.hp - hp).abs() < 1e-6, "{id} {kind:?}: {}", hero.hp);
            if id == LightConeId::CORNUCOPIA {
                assert!(hero.modifiers.is_empty())
            }
        }
        close(
            state(
                &run(LightConeId::CORNUCOPIA, Ultimate, UnitId(0), 2),
                UnitId(0),
            )
            .hp,
            312.,
        );
    }

    #[test]
    fn advance_and_speed_change_next_turn_only_on_matching_skill() {
        use ActionKind::*;
        for (id, kind, expected) in [
            (LightConeId::DANCE_DANCE_DANCE, Ultimate, 84.),
            (LightConeId::DANCE_DANCE_DANCE, Basic, 200.),
            (LightConeId::AFTER_THE_CHARMONY_FALL, Ultimate, 100. / 1.08),
        ] {
            close(run(id, kind, UnitId(0), 2).elapsed_av, expected);
        }
        let opening = cone_effect(LightConeId::MEDIATION, 1)
            .unwrap()
            .into_trigger(UnitId(0), |_, _| Ok("speed".into()))
            .unwrap();
        assert_eq!(opening.subject, None);
        assert_eq!(opening.uses, 1);
        let wave = run(LightConeId::MEDIATION, Basic, UnitId(0), 1);
        close(wave.elapsed_av, 10000. / 112.);
        assert_eq!(state(&wave, UnitId(1)).modifiers.len(), 1);
    }

    #[test]
    fn team_effects_require_wearer_and_correct_skill() {
        for (id, kind) in [
            (LightConeId::TOMORROW_TOGETHER, ActionKind::Ultimate),
            (LightConeId::MEMORYS_CURTAIN_NEVER_FALLS, ActionKind::Skill),
        ] {
            for (owner, action, expected) in [(0, kind, 1), (1, kind, 0), (0, ActionKind::Basic, 0)]
            {
                let result = run(id, action, UnitId(owner), 1);
                for i in 0..2 {
                    assert_eq!(
                        state(&result, UnitId(i)).modifiers.len(),
                        expected,
                        "{id} {owner} {action:?}"
                    );
                }
                assert!(state(&result, UnitId(2)).modifiers.is_empty());
            }
        }
    }
}

#[test]
fn callback_ranks_and_effect_parameters() {
    use battle_core::{
        mechanics::attributes::Attribute,
        model::{BattleEvent, Effect, Scale, Target},
        modifiers::TickUnit,
    };
    use BattleEvent::*;
    for (id, event, property, first, step, team, life) in [
        (
            LightConeId::CORNUCOPIA,
            BeforeSkillUse,
            Property::Bonus(Attribute::HealingBonus),
            0.12,
            0.03,
            false,
            Some((ActionEnd, 1)),
        ),
        (
            LightConeId::MEDIATION,
            WaveStart,
            Property::Bonus(Attribute::Speed),
            12.,
            2.,
            true,
            Some((TurnEnd, 1)),
        ),
        (
            LightConeId::SAGACITY,
            BeforeSkillUse,
            Property::AttackAddedRatio,
            0.24,
            0.06,
            false,
            Some((TurnEnd, 2)),
        ),
        (
            LightConeId::EYES_OF_THE_PREY,
            BattleStart,
            Property::DotDamageBonus,
            0.24,
            0.06,
            false,
            None,
        ),
        (
            LightConeId::INDELIBLE_PROMISE,
            BeforeSkillUse,
            Property::Bonus(Attribute::CritRate),
            0.15,
            0.0375,
            false,
            Some((TurnEnd, 2)),
        ),
        (
            LightConeId::AFTER_THE_CHARMONY_FALL,
            ActionEnd,
            Property::SpeedAddedRatio,
            0.08,
            0.02,
            false,
            Some((TurnEnd, 2)),
        ),
        (
            LightConeId::HEY_OVER_HERE,
            BeforeSkillUse,
            Property::Bonus(Attribute::HealingBonus),
            0.16,
            0.03,
            false,
            Some((TurnEnd, 2)),
        ),
        (
            LightConeId::FOR_TOMORROWS_JOURNEY,
            ActionEnd,
            Property::Bonus(Attribute::DamageBonus),
            0.18,
            0.03,
            false,
            Some((TurnEnd, 1)),
        ),
        (
            LightConeId::TOMORROW_TOGETHER,
            ActionEnd,
            Property::Bonus(Attribute::Elation),
            0.08,
            0.01,
            true,
            Some((TurnEnd, 1)),
        ),
        (
            LightConeId::MEMORYS_CURTAIN_NEVER_FALLS,
            ActionEnd,
            Property::Bonus(Attribute::DamageBonus),
            0.08,
            0.02,
            true,
            Some((TurnEnd, 3)),
        ),
    ] {
        for rank in 1..=5 {
            let rule = cone_effect(id, rank).unwrap();
            assert_eq!(rule.event, event);
            assert_eq!(
                rule.priority,
                if id == LightConeId::MEDIATION { -80 } else { 0 }
            );
            let ConeTask::Status {
                definition, target, ..
            } = rule.task
            else {
                panic!("缺失状态 {id}")
            };
            assert_eq!(
                target,
                if team {
                    Target::AllAllies
                } else {
                    Target::SelfUnit
                }
            );
            assert_eq!(
                definition.lifetime.map(|l| {
                    assert_eq!(l.unit, TickUnit::Owner);
                    (l.event, l.ticks)
                }),
                life
            );
            assert_eq!(definition.properties.len(), 1);
            let change = &definition.properties[0];
            assert_eq!(change.property, property);
            let Expression::Constant { value } = change.value else {
                panic!("未绑定叠影")
            };
            assert!(
                (value - first - f64::from(rank - 1) * step).abs() < 1e-7,
                "{id} {rank}"
            );
        }
        assert!(cone_effect(id, 0).is_none() && cone_effect(id, 6).is_none());
    }
    for (id, event, first, step) in [
        (LightConeId::DEFENSE, BeforeSkillUse, 0.18, 0.03),
        (LightConeId::DANCE_DANCE_DANCE, ActionEnd, 0.16, 0.02),
        (LightConeId::NOWHERE_TO_RUN, Kill, 0.12, 0.03),
        (LightConeId::WHAT_IS_REAL, ActionEnd, 0.02, 0.005),
    ] {
        for rank in 1..=5 {
            let rule = cone_effect(id, rank).unwrap();
            assert_eq!(rule.event, event);
            let value = match rule.task {
                ConeTask::Immediate(Effect::Advance {
                    fraction,
                    target: Target::AllAllies,
                }) if id == LightConeId::DANCE_DANCE_DANCE => fraction,
                ConeTask::Immediate(Effect::Heal {
                    scale,
                    ratio,
                    flat,
                    target: Target::SelfUnit,
                }) if id != LightConeId::DANCE_DANCE_DANCE => {
                    assert_eq!(
                        scale,
                        if id == LightConeId::NOWHERE_TO_RUN {
                            Scale::Attack
                        } else {
                            Scale::MaxHp
                        }
                    );
                    assert_eq!(
                        flat,
                        if id == LightConeId::WHAT_IS_REAL {
                            800.
                        } else {
                            0.
                        }
                    );
                    ratio
                }
                _ => panic!("错误的即时效果 {id}"),
            };
            assert!((value - first - f64::from(rank - 1) * step).abs() < 1e-7);
        }
        assert!(cone_effect(id, 0).is_none() && cone_effect(id, 6).is_none());
    }
    for id in [
        LightConeId::WARMTH_SHORTENS_COLD_NIGHTS,
        LightConeId::SHARED_FEELING,
    ] {
        assert!(cone_effect(id, 1).is_some())
    }
    assert!(cone_effects(LightConeId::new(u16::MAX).unwrap(), 1).is_none());
}

mod hit_tests;
mod layer_tests;

mod effects;
