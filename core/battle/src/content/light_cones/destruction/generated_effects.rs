/// 天倾（20002）。
pub mod collapsing_sky {
    use crate::light_cones::support::*;

    /// 天倾。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_and_skill_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    pub(crate) fn attack_property(rank: u8) -> Option<PropertyChange> {
        Some(PropertyChange {
            property: attack_damage(true, true, false, false),
            value: Expression::Constant {
                value: basic_and_skill_damage(rank, [])?,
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

/// 乐圮（20009）。
pub mod shattered_home {
    use crate::light_cones::support::*;

    /// 乐圮。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn target_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.5_f64)
    }

    /// 乐圮。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn high_hp_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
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
                    hit_hp(
                        Comparison::Greater,
                        percent(target_hp_threshold(rank, [])?)?,
                    ),
                    HitStat::Damage,
                    high_hp_damage(rank, [])?,
                )],
            ),
        }])
    }
}

/// 俱殁（20016）。
pub mod mutual_demise {
    use crate::light_cones::support::*;

    /// 俱殁。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn opening_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.8_f64)
    }

    /// 俱殁。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn update_hp_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.8_f64)
    }

    /// 俱殁。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(range_hp(
            Comparison::Less,
            opening_hp_threshold(rank, [])?,
            Attribute::CritRate,
            None,
            crit_rate_bonus(rank, [])?,
        ))
    }
}

/// 鼹鼠党欢迎你（21005）。
pub mod the_moles_welcome_you {
    use crate::light_cones::support::*;

    /// 鼹鼠党欢迎你。按 `[basic, skill, ultimate]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_types_used(level: u8, [basic, skill, ultimate]: [f64; 3]) -> Option<f64> {
        rank_index(level)?;
        finite((basic + skill) + ultimate)
    }

    /// 鼹鼠党欢迎你。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn additional_mark_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 鼹鼠党欢迎你。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn first_mark_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    /// 鼹鼠党欢迎你。按 `[attack_per_mark, marks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [attack_per_mark, marks]: [f64; 2]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_per_mark * marks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let amount = additional_mark_attack(rank, [])?;
        Some(
            [
                (Act::Basic, "mark_Basic"),
                (Act::Skill, "mark_Skill"),
                (Act::Ultimate, "mark_Ultimate"),
            ]
            .map(|(kind, key)| {
                listen(
                    E::AttackCompleted,
                    Some(all(vec![cast(kind), Condition::TeamAttackHitEnemy])),
                    status(key, SelfUnit, None, constant(P::AttackAddedRatio, amount)),
                )
            })
            .into(),
        )
    }
}

/// 秘密誓心（21012）。
pub mod a_secret_vow {
    use crate::light_cones::support::*;

    /// 秘密誓心。按 `[wearer_hp_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn hp_threshold(level: u8, [wearer_hp_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(wearer_hp_ratio)
    }

    /// 秘密誓心。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![passive(vec![hit_change(
            HitFilter::Any,
            hp_at_least_attacker(),
            HitStat::Damage,
            extra_damage(rank, [])?,
        )])])
    }
}

/// 在蓝天下（21019）。
pub mod under_the_blue_sky {
    use crate::light_cones::support::*;

    /// 在蓝天下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 在蓝天下。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_on_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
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
                    property: Property::Bonus(Attribute::CritRate),
                    value: num(crit_rate_on_kill(rank, [])?),
                }],
            ),
        }])
    }
}

/// 汪！散步时间！（21026）。
pub mod woof_walk_time {
    use crate::light_cones::support::*;

    /// 汪！散步时间！。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_to_burning_or_bleeding(level: u8, _: [f64; 0]) -> Option<f64> {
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
                    either_dot(Element::Physical, Element::Fire),
                    HitStat::Damage,
                    damage_to_burning_or_bleeding(rank, [])?,
                )],
            ),
        }])
    }
}

/// 无处可逃（21033）。
pub mod nowhere_to_run {
    use crate::light_cones::support::*;

