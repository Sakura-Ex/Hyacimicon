/// 物穰（20001）。
pub mod cornucopia {
    use crate::light_cones::support::*;

    /// 物穰。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_and_ultimate_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BeforeSkillUse,
            priority: 0,
            condition: Some(Condition::Any {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::Ultimate,
                    },
                ],
            }),
            task: status_group(
                "skill_bonus",
                Target::SelfUnit,
                Some(Lifetime {
                    event: BattleEvent::ActionEnd,
                    unit: TickUnit::Owner,
                    ticks: 1,
                }),
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::HealingBonus),
                    value: num(skill_and_ultimate_healing(rank, [])?),
                }],
            ),
        }])
    }
}

/// 嘉果（20008）。
pub mod fine_fruit {
    use crate::light_cones::support::*;

    /// 嘉果。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([6_f64, 7.5_f64, 9_f64, 10.5_f64, 12_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::WaveStart,
            priority: -80,
            condition: None,
            task: ConeTask::Immediate(team_energy(starting_energy(rank, [])?, false)),
        }])
    }
}

/// 蕃息（20015）。
pub mod multiplication {
    use crate::light_cones::support::*;

    /// 蕃息。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn action_delay_after_basic(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BeforeSkillUse,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Basic,
            }),
            task: ConeTask::Immediate(Effect::AdvanceNext {
                fraction: -action_delay_after_basic(rank, [])?,
                target: Target::SelfUnit,
            }),
        }])
    }
}

/// 一场术后对话（21000）。
pub mod post_op_conversation {
    use crate::light_cones::support::*;

    /// 一场术后对话。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![during(
            Act::Ultimate,
            vec![bonus(Attribute::HealingBonus, ultimate_healing(rank, [])?)],
        )])
    }
}

/// 同一种心情（21007）。
pub mod shared_feeling {
    use crate::light_cones::support::*;

    /// 同一种心情。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_team_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([2_f64, 2.5_f64, 3_f64, 3.5_f64, 4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Skill,
            }),
            task: ConeTask::Immediate(team_energy(skill_team_energy(rank, [])?, false)),
        }])
    }
}

/// 此时恰好（21014）。
pub mod perfect_timing {
    use crate::light_cones::support::*;

    /// 此时恰好。按 `[effect_resistance]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_healing(level: u8, [effect_resistance]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(effect_resistance * [0.33_f64, 0.36_f64, 0.39_f64, 0.42_f64, 0.45_f64][rank])
    }

    /// 此时恰好。按 `[effect_resistance]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn updated_healing(level: u8, [effect_resistance]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(effect_resistance * [0.33_f64, 0.36_f64, 0.39_f64, 0.42_f64, 0.45_f64][rank])
    }

    /// 此时恰好。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64][rank])
    }

    /// 此时恰好。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64][rank])
    }

    /// 此时恰好。按 `[converted_healing]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_bonus(level: u8, [converted_healing]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(converted_healing)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![passive(vec![live(
            Attribute::HealingBonus,
            cap(
                scaled(total(Attribute::EffectRes), updated_healing(rank, [1.])?),
                healing_threshold(rank, [])?,
            ),
        )])])
    }
}

/// 等价交换（21021）。
pub mod quid_pro_quo {
    use crate::light_cones::support::*;

    /// 等价交换。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 等价交换。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([8_f64, 10_f64, 12_f64, 14_f64, 16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let amount = restored_energy(rank, [])?;
        let ratio = energy_threshold(rank, [])?;
        Some(vec![on(E::TurnStart, move |_| {
            Ok(pick_one(
                "cone.21021.chosen",
                TargetSelection {
                    area: TargetArea::RosterRow(BattleRow::Front),
                    exclude_self: true,
                    ..TargetSelection::new(TargetSide::Friendly)
                },
                compare(
                    Expression::TargetEnergy {
                        target: ContextTarget,
                    },
                    Comparison::Less,
                    scaled(
                        Expression::TargetMaxEnergy {
                            target: ContextTarget,
                        },
                        ratio,
                    ),
                ),
                Effect::RegenerateEnergy {
                    amount: num(amount),
                    target: ContextTarget,
                },
            ))
        })])
    }
}

/// 暖夜不会漫长（21028）。
pub mod warmth_shortens_cold_nights {
    use crate::light_cones::support::*;

