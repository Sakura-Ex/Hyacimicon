/// 幽邃（20004）。
pub mod void {
    use crate::light_cones::support::*;

    /// 幽邃。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn effect_hit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    /// 幽邃。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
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
                    property: Property::EffectHit,
                    value: num(effect_hit_rate(rank, [])?),
                }],
            ),
        }])
    }
}

/// 渊环（20011）。
pub mod the_loop {
    use crate::light_cones::support::*;

    /// 渊环。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn slowed_target_damage(level: u8, _: [f64; 0]) -> Option<f64> {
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
                vec![hit_change(
                    HitFilter::Any,
                    on_hit_if(Condition::Slowed {
                        target: ContextTarget,
                    }),
                    HitStat::Damage,
                    slowed_target_damage(rank, [])?,
                )],
            ),
        }])
    }
}

/// 匿影（20018）。
pub mod hidden_shadow {
    use crate::light_cones::support::*;

    /// 匿影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn additional_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.6_f64, 0.75_f64, 0.9_f64, 1.05_f64, 1.2_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        const READY: &str = "cone.20018.ready";
        Some(vec![
            effect(E::ActionEnd, kind(Act::Skill), put(READY, 1.)),
            effect(
                E::AttackCompleted,
                Some(all(vec![cast(Act::Basic), is(READY, 1.)])),
                random_hit(vec![extra(
                    SelfUnit,
                    additional_damage_ratio(rank, [])?,
                    num(0.),
                    ContextTarget,
                )]),
            ),
            effect(E::ActionEnd, kind(Act::Basic), put(READY, 0.)),
        ])
    }
}

/// 晚安与睡颜（21001）。
pub mod good_night_and_sleep_well {
    use crate::light_cones::support::*;

    /// 晚安与睡颜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_per_debuff(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 晚安与睡颜。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn debuff_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 晚安与睡颜。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn cap_threshold(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(debuff_limit)
    }

    /// 晚安与睡颜。按 `[debuff_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn capped_count(level: u8, [debuff_limit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(debuff_limit)
    }

    /// 晚安与睡颜。按 `[damage_per_debuff, debuff_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [damage_per_debuff, debuff_count]: [f64; 2]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_per_debuff * debuff_count)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![passive(vec![hit_change(
            HitFilter::Any,
            debuffs(count(debuff_limit(rank, [])?)?),
            HitStat::Damage,
            damage_bonus(rank, [damage_per_debuff(rank, [])?, 1.])?,
        )])])
    }
}

/// 猎物的视线（21008）。
pub mod eyes_of_the_prey {
    use crate::light_cones::support::*;

    /// 猎物的视线。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_over_time_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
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
                vec![PropertyChange {
                    property: Property::DotDamageBonus,
                    value: num(damage_over_time_bonus(rank, [])?),
                }],
            ),
        }])
    }
}

/// 决心如汗珠般闪耀（21015）。
pub mod resolution_shines_as_pearls_of_sweat {
    use crate::light_cones::support::*;

    /// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ensnare_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.6_f64, 0.7_f64, 0.8_f64, 0.9_f64, 1_f64][rank])
    }

    /// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 决心如汗珠般闪耀。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.12_f64, 0.13_f64, 0.14_f64, 0.15_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![{
            let chance = ensnare_chance(rank, [])?;
            let duration = ticks(duration_turns(rank, [])?)?;
            let change = defense_down(-defense_penalty(rank, [])?);
            let cone = const { LightConeId::new(21015).unwrap() };
            on(E::BeforeDamage, move |reg| {
                let id = debuff(
                    reg,
                    "ensnared",
                    unique(cone),
                    duration,
                    Some(chance),
                    vec![change],
                )?;
                Ok(vec![when(
                    all(vec![
                        hostile(),
                        not(hit(AttackType::Dot)),
                        not(flag(EventFlag::BreakDamage)),
                        not(grouped(cone, EventTarget)),
                    ]),
                    vec![activate(id, EventTarget)],
                )])
            })
        }])
    }
}