    /// 无处可逃。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_on_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::Kill,
            priority: 0,
            condition: None,
            task: ConeTask::Immediate(Effect::Heal {
                scale: Scale::Attack,
                ratio: healing_on_kill(rank, [])?,
                flat: 0.0,
                target: Target::SelfUnit,
            }),
        }])
    }
}

/// 在火的远处（21038）。
#[path = "flames_afar/generated_effects.rs"]
pub mod flames_afar;

/// 铭记于心的约定（21042）。
pub mod indelible_promise {
    use crate::light_cones::support::*;

    /// 铭记于心的约定。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 铭记于心的约定。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_rate_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.15_f64, 0.1875_f64, 0.225_f64, 0.2625_f64, 0.3_f64][rank])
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
                    property: Property::Bonus(Attribute::CritRate),
                    value: num(crit_rate_bonus(rank, [])?),
                }],
            ),
        }])
    }
}

/// 一行往日的血（21058）。
pub mod a_trail_of_bygone_blood {
    use crate::light_cones::support::*;

    /// 一行往日的血。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn skill_and_ultimate_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn attack_property(rank: u8) -> Option<PropertyChange> {
        Some(PropertyChange {
            property: attack_damage(false, true, true, false),
            value: Expression::Constant {
                value: skill_and_ultimate_damage(rank, [])?,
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

/// 忍事录•音律狩猎（22003）。
pub mod ninja_record_sound_hunt {
    use crate::light_cones::support::*;

    /// 忍事录•音律狩猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 忍事录•音律狩猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn hp_change_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 忍事录•音律狩猎。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn crit_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.225_f64, 0.27_f64, 0.315_f64, 0.36_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let length = ticks(hp_change_duration(rank, [])?)?;
        let bonus = constant(
            P::Bonus(Attribute::CritDamage),
            crit_damage_bonus(rank, [])?,
        );
        Some(vec![
            turn_limited(
                const { LightConeId::new(22003).unwrap() },
                E::Heal,
                Some(flag(EventFlag::TargetIsSelf)),
                length,
                bonus.clone(),
            ),
            turn_limited(
                const { LightConeId::new(22003).unwrap() },
                E::HpLost,
                None,
                length,
                bonus.clone(),
            ),
        ])
    }
}

/// 无可取代的东西（23002）。
pub mod something_irreplaceable {
    use crate::light_cones::support::*;

    /// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_on_kill(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn healing_when_hit(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank])
    }

    /// 无可取代的东西。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        const CLEAR: &str = "cone.23002.clear";
        let healing = healing_on_kill(rank, [])?;
        let bonus = damage_bonus(rank, [])?;
        let status = move |r: &mut Register<'_>| {
            define(
                r,
                "irreplaceable",
                None,
                vec![constant(P::DamageBonus, bonus)],
            )
        };
        let apply = move |r: &mut Register<'_>| {
            let id = status(r)?;
            Ok(vec![when(
                missing(&id, SelfUnit),
                vec![
                    Effect::Heal {
                        scale: Scale::Attack,
                        ratio: healing,
                        flat: 0.,
                        target: SelfUnit,
                    },
                    put(CLEAR, 0.),
                    activate(id, SelfUnit),
                ],
            )])
        };
        Some(vec![
            on(E::Kill, apply),
            on(E::AfterBeingAttacked, apply),
            on(E::TurnStart, move |r| {
                Ok(vec![when(
                    Condition::HasModifier {
                        id: status(r)?,
                        target: SelfUnit,
                    },
                    vec![put(CLEAR, 1.)],
                )])
            }),
            on(E::TurnEnd, move |r| {
                Ok(vec![when(
                    is(CLEAR, 1.),
                    vec![remove(&status(r)?, SelfUnit), put(CLEAR, 0.)],
                )])
            }),
        ])
    }
}

/// 到不了的彼岸（23009）。
pub mod the_unreachable_side {
    use crate::light_cones::support::*;

