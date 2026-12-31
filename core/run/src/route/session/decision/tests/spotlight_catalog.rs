//! 4.8 全部八十二项，覆盖正式选取、阵容变化、重选与开战签发。
use super::*;
mod eighth;
mod ninth;
mod seventh;
use crate::{
    CharacterCatalog, CharacterSpec, Layout, TraitKind, Unit, UnitId, session::MemberBonuses,
    spotlight::SpotlightRules,
};

#[test]
fn ordinary_implant_uses_field_slot_and_returns_on_exit() {
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    for id in [11, 12, 13] {
        let gear = r.add_equipment(id);
        assert!(r.equip_from_bag(gear, one));
    }
    let a = r.add_equipment(352601);
    let b = r.add_equipment(352602);
    assert!(r.equip_from_bag(a, one));
    assert!(r.equip_from_bag(b, one));
    assert_eq!(r.equipped_implant(one).unwrap().instance_id, b);
    assert_eq!(r.battle_equipment(one).len(), 3);
    assert!(
        r.equipment()
            .iter()
            .any(|e| e.instance_id == a && e.location == crate::EquipmentLocation::Bag)
    );
    r.swap_positions(Position::Field(0), Position::Field(1))
        .unwrap();
    assert!(r.equipped_implant(one).is_some());
    r.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert!(r.equipped_implant(one).is_none());
    assert!(!r.equip_from_bag(b, one));
    r.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    assert!(r.equip_from_bag(b, one));
    let invalid = r.add_equipment(353201);
    assert!(!r.equip_from_bag(invalid, one));
    assert_eq!(r.equipped_implant(one).unwrap().instance_id, b);
}