/// 延长记号（21022）。
pub mod fermata {
    use crate::light_cones::support::*;

    /// 延长记号。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_to_shocked_or_wind_sheared(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.16_f64, 0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64][rank])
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
                vec![hit_change(
                    HitFilter::Any,
                    either_dot(Element::Thunder, Element::Wind),
                    HitStat::Damage,
                    damage_to_shocked_or_wind_sheared(rank, [])?,
                )],
            ),
        }])
    }
}

/// 后会有期（21029）。
pub mod we_will_meet_again {
    use crate::light_cones::support::*;

    /// 后会有期。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn additional_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.48_f64, 0.6_f64, 0.72_f64, 0.84_f64, 0.96_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![effect(
            E::AttackCompleted,
            Some(basic_skill()),
            random_hit(vec![extra(
                SelfUnit,
                additional_damage_ratio(rank, [])?,
                num(0.),
                ContextTarget,
            )]),
        )])
    }
}

/// 好戏开演（21041）。
pub mod its_showtime {
    use crate::light_cones::support::*;

    /// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn effect_hit_rate_max(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.8_f64)
    }

    /// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn effect_hit_rate_min(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.8_f64)
    }

    /// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 好戏开演。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank] * stacks)
    }

    /// 好戏开演。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let cap = ticks(stack_limit(rank, [])?)?;
        let duration = ticks(duration_turns(rank, [])?)?;
        let amount = damage_bonus(rank, [1.])?;
        let layer = watch(E::DebuffApplied, move |r| {
            let id = layers(
                r,
                "layers",
                cap,
                turns(duration),
                vec![constant(P::DamageBonus, amount)],
            )?;
            Ok(vec![when(
                all(vec![
                    flag(EventFlag::SourceIsSelf),
                    not(Condition::EventTargetInTeam),
                ]),
                vec![activate(id, SelfUnit)],
            )])
        });
        Some(vec![
            passive(vec![live(
                Attribute::Attack,
                times(
                    field(FieldValue::BaseAttack),
                    scaled(
                        test(
                            total(Attribute::EffectHit),
                            Comparison::GreaterEqual,
                            num(effect_hit_rate_min(rank, [])?),
                        ),
                        attack_bonus(rank, [])?,
                    ),
                ),
            )]),
            layer,
        ])
    }
}

/// 无边曼舞（21044）。
pub mod boundless_choreo {
    use crate::light_cones::support::*;

    /// 无边曼舞。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn debuffed_target_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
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
                vec![hit_change(
                    HitFilter::Any,
                    slowed_or_defense_down(),
                    HitStat::CritDamage,
                    debuffed_target_crit_damage(rank, [])?,
                )],
            ),
        }])
    }
}

/// 假日浴场大冒险（21061）。
pub mod holiday_thermae_escapade {
    use crate::light_cones::support::*;

    /// 假日浴场大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn vulnerability_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 假日浴场大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 假日浴场大冒险。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.1_f64, 0.115_f64, 0.13_f64, 0.145_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let n = ticks(duration_turns(rank, [])?)?;
        let amount = vulnerability(rank, [])?;
        let chance = Some(vulnerability_chance(rank, [])?);
        Some(vec![after_targets(None, move |reg| {
            let id = debuff(
                reg,
                "expose",
                unique(const { LightConeId::new(21061).unwrap() }),
                n,
                chance,
                vec![constant(P::Vulnerability, amount)],
            )?;
            Ok(vec![activate(id, ContextTarget)])
        })])
    }
}

/// 新手任务开始前（22000）。
pub mod before_the_tutorial_mission_starts {
    use crate::light_cones::support::*;

    /// 新手任务开始前。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([4_f64, 5_f64, 6_f64, 7_f64, 8_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::AttackCompleted,
            Some(Condition::AttackHitDefenseDownEnemy),
            ConeTask::Immediate(energy(restored_energy(rank, [])?)),
        )])
    }
}