    /// 到不了的彼岸。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let bonus = constant(P::Bonus(Attribute::DamageBonus), damage_bonus(rank, [])?);
        Some(
            [E::AfterBeingAttacked, E::HpConsumed]
                .into_iter()
                .map(|event| {
                    listen(
                        event,
                        None,
                        status(
                            "next_attack",
                            SelfUnit,
                            duration(E::AttackCompleted, 1),
                            bonus.clone(),
                        ),
                    )
                })
                .collect(),
        )
    }
}

/// 此身为剑（23014）。
#[path = "i_shall_be_my_own_sword/generated_effects.rs"]
pub mod i_shall_be_my_own_sword;

/// 比阳光更明亮的（23015）。
pub mod brighter_than_the_sun {
    use crate::light_cones::support::*;

    /// 比阳光更明亮的。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 比阳光更明亮的。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 比阳光更明亮的。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.21_f64, 0.24_f64, 0.27_f64, 0.3_f64][rank] * stacks)
    }

    /// 比阳光更明亮的。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_regeneration(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.06_f64, 0.07_f64, 0.08_f64, 0.09_f64, 0.1_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![listen(
            BattleEvent::BeforeSkillUse,
            kind(ActionKind::Basic),
            layered(
                ticks(stack_limit(rank, [])?)?,
                duration(BattleEvent::TurnEnd, ticks(duration_turns(rank, [])?)?),
                vec![
                    PropertyChange {
                        property: Property::AttackAddedRatio,
                        value: num(attack_bonus(rank, [1.])?),
                    },
                    PropertyChange {
                        property: Property::Bonus(Attribute::EnergyRegenRate),
                        value: num(energy_regeneration(rank, [1.])?),
                    },
                ],
            ),
        )])
    }
}

/// 梦应归于何处（23025）。
pub mod whereabouts_should_dreams_rest {
    use crate::light_cones::support::*;

    /// 梦应归于何处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 梦应归于何处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_vulnerability(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.28_f64, 0.32_f64, 0.36_f64, 0.4_f64][rank])
    }

    /// 梦应归于何处。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_penalty(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(-0.2_f64)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let turns = ticks(duration_turns(rank, [])?)?;
        let amount = break_vulnerability(rank, [])?;
        let speed = speed_penalty(rank, [])?;
        Some(vec![on(E::BeforeDamage, move |r| {
            let id = debuff(
                r,
                "routed",
                unique(const { LightConeId::new(23025).unwrap() }),
                turns,
                None,
                vec![
                    constant(P::BreakVulnerabilityFromSource, amount),
                    constant(P::SpeedAddedRatio, speed),
                ],
            )?;
            Ok(vec![when(
                all(vec![hostile(), flag(EventFlag::BreakDamage)]),
                vec![activate(id, EventTarget)],
            )])
        })])
    }
}

/// 落日时起舞（23030）。
pub mod dance_at_sunset {
    use crate::light_cones::support::*;

    /// 落日时起舞。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn taunt_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(5_f64)
    }

    /// 落日时起舞。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 落日时起舞。按 `[total_bonus]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn follow_up_damage(level: u8, [total_bonus]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(total_bonus)
    }

    /// 落日时起舞。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stacked_damage(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.36_f64, 0.42_f64, 0.48_f64, 0.54_f64, 0.6_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            listen(
                E::BattleStart,
                None,
                status(
                    "taunt",
                    SelfUnit,
                    None,
                    constant(P::TauntRatio, taunt_ratio(rank, [])?),
                ),
            ),
            listen(
                E::ActionEnd,
                kind(Act::Ultimate),
                layered(
                    ticks(stack_limit(rank, [])?)?,
                    turns(ticks(2.0)?),
                    vec![constant(P::InsertDamageBonus, stacked_damage(rank, [1.])?)],
                ),
            ),
        ])
    }
}

/// 血火啊，燃烧前路（23039）。
#[path = "flame_of_blood_blaze_my_path/generated_effects.rs"]
pub mod flame_of_blood_blaze_my_path;

/// 黎明恰如此燃烧（23044）。
pub mod thus_burns_the_dawn {
    use crate::light_cones::support::*;