#[test]
fn restored_locked_implant_ejects_ordinary_exactly_once() {
    let (mut g, [one, two, ..]) = setup();
    let ordinary = g.session.run.add_equipment(352601);
    assert!(g.session.run.equip_from_bag(ordinary, one));
    choose(&mut g, SpotlightMode::Boss, 100208, one);
    assert!(g.session.run.equipped_implant(one).is_none());
    assert!(!g.session.run.equip_from_bag(ordinary, one));
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert!(g.session.run.spotlight_implant(one).is_none());
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert!(g.session.run.spotlight_implant(one).is_some());
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    assert!(g.session.run.equip_from_bag(ordinary, one));
    let old = g.session.run.spotlight_history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(old), 100200, two);
    assert!(g.session.run.spotlight_implant(one).is_some());
    assert!(g.session.run.equipped_implant(one).is_none());
    assert_eq!(
        g.session
            .run
            .equipment()
            .iter()
            .filter(|e| e.instance_id == ordinary && e.location == crate::EquipmentLocation::Bag)
            .count(),
        1
    );
}
#[test]
fn participation_is_source_independent_and_copied_by_fork() {
    use crate::effect::{Effect, Participation, Trigger};
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    let source = crate::EffectSource::Equipment(123);
    let h = r.bind_effects(
        source,
        &[Effect::On(Trigger::Participated(
            crate::MemberTarget::Unit(one),
            Participation::Gold(3),
        ))],
    );
    let start = r.coins();
    r.finish_member_battle(true, false, &mut |_| 0);
    let mut fork = r.clone();
    assert!(fork.set_effect_active(h, false));
    fork.enter_member_node();
    assert_eq!(fork.coins(), start + 3);
    fork.finish_member_battle(true, false, &mut |_| 0);
    fork.enter_member_node();
    assert_eq!(fork.coins(), start + 3);
    assert_eq!(r.coins(), start);
    r.enter_member_node();
    assert_eq!(r.coins(), start + 3);
}
#[test]
fn implant_returns_on_sale_and_same_name_replacement() {
    let (mut g, [one, ..]) = setup();
    let r = &mut g.session.run;
    let character = r.unit(one).character;
    let item = r.add_equipment(352601);
    assert!(r.equip_from_bag(item, one));
    r.sell_unit(one);
    assert!(
        r.equipment()
            .iter()
            .any(|e| e.instance_id == item && e.location == crate::EquipmentLocation::Bag)
    );
    let other = r.insert_unit(Unit {
        character,
        stars: 1,
    });
    r.set_position(Position::Field(0), Some(other)).unwrap();
    assert!(r.equipped_implant(other).is_none());
    assert!(r.equip_from_bag(item, other));
}
#[test]
fn signed_loadout_keeps_three_items_and_separate_implant() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    for item in [11, 12, 13, 352601] {
        let instance = g.session.run.add_equipment(item);
        assert!(g.session.run.equip_from_bag(instance, one));
    }
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    let holder = &roster.members[0];
    assert_eq!(holder.equipment.len(), 3);
    assert_eq!(holder.implant.unwrap().definition_id, 352601);
    assert!(roster.members[1].implant.is_none());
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
        let h = g.session.run.spotlight_history()[0].handle;
        assert!(g.session.run.set_effect_active(h, false));
        assert_eq!(bonus(&g, one), MemberBonuses::ZERO);
        assert!(g.session.run.set_effect_active(h, true));
        let battle = start(&mut g);
        let roster = g.session().battle_roster(battle.id).unwrap();
        assert_eq!(roster.members[0].investment, b);
    }
}
#[test]
fn mentor_is_chosen_per_light_and_restored_by_character() {
    let (mut g, [student, mentor, third, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100705, student);
    assert!(!g.session.run.choose_mentor(student, student));
    assert!(!g.session.run.choose_mentor(mentor, third));
    submit(&mut g, Action::ChooseMentor { student, mentor });
    assert_eq!(g.session.run.mentor_traits(student), [100502, 200202]);
    let mut fork = g.clone();
    submit(
        &mut fork,
        Action::ChooseMentor {
            student,
            mentor: third,
        },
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
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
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
    let h = g.session.run.spotlight_history()[0].handle;
    g.session.run.add_extra_trait(ch, oath);
    assert_eq!(g.session.run.trait_status(oath).members, 1);
    assert!(g.session.run.set_effect_active(h, false));
    assert_eq!(bonus(&g, one).speed, 0);
    assert_eq!(g.session.run.trait_status(oath).members, 1);
    g.session.run.remove_extra_trait(ch, oath);
    assert_eq!(g.session.run.trait_status(oath).members, 0);
    assert!(g.session.run.set_effect_active(h, true));
    let second = g.session.run.unit(five).character;
    g.session.run.add_extra_trait(second, oath);
    assert_eq!(bonus(&g, one).speed, 40);
    g.session.run.remove_extra_trait(second, oath);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Field(4)));
    assert_eq!(bonus(&g, one).speed, 0);
    assert_eq!(bonus(&g, two).speed, 0);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100400, one);
    assert_eq!(g.session.run.trait_status(oath).members, 0);
    let cover = g.session.run.spotlight_history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(cover), 100400, two);
    assert_eq!(g.session.run.trait_status(oath).members, 1);
}
#[test]
fn sixth_batch_combat_rules_follow_signed_holder() {
    use crate::spotlight::BattleSpotlight::*;
    for id in [100410, 100411, 100413, 100600] {
        let (mut g, [one, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        let b = bonus(&g, one);
        let mut back = g.clone();
        let battle = start(&mut g);
        let roster = g.session().battle_roster(battle.id).unwrap();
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
                    Action::Swap(Position::Field(0), Position::Field(4)),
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
fn torch_reads_actual_copies_and_fixed_first_slots() {
    let (mut g, [one, two, three, _, five]) = setup();
    // 二星三费按九枚金币价值计算。
    g.session.run.unit_mut(three).stars = 2;
    choose(&mut g, SpotlightMode::Boss, 100412, three);
    assert_eq!(bonus(&g, one).power, 90);
    assert_eq!(bonus(&g, five).power, 90);
    assert_eq!(bonus(&g, two).power, 0);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert_eq!(bonus(&g, two).power, 0);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Field(2)));
    assert_eq!(bonus(&g, three).power, 90);
    let mut fork = g.clone();
    submit(
        &mut fork,
        Action::Swap(Position::Field(0), Position::Bench(1)),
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
        Action::OfferSpotlights {
            mode: SpotlightMode::Boss,
            options: [100800, 100801].map(|id| SpotlightOption::s2(id).unwrap()),
        },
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
        Err(crate::session::ActionError::Spotlight(
            crate::spotlight::SpotlightError::InvalidTarget
        ))
    ));
    assert!(g.session.run.spotlight_history().is_empty());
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
fn setup() -> (DecisionSession, [UnitId; 5]) {
    setup_with_first(3)
}
fn setup_with_first(first_stars: u8) -> (DecisionSession, [UnitId; 5]) {
    let mut catalog = CharacterCatalog::new(std::array::from_fn(|_| {
        vec![CharacterSpec { max_stars: 3 }]
    }));
    catalog
        .bind_s2_roles(&[100402, 110502, 120302, 110302, 100502])
        .unwrap();
    let a = catalog
        .define_s2_trait(100502, TraitKind::Faction, [2, 5])
        .unwrap();
    let b = catalog
        .define_s2_trait(200202, TraitKind::Style, [2])
        .unwrap();
    let c = catalog.define_trait(TraitKind::Unique, [1]);
    catalog
        .define_s2_trait(200102, TraitKind::Style, [3, 5, 7, 10])
        .unwrap();
    for n in [400102, 400202, 400302, 400402, 400502] {
        catalog
            .define_s2_trait(
                n,
                TraitKind::Spotlight,
                if matches!(n, 400402 | 400502) {
                    vec![1]
                } else {
                    vec![1, 2]
                },
            )
            .unwrap();
    }
    let chars = [1, 2, 3, 4, 5].map(|cost| catalog.character_id(cost, 0));
    for (i, ch) in chars.into_iter().enumerate() {
        catalog.set_innate_traits(ch, if i < 2 { vec![a, b, c] } else { vec![a] });
    }
    let mut run = crate::RunState::with_card_pool(
        Layout {
            offers: 1,
            field: 9,
            bench: 9,
        },
        crate::CardPool::new(catalog.into()),
    );
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    run.set_coins(100);
    assert!(run.set_shop_progress(6, 0));
    let ids = std::array::from_fn(|i| {
        let u = run.insert_unit(Unit {
            character: chars[i],
            stars: [first_stars, 2, 3, 1, 1][i],
        });
        run.set_position(Position::Field(i), Some(u)).unwrap();
        u
    });
    run.enable_spotlights(SpotlightRules {
        reselection: true,
        ..Default::default()
    });
    let route = RouteProgress {
        index: 8,
        ..Default::default()
    };
    (
        MatchSession::new(run, route).unwrap().into_decisions(|_| 0),
        ids,
    )
}
fn choose(g: &mut DecisionSession, mode: SpotlightMode, n: u32, unit: UnitId) {
    let options = [
        SpotlightOption::s2(n).unwrap(),
        SpotlightOption::s2(if n == 100900 { 100000 } else { 100900 }).unwrap(),
    ];
    submit(g, Action::OfferSpotlights { mode, options });
    submit(g, Action::ChooseSpotlight { index: 0, unit });
}
fn bonus(g: &DecisionSession, u: UnitId) -> MemberBonuses {
    g.session().run().member_investment_bonuses(u).unwrap()
}
fn start(g: &mut DecisionSession) -> super::BattleStart {
    let ActionResult::Battle(b) = submit(g, Action::Start { seed: 12 }) else {
        panic!()
    };
    b
}

#[test]
fn legacy_does_not_vacate_the_only_slot_for_a_pending_summon() {
    // 满员时饮月的分身尚未出现。清空后台会让分身先占用此格。
    let mut catalog =
        CharacterCatalog::new([12, 2, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[
            100402, 111202, 120402, 121002, 122202, 122402, 122502, 130702, 131502, 140502, 141202,
            141302, 110502, 121102, 121302, 141402,
        ])
        .unwrap();
    let mut r = crate::RunState::empty(
        Layout {
            field: 13,
            bench: 4,
            offers: 5,
        },
        catalog.into(),
    );
    assert!(r.set_shop_progress(11, 0));
    assert!(r.set_extra_population(2));
    for i in 0..13 {
        let character = if i == 12 {
            r.catalog().character_id(5, 0)
        } else {
            r.catalog().character_id(1, i)
        };
        let id = r.insert_unit(Unit {
            character,
            stars: 1,
        });
        r.set_position(Position::Field(i), Some(id)).unwrap();
    }
    r.enable_spotlights(SpotlightRules::default());
    let rear = r.field()[6].unwrap();
    let front = r.field()[0].unwrap();
    let original = *r.unit(rear);
    assert!(r.twin_dragons().is_none());
    let mut g = MatchSession::new(
        r,
        RouteProgress {
            index: 8,
            ..Default::default()
        },
    )
    .unwrap()
    .into_decisions(|_| 0);
    let options = [110002, 100900].map(|n| SpotlightOption::s2(n).unwrap());
    submit(
        &mut g,
        Action::OfferSpotlights {
            mode: SpotlightMode::Boss,
            options,
        },
    );
    let invalid = || Action::ChooseSpotlight {
        index: 0,
        unit: rear,
    };
    let id = g.decision().0;
    let err = ActionError::Spotlight(SpotlightError::InvalidTarget);
    assert_eq!(g.check_command(invalid()), Err(err));
    assert_eq!(g.step(id, invalid(), |_| unreachable!()).unwrap_err(), err);
    assert_eq!(g.decision().0, id);
    assert!(g.session().run().spotlight_history().is_empty());
    assert_eq!(g.session().run().field()[6], Some(rear));
    assert_eq!(*g.session().run().unit(rear), original);
    assert_eq!(
        g.session()
            .run()
            .field_upgrade_targets(rear, 6, None)
            .count(),
        0
    );
    submit(
        &mut g,
        Action::ChooseSpotlight {
            index: 0,
            unit: front,
        },
    );
    let r = g.session().run();
    assert_eq!(r.field()[0], Some(front));
    assert_eq!(r.character_cost(r.unit(front).character), 2);
    assert!(r.twin_dragons().is_none());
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
        let battle = start(&mut g);
        let roster = g.session().battle_roster(battle.id).unwrap();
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
    use crate::effect::{Buff, Effect, Modifier};
    use crate::session::DamageReduction;
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100401, one);
    let run = &mut g.session.run;
    let buff = |b| Effect::Modify(Modifier::Buff(b));
    run.bind_effects(
        crate::EffectSource::Advantage(1),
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
fn equipment_lights_use_only_holder_materials_and_follow_field_changes() {
    for (id, basic, pair, privilege) in [
        (100405, 350205, 35030505, 35040505),
        (100406, 350201, 47030101, 47040101),
        (100408, 350206, 35030606, 35040606),
    ] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        for (unit, item) in [(one, basic), (one, pair), (one, privilege), (two, basic)] {
            let instance = g.session.run.add_equipment(item);
            submit(&mut g, Action::Equip { instance, unit });
        }
        let member = bonus(&g, one);
        let team = g.session.run.investment_bonuses();
        assert_eq!(member.hp, if id == 100405 { 115 } else { 0 });
        assert_eq!(member.speed, if id == 100406 { 80 } else { 0 });
        assert_eq!(
            team.damage_reduction.percent(),
            if id == 100408 { 45. } else { 0. }
        );
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
        let mut fork = g.clone();
        submit(
            &mut fork,
            Action::Swap(Position::Field(0), Position::Bench(0)),
        );
        assert_eq!(
            fork.session
                .run
                .investment_bonuses()
                .damage_reduction
                .percent(),
            0.
        );
        let b = start(&mut g);
        assert_eq!(b.investment.damage_reduction, team.damage_reduction);
        let roster = g.session().battle_roster(b.id).unwrap();
        assert_eq!(roster.members[0].investment, member);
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
    let handle = g.session.run.spotlight_history()[1].handle;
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
fn collectors_count_deployed_materials_without_consuming_a_gear_slot() {
    use crate::spotlight::SpotlightImplant::*;
    let (mut g, [one, two, _, _, five]) = setup();
    for (unit, item) in [
        (one, 350202),
        (one, 47030202),
        (one, 35040203),
        (two, 47040303),
        (five, 350203),
    ] {
        let instance = g.session.run.add_equipment(item);
        submit(&mut g, Action::Equip { instance, unit });
    }
    choose(&mut g, SpotlightMode::Boss, 100208, one);
    assert_eq!(g.session.run.spotlight_implant(one), Some(StarBlade));
    assert_eq!(g.session.run.battle_equipment(one).len(), 3);
    let b = bonus(&g, one);
    assert_eq!(
        (b.front_power, b.back_power, b.original_damage_bonus),
        (100, 0, 15)
    );
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100209, one);
    assert_eq!(g.session.run.spotlight_implant(one), Some(OrbitalCannon));
    assert_eq!(
        (bonus(&g, one).front_power, bonus(&g, one).back_power),
        (0, 100)
    );
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
    assert_eq!(bonus(&g, one).back_power, 90);
    let h = g.session.run.spotlight_history()[1].handle;
    choose(&mut g, SpotlightMode::Reselect(h), 100300, two);
    assert_eq!(g.session.run.spotlight_implant(one), Some(StarBlade));
    assert_eq!(g.session.run.spotlight_implant(two), Some(SkillTicket));
    let b = start(&mut g);
    let roster = g.session().battle_roster(b.id).unwrap();
    assert_eq!(roster.members[0].investment.front_power, 100);
    assert_eq!(roster.members[0].equipment.len(), 3);
}

#[test]
fn ticket_prizes_and_gold_follow_only_the_final_attempt() {
    use crate::spotlight::TicketPrize::*;
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100300, one);
    let first = start(&mut g);
    assert!(first.required_stats.ticket_gold);
    let rule = g.session().battle_roster(first.id).unwrap().members[0]
        .spotlight
        .unwrap();
    for roll in 0..100 {
        assert_eq!(
            rule.ticket_prize(roll),
            Some(match roll {
                0..=69 => BasicAndSkillDamage(8),
                70..=91 => BasicAndSkillDamage(20),
                92..=97 => ExtraTurns {
                    points: 2,
                    turns: 1
                },
                _ => Gold(1),
            })
        );
    }
    assert_eq!(rule.ticket_prize(100), None);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    let mut fork = g.clone();
    let finish = |game: &mut DecisionSession, attempt, ticket_gold| {
        game.step(
            game.decision().0,
            Action::Finish {
                attempt,
                result: NodeResult::Win,
                progress: 100.0,
                report: BattleReport {
                    stats: Some(crate::session::BattleStats {
                        ticket_gold,
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                drops: &mut vec![],
            },
            |_| 0,
        )
    };
    assert!(finish(&mut g, first.id, 8).is_err());
    assert!(
        g.step(g.decision().0, win(retry.id, &mut vec![]), |_| 0)
            .is_err()
    );
    let ActionResult::Settlement(payout) = finish(&mut g, retry.id, 3).unwrap() else {
        panic!()
    };
    assert_eq!(payout.gold.ticket_gold, 3);
    finish(&mut fork, retry.id, 0).unwrap();
    assert_eq!(g.session.run.coins(), fork.session.run.coins() + 3);
    assert!(finish(&mut g, retry.id, 3).is_err());
}

#[test]
fn unrelated_battles_cannot_claim_ticket_gold() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100301, one);
    let b = start(&mut g);
    assert!(!b.required_stats.ticket_gold);
    let ActionResult::Settlement(payout) = submit(
        &mut g,
        Action::Finish {
            attempt: b.id,
            result: NodeResult::Win,
            progress: 100.0,
            report: BattleReport {
                stats: Some(crate::session::BattleStats {
                    ticket_gold: 12,
                    ..Default::default()
                }),
                ..Default::default()
            },
            drops: &mut vec![],
        },
    ) else {
        panic!()
    };
    assert_eq!(payout.gold.ticket_gold, 0);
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
        let battle = start(&mut g);
        let roster = g.session().battle_roster(battle.id).unwrap();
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

#[test]
fn invitation_grants_one_matching_emblem() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100202, one);
    let gear = g.session.run.equipment();
    assert_eq!(gear.len(), 1);
    assert_eq!(gear[0].definition_id, 355100502);
    assert_eq!(gear[0].location, crate::EquipmentLocation::Bag);
}
#[test]
fn nano_dice_issue_two_privilege_items_without_replacing_the_node_roll() {
    use crate::{
        EquipmentCatalog, ReforgePool,
        generated_run_catalog::{DICE, PRIVILEGE_DICE},
    };
    let (mut g, [one, ..]) = setup();
    let catalog = EquipmentCatalog::new(
        [],
        ReforgePool::new(
            vec![],
            vec![DICE, 35030104],
            vec![PRIVILEGE_DICE, 35040104],
            vec![],
            [10, 11],
        ),
        [(DICE, PRIVILEGE_DICE)].into(),
    );
    let run = &mut g.session.run;
    *run = run.clone().with_equipment_catalog(catalog.into());
    let instance = run.add_equipment(DICE);
    assert!(run.equip_from_bag(instance, one));
    run.roll_dice_gear(|_| 0);
    let original = run.battle_equipment(one);
    assert_eq!(
        original.iter().map(|e| e.definition_id).collect::<Vec<_>>(),
        [DICE, 35030104, 35030104]
    );
    choose(&mut g, SpotlightMode::Boss, 100201, one);
    let first = start(&mut g);
    let roster = g.session().battle_roster(first.id).unwrap();
    let gear = &roster.members[0].equipment;
    assert_eq!(
        gear.iter().map(|e| e.definition_id).collect::<Vec<_>>(),
        [PRIVILEGE_DICE, 35040104, 35040104]
    );
    assert_eq!(gear[0].instance_id, instance);
    assert_ne!(gear[1].instance_id, gear[2].instance_id);
    assert_eq!(g.session.run.equipment().len(), 1);
    assert_eq!(g.session.run.battle_equipment(one), original);
    let mut fork = g.clone();
    for branch in [&mut g, &mut fork] {
        let ActionResult::Battle(retry) = submit(branch, Action::Restart) else {
            panic!()
        };
        assert_eq!(
            branch.session().battle_roster(retry.id).unwrap().members[0].equipment,
            *gear
        );
        submit(branch, Action::Pause);
        assert_eq!(branch.session.run.battle_equipment(one), original);
    }
}

#[test]
fn nano_reuses_one_upgrade_on_restart_without_changing_inventory() {
    let (mut g, [one, ..]) = setup();
    for item in [35030104, 35030107] {
        let instance = g.session.run.add_equipment(item);
        submit(
            &mut g,
            Action::Equip {
                instance,
                unit: one,
            },
        );
    }
    choose(&mut g, SpotlightMode::Boss, 100201, one);
    let mut mixed = g.clone();
    mixed
        .session
        .route
        .grant_investment(
            &mut mixed.session.run,
            InvestmentId::from_id(332001).unwrap(),
            |_| 0,
        )
        .unwrap();
    let instance = mixed.session.run.add_equipment(35030203);
    submit(
        &mut mixed,
        Action::Equip {
            instance,
            unit: one,
        },
    );
    let id = start(&mut mixed).id;
    let roster = mixed.session.battle_roster(id).unwrap();
    let gear = &roster.members[0].equipment;
    assert_eq!(gear.len(), 3);
    assert_eq!(
        gear.iter()
            .filter(|e| crate::generated_run_catalog::is_privilege(e.definition_id))
            .count(),
        2
    );

    let original = g.session.run.equipment().to_vec();
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    let gear = &roster.members[0].equipment;
    assert_eq!(gear.len(), 2);
    assert_eq!(
        gear.iter()
            .zip(&original)
            .filter(|(a, b)| a.definition_id == b.definition_id + 10000)
            .count(),
        1
    );
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    assert_eq!(
        g.session().battle_roster(retry.id).unwrap().members[0].equipment,
        *gear
    );
    assert_eq!(g.session.run.equipment(), original);
}

#[test]
fn salary_pays_once_per_participation() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100200, one);
    let r = &mut g.session.run;
    r.finish_member_battle(false, true, &mut |_| 0);
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    let balance = r.coins();
    r.enter_member_node();
    assert_eq!(r.coins(), balance + 2);
    r.finish_member_battle(true, false, &mut |_| 0);
    r.enter_member_node();
    assert_eq!(r.coins(), balance + 2);
}

#[test]
fn alchemy_rejects_unaffordable_choice_then_pays_once_unless_replaced() {
    let (mut g, [one, ..]) = setup();
    g.session.run.set_coins(19);
    submit(
        &mut g,
        Action::OfferSpotlights {
            mode: SpotlightMode::Boss,
            options: [100111, 100112].map(|id| SpotlightOption::s2(id).unwrap()),
        },
    );
    let revision = g.decision().0;
    assert!(matches!(
        g.step(
            revision,
            Action::ChooseSpotlight {
                index: 0,
                unit: one
            },
            |_| 0
        ),
        Err(crate::session::ActionError::Spotlight(
            crate::spotlight::SpotlightError::InsufficientCoins
        ))
    ));
    assert_eq!(g.decision().0, revision);
    assert_eq!(g.session.run.coins(), 19);
    assert!(g.session.run.spotlight_history().is_empty());
    g.session.run.set_coins(20);
    submit(
        &mut g,
        Action::ChooseSpotlight {
            index: 0,
            unit: one,
        },
    );
    assert_eq!(g.session.run.coins(), 0);
    for _ in 0..2 {
        g.session.run.enter_member_node();
    }
    assert_eq!(g.session.run.coins(), 0);
    assert_eq!(bonus(&g, one).power, 0);
    let mut fork = g.clone();
    fork.session.route.index = 12;
    let handle = fork.session.run.spotlight_history()[0].handle;
    choose(&mut fork, SpotlightMode::Reselect(handle), 100004, one);
    fork.session.run.enter_member_node();
    assert_eq!(fork.session.run.coins(), 0);
    assert_eq!(bonus(&fork, one).power, 0);
    g.session.run.enter_member_node();
    assert_eq!(bonus(&g, one).power, 80);
    assert_eq!(g.session.run.coins(), 40);
    g.session.run.enter_member_node();
    assert_eq!(g.session.run.coins(), 40);
}

#[test]
fn streak_halves_down_and_pauses_when_benched() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100112, one);
    for _ in 0..3 {
        g.session.run.finish_member_battle(true, false, &mut |_| 0);
    }
    assert_eq!((bonus(&g, one).power, bonus(&g, one).speed), (75, 15));
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    g.session.run.finish_member_battle(false, true, &mut |_| 0);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert_eq!(bonus(&g, one).power, 75);
    g.session.run.finish_member_battle(false, false, &mut |_| 0);
    assert_eq!((bonus(&g, one).power, bonus(&g, one).speed), (25, 5));
    g.session.run.finish_member_battle(false, true, &mut |_| 0);
    assert_eq!(bonus(&g, one).power, 0);
}