/// 以世界之名（23004）。
pub mod in_the_name_of_the_world {
    use crate::light_cones::support::*;

    /// 以世界之名。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn debuffed_target_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 以世界之名。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 以世界之名。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_effect_hit_rate(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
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
                        debuffs(1),
                        HitStat::Damage,
                        debuffed_target_damage(rank, [])?,
                    )],
                ),
            },
            ConeEffect {
                event: BattleEvent::BeforeSkillUse,
                priority: 0,
                condition: Some(Condition::ActionKind {
                    kind: ActionKind::Skill,
                }),
                task: status_group(
                    "skill_bonus",
                    Target::SelfUnit,
                    Some(Lifetime {
                        event: BattleEvent::ActionEnd,
                        unit: TickUnit::Owner,
                        ticks: 1,
                    }),
                    vec![
                        PropertyChange {
                            property: Property::AttackAddedRatio,
                            value: num(skill_attack(rank, [])?),
                        },
                        PropertyChange {
                            property: Property::EffectHit,
                            value: num(skill_effect_hit_rate(rank, [])?),
                        },
                    ],
                ),
            },
        ])
    }
}

/// 只需等待（23006）。
#[path = "patience_is_all_you_need/generated_effects.rs"]
pub mod patience_is_all_you_need;

/// 雨一直下（23007）。
#[path = "incessant_rain/generated_effects.rs"]
pub mod incessant_rain;

/// 重塑时光之忆（23022）。
#[path = "reforged_remembrance/generated_effects.rs"]
pub mod reforged_remembrance;

/// 行于流逝的岸（23024）。
pub mod along_the_passing_shore {
    use crate::light_cones::support::*;

    /// 行于流逝的岸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn mirage_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 行于流逝的岸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 行于流逝的岸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(
            [0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank]
                + [0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank],
        )
    }

    /// 行于流逝的岸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn mirage_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let cond = Expression::Hit {
            field: HitValue::MarkedByAttacker(group(const { LightConeId::new(23024).unwrap() })),
        };
        Some(vec![
            passive(vec![
                hit_change(
                    HitFilter::Any,
                    cond.clone(),
                    HitStat::Damage,
                    mirage_damage_ratio(rank, [])?,
                ),
                hit_change(
                    ULTIMATE,
                    cond,
                    HitStat::Damage,
                    ultimate_damage_ratio(rank, [])?,
                ),
            ]),
            on(E::BeforeAttackHit, move |r| {
                let id = debuff(
                    r,
                    "mirage",
                    unique(const { LightConeId::new(23024).unwrap() }),
                    1,
                    None,
                    vec![],
                )?;
                Ok(vec![activate(id, EventTarget)])
            }),
        ])
    }
}

/// 那无数个春天（23029）。
#[path = "those_many_springs/generated_effects.rs"]
pub mod those_many_springs;

/// 长路终有归途（23035）。
pub mod long_road_leads_home {
    use crate::light_cones::support::*;

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_layer_capacity(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64 + 1_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn joining_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_layer_capacity(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64 + 1_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank])
    }

    /// 长路终有归途。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 长路终有归途。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_vulnerability(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(total_bonus)
    }

    /// 长路终有归途。按 `[damage_per_stack, layer_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacked_vulnerability(
        level: u8,
        [damage_per_stack, layer_count]: [f64; 2],
    ) -> Option<f64> {
        rank_index(level)?;
        finite(damage_per_stack * (layer_count - 1_f64))
    }

    /// 长路终有归途。按 `[removed_count]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn removed_layers(level: u8, [removed_count]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64 - removed_count)
    }

    /// 长路终有归途。按 `[base_chance]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn debuff_chance(level: u8, [base_chance]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(base_chance)
    }

    /// 长路终有归途。按 `[stack_limit]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn initial_capacity(level: u8, [stack_limit]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(stack_limit + 1_f64)
    }

    /// 长路终有归途。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_per_stack(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    /// 长路终有归途。按 `[duration]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, [duration]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(duration)
    }

    /// 长路终有归途。按 `[max_stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, [max_stacks]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(max_stacks)
    }

    /// 长路终有归途。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn refreshed_damage(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    /// 长路终有归途。按 `[max_stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn refreshed_limit(level: u8, [max_stacks]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(max_stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let tier = rank_index(rank)?;
        let base_chance = 1.0;
        let break_vulnerability = [0.18, 0.21, 0.24, 0.27, 0.3][tier];
        let duration_turns = 2.0;
        let stack_limit = 2.0;
        crate::light_cones::nihility::apply_charring([
            [0.6, 0.7, 0.8, 0.9, 1.0][tier],
            base_chance,
            break_vulnerability,
            duration_turns,
            stack_limit,
        ])
    }
}

