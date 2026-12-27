/// 锋镝（20000）。
pub mod arrows {
    use crate::light_cones::support::*;

    /// 锋镝。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 锋镝。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BattleStart,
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
                    property: Property::Bonus(Attribute::CritRate),
                    value: num(crit_rate_bonus(rank, [])?),
                }],
            ),
        }])
    }
}

/// 离弦（20007）。
pub mod darting_arrow {
    use crate::light_cones::support::*;

    /// 离弦。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 离弦。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_after_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    /// 离弦。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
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
                    property: Property::AttackAddedRatio,
                    value: num(attack_after_kill(rank, [])?),
                }],
            ),
        }])
    }
}

/// 相抗（20014）。
pub mod adversarial {
    use crate::light_cones::support::*;

    /// 相抗。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 相抗。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_after_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64][rank])
    }

    /// 相抗。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed_ratio)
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
                    property: Property::SpeedAddedRatio,
                    value: num(speed_after_kill(rank, [])?),
                }],
            ),
        }])
    }
}

/// 唯有沉默（21003）。
pub mod only_silence_remains {
    use crate::light_cones::support::*;

    /// 唯有沉默。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn arrival_crit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 唯有沉默。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn departure_crit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 唯有沉默。按 `[crit_rate]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, [crit_rate]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(crit_rate)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let bonuses = range(
            test(
                field(FieldValue::EnemyCount),
                Comparison::LessEqual,
                num(2.),
            ),
            Attribute::CritRate,
            None,
            arrival_crit_rate(rank, [])?,
        );
        Some(bonuses)
    }
}

/// 论剑（21010）。
#[path = "swordplay/generated_effects.rs"]
pub mod swordplay;

/// 点个关注吧！（21017）。
pub mod subscribe_for_more {
    use crate::light_cones::support::*;

    /// 点个关注吧！。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn full_energy_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(
            [0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank]
                + [0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank],
        )
    }

    /// 点个关注吧！。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_and_skill_damage(level: u8, _: [f64; 0]) -> Option<f64> {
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
                        BASIC_OR_SKILL,
                        num(1.),
                        HitStat::Damage,
                        basic_and_skill_damage(rank, [])?,
                    ),
                    hit_change(
                        BASIC_OR_SKILL,
                        full_energy(),
                        HitStat::Damage,
                        full_energy_damage(rank, [])? - basic_and_skill_damage(rank, [])?,
                    ),
                ],
            ),
        }])
    }
}

/// 春水初生（21024）。
pub mod river_flows_in_spring {
    use crate::light_cones::support::*;

    /// 春水初生。按 `[hp_before_hit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn previous_hp(level: u8, [hp_before_hit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(hp_before_hit)
    }

    /// 春水初生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 春水初生。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let speed = speed_bonus(rank, [])?;
        let damage = damage_bonus(rank, [])?;
        let status = move |r: &mut Register<'_>| {
            define(
                r,
                "spring",
                None,
                vec![
                    constant(P::SpeedAddedRatio, speed),
                    constant(P::DamageBonus, damage),
                ],
            )
        };
        Some(vec![
            ConeEffect {
                priority: -80,
                ..on(E::BattleStart, move |r| {
                    Ok(vec![activate(status(r)?, SelfUnit)])
                })
            },
            on(E::HpLost, move |r| {
                Ok(vec![when(
                    not(flag(EventFlag::HpConsumption)),
                    vec![remove(&status(r)?, SelfUnit)],
                )])
            }),
            on(E::TurnEnd, move |r| {
                let id = status(r)?;
                Ok(vec![when(
                    missing(&id, SelfUnit),
                    vec![activate(id, SelfUnit)],
                )])
            }),
        ])
    }
}

/// 重返幽冥（21031）。
pub mod return_to_darkness {
    use crate::light_cones::support::*;

    /// 重返幽冥。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn dispel_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        const DONE: &str = "cone.21031.done";
        Some(vec![
            effect(E::AttackStart, None, put(DONE, 0.)),
            effect(
                E::Hit,
                Some(all(vec![
                    hostile(),
                    flag(EventFlag::Critical),
                    is(DONE, 0.),
                ])),
                Effect::DynamicChance {
                    probability: num(dispel_chance(rank, [])?),
                    effects: vec![
                        put(DONE, 1.),
                        Effect::DispelLatest {
                            kind: StatusKind::Buff,
                            target: EventTarget,
                        },
                    ],
                },
            ),
        ])
    }
}