    /// 黎明恰如此燃烧。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn sunlight_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.6_f64, 0.78_f64, 0.96_f64, 1.14_f64, 1.32_f64][rank])
    }

    /// 黎明恰如此燃烧。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_ignore(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.18_f64, 0.225_f64, 0.27_f64, 0.315_f64, 0.36_f64][rank])
    }

    /// 黎明恰如此燃烧。按 `[damage_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [damage_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(damage_ratio)
    }

    /// 黎明恰如此燃烧。按 `[ignore_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn defense_penalty(level: u8, [ignore_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(0_f64 - ignore_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![
            passive(vec![bonus(
                Attribute::DefenseIgnore,
                defense_ignore(rank, [])?,
            )]),
            listen(
                E::ActionEnd,
                kind(Act::Ultimate),
                status(
                    "sun",
                    SelfUnit,
                    duration(E::TurnStart, 1),
                    constant(P::DamageBonus, sunlight_damage(rank, [])?),
                ),
            ),
        ])
    }
}

/// 没有回报的加冕（23045）。
pub mod a_thankless_coronation {
    use crate::light_cones::support::*;

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
    }

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(300_f64)
    }

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn energy_refund_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(0.1_f64)
    }

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_attack_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 没有回报的加冕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_attack_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.4_f64, 0.5_f64, 0.6_f64, 0.7_f64, 0.8_f64][rank])
    }

    /// 没有回报的加冕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    /// 没有回报的加冕。按 `[attack_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn extra_attack_bonus(level: u8, [attack_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(attack_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let max = Expression::TargetMaxEnergy {
            target: Target::SelfUnit,
        };
        let qualified = Some(all(vec![
            cast(Act::Ultimate),
            compare(
                max.clone(),
                Comparison::GreaterEqual,
                num(energy_threshold(rank, [])?),
            ),
        ]));
        Some(vec![
            listen(
                E::BeforeSkillUse,
                kind(Act::Ultimate),
                status(
                    "attack",
                    SelfUnit,
                    duration(E::TurnEnd, ticks(attack_duration(rank, [])?)?),
                    constant(P::AttackAddedRatio, attack_ratio(rank, [])?),
                ),
            ),
            listen(
                E::BeforeSkillUse,
                qualified.clone(),
                ConeTask::Immediate(Effect::DynamicEnergy {
                    amount: scaled(max, energy_refund_ratio(rank, [])?),
                    target: SelfUnit,
                }),
            ),
            listen(
                E::BeforeSkillUse,
                qualified,
                status(
                    "extra_attack",
                    SelfUnit,
                    duration(E::TurnEnd, ticks(extra_attack_duration(rank, [])?)?),
                    constant(P::AttackAddedRatio, extra_attack_ratio(rank, [])?),
                ),
            ),
        ])
    }
}

/// 所见即我（23062）。
#[path = "i_am_as_you_behold/generated_effects.rs"]
pub mod i_am_as_you_behold;

/// 雨天请勿排班（23066）。
#[path = "no_shifts_on_rainy_days/generated_effects.rs"]
pub mod no_shifts_on_rainy_days;

/// 记一位星神的陨落（24000）。
pub mod on_the_fall_of_an_aeon {
    use crate::light_cones::support::*;

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_threshold(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn next_stack_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn first_stack_attack(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn first_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 记一位星神的陨落。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn attack_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank] * stacks)
    }

    /// 记一位星神的陨落。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn break_damage_bonus(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let turns_left = ticks(break_duration(rank, [])?)?;
        let damage = constant(
            P::Bonus(Attribute::DamageBonus),
            break_damage_bonus(rank, [])?,
        );
        Some(vec![
            listen(
                E::AttackStart,
                None,
                layered(
                    ticks(stack_limit(rank, [])?)?,
                    None,
                    vec![constant(P::AttackAddedRatio, next_stack_attack(rank, [])?)],
                ),
            ),
            on_break(move |r| {
                let id = define(r, "break", turns(turns_left), vec![damage.clone()])?;
                Ok(vec![activate(id, SelfUnit)])
            }),
        ])
    }
}
