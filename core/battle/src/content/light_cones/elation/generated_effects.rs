/// 嗤笑（20023）。
pub mod sneering {
    use crate::light_cones::support::*;

    /// 嗤笑。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn elation_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(range_moment(elation_bonus(rank, [])?))
    }
}

/// 残泪（20024）。
pub mod lingering_tear {
    use crate::light_cones::support::*;

    /// 残泪。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn punchline_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(10_f64)
    }

    /// 残泪。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(range_points(
            Comparison::GreaterEqual,
            punchline_threshold(rank, [])?,
            Attribute::CritDamage,
            None,
            crit_damage_bonus(rank, [])?,
        ))
    }
}

/// 菇菇嘎嘎历险记（21064）。
pub mod mushy_shroomys_adventures {
    use crate::light_cones::support::*;

    /// 菇菇嘎嘎历险记。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 菇菇嘎嘎历险记。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn elation_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let n = ticks(duration_turns(rank, [])?)?;
        let amount = elation_vulnerability(rank, [])?;
        let chance = None;
        Some(vec![on(E::BeforeSkillUse, move |reg| {
            let id = debuff(
                reg,
                "expose",
                StackMode::ReplaceBySource,
                n,
                chance,
                vec![constant(P::ElationVulnerability, amount)],
            )?;
            Ok(vec![when(
                cast(Act::Elation),
                vec![activate(id, AllEnemies)],
            )])
        })])
    }
}

/// 今日好手气（21065）。
pub mod todays_good_luck {
    use crate::light_cones::support::*;

    /// 今日好手气。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 今日好手气。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn elation_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(stacks * [0.12_f64, 0.14_f64, 0.16_f64, 0.18_f64, 0.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::BeforeSkillUse,
            kind(ActionKind::Elation),
            layered(
                ticks(stack_limit(rank, [])?)?,
                None,
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::Elation),
                    value: num(elation_bonus(rank, [1.])?),
                }],
            ),
        )])
    }
}

/// 放个短假（21066）。
pub mod a_little_getaway {
    use crate::light_cones::support::*;

    /// 放个短假。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn elation_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![during(
            Act::Elation,
            vec![bonus(
                Attribute::DefenseIgnore,
                -elation_defense_penalty(rank, [])?,
            )],
        )])
    }
}

/// 未来，有我们一起（22007）。
pub mod tomorrow_together {
    use crate::light_cones::support::*;

    /// 未来，有我们一起。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 未来，有我们一起。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_elation(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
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
                Target::AllAllies,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: ticks(duration_turns(rank, [])?)?,
                }),
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::Elation),
                    value: num(team_elation(rank, [])?),
                }],
            ),
        }])
    }
}

/// 在世界尽头相会吧！（22009）。
#[path = "see_you_at_the_worlds_end/generated_effects.rs"]
pub mod see_you_at_the_worlds_end;

/// 花花世界迷人眼（23053）。
#[path = "dazzled_by_a_flowery_world/generated_effects.rs"]
pub mod dazzled_by_a_flowery_world;

/// 当她决定看见（23054）。
#[path = "when_she_decided_to_see/generated_effects.rs"]
pub mod when_she_decided_to_see;

/// 献给明日的色彩（23055）。
#[path = "colors_for_tomorrow/generated_effects.rs"]
pub mod colors_for_tomorrow;

/// 欢迎来到银河城（23057）。
#[path = "welcome_to_the_cosmic_city/generated_effects.rs"]
pub mod welcome_to_the_cosmic_city;

/// 邂逅于下一个花季（23058）。
pub mod until_the_flowers_bloom_again {
    use crate::light_cones::support::*;

    /// 邂逅于下一个花季。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 邂逅于下一个花季。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn vulnerability_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.15_f64, 0.1875_f64, 0.225_f64, 0.2625_f64, 0.3_f64][rank])
    }

    /// 邂逅于下一个花季。按 `[damage_taken]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn vulnerability(level: u8, [damage_taken]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_taken)
    }

    /// 邂逅于下一个花季。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(120_f64)
    }

    /// 邂逅于下一个花季。按 `[max_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn excess_energy(level: u8, [max_energy]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(max_energy - 120_f64)
    }

    /// 邂逅于下一个花季。按 `[excess_energy]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_regeneration(level: u8, [excess_energy]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite((finite(excess_energy)?.min(finite(360_f64)?) / 10_f64).floor() * 0.0029999998_f64)
    }

    /// 邂逅于下一个花季。按 `[extra_regeneration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn total_regeneration(level: u8, [extra_regeneration]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(extra_regeneration + [0.1_f64, 0.115_f64, 0.13_f64, 0.145_f64, 0.16_f64][rank])
    }

    /// 邂逅于下一个花季。按 `[total_regeneration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_regeneration(level: u8, [total_regeneration]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(total_regeneration)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let tier = rank_index(rank)?;
        let vulnerability = [0.15, 0.1875, 0.225, 0.2625, 0.3][tier];
        let duration_turns = 2.0;
        let base_regeneration = [0.1, 0.115, 0.13, 0.145, 0.16][tier];
        let energy_threshold = 120.0;
        let regeneration_per_step = 0.0029999998;
        let excess_limit = 360.0;
        crate::light_cones::elation::convert_max_energy([
            [0.6, 0.75, 0.9, 1.05, 1.2][tier],
            vulnerability,
            duration_turns,
            base_regeneration,
            energy_threshold,
            regeneration_per_step,
            excess_limit,
        ])
    }
}

/// 向浪花掷下盛夏（23064）。
#[path = "summer_rides_the_surf/generated_effects.rs"]
pub mod summer_rides_the_surf;

/// 当第一声「阿哈」响起（23065）。
#[path = "upon_the_first_echo_of_aha/generated_effects.rs"]
pub mod upon_the_first_echo_of_aha;

/// 欢愉满溢祝福（24006）。
pub mod elation_brimming_with_blessings {
    use crate::light_cones::support::*;

    /// 欢愉满溢祝福。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 欢愉满溢祝福。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn elation_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![timed(
            E::ActionEnd,
            Some(all(vec![
                any(vec![cast(Act::Skill), cast(Act::Ultimate)]),
                single_character(),
            ])),
            "recipient",
            EventTarget,
            ticks(duration_turns(rank, [])?)?,
            vec![constant(
                P::Bonus(Attribute::Elation),
                elation_bonus(rank, [])?,
            )],
        )])
    }
}
