/// 琥珀（20003）。
pub mod amber {
    use crate::light_cones::support::*;

    /// 琥珀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 琥珀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_defense_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    /// 琥珀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn update_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 琥珀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn updated_defense_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    /// 琥珀。按 `[bonus_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn low_hp_defense(level: u8, [bonus_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(bonus_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(range_hp(
            Comparison::Less,
            opening_hp_threshold(rank, [])?,
            Attribute::Defense,
            Some(FieldValue::BaseDefense),
            low_hp_defense(rank, [opening_defense_bonus(rank, [])?])?,
        ))
    }
}

/// 戍御（20010）。
pub mod defense {
    use crate::light_cones::support::*;

    /// 戍御。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BeforeSkillUse,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Ultimate,
            }),
            task: ConeTask::Immediate(Effect::Heal {
                scale: Scale::MaxHp,
                ratio: ultimate_healing(rank, [])?,
                flat: 0.0,
                target: Target::SelfUnit,
            }),
        }])
    }
}

/// 开疆（20017）。
pub mod pioneering {
    use crate::light_cones::support::*;

    /// 开疆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let ratio = break_healing(rank, [])?;
        Some(vec![on_break(move |_| {
            Ok(vec![Effect::Heal {
                scale: Scale::MaxHp,
                ratio,
                flat: 0.,
                target: SelfUnit,
            }])
        })])
    }
}

/// 余生的第一天（21002）。
pub mod day_one_of_my_new_life {
    use crate::light_cones::support::*;

    /// 余生的第一天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_resistance(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 余生的第一天。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_resistance(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 余生的第一天。按 `[resistance_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_resistance(level: u8, [resistance_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(resistance_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(unique_aura(
            const { LightConeId::new(21002).unwrap() },
            constant(
                Property::Bonus(Attribute::Resistance),
                team_resistance(rank, [opening_resistance(rank, [])?])?,
            ),
        ))
    }
}

/// 朗道的选择（21009）。
pub mod landaus_choice {
    use crate::light_cones::support::*;

    /// 朗道的选择。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn taunt_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 朗道的选择。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_reduction(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::BattleStart,
            priority: 0,
            condition: None,
            task: status_group(
                "passive_bonus",
                Target::SelfUnit,
                None,
                vec![
                    PropertyChange {
                        property: Property::TauntRatio,
                        value: num(taunt_ratio(rank, [])?),
                    },
                    PropertyChange {
                        property: Property::DamageReduction,
                        value: num(damage_reduction(rank, [])?),
                    },
                ],
            ),
        }])
    }
}

/// 宇宙市场趋势（21016）。
#[path = "trend_of_the_universal_market/generated_effects.rs"]
pub mod trend_of_the_universal_market;

/// 我们是地火（21023）。
pub mod we_are_wildfire {
    use crate::light_cones::support::*;

    /// 我们是地火。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn lost_hp_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
    }

    /// 我们是地火。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(5_f64)
    }

    /// 我们是地火。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_damage_reduction(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            opening(ConeTask::Immediate(team_heal(
                lost_hp_healing(rank, [])?,
                true,
            ))),
            opening(status(
                "protection",
                AllAllies,
                duration(E::NormalTurnStartEnd, ticks(duration_turns(rank, [])?)?),
                constant(P::DamageReduction, team_damage_reduction(rank, [])?),
            )),
        ])
    }
}

/// 这就是我啦！（21030）。
pub mod this_is_me {
    use crate::light_cones::support::*;

    /// 这就是我啦！。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_flat_damage(level: u8, [defense]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.6_f64, 0.75_f64, 0.9_f64, 1.05_f64, 1.2_f64][rank] * defense)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let ratio = ultimate_flat_damage(rank, [1.])?;
        Some(vec![on(E::BeforeDamage, move |r| {
            let seen = define(
                r,
                "struck",
                Some(Lifetime {
                    event: E::ActionEnd,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                vec![],
            )?;
            let base = define(
                r,
                "impact",
                Some(Lifetime {
                    event: E::DamageResolved,
                    unit: TickUnit::Source,
                    ticks: 1,
                }),
                vec![change(
                    P::HitBaseFromSource,
                    scaled(total(Attribute::Defense), ratio),
                )],
            )?;
            Ok(vec![when(
                all(vec![
                    direct(),
                    cast(Act::Ultimate),
                    hit(AttackType::Ultimate),
                    missing(&seen, EventTarget),
                ]),
                vec![activate(seen, EventTarget), activate(base, EventTarget)],
            )])
        })])
    }
}

/// 织造命运之线（21039）。
pub mod destinys_threads_forewoven {
    use crate::light_cones::support::*;

