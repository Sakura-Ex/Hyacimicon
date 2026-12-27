/// 焚影（20021）。
pub mod shadowburn {
    use crate::light_cones::support::*;

    /// 焚影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_skill_points(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 焚影。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn restored_energy(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([12_f64, 14_f64, 16_f64, 18_f64, 20_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        const FIRST: &str = "cone.20021.summoned";
        let points = restored_skill_points(rank, [])?;
        let restored = restored_energy(rank, [])?;
        Some(vec![sprite_event(E::MemospriteEnter, move |_| {
            Ok(vec![when(
                is(FIRST, 0.),
                vec![put(FIRST, 1.), sp(points), energy(restored)],
            )])
        })])
    }
}

/// 溯忆（20022）。
pub mod reminiscence {
    use crate::light_cones::support::*;

    /// 溯忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wearer_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 溯忆。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn sprite_stack_limit(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(4_f64)
    }

    /// 溯忆。按 `[stacks]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn damage_bonus(level: u8, [stacks]: [f64; 1]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.09_f64, 0.1_f64, 0.11_f64, 0.12_f64][rank] * stacks)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let limit = ticks(wearer_stack_limit(rank, [])?)?;
        let amount = damage_bonus(rank, [1.])?;
        let rule = move |r: &mut Register<'_>| {
            layers(
                r,
                "memory",
                limit,
                None,
                separate(vec![constant(P::DamageBonus, amount)]),
            )
        };
        Some(vec![
            sprite_event(E::TurnStart, move |r| Ok(both(rule(r)?))),
            sprite_event(E::MemospriteExit, move |r| Ok(vec![revoke(rule(r)?)])),
        ])
    }
}

/// 胜利只在朝夕间（21050）。
pub mod victory_in_a_blink {
    use crate::light_cones::support::*;

    /// 胜利只在朝夕间。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 胜利只在朝夕间。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let change = constant(P::Bonus(Attribute::DamageBonus), team_damage(rank, [])?);
        let n = ticks(duration_turns(rank, [])?)?;
        Some(vec![sprite_event(E::BeforeSkillUse, move |reg| {
            let id = define(reg, "sprite_team", turns(n), separate(vec![change]))?;
            Ok(vec![when(allies(), vec![activate(id, AllAllies)])])
        })])
    }
}

/// 天才们的问候（21051）。
pub mod geniuses_greetings {
    use crate::light_cones::support::*;

    /// 天才们的问候。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wearer_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 天才们的问候。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn sprite_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 天才们的问候。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn basic_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let change = attacks(true, false, false, false, basic_damage(rank, [])?);
        let n = ticks(wearer_duration(rank, [])?)?;
        Some(vec![ConeEffect {
            condition: kind(Act::Ultimate),
            ..on(E::ActionEnd, move |reg| {
                pair_buff(reg, "pair", n, vec![change])
            })
        }])
    }
}

/// 多流汗，少流泪（21052）。
pub mod sweat_now_cry_less {
    use crate::light_cones::support::*;

    /// 多流汗，少流泪。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn pair_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.27_f64, 0.3_f64, 0.33_f64, 0.36_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let change = constant(P::Bonus(Attribute::DamageBonus), pair_damage(rank, [])?);
        let rule =
            move |reg: &mut Register<'_>| define(reg, "bond", None, separate(vec![change.clone()]));
        Some(vec![
            sprite_event(E::MemospriteEnter, {
                let rule = rule.clone();
                move |reg| Ok(both(rule(reg)?))
            }),
            sprite_event(E::MemospriteExit, move |reg| Ok(vec![revoke(rule(reg)?)])),
        ])
    }
}

/// 故事的下一页（21054）。
pub mod the_storys_next_page {
    use crate::light_cones::support::*;

    /// 故事的下一页。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn wearer_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 故事的下一页。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn sprite_duration(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(1_f64)
    }

    /// 故事的下一页。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn pair_healing(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.12_f64, 0.15_f64, 0.18_f64, 0.21_f64, 0.24_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let change = constant(P::Bonus(Attribute::HealingBonus), pair_healing(rank, [])?);
        let n = ticks(wearer_duration(rank, [])?)?;
        Some(vec![sprite_event(E::AttackCompleted, move |reg| {
            pair_buff(reg, "pair", n, vec![change])
        })])
    }
}

