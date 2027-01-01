use super::*;

#[test]
fn participation_is_source_independent_and_copied_by_fork() {
    use crate::effect::{Effect, Participation, Trigger};
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    let source = crate::effect::EffectSource::Equipment(123);
    let h = r.bind_effects(
        source,
        &[Effect::On(Trigger::Participated(
            crate::effect::MemberTarget::Unit(one),
            Participation::Gold(3),
        ))],
    );
    let start = r.economy.coins();
    r.finish_member_battle(true, false, &mut |_| 0);
    let mut fork = r.clone();
    assert!(fork.set_effect_active(h, false));
    fork.enter_member_node();
    assert_eq!(fork.economy.coins(), start + 3);
    fork.finish_member_battle(true, false, &mut |_| 0);
    fork.enter_member_node();
    assert_eq!(fork.economy.coins(), start + 3);
    assert_eq!(r.economy.coins(), start);
    r.enter_member_node();
    assert_eq!(r.economy.coins(), start + 3);
}

#[test]
fn elite_damage_types_stack_with_general_damage_and_retire_cleanly() {
    for (id, basic, skill) in [(100414, 50, 0), (100415, 0, 50)] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        let b = bonus(&g, one);
        assert_eq!(
            (b.damage, b.basic_damage, b.skill_damage, b.ultimate_damage),
            (30, basic, skill, 0)
        );
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
        let twice = b.saturating_add(b);
        assert_eq!(
            (twice.damage, twice.basic_damage, twice.skill_damage),
            (60, basic * 2, skill * 2)
        );
        let h = g.session.run.spotlights.history()[0].handle;
        assert!(g.session.run.set_effect_active(h, false));
        assert_eq!(bonus(&g, one), MemberBonuses::ZERO);
        assert!(g.session.run.set_effect_active(h, true));
        let roster = signed_roster(&mut g);
        assert_eq!(roster.members[0].investment, b);
    }
}

#[test]
fn mentor_is_chosen_per_light_and_restored_by_character() {
    let (mut g, [student, mentor, third, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100705, student);
    assert!(!g.session.run.choose_mentor(student, student));
    assert!(!g.session.run.choose_mentor(mentor, third));
    submit(
        &mut g,
        Action::Lineup(LineupAction::ChooseMentor { student, mentor }),
    );
    assert_eq!(g.session.run.mentor_traits(student), [100502, 200202]);
    let mut fork = g.clone();
    submit(
        &mut fork,
        Action::Lineup(LineupAction::ChooseMentor {
            student,
            mentor: third,
        }),
    );
    assert_eq!(fork.session.run.mentor_traits(student), [100502]);
    assert_eq!(g.session.run.spotlight_mentor(student), Some(mentor));
    let r = &mut g.session.run;
    let other = r.insert_unit(Unit {
        character: r.unit(mentor).character,
        stars: 1,
    });
    r.set_position(Position::Bench(1), Some(other)).unwrap();
    r.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert_eq!(r.spotlight_mentor(student), None);
    assert!(r.mentor_traits(student).is_empty());
    assert!(!r.choose_mentor(student, mentor));
    r.swap_positions(Position::Field(1), Position::Bench(1))
        .unwrap();
    assert_eq!(r.spotlight_mentor(student), Some(other));
    let roster = signed_roster(&mut g);
    assert_eq!(roster.members[0].mentor_traits, [100502, 200202]);
    assert!(roster.members[0].trait_ids.contains(&400502));
    assert_eq!(
        roster.members[0].spotlight,
        Some(crate::spotlight::BattleSpotlight::Apprentice {
            mentor: Some(other)
        })
    );
}

#[test]
fn star_oath_uses_other_units_stars_and_tracks_sources() {
    let (mut g, [one, two, _, _, five]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100801, one);
    let b = bonus(&g, one);
    assert_eq!((b.speed, b.damage), (35, 35));
    let ch = g.session.run.unit(one).character;
    let oath = g.session.run.catalog.s2_trait(400302).unwrap();
    let h = g.session.run.spotlights.history()[0].handle;
    g.session.run.add_extra_trait(ch, oath);
    assert_eq!(g.session.run.traits.status(oath).members, 1);
    assert!(g.session.run.set_effect_active(h, false));
    assert_eq!(bonus(&g, one).speed, 0);
    assert_eq!(g.session.run.traits.status(oath).members, 1);
    g.session.run.remove_extra_trait(ch, oath);
    assert_eq!(g.session.run.traits.status(oath).members, 0);
    assert!(g.session.run.set_effect_active(h, true));
    let second = g.session.run.unit(five).character;
    g.session.run.add_extra_trait(second, oath);
    assert_eq!(bonus(&g, one).speed, 40);
    g.session.run.remove_extra_trait(second, oath);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Field(4))),
    );
    assert_eq!(bonus(&g, one).speed, 0);
    assert_eq!(bonus(&g, two).speed, 0);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    assert_eq!(g.session.run.traits.status(oath).members, 0);
    let cover = g.session.run.spotlights.history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(cover), 100400, two);
    assert_eq!(g.session.run.traits.status(oath).members, 1);
}