    /// 织造命运之线。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn tiers_after_ratio_change(level: u8, [defense]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite((defense / 100_f64).trunc())
    }

    /// 织造命运之线。按 `[tiers]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacks_after_ratio_change(level: u8, [tiers]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(tiers)
    }

    /// 织造命运之线。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn tiers_after_flat_change(level: u8, [defense]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite((defense / 100_f64).trunc())
    }

    /// 织造命运之线。按 `[tiers]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacks_after_flat_change(level: u8, [tiers]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(tiers)
    }

    /// 织造命运之线。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn tiers_after_conversion(level: u8, [defense]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite((defense / 100_f64).trunc())
    }

    /// 织造命运之线。按 `[tiers]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacks_after_conversion(level: u8, [tiers]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(tiers)
    }

    /// 织造命运之线。按 `[defense]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn initial_tiers(level: u8, [defense]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite((defense / 100_f64).trunc())
    }

    /// 织造命运之线。按 `[tiers]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn initial_stacks(level: u8, [tiers]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(tiers)
    }

    /// 织造命运之线。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn uncapped_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.007999999_f64, 0.009_f64, 0.01_f64, 0.011_f64, 0.012_f64][rank] * stacks)
    }

    /// 织造命运之线。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.32_f64, 0.36_f64, 0.4_f64, 0.44_f64, 0.48_f64][rank])
    }

    /// 织造命运之线。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_cap(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.32_f64, 0.36_f64, 0.4_f64, 0.44_f64, 0.48_f64][rank])
    }

    /// 织造命运之线。按 `[converted_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [converted_damage]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(converted_damage)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let tier = rank_index(rank)?;
        let defense_step = 100.0;
        let damage_per_step = [0.007999999, 0.009, 0.01, 0.011, 0.012][tier];
        let damage_cap = [0.32, 0.36, 0.4, 0.44, 0.48][tier];
        crate::light_cones::preservation::convert_defense_to_damage([
            [0.12, 0.14, 0.16, 0.18, 0.2][tier],
            defense_step,
            damage_per_step,
            damage_cap,
        ])
    }
}

/// 两个人的演唱会（21043）。
pub mod concert_for_two {
    use crate::light_cones::support::*;

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn before_gain(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies)
    }

    /// 两个人的演唱会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn reset_on_gain(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0_f64)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn count_on_gain(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies + 1_f64)
    }

    /// 两个人的演唱会。按 `[previous_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn gain_threshold(level: u8, [previous_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(previous_count)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn gain_count(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies)
    }

    /// 两个人的演唱会。按 `[previous_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn previous_gain_count(level: u8, [previous_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(previous_count)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn before_loss(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies)
    }

    /// 两个人的演唱会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn reset_on_loss(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0_f64)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn count_on_loss(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies + 1_f64)
    }

    /// 两个人的演唱会。按 `[previous_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn loss_threshold(level: u8, [previous_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(previous_count)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn loss_count(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(shielded_allies)
    }

    /// 两个人的演唱会。按 `[previous_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn previous_loss_count(level: u8, [previous_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(previous_count)
    }

    /// 两个人的演唱会。按 `[shielded_allies]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_from_shields(level: u8, [shielded_allies]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(shielded_allies * [0.04_f64, 0.05_f64, 0.06_f64, 0.07_f64, 0.08_f64][rank])
    }

    /// 两个人的演唱会。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(total_bonus)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![passive(vec![live(
            Attribute::DamageBonus,
            scaled(
                field(FieldValue::ShieldedCharacters),
                damage_from_shields(rank, [1.])?,
            ),
        )])])
    }
}

/// 愿旅途永远坦然（21053）。
pub mod journey_forever_peaceful {
    use crate::light_cones::support::*;

    /// 愿旅途永远坦然。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn shield_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 愿旅途永远坦然。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn shielded_ally_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let mut list = aura(vec![held(
            Attribute::DamageBonus,
            scaled(shielded(), shielded_ally_damage(rank, [])?),
        )]);
        list.push(passive(vec![constant(
            P::Bonus(Attribute::ShieldBonus),
            shield_bonus(rank, [])?,
        )]));
        Some(list)
    }
}

