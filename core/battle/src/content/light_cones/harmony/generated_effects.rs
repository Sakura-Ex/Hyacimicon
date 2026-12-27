/// 齐颂（20005）。
pub mod chorus {
    use crate::light_cones::support::*;

    /// 齐颂。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_attack_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 齐颂。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_attack_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 齐颂。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_attack(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(unique_aura(
            const { LightConeId::new(20005).unwrap() },
            constant(
                Property::AttackAddedRatio,
                team_attack(rank, [opening_attack_bonus(rank, [])?])?,
            ),
        ))
    }
}

/// 轮契（20012）。
pub mod meshing_cogs {
    use crate::light_cones::support::*;

    /// 轮契。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_after_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([4_f64, 5_f64, 6_f64, 7_f64, 8_f64][rank])
    }

    /// 轮契。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_when_hit(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([4_f64, 5_f64, 6_f64, 7_f64, 8_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            listen(
                BattleEvent::AttackCompleted,
                None,
                limited_energy(
                    const { LightConeId::new(20012).unwrap() },
                    LimitScope::UntilTurnEnd,
                    1,
                    energy_after_attack(rank, [])?,
                ),
            ),
            listen(
                BattleEvent::AfterBeingAttacked,
                None,
                limited_energy(
                    const { LightConeId::new(20012).unwrap() },
                    LimitScope::UntilTurnEnd,
                    1,
                    energy_when_hit(rank, [])?,
                ),
            ),
        ])
    }
}

/// 调和（20019）。
pub mod mediation {
    use crate::light_cones::support::*;

    /// 调和。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 调和。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_speed(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::WaveStart,
            priority: -80,
            condition: None,
            task: status_group(
                "timed_bonus",
                Target::AllAllies,
                Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: ticks(duration_turns(rank, [])?)?,
                }),
                vec![PropertyChange {
                    property: Property::Bonus(Attribute::Speed),
                    value: num(team_speed(rank, [])?),
                }],
            ),
        }])
    }
}

/// 记忆中的模样（21004）。
pub mod memories_of_the_past {
    use crate::light_cones::support::*;

    /// 记忆中的模样。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_after_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([4_f64, 5_f64, 6_f64, 7_f64, 8_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::AttackCompleted,
            None,
            limited_energy(
                const { LightConeId::new(21004).unwrap() },
                LimitScope::UntilTurnEnd,
                1,
                energy_after_attack(rank, [])?,
            ),
        )])
    }
}

/// 与行星相会（21011）。
pub mod planetary_rendezvous {
    use crate::light_cones::support::*;

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn physical_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn fire_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ice_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn lightning_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wind_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn quantum_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 与行星相会。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn imaginary_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let mut result = vec![];
        for element in Element::ALL {
            let amount = match element {
                Element::Fire => fire_damage(rank, [])?,
                Element::Ice => ice_damage(rank, [])?,
                Element::Imaginary => imaginary_damage(rank, [])?,
                Element::Physical => physical_damage(rank, [])?,
                Element::Quantum => quantum_damage(rank, [])?,
                Element::Thunder => lightning_damage(rank, [])?,
                Element::Wind => wind_damage(rank, [])?,
            };
            result.extend(element_aura(element, amount));
        }
        Some(result)
    }
}

/// 舞！舞！舞！（21018）。
pub mod dance_dance_dance {
    use crate::light_cones::support::*;

    /// 舞！舞！舞！。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_delay_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    /// 舞！舞！舞！。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Ultimate,
            }),
            task: ConeTask::Immediate(Effect::Advance {
                fraction: -team_action_delay(rank, [])?,
                target: Target::AllAllies,
            }),
        }])
    }
}

/// 过往未来（21025）。
pub mod past_and_future {
    use crate::light_cones::support::*;

    /// 过往未来。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 过往未来。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_ally_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![next_ally(
            next_ally_damage(rank, [])?,
            ticks(duration_turns(rank, [])?)?,
        )])
    }
}

/// 镂月裁云之意（21032）。
#[path = "carve_the_moon_weave_the_clouds/generated_effects.rs"]
pub mod carve_the_moon_weave_the_clouds;

/// 美梦小镇大冒险（21036）。
#[path = "dreamville_adventure/generated_effects.rs"]
pub mod dreamville_adventure;

/// 芳华待灼（21046）。
pub mod poised_to_bloom {
    use crate::light_cones::support::*;

    /// 芳华待灼。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn shared_path_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![{
            let shared_change = constant(
                P::Bonus(Attribute::CritDamage),
                shared_path_crit_damage(rank, [])?,
            );
            on(E::BattleStart, move |register| {
                let id = mode_status(
                    register,
                    "peers",
                    unique(const { LightConeId::new(21046).unwrap() }),
                    None,
                    vec![shared_change, constant(P::ExcludeFromInheritance, 1.)],
                )?;
                Ok(vec![team(vec![when(
                    Condition::SharesPath {
                        target: ContextTarget,
                    },
                    vec![activate(id, ContextTarget)],
                )])])
            })
        }])
    }
}