#[test]
fn torch_reads_actual_copies_and_fixed_first_slots() {
    let (mut g, [one, two, three, _, five]) = setup();
    // 二星三费按九枚金币价值计算。
    g.session.run.units.get_mut(three).stars = 2;
    choose(&mut g, SpotlightMode::Boss, 100412, three);
    assert_eq!(bonus(&g, one).power, 90);
    assert_eq!(bonus(&g, five).power, 90);
    assert_eq!(bonus(&g, two).power, 0);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, two).power, 0);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Field(2))),
    );
    assert_eq!(bonus(&g, three).power, 90);
    let mut fork = g.clone();
    submit(
        &mut fork,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(1))),
    );
    assert_eq!(bonus(&fork, five).power, 0);
    let battle = start(&mut g);
    let rule = g.session().battle_roster(battle.id).unwrap().members[0]
        .spotlight
        .unwrap();
    assert_eq!(rule.attack_damage(900, false), 1);
    assert_eq!(rule.attack_damage(900, true), 900);
}

#[test]
fn joint_follow_up_requires_trait_before_spending_and_at_battle() {
    let (mut g, [one, two, ..]) = setup();
    submit(
        &mut g,
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Boss,
            options: [100800, 100801].map(|id| SpotlightOption::s2(id).unwrap()),
        }),
    );
    let rev = g.decision().0;
    assert!(matches!(
        g.step(
            rev,
            Action::ChooseSpotlight {
                index: 0,
                unit: one
            },
            |_| 0
        ),
        Err(crate::route::session::ActionError::Spotlight(
            crate::spotlight::SpotlightError::InvalidTarget
        ))
    ));
    assert!(g.session.run.spotlights.history().is_empty());
    let ch = g.session.run.unit(one).character;
    let follow = g.session.run.catalog.s2_trait(200102).unwrap();
    g.session.run.add_extra_trait(ch, follow);
    submit(
        &mut g,
        Action::ChooseSpotlight {
            index: 0,
            unit: one,
        },
    );
    let mut lost = g.clone();
    lost.session.run.remove_extra_trait(ch, follow);
    let signed = start(&mut lost);
    assert!(
        lost.session().battle_roster(signed.id).unwrap().members[0]
            .spotlight
            .is_none()
    );
    let mut pair = g.clone();
    let id = pair.session.run.catalog.s2_trait(400102).unwrap();
    let other = pair.session.run.unit(two).character;
    pair.session.run.add_extra_trait(other, id);
    for (mut game, ko_multiplier) in [(g, 1), (pair, 2)] {
        let signed = start(&mut game);
        let roster = game.session().battle_roster(signed.id).unwrap();
        assert!(roster.members[0].trait_ids.contains(&400102));
        assert_eq!(
            roster.members[0].spotlight,
            Some(crate::spotlight::BattleSpotlight::JointFollowUp {
                chance: 15,
                advance: 100,
                ko_multiplier
            })
        );
    }
}

#[test]
fn doctor_and_armor_team_bonuses_follow_suppression_and_restore() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100408, one);
    assert_eq!(
        g.session
            .run
            .investment_bonuses()
            .damage_reduction
            .percent(),
        15.
    );
    let mut mixed = g.clone();
    mixed
        .session
        .route
        .grant_investment(
            &mut mixed.session.run,
            InvestmentId::from_id(351601).unwrap(),
            |_| 0,
        )
        .unwrap();
    let combined = start(&mut mixed).investment;
    assert_eq!(combined.damage_reduction.percent(), 43.05);
    assert_eq!(
        combined.damage_with_reduction(0., combined.damage_reduction.percent()),
        43.05
    );
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100409, one);
    let team = g.session.run.investment_bonuses();
    assert_eq!((team.hp, team.damage_reduction.percent()), (20, 0.));
    let handle = g.session.run.spotlights.history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(handle), 100409, two);
    let b = start(&mut g);
    assert_eq!(
        (b.investment.hp, b.investment.damage_reduction.percent()),
        (20, 15.)
    );
    let roster = g.session().battle_roster(b.id).unwrap();
    assert_eq!(roster.members[0].investment.healing, 0);
    assert_eq!(roster.members[1].investment.healing, 40);
}