/// 谎言在风中飘扬（23043）。
pub mod lies_dance_on_the_breeze {
    use crate::light_cones::support::*;

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn base_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.2_f64)
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn base_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(170_f64)
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn enhanced_chance(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1.2_f64)
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn enhanced_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn base_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.16_f64, 0.18_f64, 0.2_f64, 0.22_f64, 0.24_f64][rank])
    }

    /// 谎言在风中飘扬。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_defense_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let cone = const { LightConeId::new(23043).unwrap() };
        let threshold = speed_threshold(rank, [])?;
        let bewildered = {
            let chance = base_chance(rank, [])?;
            let life = ticks(base_duration(rank, [])?)?;
            let penalty = base_defense_penalty(rank, [])?;
            move |reg: &mut Register<'_>| {
                debuff(
                    reg,
                    "bewildered",
                    unique(cone),
                    life,
                    Some(chance),
                    vec![defense_down(-penalty)],
                )
            }
        };
        let stolen = {
            let chance = enhanced_chance(rank, [])?;
            let life = ticks(enhanced_duration(rank, [])?)?;
            let penalty = extra_defense_penalty(rank, [])?;
            move |reg: &mut Register<'_>| {
                debuff(
                    reg,
                    "stolen",
                    StackMode::ReplaceGroup(group(cone) + 100_000),
                    life,
                    Some(chance),
                    vec![defense_down(-penalty)],
                )
            }
        };
        Some(vec![on(E::AttackCompleted, move |reg| {
            let a = bewildered(reg)?;
            let b = stolen(reg)?;
            Ok(vec![
                activate(a, AllEnemies),
                when(
                    compare(
                        total(Attribute::Speed),
                        Comparison::GreaterEqual,
                        num(threshold),
                    ),
                    vec![activate(b, AllEnemies)],
                ),
            ])
        })])
    }
}

/// 海洋为何而歌（23047）。
#[path = "why_does_the_ocean_sing/generated_effects.rs"]
pub mod why_does_the_ocean_sing;

/// 勿忘她的火焰（23050）。
#[path = "never_forget_her_flame/generated_effects.rs"]
pub mod never_forget_her_flame;

/// 灼尽炼狱的新骸（23059）。
#[path = "reforged_in_hellfire/generated_effects.rs"]
pub mod reforged_in_hellfire;

/// 孤独的疗愈（24003）。
pub mod solitary_healing {
    use crate::light_cones::support::*;

    /// 孤独的疗愈。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([4_f64, 4.5_f64, 5_f64, 5.5_f64, 6_f64][rank])
    }

    /// 孤独的疗愈。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 孤独的疗愈。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn dot_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            timed(
                E::BeforeSkillUse,
                kind(Act::Ultimate),
                "dot",
                SelfUnit,
                ticks(duration_turns(rank, [])?)?,
                vec![constant(P::DotDamageBonus, dot_damage_bonus(rank, [])?)],
            ),
            {
                let n = restored_energy(rank, [])?;
                watch(E::EnemyDefeated, move |_| {
                    Ok(vec![when(own_dot(EventTarget), vec![energy(n)])])
                })
            },
        ])
    }
}
