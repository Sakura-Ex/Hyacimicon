/// 智库（20006）。
pub mod data_bank {
    use crate::light_cones::support::*;

    /// 智库。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.28_f64, 0.35_f64, 0.42_f64, 0.49_f64, 0.56_f64][rank])
    }

    pub(crate) fn attack_property(rank: u8) -> Option<PropertyChange> {
        Some(PropertyChange {
            property: Property::DamageBonusForAttacks {
                basic: false,
                skill: false,
                ultimate: true,
                insert: false,
            },
            value: Expression::Constant {
                value: ultimate_damage(rank, [])?,
            },
        })
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::BattleStart,
            None,
            status(
                "attack_bonus",
                Target::SelfUnit,
                None,
                attack_property(rank)?,
            ),
        )])
    }
}

/// 灵钥（20013）。
pub mod passkey {
    use crate::light_cones::support::*;

    /// 灵钥。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_after_skill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([8_f64, 9_f64, 10_f64, 11_f64, 12_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::ActionEnd,
            kind(ActionKind::Skill),
            limited_energy(
                const { LightConeId::new(20013).unwrap() },
                LimitScope::UntilTurnEnd,
                1,
                energy_after_skill(rank, [])?,
            ),
        )])
    }
}

/// 睿见（20020）。
pub mod sagacity {
    use crate::light_cones::support::*;

    /// 睿见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 睿见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_after_ultimate(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BeforeSkillUse,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Ultimate,
            }),
            task: status_group(
                "timed_bonus",
                Target::SelfUnit,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: ticks(duration_turns(rank, [])?)?,
                }),
                vec![constant(
                    Property::AttackAddedRatio,
                    attack_after_ultimate(rank, [])?,
                )],
            ),
        }])
    }
}

/// 「我」的诞生（21006）。
pub mod the_birth_of_the_self {
    use crate::light_cones::support::*;

    /// 「我」的诞生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn target_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 「我」的诞生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn low_hp_follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(
            [0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank]
                + [0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank],
        )
    }

    /// 「我」的诞生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BattleStart,
            priority: 0,
            condition: None,
            task: status_group(
                "hit_bonus",
                Target::SelfUnit,
                None,
                vec![
                    hit_change(
                        HitFilter::Insert,
                        HitCondition::Always,
                        HitStat::Damage,
                        follow_up_damage(rank, [])?,
                    ),
                    hit_change(
                        HitFilter::Insert,
                        HitCondition::HpAtMost(percent(target_hp_threshold(rank, [])?)?),
                        HitStat::Damage,
                        low_hp_follow_up_damage(rank, [])? - follow_up_damage(rank, [])?,
                    ),
                ],
            ),
        }])
    }
}

/// 别让世界静下来（21013）。
pub mod make_the_world_clamor {
    use crate::light_cones::support::*;

    /// 别让世界静下来。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.32_f64, 0.4_f64, 0.48_f64, 0.56_f64, 0.64_f64][rank])
    }

    /// 别让世界静下来。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([20_f64, 23_f64, 26_f64, 29_f64, 32_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            ConeEffect {
                event: BattleEvent::BattleStart,
                priority: 0,
                condition: None,
                task: status_group(
                    "hit_bonus",
                    Target::SelfUnit,
                    None,
                    vec![hit_change(
                        HitFilter::Ultimate,
                        HitCondition::Always,
                        HitStat::Damage,
                        ultimate_damage(rank, [])?,
                    )],
                ),
            },
            ConeEffect {
                event: BattleEvent::WaveStart,
                priority: -80,
                condition: None,
                task: ConeTask::Immediate(energy(starting_energy(rank, [])?)),
            },
        ])
    }
}

/// 天才们的休憩（21020）。
pub mod geniuses_repose {
    use crate::light_cones::support::*;

    /// 天才们的休憩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 天才们的休憩。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_on_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::Kill,
            priority: 0,
            condition: None,
            task: status_group(
                "timed_bonus",
                Target::SelfUnit,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: ticks(duration_turns(rank, [])?)?,
                }),
                vec![constant(
                    Property::Bonus(Attribute::CritDamage),
                    crit_damage_on_kill(rank, [])?,
                )],
            ),
        }])
    }
}

/// 早餐的仪式感（21027）。
pub mod the_seriousness_of_breakfast {
    use crate::light_cones::support::*;

    /// 早餐的仪式感。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 早餐的仪式感。按 `[kills]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [kills]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.04_f64, 0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64][rank] * kills)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::Kill,
            None,
            layered(
                ticks(stack_limit(rank, [])?)?,
                None,
                vec![constant(
                    Property::AttackAddedRatio,
                    attack_bonus(rank, [1.])?,
                )],
            ),
        )])
    }
}

/// 今日亦是和平的一日（21034）。
pub mod today_is_another_peaceful_day {
    use crate::light_cones::support::*;

    /// 今日亦是和平的一日。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(160_f64)
    }

    /// 今日亦是和平的一日。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_cap(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(160_f64)
    }

    /// 今日亦是和平的一日。按 `[max_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [max_energy]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(
            [
                0.0019999999_f64,
                0.0025000002_f64,
                0.0029999998_f64,
                0.0035_f64,
                0.0039999997_f64,
            ][rank]
                * max_energy,
        )
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::BattleStart,
            None,
            status(
                "capped",
                Target::SelfUnit,
                None,
                PropertyChange {
                    property: Property::Bonus(Attribute::DamageBonus),
                    value: scaled(
                        Expression::Minimum {
                            left: Box::new(Expression::TargetMaxEnergy {
                                target: Target::SelfUnit,
                            }),
                            right: Box::new(Expression::Constant {
                                value: energy_threshold(rank, [])?,
                            }),
                        },
                        damage_bonus(rank, [1.])?,
                    ),
                },
            ),
        )])
    }
}