/// 追逐风的时候（21056）。
pub mod in_pursuit_of_the_wind {
    use crate::light_cones::support::*;

    /// 追逐风的时候。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_break_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    /// 追逐风的时候。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_break_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    /// 追逐风的时候。按 `[break_damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_break_damage(level: u8, [break_damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(break_damage_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(unique_aura(
            const { LightConeId::new(21056).unwrap() },
            constant(
                Property::BreakDamageBonus,
                team_break_damage(rank, [opening_break_damage(rank, [])?])?,
            ),
        ))
    }
}

/// 为了明日的旅途（22002）。
pub mod for_tomorrows_journey {
    use crate::light_cones::support::*;

    /// 为了明日的旅途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 为了明日的旅途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage_boost(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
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
                    property: Property::Bonus(Attribute::DamageBonus),
                    value: num(ultimate_damage_boost(rank, [])?),
                }],
            ),
        }])
    }
}

/// 永远的迷境饭（22005）。
pub mod the_forever_victual {
    use crate::light_cones::support::*;

    /// 永远的迷境饭。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 永远的迷境饭。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stored_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 永远的迷境饭。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::ActionEnd,
            kind(ActionKind::Skill),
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

/// 但战斗还未结束（23003）。
pub mod but_the_battle_isnt_over {
    use crate::light_cones::support::*;

    /// 但战斗还未结束。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 但战斗还未结束。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_ally_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.3_f64, 0.35_f64, 0.4_f64, 0.45_f64, 0.5_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            next_ally(
                next_ally_damage(rank, [])?,
                ticks(duration_turns(rank, [])?)?,
            ),
            {
                const LOCK: &str = "cone.23003.lock";
                on(E::ActionEnd, move |_| {
                    Ok(vec![when(
                        cast(Act::Ultimate),
                        vec![either(
                            is(LOCK, 1.),
                            vec![put(LOCK, 0.)],
                            vec![when(allies(), vec![put(LOCK, 1.), sp(1.)])],
                        )],
                    )])
                })
            },
        ])
    }
}

/// 镜中故我（23019）。
pub mod past_self_in_mirror {
    use crate::light_cones::support::*;

    /// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_effect_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.5_f64)
    }

    /// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn starting_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([10_f64, 12.5_f64, 15_f64, 17.5_f64, 20_f64][rank])
    }

    /// 镜中故我。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wave_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([10_f64, 12.5_f64, 15_f64, 17.5_f64, 20_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let wave = starting_energy(rank, [])?;
        Some(vec![
            timed(
                E::ActionEnd,
                kind(Act::Ultimate),
                "team",
                AllAllies,
                ticks(duration_turns(rank, [])?)?,
                vec![constant(
                    P::Bonus(Attribute::DamageBonus),
                    team_damage(rank, [])?,
                )],
            ),
            effect(
                E::ActionEnd,
                Some(all(vec![
                    cast(Act::Ultimate),
                    compare(
                        total(Attribute::BreakEffect),
                        Comparison::GreaterEqual,
                        num(break_effect_threshold(rank, [])?),
                    ),
                ])),
                sp(1.),
            ),
            on(E::WaveStart, move |r| {
                let id = mode_status(
                    r,
                    "pulse",
                    unique(const { LightConeId::new(23019).unwrap() }),
                    duration(E::WaveStart, 1),
                    vec![],
                )?;
                Ok(vec![when(
                    not(grouped(
                        const { LightConeId::new(23019).unwrap() },
                        SelfUnit,
                    )),
                    vec![activate(id, TeamAuraRecipients), team_energy(wave, true)],
                )])
            }),
        ])
    }
}

/// 游戏尘寰（23021）。
#[path = "earthly_escapade/generated_effects.rs"]
pub mod earthly_escapade;

/// 夜色流光溢彩（23026）。
#[path = "flowing_nightglow/generated_effects.rs"]
pub mod flowing_nightglow;

/// 回到大地的飞行（23034）。
#[path = "a_grounded_ascent/generated_effects.rs"]
pub mod a_grounded_ascent;

/// 如果时间是一朵花（23038）。
#[path = "if_time_were_a_flower/generated_effects.rs"]
pub mod if_time_were_a_flower;

/// 金血铭刻的时代（23048）。
pub mod epoch_etched_in_golden_blood {
    use crate::light_cones::support::*;

    /// 金血铭刻的时代。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_skill_points(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 金血铭刻的时代。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 金血铭刻的时代。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.54_f64, 0.675_f64, 0.81_f64, 0.945_f64, 1.08_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            effect(
                E::AttackCompleted,
                kind(Act::Ultimate),
                sp(restored_skill_points(rank, [])?),
            ),
            timed(
                E::ActionEnd,
                Some(all(vec![cast(Act::Skill), single_character()])),
                "recipient",
                EventTarget,
                ticks(duration_turns(rank, [])?)?,
                vec![attacks(false, true, false, false, skill_damage(rank, [])?)],
            ),
        ])
    }
}

/// 闪亮如她（23067）。
#[path = "shine_bright_like_her/generated_effects.rs"]
pub mod shine_bright_like_her;