/// 最后的赢家（21037）。
pub mod final_victor {
    use crate::light_cones::support::*;

    /// 最后的赢家。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 最后的赢家。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::DamageResolved,
            Some(Condition::EventFlag {
                flag: EventFlag::Critical,
            }),
            layered(
                ticks(stack_limit(rank, [])?)?,
                duration(BattleEvent::TurnEnd, 1),
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::CritDamage),
                    value: num(crit_damage_bonus(rank, [1.])?),
                }],
            ),
        )])
    }
}

/// 黑夜如影随行（21047）。
pub mod shadowed_by_night {
    use crate::light_cones::support::*;

    /// 黑夜如影随行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 黑夜如影随行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 黑夜如影随行。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let length = ticks(break_duration(rank, [])?)?;
        let bonus = constant(P::SpeedAddedRatio, speed_bonus(rank, [])?);
        Some(vec![
            turn_limited(
                const { LightConeId::new(21047).unwrap() },
                E::DamageResolved,
                Some(flag(EventFlag::BreakDamage)),
                length,
                bonus.clone(),
            ),
            opening(status("limited", SelfUnit, turns(length), bonus.clone())),
        ])
    }
}

/// 于那终点再见（21062）。
pub mod see_you_at_the_end {
    use crate::light_cones::support::*;

    /// 于那终点再见。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_and_follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn attack_property(rank: u8) -> Option<PropertyChange> {
        Some(PropertyChange {
            property: attack_damage(false, true, false, true),
            value: Expression::Constant {
                value: skill_and_follow_up_damage(rank, [])?,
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

/// 向着地平线的终点（22008）。
pub mod race_to_the_horizon {
    use crate::light_cones::support::*;

    /// 向着地平线的终点。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 向着地平线的终点。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(10_f64)
    }

    /// 向着地平线的终点。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.03_f64, 0.035_f64, 0.04_f64, 0.044999998_f64, 0.05_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::AttackCompleted,
            Some(Condition::AttackIncludesFollowUp),
            layered(
                ticks(stack_limit(rank, [])?)?,
                duration(BattleEvent::TurnEnd, ticks(duration_turns(rank, [])?)?),
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::CritDamage),
                    value: num(crit_damage_bonus(rank, [1.])?),
                }],
            ),
        )])
    }
}

/// 于夜色中（23001）。
pub mod in_the_night {
    use crate::light_cones::support::*;

    /// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(100_f64 + 10_f64)
    }

    /// 于夜色中。按 `[speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn excess_speed(level: u8, [speed]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed - 100_f64)
    }

    /// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(6_f64)
    }

    /// 于夜色中。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(10_f64)
    }

    /// 于夜色中。按 `[excess_speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn remaining_speed(level: u8, [excess_speed]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(excess_speed - 10_f64)
    }

    /// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_stack(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(stacks + 1_f64)
    }

    /// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_and_skill_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(stacks * [0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank])
    }

    /// 于夜色中。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_crit_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(stacks * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let limit = count(stack_limit(rank, [])?)?;
        let step = speed_per_stack(rank, [])?;
        let steps = total(Attribute::Speed).capped_steps(
            100,
            std::num::NonZeroU16::new(ticks(step)?.try_into().ok()?)?,
            limit,
        );
        Some(vec![listen(
            E::BattleStart,
            None,
            status_group(
                "hit_bonus",
                SelfUnit,
                None,
                vec![
                    hit_change(
                        BASIC_OR_SKILL,
                        steps.clone(),
                        HitStat::Damage,
                        basic_and_skill_damage(rank, [1.])?,
                    ),
                    hit_change(
                        ULTIMATE,
                        steps,
                        HitStat::CritDamage,
                        ultimate_crit_damage(rank, [1.])?,
                    ),
                ],
            ),
        )])
    }
}

/// 如泥酣眠（23012）。
pub mod sleep_like_the_dead {
    use crate::light_cones::support::*;

