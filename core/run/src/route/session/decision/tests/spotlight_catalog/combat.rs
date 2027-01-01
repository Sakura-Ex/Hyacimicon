use super::*;

#[test]
fn sixth_batch_combat_rules_follow_signed_holder() {
    use crate::spotlight::BattleSpotlight::*;
    for id in [100410, 100411, 100413, 100600] {
        let (mut g, [one, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        let b = bonus(&g, one);
        let mut back = g.clone();
        let roster = signed_roster(&mut g);
        let rule = roster.members[0].spotlight.unwrap();
        match id {
            100410 => {
                assert_eq!((b.healing, b.shield), (20, 20));
                assert_eq!(
                    rule,
                    Guardian {
                        front_share: 30,
                        ignore_own_death_penalty: true
                    }
                );
                submit(
                    &mut back,
                    Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Field(4))),
                );
                let signed = start(&mut back);
                let other = back.session().battle_roster(signed.id).unwrap();
                assert_eq!(
                    other.members[4].spotlight,
                    Some(Guardian {
                        front_share: 0,
                        ignore_own_death_penalty: true
                    })
                );
            }
            100411 => {
                assert_eq!(b.speed, 20);
                assert_eq!(rule.extra_speed(20.0), 8.0);
                assert_eq!(rule.extra_speed(65.0), 26.0);
            }
            100413 => assert_eq!(
                rule,
                Stimulant {
                    damage: 40,
                    stackable: false
                }
            ),
            _ => {
                assert_eq!(b.damage, 12);
                assert!(!rule.executes(120, 1000));
                assert!(rule.executes(119, 1000));
                assert!(!rule.executes(0, 1000));
                assert!(!rule.executes(u64::MAX, u64::MAX));
            }
        }
    }
}

#[test]
fn holder_id_is_available_even_when_all_bonuses_are_static() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100414, one);
    let battle = start(&mut g);
    let input = g.session().battle_input(battle.id).unwrap();
    let hero = input.roster.members.iter().find(|m| m.unit == one).unwrap();
    assert_eq!(hero.spotlight_id.unwrap().number(), 100414);
    assert!(hero.spotlight.is_none());
    assert_eq!(hero.bonuses.basic_damage, 50);
    let other = input.roster.members.iter().find(|m| m.unit == two).unwrap();
    assert!(other.spotlight_id.is_none());
}

#[test]
fn real_time_power_uses_current_speed_and_unamplified_row_bonuses() {
    for id in [100401, 100403, 100404] {
        let (mut g, [one, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        let roster = signed_roster(&mut g);
        let m = &roster.members[0];
        let rule = m.spotlight.unwrap();
        if id == 100401 {
            for (speed, power) in [
                (99.99, 0.),
                (100., 6.),
                (150., 6.),
                (200., 12.),
                (199.99, 6.),
            ] {
                assert_eq!(rule.extra_power(speed, 0., 0.), (power, power));
            }
        } else {
            let front = f64::from(m.investment.front_power);
            let back = f64::from(m.investment.back_power);
            let extra = rule.extra_power(100., front, back);
            assert_eq!(front + back + extra.0 + extra.1, 56.);
            assert_eq!(
                rule.extra_power(100., 75., 65.),
                if id == 100403 { (30., 0.) } else { (0., 26.) }
            );
            assert_eq!(rule.extra_power(100., front, back), extra);
        }
    }
}

#[test]
fn battle_input_separates_fixed_slot_bonuses_from_dynamic_rules() {
    use crate::{
        effect::{Buff, Effect, Modifier},
        route::session::DamageReduction,
    };

    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100401, one);
    let run = &mut g.session.run;
    let buff = |b| Effect::Modify(Modifier::Buff(b));
    run.bind_effects(
        crate::effect::EffectSource::Advantage(1),
        &[
            Effect::Modify(Modifier::SlotBonus { damage: 45, hp: 35 }),
            buff(Buff::TeamPower(5)),
            buff(Buff::Speed(10)),
            buff(Buff::Damage(9)),
            buff(Buff::Mitigation(20)),
            buff(Buff::EarlyPower {
                power: 15,
                progress: 40,
            }),
            buff(Buff::DelayedDamage { av: 70, damage: 12 }),
        ],
    );
    let b = start(&mut g);
    let input = g.session().battle_input(b.id).unwrap();
    let first = &input.roster.members[0];
    let second = &input.roster.members[1];
    assert_eq!((first.unit, second.unit), (one, two));
    assert_eq!(first.bonuses.hp, second.bonuses.hp + 35);
    assert_eq!(
        (
            first.damage_multiplier.dealt,
            second.damage_multiplier.dealt
        ),
        (145, 100)
    );
    assert_eq!((first.bonuses.speed, second.bonuses.speed), (30, 10));
    assert_eq!(first.bonuses.power, 5);
    assert_eq!(
        first.bonuses.damage_reduction,
        DamageReduction::from_percent(20)
    );
    assert_eq!(input.rules.damage_reduction, DamageReduction::ZERO);
    assert_eq!(first.bonuses.damage, 9);
    assert_eq!(input.rules.damage_at(69.), 0);
    assert_eq!(input.rules.damage_at(70.), 12);
    assert_eq!(input.rules.power_at(39., false), 15);
    assert_eq!(input.rules.power_at(40., false), 0);
    let light = first.spotlight.unwrap();
    assert_eq!(light.holder, one);
    assert_eq!(light.rule.extra_power(200., 0., 0.), (12., 12.));
    assert!(second.spotlight.is_none());
    g.session.leave_battle().unwrap();
    g.session
        .reposition(Position::Field(0), Position::Field(5))
        .unwrap();
    let next = g.session.reenter_battle(|| 456).unwrap();
    let input = g.session.battle_input(next.id).unwrap();
    // 空出首格后，剩下的前台角色不会按压缩后的名单下标继承首格收益。
    assert_eq!(
        (input.roster.members[0].field, input.roster.members[0].unit),
        (1, two)
    );
    assert_eq!(input.roster.members[0].bonuses.hp, second.bonuses.hp);
    assert_eq!(input.roster.members[0].damage_multiplier.dealt, 100);
}

#[test]
fn challenge_snapshots_final_difficulty_at_each_attempt() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100402, one);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100407, two);
    g.session.set_base_enemy_difficulty(Some(6));
    let mut battle = start(&mut g);
    for (difficulty, expected) in [
        (9, 0),
        (10, 5),
        (59, 25),
        (60, 60),
        (119, 110),
        (120, 240),
        (159, 300),
        (160, 640),
        (u64::MAX, u16::MAX),
    ] {
        g.session.set_base_enemy_difficulty(Some(difficulty - 3));
        let old = g.session().battle_roster(battle.id).unwrap();
        let issued = g.session().battle_input(battle.id).unwrap();
        assert_eq!(issued.enemy_difficulty, battle.enemy_difficulty);
        assert_eq!(
            issued.roster.members[0].bonuses.power,
            old.members[0].investment.power
        );
        let ActionResult::Battle(next) = submit(&mut g, Action::Restart) else {
            panic!()
        };
        assert_eq!(next.enemy_difficulty, difficulty);
        let roster = g.session().battle_roster(next.id).unwrap();
        assert_eq!(roster.members[0].investment.power, expected);
        assert_eq!(roster.members[1].investment.power, 0);
        if difficulty == 60 {
            assert_eq!(old.members[0].investment.power, 25);
        }
        battle = next;
    }
}