#[test]
fn suit_replaces_worn_gear_follows_character_and_vanishes_on_reselection() {
    let (mut g, [_, two, ..]) = setup();
    let r = &mut g.session.run;
    let other = r.insert_unit(Unit {
        character: r.unit(two).character,
        stars: 1,
    });
    r.set_position(Position::Bench(0), Some(other)).unwrap();
    let gear = r.add_equipment(35030104);
    let spare = r.add_equipment(35030107);
    assert!(r.equip_from_bag(gear, two));
    assert!(r.equip_from_bag(spare, other));
    choose(&mut g, SpotlightMode::Boss, 100203, two);
    let r = &mut g.session.run;
    assert_eq!(
        r.suit_equipment(two).unwrap().as_slice(),
        r.battle_equipment(two)
    );
    assert!(!r.equip_from_bag(gear, two));
    assert_eq!(r.equipment().len(), 2);
    r.swap_positions(Position::Field(1), Position::Bench(0))
        .unwrap();
    assert!(r.suit_equipment(two).is_none());
    assert_eq!(r.battle_equipment(other).len(), 3);
    assert!(
        r.equipment()
            .iter()
            .all(|e| e.location == crate::EquipmentLocation::Bag)
    );
    let handle = r.spotlight_history()[0].handle;
    g.session.route.index = 12;
    choose(&mut g, SpotlightMode::Reselect(handle), 100004, other);
    let r = &mut g.session.run;
    assert!(r.battle_equipment(other).is_empty());
    assert_eq!(r.equipment().len(), 2);
    assert!(r.equip_from_bag(spare, other));
}