    /// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn cooldown_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64 - 1_f64)
    }

    /// 如泥酣眠。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![{
            let life = ticks(duration_turns(rank, [])?)?;
            let cd = ticks(cooldown_turns(rank, [])? + 1.)?;
            let change = constant(P::Bonus(Attribute::CritRate), crit_rate_bonus(rank, [])?);
            on(E::Hit, move |register| {
                let id = define(register, "sleep", turns(life), vec![change])?;
                let proc = cooldown(register, cd, vec![activate(id, SelfUnit)])?;
                Ok(vec![when(
                    all(vec![
                        basic_skill(),
                        direct(),
                        hit(AttackType::Direct),
                        not(flag(EventFlag::Critical)),
                    ]),
                    vec![proc],
                )])
            })
        }])
    }
}

/// 烦恼着，幸福着（23016）。
pub mod worrisome_blissful {
    use crate::light_cones::support::*;

    /// 烦恼着，幸福着。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
    }

    /// 烦恼着，幸福着。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 烦恼着，幸福着。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_per_stack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    /// 烦恼着，幸福着。按 `[crit_damage_per_stack, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(level: u8, [crit_damage_per_stack, stacks]: [f64; 2]) -> Option<f64> {
        rank_index(level)?;
        finite(crit_damage_per_stack * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let max = ticks(stack_limit(rank, [])?)?;
        let crit = crit_damage_per_stack(rank, [])?;
        Some(vec![
            passive(vec![constant(
                P::InsertDamageBonus,
                follow_up_damage(rank, [])?,
            )]),
            after_targets(Some(Condition::AttackIncludesFollowUp), move |r| {
                let id = negative(
                    r,
                    "tame",
                    StackMode::AddBySource,
                    max,
                    None,
                    None,
                    vec![constant(P::CritDamageTaken, crit)],
                )?;
                Ok(vec![activate(id, ContextTarget)])
            }),
        ])
    }
}

/// 纯粹思维的洗礼（23020）。
pub mod baptism_of_pure_thought {
    use crate::light_cones::support::*;

    /// 纯粹思维的洗礼。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn cap_threshold(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(debuff_limit)
    }

    /// 纯粹思维的洗礼。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn capped_count(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(debuff_limit)
    }

    /// 纯粹思维的洗礼。按 `[crit_damage_per_debuff, debuff_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(
        level: u8,
        [crit_damage_per_debuff, debuff_count]: [f64; 2],
    ) -> Option<f64> {
        rank_index(level)?;
        finite(crit_damage_per_debuff * debuff_count)
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank])
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 纯粹思维的洗礼。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(-ignore_ratio)
    }

    /// 纯粹思维的洗礼。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_per_debuff(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 纯粹思维的洗礼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn debuff_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            passive(vec![hit_change(
                HitFilter::Any,
                debuffs(u8::try_from(ticks(debuff_limit(rank, [])?)?).ok()?),
                HitStat::CritDamage,
                crit_damage_per_debuff(rank, [])?,
            )]),
            timed(
                E::AttackStart,
                kind(Act::Ultimate),
                "disputation",
                SelfUnit,
                ticks(duration_turns(rank, [])?)?,
                vec![
                    constant(P::DamageBonus, damage_ratio(rank, [])?),
                    pierce(INSERT, defense_ignore(rank, [])?),
                ],
            ),
        ])
    }
}

/// 驶向第二次生命（23027）。
pub mod sailing_towards_a_second_life {
    use crate::light_cones::support::*;

    /// 驶向第二次生命。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_effect_max(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.5_f64)
    }

    /// 驶向第二次生命。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_on_change(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    /// 驶向第二次生命。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(0_f64 - [0.2_f64, 0.23_f64, 0.26_f64, 0.29_f64, 0.32_f64][rank])
    }

    /// 驶向第二次生命。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_effect_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.5_f64)
    }

    /// 驶向第二次生命。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_on_entry(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    /// 驶向第二次生命。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let qualified = test(
            total(Attribute::BreakEffect),
            Comparison::GreaterEqual,
            num(break_effect_threshold(rank, [])?),
        );
        Some(vec![passive(vec![
            constant(P::BreakDefenseIgnore, -(break_defense_penalty(rank, [])?)),
            live(
                Attribute::Speed,
                times(
                    scaled(field(FieldValue::BaseSpeed), speed_on_entry(rank, [])?),
                    qualified,
                ),
            ),
        ])])
    }
}