#[test]
fn conditional_power_and_lucky_damage_follow_lineup() {
    let (base, [one, two, three, _, five]) = setup();
    let boss = SpotlightMode::Boss;
    let mut g = base.clone();
    choose(&mut g, boss, 100000, two);
    assert_eq!(bonus(&g, two).power, 90);
    assert_eq!(bonus(&g, one).power, 0);
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    assert_eq!(bonus(&g, two).power, 0);
    let mut g = base.clone();
    choose(&mut g, boss, 100003, three);
    assert_eq!(
        (bonus(&g, three).damage, bonus(&g, three).lucky_damage),
        (20, 16)
    );
    for item in [35030104, 35030107, 35030203] {
        let instance = g.session.run.add_equipment(item);
        submit(
            &mut g,
            Action::Gear(GearAction::Equip {
                instance,
                unit: three,
            }),
        );
    }
    assert_eq!(
        (bonus(&g, three).damage, bonus(&g, three).lucky_damage),
        (60, 48)
    );
    let battle = start(&mut g);
    assert_eq!(battle.enemy_difficulty_delta, 3);
    assert_eq!(
        g.session().battle_roster(battle.id).unwrap().members[2]
            .investment
            .damage,
        60
    );
    for (unit, value) in [(five, 60), (two, 30)] {
        let mut g = base.clone();
        choose(&mut g, boss, 100004, unit);
        assert_eq!(
            (bonus(&g, unit).lucky_chance, bonus(&g, unit).lucky_damage),
            (value, value)
        );
    }
    let mut g = base;
    choose(&mut g, boss, 100008, one);
    assert_eq!(
        (bonus(&g, one).power, bonus(&g, one).lucky_chance),
        (70, 35)
    );
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(4), Position::Bench(0))),
    );
    assert_eq!((bonus(&g, one).power, bonus(&g, one).lucky_chance), (70, 0));
}

#[test]
fn multiple_shared_traits_count_each_unit_once_and_include_holder() {
    let (base, [one, two, ..]) = setup();
    for n in [100005, 100006, 100007] {
        let mut g = base.clone();
        choose(&mut g, SpotlightMode::Boss, n, one);
        match n {
            100005 => {
                assert_eq!(bonus(&g, one).lucky_chance, 30);
                assert_eq!(bonus(&g, two).lucky_chance, 30);
                submit(
                    &mut g,
                    Action::Lineup(LineupAction::Swap(Position::Field(4), Position::Bench(0))),
                );
                assert_eq!(bonus(&g, two).lucky_chance, 20);
            }
            100006 => assert_eq!(bonus(&g, one).power, 75),
            _ => assert_eq!((bonus(&g, one).power, bonus(&g, two).power), (38, 6)),
        }
        submit(
            &mut g,
            Action::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(1))),
        );
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
    }
}

#[test]
fn hoard_tracks_live_balance_and_giant_blocks_start_until_repositioned() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100108, one);
    assert_eq!(bonus(&g, one).power, 120);
    g.session.run.set_coins(11);
    assert_eq!((bonus(&g, one).power, bonus(&g, one).damage), (22, 20));
    g.session.route.index = 15;
    assert!(g.session.run.set_shop_progress(5, 0));
    choose(&mut g, SpotlightMode::Boss, 100110, two);
    assert_eq!(bonus(&g, two).original_damage_bonus, 100);
    assert_eq!(g.session.run.field_overflow(), 1);
    assert!(
        g.step(g.decision().0, Action::Start { seed: 1 }, |_| 0)
            .is_err()
    );
    submit(
        &mut g,
        Action::Lineup(LineupAction::Swap(Position::Field(4), Position::Bench(0))),
    );
    assert!(
        g.session
            .run
            .swap_positions(Position::Field(4), Position::Bench(0))
            .is_err()
    );
    start(&mut g);
}
