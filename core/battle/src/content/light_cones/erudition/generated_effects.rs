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
            property: attack_damage(false, false, true, false),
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
                vec![PropertyChange {
                    property: Property::AttackAddedRatio,
                    value: num(attack_after_ultimate(rank, [])?),
                }],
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
                        INSERT,
                        num(1.),
                        HitStat::Damage,
                        follow_up_damage(rank, [])?,
                    ),
                    hit_change(
                        INSERT,
                        hit_hp(
                            Comparison::LessEqual,
                            percent(target_hp_threshold(rank, [])?)?,
                        ),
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
                        ULTIMATE,
                        num(1.),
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
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::CritDamage),
                    value: num(crit_damage_on_kill(rank, [])?),
                }],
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
                vec![PropertyChange {
                    property: Property::AttackAddedRatio,
                    value: num(attack_bonus(rank, [1.])?),
                }],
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
                        cap(
                            Expression::TargetMaxEnergy {
                                target: Target::SelfUnit,
                            },
                            energy_threshold(rank, [])?,
                        ),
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
                vec![PropertyChange {
                    property: Property::SpeedAddedRatio,
                    value: num(speed_bonus(rank, [])?),
                }],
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
            property: attack_damage(false, false, true, true),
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
            cap(
                Expression::WeaknessCount {
                    target: ContextTarget,
                },
                7.,
            ),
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
pub mod before_dawn {
    use crate::light_cones::support::*;

    /// 拂晓之前。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_and_ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
    }

    /// 拂晓之前。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.48_f64, 0.56_f64, 0.64_f64, 0.72_f64, 0.8_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let follow = follow_up_damage(rank, [])?;
        let dream = move |r: &mut Register<'_>| {
            define(
                r,
                "dream",
                None,
                vec![constant(P::InsertDamageBonus, follow)],
            )
        };
        Some(vec![
            passive(vec![attacks(
                false,
                true,
                true,
                false,
                skill_and_ultimate_damage(rank, [])?,
            )]),
            ConeEffect {
                condition: Some(skill_or_ultimate()),
                ..on(E::ActionEnd, move |r| {
                    Ok(vec![activate(dream(r)?, SelfUnit)])
                })
            },
            ConeEffect {
                condition: Some(Condition::AttackIncludesFollowUp),
                ..on(E::AttackCompleted, move |r| {
                    Ok(vec![remove(&dream(r)?, SelfUnit)])
                })
            },
        ])
    }
}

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
        let property = attack_damage(basic, skill, ultimate, insert);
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
pub mod yet_hope_is_priceless {
    use crate::light_cones::support::*;

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.2_f64 + 0.2_f64)
    }

    /// 偏偏希望无价。按 `[crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn excess_crit_damage(level: u8, [crit_damage]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(crit_damage - 1.2_f64)
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.2_f64)
    }

    /// 偏偏希望无价。按 `[excess_crit_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn remaining_crit_damage(level: u8, [excess_crit_damage]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(excess_crit_damage - 0.2_f64)
    }

    /// 偏偏希望无价。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_stack(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(stacks + 1_f64)
    }

    /// 偏偏希望无价。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(stacks * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
    }

    /// 偏偏希望无价。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let limit = count(stack_limit(rank, [])?)?;
        let step = crit_damage_per_stack(rank, [])?;
        let steps = crit_damage_steps(-excess_crit_damage(rank, [0.])?, step, limit)?;
        let duration = ticks(ultimate_duration(rank, [])?)?;
        let amount = -defense_penalty(rank, [])?;
        let add = move |event, condition| {
            timed(
                event,
                condition,
                "ignore",
                SelfUnit,
                duration,
                vec![pierce(ULTIMATE_OR_INSERT, amount)],
            )
        };
        Some(vec![
            passive(vec![hit_change(
                INSERT,
                steps,
                HitStat::Damage,
                follow_up_damage(rank, [1.])?,
            )]),
            add(E::BattleStart, None),
            add(E::ActionEnd, kind(Act::Basic)),
        ])
    }
}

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
pub mod eternal_calculus {
    use crate::light_cones::support::*;

    /// 不息的演算。按 `[target_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_per_target(level: u8, [target_count]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(target_count * [0.04_f64, 0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64][rank])
    }

    /// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn target_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 不息的演算。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    /// 不息的演算。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    /// 不息的演算。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            listen(
                E::AttackCompleted,
                at_least(1.),
                ConeTask::Status {
                    local: "targets",
                    target: SelfUnit,
                    stacks: targets(),
                    definition: ModifierDefinition {
                        stack_mode: StackMode::ReplaceBySource,
                        max_stacks: u32::MAX,
                        lifetime: duration(E::AttackCompleted, 1),
                        properties: vec![constant(
                            P::AttackAddedRatio,
                            attack_per_target(rank, [1.])?,
                        )],
                    },
                },
            ),
            listen(
                E::AttackCompleted,
                at_least(target_threshold(rank, [])?),
                status(
                    "speed",
                    SelfUnit,
                    turns(ticks(duration_turns(rank, [])?)?),
                    constant(P::SpeedAddedRatio, speed_ratio(rank, [])?),
                ),
            ),
        ])
    }
}