/// 花儿不会忘记（21057）。
pub mod the_flower_remembers {
    use crate::light_cones::support::*;

    /// 花儿不会忘记。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn sprite_crit_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.24_f64, 0.3_f64, 0.36_f64, 0.42_f64, 0.48_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let change = constant(
            P::Bonus(Attribute::CritDamage),
            sprite_crit_damage(rank, [])?,
        );
        Some(vec![sprite_event(E::MemospriteEnter, move |reg| {
            let id = define(reg, "sprite", None, vec![change])?;
            Ok(vec![activate(id, EventTarget)])
        })])
    }
}

/// 飞向粉色的明天（22006）。
#[path = "fly_into_a_pink_tomorrow/generated_effects.rs"]
pub mod fly_into_a_pink_tomorrow;

/// 将光阴织成黄金（23036）。
#[path = "time_woven_into_gold/generated_effects.rs"]
pub mod time_woven_into_gold;

/// 让告别，更美一些（23040）。
#[path = "make_farewells_more_beautiful/generated_effects.rs"]
pub mod make_farewells_more_beautiful;

/// 愿虹光永驻天空（23042）。
#[path = "long_may_rainbows_adorn_the_sky/generated_effects.rs"]
pub mod long_may_rainbows_adorn_the_sky;

/// 致长夜的星光（23049）。
#[path = "to_evernights_stars/generated_effects.rs"]
pub mod to_evernights_stars;

/// 爱如此刻永恒（23052）。
#[path = "this_love_forever/generated_effects.rs"]
pub mod this_love_forever;

/// 你将起身歌唱（23063）。
pub mod rise_and_sing {
    use crate::light_cones::support::*;

    /// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn action_delay(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite(-[0.3_f64, 0.325_f64, 0.35_f64, 0.375_f64, 0.4_f64][rank])
    }

    /// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(2_f64)
    }

    /// 你将起身歌唱。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn speed_ratio(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.2_f64, 0.25_f64, 0.3_f64, 0.35_f64, 0.4_f64][rank])
    }

    /// 你将起身歌唱。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn shared_speed(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed_ratio)
    }

    /// 你将起身歌唱。按 `[speed_ratio]` 传入战斗数值。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_speed(level: u8, [speed_ratio]: [f64; 1]) -> Option<f64> {
        rank_index(level)?;
        finite(speed_ratio)
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        let aura = Window::team(
            "cone.23063.left",
            vec![constant(P::SpeedAddedRatio, speed_ratio(rank, [])?)],
        );
        let start = aura.begin(ticks(duration_turns(rank, [])?)?);
        Some(aura.bind(vec![
            start,
            opening(ConeTask::Immediate(Effect::Advance {
                fraction: -(action_delay(rank, [])?),
                target: SelfUnit,
            })),
            effect(E::ActionEnd, kind(Act::Ultimate), sp(1.)),
        ]))
    }
}

/// 记忆永不落幕（24005）。
pub mod memorys_curtain_never_falls {
    use crate::light_cones::support::*;

    /// 记忆永不落幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn duration_turns(level: u8, _: [f64; 0]) -> Option<f64> {
        rank_index(level)?;
        finite(3_f64)
    }

    /// 记忆永不落幕。无需战斗输入。叠影等级超出 1 至 5 或结果非有限时返回 `None`。
    pub fn team_damage(level: u8, _: [f64; 0]) -> Option<f64> {
        let rank = rank_index(level)?;
        finite([0.08_f64, 0.1_f64, 0.12_f64, 0.14_f64, 0.16_f64][rank])
    }

    pub(crate) fn effects(rank: u8) -> Option<Vec<ConeEffect>> {
        Some(vec![ConeEffect {
            event: BattleEvent::ActionEnd,
            priority: 0,
            condition: Some(Condition::ActionKind {
                kind: ActionKind::Skill,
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
                    property: Property::Bonus(Attribute::DamageBonus),
                    value: num(team_damage(rank, [])?),
                }],
            ),
        }])
    }
}