/// 银河沦陷日（21040）。
#[path = "the_day_the_cosmos_fell/generated_effects.rs"]
pub mod the_day_the_cosmos_fell;

/// 谐乐静默之后（21045）。
pub mod after_the_charmony_fall {
    use crate::light_cones::support::*;

    /// 谐乐静默之后。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn action_speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    /// 谐乐静默之后。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 谐乐静默之后。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Ultimate,
            }),
            task: status_group(
                "timed_bonus",
                Target::SelfUnit,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: ticks(duration_turns(rank, [])?)?,
                }),
                vec![constant(Property::SpeedAddedRatio, speed_bonus(rank, [])?)],
            ),
        }])
    }
}

/// 氤氲麦香的梦（21060）。
pub mod a_dream_scented_in_wheat {
    use crate::light_cones::support::*;

    /// 氤氲麦香的梦。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_and_follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn attack_property(rank: u8) -> Option<PropertyChange> {
        Some(PropertyChange {
            property: Property::DamageBonusForAttacks {
                basic: false,
                skill: false,
                ultimate: true,
                insert: true,
            },
            value: Expression::Constant {
                value: ultimate_and_follow_up_damage(rank, [])?,
            },
        })
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::BattleStart,
            None,
            status(
                "attack_bonus",
                Target::SelfUnit,
                None,
                attack_property(rank)?,
            ),
        )])
    }
}

/// 宇宙大生意（22004）。
pub mod the_great_cosmic_enterprise {
    use crate::light_cones::support::*;

    /// 宇宙大生意。按 `[weakness_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn weakness_damage(level: u8, [weakness_count]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.04_f64, 0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64][rank] * weakness_count)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![passive(vec![hit_change(
            HitFilter::Any,
            HitCondition::Weaknesses(7),
            HitStat::Damage,
            weakness_damage(rank, [1.])?,
        )])])
    }
}

/// 银河铁道之夜（23000）。
pub mod night_on_the_milky_way {
    use crate::light_cones::support::*;

    /// 银河铁道之夜。按 `[enemy_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_attack(level: u8, [enemy_count]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank] * enemy_count)
    }

    /// 银河铁道之夜。按 `[enemy_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn arrival_attack(level: u8, [enemy_count]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank] * enemy_count)
    }

    /// 银河铁道之夜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_after_break(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
    }

    /// 银河铁道之夜。按 `[enemy_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn updated_attack(level: u8, [enemy_count]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank] * enemy_count)
    }

    /// 银河铁道之夜。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    /// 银河铁道之夜。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let bonuses = range(
            cap(field(FieldValue::EnemyCount), 5.),
            Attribute::Attack,
            Some(FieldValue::BaseAttack),
            arrival_attack(rank, [1.])?,
        );
        let mut bonuses = bonuses;
        let bonus = damage_after_break(rank, [])?;
        bonuses.push(watch(E::Break, move |reg| {
            let id = define(
                reg,
                "after_break",
                turns(1),
                vec![constant(P::Bonus(Attribute::DamageBonus), bonus)],
            )?;
            Ok(vec![when(hostile(), vec![activate(id, SelfUnit)])])
        }));
        Some(bonuses)
    }
}

/// 拂晓之前（23010）。
#[path = "before_dawn/generated_effects.rs"]
pub mod before_dawn;

/// 片刻，留在眼底（23018）。
pub mod an_instant_before_a_gaze {
    use crate::light_cones::support::*;

    /// 片刻，留在眼底。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(180_f64)
    }

    /// 片刻，留在眼底。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_cap(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(180_f64)
    }

    /// 片刻，留在眼底。按 `[max_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage(level: u8, [max_energy]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(
            [
                0.0036000002_f64,
                0.0042_f64,
                0.0048_f64,
                0.0054_f64,
                0.0059999996_f64,
            ][rank]
                * max_energy,
        )
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let [basic, skill, ultimate, insert] = [false, false, true, false];
        let property = P::DamageBonusForAttacks {
            basic,
            skill,
            ultimate,
            insert,
        };
        Some(vec![during(
            Act::Ultimate,
            vec![change(
                property,
                scaled(
                    cap(
                        Expression::TargetMaxEnergy {
                            target: Target::SelfUnit,
                        },
                        energy_threshold(rank, [])?,
                    ),
                    ultimate_damage(rank, [1.])?,
                ),
            )],
        )])
    }
}

/// 偏偏希望无价（23028）。
#[path = "yet_hope_is_priceless/generated_effects.rs"]
pub mod yet_hope_is_priceless;

/// 忍法帖•缭乱破魔（23033）。
#[path = "ninjutsu_inscription_dazzling_evilbreaker/generated_effects.rs"]
pub mod ninjutsu_inscription_dazzling_evilbreaker;

/// 向着不可追问处（23037）。
#[path = "into_the_unreachable_veil/generated_effects.rs"]
pub mod into_the_unreachable_veil;

/// 生命当付之一炬（23041）。
#[path = "life_should_be_cast_to_flames/generated_effects.rs"]
pub mod life_should_be_cast_to_flames;

/// 当一颗星照亮夜空（23060）。
#[path = "a_star_that_lights_the_night/generated_effects.rs"]
pub mod a_star_that_lights_the_night;

/// 星火悄然闪耀（23061）。
#[path = "flickering_stars/generated_effects.rs"]
pub mod flickering_stars;

/// 不息的演算（24004）。
#[path = "eternal_calculus/generated_effects.rs"]
pub mod eternal_calculus;