/// 我将，巡征追猎（23031）。
pub mod i_venture_forth_to_hunt {
    use crate::light_cones::support::*;

    /// 我将，巡征追猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 我将，巡征追猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stored_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 我将，巡征追猎。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_defense_penalty(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite((-[0.27_f64, 0.3_f64, 0.33_f64, 0.36_f64, 0.39_f64][rank]) * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        const AMOUNT: &str = "cone.23031.layers";
        const ADDED: &str = "cone.23031.added";
        let max = ticks(stack_limit(rank, [])?)?;
        let ignore = -(ultimate_defense_penalty(rank, [1.])?);
        let rule = move |r: &mut Register<'_>| {
            r(
                "stream",
                ModifierDefinition {
                    stack_mode: StackMode::ReplaceBySource,
                    max_stacks: max,
                    lifetime: None,
                    properties: vec![pierce(ULTIMATE, ignore)],
                },
                None,
            )
        };
        Some(vec![
            effect(E::AttackStart, None, put(ADDED, 0.)),
            on(E::BeforeDamage, move |r| {
                let id = rule(r)?;
                Ok(vec![when(
                    all(vec![hit(AttackType::Insert), is(ADDED, 0.)]),
                    vec![
                        put(ADDED, 1.),
                        add_stacks(id.clone(), SelfUnit, sum(stacks(&id, SelfUnit), num(1.))),
                    ],
                )])
            }),
            on(E::TurnEnd, move |r| {
                let id = rule(r)?;
                Ok(vec![
                    save(AMOUNT, stacks(&id, SelfUnit)),
                    either(
                        compare(value(AMOUNT), Comparison::Greater, num(1.)),
                        vec![add_stacks(
                            id.clone(),
                            SelfUnit,
                            diff(value(AMOUNT), num(1.)),
                        )],
                        vec![remove(&id, SelfUnit)],
                    ),
                ])
            }),
        ])
    }
}

/// 理想燃烧的地狱（23046）。
pub mod the_hell_where_ideals_burn {
    use crate::light_cones::support::*;

    /// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_per_skill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
    }

    /// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_point_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(6_f64)
    }

    /// 理想燃烧的地狱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
    }

    /// 理想燃烧的地狱。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn base_attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    /// 理想燃烧的地狱。按 `[attack_per_skill, stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacked_attack(level: u8, [attack_per_skill, stacks]: [f64; 2]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_per_skill * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            listen(
                E::WaveStart,
                Some(compare(
                    field(FieldValue::SkillPointCap),
                    Comparison::GreaterEqual,
                    num(skill_point_threshold(rank, [])?),
                )),
                status(
                    "initial",
                    SelfUnit,
                    None,
                    constant(P::AttackAddedRatio, opening_attack(rank, [])?),
                ),
            ),
            listen(
                E::ActionEnd,
                kind(Act::Skill),
                layered(
                    ticks(stack_limit(rank, [])?)?,
                    None,
                    vec![constant(P::AttackAddedRatio, attack_per_skill(rank, [])?)],
                ),
            ),
        ])
    }
}

/// 一场谎言的终幕（23056）。
#[path = "the_finale_of_a_lie/generated_effects.rs"]
pub mod the_finale_of_a_lie;

/// 星海巡航（24001）。
pub mod cruising_in_the_stellar_sea {
    use crate::light_cones::support::*;

    /// 星海巡航。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn target_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 星海巡航。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    /// 星海巡航。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 星海巡航。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_after_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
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
                        HitFilter::Any,
                        hit_hp(
                            Comparison::LessEqual,
                            percent(target_hp_threshold(rank, [])?)?,
                        ),
                        HitStat::CritRate,
                        crit_rate_bonus(rank, [])?,
                    )],
                ),
            },
            ConeEffect {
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
                        property: Property::AttackAddedRatio,
                        value: num(attack_after_kill(rank, [])?),
                    }],
                ),
            },
        ])
    }
}