// 保留 fb71bd99 的抽样下标，目录调整不能改变旧种子的选择。
#[test]
fn replay_order_and_weights_are_stable() {
    let expected = [
        100000, 100100, 100101, 100102, 100103, 100104, 100105, 100106, 100107, 100108, 100200,
        100201, 100202, 100203, 100204, 100205, 100206, 100207, 100301, 100302, 100303, 100304,
        100305, 100306, 100400, 100401, 100402, 100403, 100404, 100405, 100406, 100407, 100410,
        100600, 100900, 110101, 110201, 110301, 110302, 110303, 110901, 110902, 120101, 120201,
        120401, 120901, 120902, 130101, 130501, 100408, 120202, 100001, 100002, 110001, 100003,
        100004, 100409, 110002, 100411, 100208, 100209, 110202, 120102, 100414, 100415, 100307,
        100800, 100300, 110801, 100005, 100413, 100801, 100412, 110102, 100110, 100006, 100007,
        100008, 100109, 100111, 100112, 100705,
    ];
    let options = crate::spotlight::lights().collect::<Vec<_>>();
    assert_eq!(options.len(), expected.len());
    for ((option, weight), id) in options.into_iter().zip(expected) {
        assert_eq!((option.id, weight), (id, 1));
        assert_eq!(SpotlightOption::s2(id), Some(option));
    }
}
#[test]
fn earned_reward_and_suppressed_stacks_survive_reselection_in_one_fork() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100106, one);
    submit(&mut g, Action::RefreshShop);
    g.session.run.finish_member_battle(true, false, &mut |_| 0);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100407, one);
    let old = g.session.run.spotlight_history()[1].handle;
    let mut fork = g.clone();
    submit(&mut fork, Action::RefreshShop);
    choose(&mut fork, SpotlightMode::Reselect(old), 100200, two);
    let r = &mut fork.session.run;
    r.enter_member_node();
    assert_eq!(r.free_shop_refreshes(), 1);
    assert_eq!(r.spotlight_history().len(), 3);
    assert_eq!(
        r.owned_spotlights()
            .map(|r| r.selected.id)
            .collect::<Vec<_>>(),
        [100106, 100200]
    );
    assert!(!r.set_effect_active(old, true));
    assert_eq!(bonus(&fork, two).power_basis_points, 50);
    assert_eq!(bonus(&g, two).power_basis_points, 0);
    assert_eq!(g.session.run.spotlight_history().len(), 2);
    assert_eq!(g.session.run.free_shop_refreshes(), 0);
}
#[test]
fn investment_promotion_stacks_with_spotlight_and_forked_disable() {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100008, one);
    for id in [201601, 350301, 350701] {
        g.session
            .route
            .grant_investment(
                &mut g.session.run,
                InvestmentId::from_id(id).unwrap(),
                |_| 0,
            )
            .unwrap();
    }
    let mut fork = g.clone();
    let handle = fork.session.run.spotlight_history()[0].handle;
    assert!(fork.session.run.set_effect_active(handle, false));
    let a = start(&mut g);
    let b = start(&mut fork);
    let left = g.session().battle_roster(a.id).unwrap();
    let right = fork.session().battle_roster(b.id).unwrap();
    assert_eq!(left.members[0].stars, right.members[0].stars);
    assert_eq!(
        left.members[0].investment.power,
        right.members[0].investment.power + 70
    );
}
#[test]
fn catalog_numbers_and_difficulty() {
    let mut ids: Vec<_> = crate::spotlight::lights().map(|(o, _)| o).collect();
    assert_eq!(ids.len(), 82);
    ids.sort_by_key(|o| o.id);
    assert!(ids.windows(2).all(|w| w[0].id != w[1].id));
    for o in ids {
        assert!(o.implemented(), "{o:?}");
        assert_eq!(
            o.difficulty,
            match o.id {
                100003 | 100200 | 100406 | 100407 | 100411 | 110001 | 110002 | 110101 | 110201
                | 110202 | 110301 | 110302 | 110303 | 110901 | 110902 => 3,
                100105 | 120101 | 120102 | 120201 | 120202 | 120401 | 120901 | 120902 | 130501 => 5,
                130101 => 8,
                _ => 0,
            }
        );
    }
    assert_eq!(SpotlightOption::s2(99999), None);
}
#[test]
fn conditional_power_and_lucky_damage_follow_lineup() {
    let (base, [one, two, three, _, five]) = setup();
    let boss = SpotlightMode::Boss;
    let mut g = base.clone();
    choose(&mut g, boss, 100000, two);
    assert_eq!(bonus(&g, two).power, 90);
    assert_eq!(bonus(&g, one).power, 0);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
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
            Action::Equip {
                instance,
                unit: three,
            },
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
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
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
                submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
                assert_eq!(bonus(&g, two).lucky_chance, 20);
            }
            100006 => assert_eq!(bonus(&g, one).power, 75),
            _ => assert_eq!((bonus(&g, one).power, bonus(&g, two).power), (38, 6)),
        }
        submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(1)));
        assert_eq!(bonus(&g, two), MemberBonuses::ZERO);
    }
}
#[test]
fn temporary_stars_do_not_promote_cards_and_real_merge_earns_an_extra_choice() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100001, one);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100002, two);
    // 同一名一费主角同时获得两项投资和光环，升星取高，额外强度保留。
    let mut mixed = g.clone();
    for id in [201601, 350301, 350701] {
        mixed
            .session
            .route
            .grant_investment(
                &mut mixed.session.run,
                InvestmentId::from_id(id).unwrap(),
                |_| 0,
            )
            .unwrap();
    }
    let signed = start(&mut mixed);
    let members = mixed.session().battle_roster(signed.id).unwrap().members;
    assert_eq!(signed.temporary_stars.len(), 2);
    assert_eq!((members[0].stars, members[0].investment.power), (4, 5));
    assert_eq!(members[1].stars, 3);
    assert_eq!(signed.investment.entry.wind_arrows, 4 + 3 + 3 + 1 + 1 + 8);
    let battle = start(&mut g);
    let roster = g.session().battle_roster(battle.id).unwrap();
    assert_eq!((roster.members[0].stars, roster.members[1].stars), (4, 3));
    assert_eq!(
        (
            g.session().run().unit(one).stars,
            g.session().run().unit(two).stars
        ),
        (3, 2)
    );
    submit(&mut g, win(battle.id, &mut vec![]));
    assert!(g.session().run().pending_spotlight_reselection().is_none());
    g.session.route.index = 12;
    let run = &mut g.session.run;
    let character = run.unit(two).character;
    for i in 0..2 {
        let other = run.insert_unit(Unit {
            character,
            stars: 2,
        });
        run.set_position(Position::Bench(i), Some(other)).unwrap();
    }
    let implant = run.add_equipment(352601);
    assert!(run.equip_from_bag(implant, two));
    run.finish_promotion((Position::Field(1), two), character);
    assert_eq!(run.equipped_implant(two).unwrap().instance_id, implant);
    let Decision::NeedSpotlightReselection(h) = g.decision().1 else {
        panic!()
    };
    let mut fork = g.clone();
    choose(&mut g, SpotlightMode::Promotion(h), 100004, one);
    assert_eq!(bonus(&g, one).lucky_damage, 30);
    let active = g.session().run().spotlight_history().last().unwrap().handle;
    assert!(g.can_offer_spotlights(SpotlightMode::Reselect(active)));
    choose(&mut g, SpotlightMode::Reselect(active), 100003, two);
    assert_eq!(
        g.session()
            .run()
            .combat_stars(&g.session().run().spotlight_promotions(), one),
        4
    );
    assert_eq!(g.session().run().owned_spotlights().count(), 2);
    assert_eq!(fork.decision().1, Decision::NeedSpotlightReselection(h));
    choose(&mut fork, SpotlightMode::Promotion(h), 100008, two);
    assert_eq!(bonus(&fork, two).power, 70);
}
#[test]
fn one_manual_refresh_advances_environment_investment_and_spotlight_once() {
    use crate::{
        EffectSource, InvestmentId,
        effect::{Effect, RefreshGoal, Trigger},
        environment::{CountedRefreshes, EnvironmentId},
    };
    let (mut game, [one, ..]) = setup();
    choose(&mut game, SpotlightMode::Boss, 100100, one);
    let run = &mut game.session.run;
    // 二手市场缩短到两次，用实际淘金客和刷新视界区分免费手刷和支付金币。
    run.bind_effects(
        EffectSource::Environment(EnvironmentId {
            season: 2,
            portal_id: 106,
        }),
        &[Effect::On(Trigger::ManualRefresh(RefreshGoal {
            scope: CountedRefreshes::AllManual,
            count: 2,
            gold: 0,
            projector: true,
            price_after: None,
        }))],
    );
    let mut route = RouteProgress {
        index: 2,
        stage: crate::route::RouteStage::InvestmentChoice,
        ..Default::default()
    };
    route.sync_version(run);
    route
        .grant_investment(run, InvestmentId::from_id(301601).unwrap(), |_| 0)
        .unwrap();
    assert!(run.set_shop_progress(8, 0));
    run.set_coins(0);
    let state = |run: &crate::RunState| {
        (
            run.refreshes_until_reward(),
            run.shop_experience(),
            run.spotlight_history()[0].refresh_stacks,
            run.employee_projector_uses(),
        )
    };
    run.auto_refresh_shop(|_| 0);
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(crate::PurchaseError::InsufficientCoins)
    );
    assert_eq!(state(run), (Some(2), 0, 0, 0));
    run.grant_free_refreshes(1);
    run.preview_shop_refresh(2).unwrap();
    assert_eq!(state(run), (Some(2), 0, 0, 0));
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(state(run), (Some(1), 0, 1, 0));
    run.set_coins(2);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(state(run), (Some(0), 2, 2, 1));
    run.auto_refresh_shop(|_| 0);
    assert_eq!(state(run), (Some(0), 2, 2, 1));
}