/// 制胜的瞬间（23005）。
pub mod moment_of_victory {
    use crate::light_cones::support::*;

    /// 制胜的瞬间。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn taunt_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 制胜的瞬间。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_when_hit(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 制胜的瞬间。按 `[defense_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_bonus(level: u8, [defense_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(defense_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            passive(vec![constant(P::TauntRatio, taunt_ratio(rank, [])?)]),
            listen(
                E::AfterBeingAttacked,
                None,
                status(
                    "defense",
                    SelfUnit,
                    turns(1),
                    constant(P::DefenseAddedRatio, defense_when_hit(rank, [])?),
                ),
            ),
        ])
    }
}

/// 她已闭上双眼（23011）。
pub mod she_already_shut_her_eyes {
    use crate::light_cones::support::*;

    /// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_after_hp_loss(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.09_f64, 0.105_f64, 0.12_f64, 0.135_f64, 0.15_f64][rank])
    }

    /// 她已闭上双眼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wave_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.8_f64, 0.85_f64, 0.9_f64, 0.95_f64, 1_f64][rank])
    }

    /// 她已闭上双眼。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let ratio = wave_healing(rank, [])?;
        let bonus = damage_after_hp_loss(rank, [])?;
        let duration = ticks(duration_turns(rank, [])?)?;
        Some(vec![
            ConeEffect {
                priority: -80,
                ..on(E::WaveStart, move |_| Ok(vec![team_heal(ratio, true)]))
            },
            on(E::HpLost, move |r| {
                let id = define(
                    r,
                    "team_damage",
                    turns(duration),
                    vec![constant(P::DamageBonus, bonus)],
                )?;
                Ok(vec![once(
                    const { LightConeId::new(23011).unwrap() },
                    LimitScope::UntilTurnEnd,
                    vec![activate(id, AllAllies)],
                )])
            }),
        ])
    }
}

/// 命运从未公平（23023）。
#[path = "inherently_unjust_destiny/generated_effects.rs"]
pub mod inherently_unjust_destiny;

/// 纵然山河万程（23051）。
pub mod though_worlds_apart {
    use crate::light_cones::support::*;

    /// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn base_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    /// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
    }

    /// 纵然山河万程。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn lowest_ally_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.1_f64, 0.125_f64, 0.15_f64, 0.175_f64, 0.2_f64][rank])
    }

    /// 纵然山河万程。按 `[base_damage, extra_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn enhanced_damage(level: u8, [base_damage, extra_damage]: [f64; 2]) -> Option<f64> {
        rank_index(level)?;
        finite(base_damage + extra_damage)
    }

    /// 纵然山河万程。按 `[base_damage]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn normal_damage(level: u8, [base_damage]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(base_damage)
    }

    /// 纵然山河万程。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let duration = ticks(duration_turns(rank, [])?)?;
        let base = base_damage(rank, [])?;
        let extra = extra_damage(rank, [])?;
        let heal = team_healing(rank, [])?;
        let lowest = lowest_ally_healing(rank, [])?;
        Some(vec![on(E::BeforeSkillUse, move |r| {
            let id = define(
                r,
                "guard",
                turns(duration),
                vec![constant(P::DamageBonus, base)],
            )?;
            let more = define(
                r,
                "summoner",
                turns(duration),
                vec![constant(P::DamageBonus, extra)],
            )?;
            Ok(vec![when(
                cast(Act::Ultimate),
                vec![
                    team(vec![
                        activate(id, ContextTarget),
                        when(
                            Condition::HasSummon {
                                target: ContextTarget,
                            },
                            vec![activate(more, ContextTarget)],
                        ),
                    ]),
                    Effect::Heal {
                        scale: Scale::Attack,
                        ratio: heal,
                        flat: 0.,
                        target: AllAllies,
                    },
                    Effect::WithTargets {
                        selection: TargetSelection {
                            order: TargetOrder::LowestHp,
                            count: Some(1),
                            ..TargetSelection::new(TargetSide::Friendly)
                        },
                        effects: vec![Effect::Heal {
                            scale: Scale::Attack,
                            ratio: lowest,
                            flat: 0.,
                            target: ContextTarget,
                        }],
                    },
                ],
            )])
        })])
    }
}

/// 记忆的质料（24002）。
#[path = "texture_of_memories/generated_effects.rs"]
pub mod texture_of_memories;