    /// 暖夜不会漫长。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.02_f64, 0.025_f64, 0.03_f64, 0.035_f64, 0.04_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::Any {
                conditions: vec![
                    Condition::ActionKind {
                        kind: ActionKind::Basic,
                    },
                    Condition::ActionKind {
                        kind: ActionKind::Skill,
                    },
                ],
            }),
            task: ConeTask::Immediate(team_heal(team_healing(rank, [])?, false)),
        }])
    }
}

/// 何物为真（21035）。
pub mod what_is_real {
    use crate::light_cones::support::*;

    /// 何物为真。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn max_hp_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.02_f64, 0.025_f64, 0.03_f64, 0.035_f64, 0.04_f64][rank])
    }

    /// 何物为真。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn flat_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(800_f64)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Basic,
            }),
            task: ConeTask::Immediate(Effect::Heal {
                scale: Scale::MaxHp,
                ratio: max_hp_healing(rank, [])?,
                flat: flat_healing(rank, [])?,
                target: Target::SelfUnit,
            }),
        }])
    }
}

/// 梦的蒙太奇（21048）。
pub mod dreams_montage {
    use crate::light_cones::support::*;

    /// 梦的蒙太奇。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn turn_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 梦的蒙太奇。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([3_f64, 3.5_f64, 4_f64, 4.5_f64, 5_f64][rank])
    }

    /// 梦的蒙太奇。按 `[trigger_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_trigger_count(level: u8, [trigger_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(trigger_count + 1_f64)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            E::AttackCompleted,
            Some(Condition::AttackHitBrokenEnemy),
            limited_energy(
                const { LightConeId::new(21048).unwrap() },
                LimitScope::OwnerTurn,
                ticks(turn_limit(rank, [])?)?,
                restored_energy(rank, [])?,
            ),
        )])
    }
}

/// 直到明天的明天（21055）。
pub mod unto_tomorrows_morrow {
    use crate::light_cones::support::*;

    /// 直到明天的明天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 直到明天的明天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn update_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 直到明天的明天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn high_hp_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(aura(vec![held(
            Attribute::DamageBonus,
            scaled(
                at_hp(Comparison::GreaterEqual, opening_hp_threshold(rank, [])?),
                high_hp_damage(rank, [])?,
            ),
        )]))
    }
}

/// 嘿，我在这儿（22001）。
pub mod hey_over_here {
    use crate::light_cones::support::*;

    /// 嘿，我在这儿。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 嘿，我在这儿。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.19_f64, 0.22_f64, 0.25_f64, 0.28_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BeforeSkillUse,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Skill,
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
                    property: Property::Bonus(Attribute::HealingBonus),
                    value: num(healing_bonus(rank, [])?),
                }],
            ),
        }])
    }
}

/// 棺的回响（23008）。
pub mod echoes_of_the_coffin {
    use crate::light_cones::support::*;

    /// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn flat_speed(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
    }

    /// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn target_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 棺的回响。按 `[targets]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_target_count(level: u8, [targets]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(targets + 1_f64)
    }

    /// 棺的回响。按 `[targets]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, [targets]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(targets * [3_f64, 3.5_f64, 4_f64, 4.5_f64, 5_f64][rank])
    }

    /// 棺的回响。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_speed(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
    }

    /// 棺的回响。按 `[flat_speed]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_bonus(level: u8, [flat_speed]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(flat_speed)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            listen(
                E::AttackCompleted,
                None,
                target_energy(target_limit(rank, [])?, restored_energy(rank, [1.])?),
            ),
            listen(
                E::ActionEnd,
                kind(Act::Ultimate),
                status(
                    "team_speed",
                    AllAllies,
                    turns(1),
                    constant(P::Bonus(Attribute::Speed), team_speed(rank, [])?),
                ),
            ),
        ])
    }
}

/// 时节不居（23013）。
#[path = "time_waits_for_no_one/generated_effects.rs"]
pub mod time_waits_for_no_one;

/// 惊魂夜（23017）。
#[path = "night_of_fright/generated_effects.rs"]
pub mod night_of_fright;

/// 唯有香如故（23032）。
#[path = "scent_alone_stays_true/generated_effects.rs"]
pub mod scent_alone_stays_true;