#[test]
fn refresh_stacks_and_next_entry_credit_are_independent_of_retries() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100100, one);
    submit(&mut g, Action::RefreshShop);
    assert_eq!(bonus(&g, two).power, 1);
    let _ = start(&mut g);
    let ActionResult::Battle(retry) = submit(&mut g, Action::Restart) else {
        panic!()
    };
    submit(&mut g, win(retry.id, &mut vec![]));
    assert_eq!(g.session().run().free_shop_refreshes(), 1);
    assert_eq!(bonus(&g, two).power, 1);
    let coins = g.session().run().coins();
    submit(&mut g, Action::RefreshShop);
    assert_eq!(g.session().run().coins(), coins);
    assert_eq!(bonus(&g, two).power, 2);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert_eq!(bonus(&g, two).power, 0);
    submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
    assert_eq!(bonus(&g, two).power, 2);
}

#[test]
fn social_counts_only_manual_rolls_and_keeps_natural_matches() {
    let (mut g, [one, two, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 100101, one);
    let r = &mut g.session.run;
    let first = r.unit(one).character;
    let second = r.unit(two).character;
    r.grant_free_refreshes(1);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.spotlight_history()[0].progress, 1);
    r.auto_refresh_shop(|_| 0);
    assert_eq!(r.spotlight_history()[0].progress, 1);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.offers(), &[Some(second)]);
    assert_eq!(r.spotlight_history()[0].progress, 0);
    r.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(r.offers(), &[Some(first)]);
    let mut baseline = r.clone();
    baseline.refresh_shop(|n| n - 1);
    r.buy_shop_refresh(|n| n - 1).unwrap();
    assert_eq!(r.offers(), baseline.offers());
}
#[test]
fn scholar_credits_participation_once_and_scales_with_level() {
    for (id, amount) in [(100102, 2), (100103, 4)] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, id, one);
        assert_eq!(bonus(&g, two).power, 36);
        let r = &mut g.session.run;
        r.finish_member_battle(false, false, &mut |_| 0);
        r.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        r.enter_member_node();
        assert_eq!(r.shop_experience(), amount);
        r.finish_member_battle(false, false, &mut |_| 0);
        r.enter_member_node();
        assert_eq!(r.shop_experience(), amount);
        assert_eq!(bonus(&g, two).power, 0);
        assert!(g.session.run.set_shop_progress(7, 0));
        submit(&mut g, Action::Swap(Position::Field(0), Position::Bench(0)));
        assert_eq!(bonus(&g, one).power, 42);
    }
}
#[test]
fn copy_ticks_on_bench_and_restarts_after_grant() {
    let (mut g, [_, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100104, two);
    submit(&mut g, Action::Swap(Position::Field(1), Position::Bench(0)));
    let r = &mut g.session.run;
    r.enter_member_node();
    assert_eq!(r.spotlight_history()[0].progress, 1);
    r.enter_member_node();
    assert_eq!(r.spotlight_history()[0].progress, 0);
    assert_eq!(
        *r.unit(r.bench()[1].unwrap().unit().unwrap()),
        Unit {
            character: r.unit(two).character,
            stars: 1
        }
    );
}
#[test]
fn hunter_grants_two_same_cost_units_or_a_free_reselection() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100105, two);
    let b = start(&mut g);
    let mut fork = g.clone();
    submit(&mut g, win(b.id, &mut vec![]));
    let r = g.session().run();
    for slot in &r.bench()[..2] {
        assert_eq!(
            *r.unit(slot.unwrap().unit().unwrap()),
            Unit {
                character: r.unit(two).character,
                stars: 1
            }
        );
    }
    submit(
        &mut fork,
        Action::Finish {
            attempt: b.id,
            result: NodeResult::Loss,
            progress: 50.0,
            report: BattleReport::default(),
            drops: &mut vec![],
        },
    );
    let Decision::NeedSpotlightReselection(h) = fork.decision().1 else {
        panic!("{:?}", fork.decision().1)
    };
    assert!(!fork.can_offer_spotlights(SpotlightMode::Promotion(h)));
    choose(&mut fork, SpotlightMode::Defeat(h), 100004, one);
    let new = fork
        .session()
        .run()
        .owned_spotlights()
        .next()
        .unwrap()
        .handle;
    assert!(fork.can_offer_spotlights(SpotlightMode::Reselect(new)));
    assert_eq!(fork.session().run().spotlight_difficulty(), 0);
}
#[test]
fn advanced_refresh_preserves_half_points_and_one_credit() {
    let (mut g, [one, two, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100106, one);
    submit(&mut g, Action::RefreshShop);
    let b = bonus(&g, two);
    assert_eq!((b.power, b.power_basis_points), (1, 50));
    assert_eq!(b.saturating_add(b).power, 3);
    let battle = start(&mut g);
    submit(&mut g, win(battle.id, &mut vec![]));
    assert_eq!(g.session().run().free_shop_refreshes(), 1);
    submit(&mut g, Action::RefreshShop);
    assert_eq!(
        (bonus(&g, two).power, bonus(&g, two).power_basis_points),
        (3, 0)
    );
}
#[test]
fn race_remembers_loss_before_pick_and_before_healing() {
    let (mut g, [one, two, ..]) = setup();
    let r = &mut g.session.run;
    r.preview_combat_health(19, 19, 0).commit(r);
    choose(&mut g, SpotlightMode::Boss, 100107, one);
    assert_eq!(bonus(&g, one).speed, 8);
    let r = &mut g.session.run;
    r.preview_combat_health(1, 1, 0).commit(r);
    assert_eq!(r.health().current, 100);
    assert_eq!(bonus(&g, one).speed, 16);
    let b = bonus(&g, two);
    assert_eq!(
        (b.speed, b.damage, b.damage_reduction.percent()),
        (0, 8, 8.)
    );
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
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
    assert!(
        g.session
            .run
            .swap_positions(Position::Field(4), Position::Bench(0))
            .is_err()
    );
    start(&mut g);
}
#[test]
fn future_reserves_two_extra_copies_only_below_33_percent() {
    let (mut g, [one, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 100109, one);
    let r = &mut g.session.run;
    let ch = r.unit(one).character;
    r.set_offer(0, None);
    let before = r.card_pool().unwrap().remaining(ch);
    for (roll, stars, copies) in [(32, 2, 3), (33, 1, 1)] {
        let mut sample = [0, 0, roll].into_iter();
        r.refresh_shop(|_| sample.next().unwrap());
        assert_eq!(r.shop_unit(0).unwrap().stars, stars);
        assert_eq!(r.card_pool().unwrap().remaining(ch), before - copies);
    }
}