#[test]
fn personal_attributes_are_distinct_and_survive_roster_export() {
    for (id, expected) in [
        (
            100400,
            MemberBonuses {
                lucky_chance: 45,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100401,
            MemberBonuses {
                speed: 20,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100403,
            MemberBonuses {
                front_power: 40,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100404,
            MemberBonuses {
                back_power: 40,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100405,
            MemberBonuses {
                hp: 40,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100406,
            MemberBonuses {
                speed: 30,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100407,
            MemberBonuses {
                damage: 30,
                ultimate_damage: 50,
                ..MemberBonuses::ZERO
            },
        ),
        (
            100409,
            MemberBonuses {
                healing: 40,
                shield: 40,
                ..MemberBonuses::ZERO
            },
        ),
    ] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        assert_eq!(bonus(&g, one), expected);
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
        let b = start(&mut g);
        assert_eq!(
            b.enemy_difficulty_delta,
            if matches!(id, 100406 | 100407) { 3 } else { 0 }
        );
        let roster = g.session().battle_roster(b.id).unwrap();
        assert_eq!(roster.members[0].investment, expected);
        assert_eq!(roster.members[1].investment, MemberBonuses::ZERO);
    }
}

#[test]
fn battle_only_lights_are_attached_to_the_holder() {
    use crate::spotlight::BattleSpotlight::*;
    for (id, effect) in [
        (
            100204,
            FragileKiller {
                vulnerability: 40,
                team_damage_vs_weak: 20,
            },
        ),
        (
            100205,
            WeakHunter {
                weakness: 14,
                vulnerability_vs_fragile: 14,
            },
        ),
        (
            100206,
            Inspire {
                front_power: 70,
                damage_reduction: 20,
                turns: 2,
            },
        ),
        (100207, OpeningUltimate),
        (
            100301,
            UltimateFire {
                first: 5,
                additional_per_cast: 1,
                attack_percent: 500,
            },
        ),
        (
            100302,
            Frost {
                threshold: 1000,
                damage: 600,
                threshold_step: 500,
                damage_step: 300,
            },
        ),
        (100303, AhaMoment { punchlines: 50 }),
        (
            100304,
            Memosprite {
                power_per_summon: 20,
                team_summons: false,
            },
        ),
        (
            100305,
            Breaker {
                efficiency: 40,
                damage_per_break: 4,
                limit: 20,
            },
        ),
        (
            100306,
            BasicCombo {
                combo_chance: 10,
                stack_combo: true,
                speed: 8,
                damage: 8,
                limit: 99,
                prefer_basic: true,
            },
        ),
        (100307, Deconstruction { true_damage: 32 }),
    ] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, two);
        let roster = signed_roster(&mut g);
        assert_eq!(roster.members[0].unit, one);
        assert_eq!(roster.members[0].spotlight, None);
        assert_eq!(roster.members[1].spotlight, Some(effect));
        let payload = roster.members[1].spotlight_payload().unwrap();
        assert_eq!(
            (payload.holder, payload.source.number(), payload.rule),
            (two, id, effect)
        );
        assert!(roster.members[0].spotlight_payload().is_none());
        assert_eq!(
            roster.members[1].investment.speed,
            if id == 100303 { 25 } else { 0 }
        );
        assert_eq!(
            roster.members[1].investment.power,
            if id == 100304 { 50 } else { 0 }
        );
        for member in roster.members {
            assert_eq!(member.investment.damage, if id == 100207 { 15 } else { 0 });
        }
    }
}
