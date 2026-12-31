//! 最后五项。角色的原始羁绊、有效人数与仅供战斗借用的效果分别核对。
use super::*;
use crate::spotlight::{BattleSpotlight, SitUpEffect};

fn sign(id: u32) -> (MemberBonuses, BattleSpotlight) {
    let (mut g, [one, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, id, one);
    let b = start(&mut g);
    let roster = g.session().battle_roster(b.id).unwrap();
    let m = &roster.members[0];
    assert_eq!(m.spotlight_id.unwrap().number(), id);
    (m.investment, m.spotlight.unwrap())
}

#[test]
fn soul_strike_and_wind_eye_apply_once_and_handle_large_values() {
    let (_, soul) = sign(120401);
    assert_eq!(soul.extra_true_damage(101, false), 50);
    assert_eq!(soul.extra_true_damage(u64::MAX, false), u64::MAX / 2);
    assert_eq!(soul.extra_true_damage(99, true), 0);
    assert_eq!(soul.turn_start_wind_damage(10_000), 0);
    let (b, wind) = sign(120901);
    assert_eq!(b.speed, 120);
    assert_eq!(wind.turn_start_wind_damage(10_001), 6000);
    assert_eq!(wind.turn_start_wind_damage(u64::MAX), u64::MAX / 5 * 3);
    assert_eq!(wind.extra_true_damage(100, false), 0);
}

#[test]
fn sit_ups_are_strictly_below_threshold_and_reset_with_attempt() {
    let (_, rule) = sign(130501);
    assert_eq!(rule.sit_up(30, 100, 0), None);
    assert_eq!(rule.sit_up(0, 0, 0), None);
    for previous in 0..3 {
        assert_eq!(
            rule.sit_up(29, 100, previous),
            Some(SitUpEffect {
                triggers: previous + 1,
                restore_hp_to: 100,
                activate_ultimate: true,
                extra_turns: 1,
                total_damage_bonus: 30 * u16::from(previous + 1)
            })
        );
    }
    assert_eq!(rule.sit_up(0, 100, 3), None);
    assert_eq!(rule.sit_up(0, 100, 0).unwrap().triggers, 1);
    assert_eq!(rule.sit_up(30, 101, 0).unwrap().restore_hp_to, 101);
    assert_eq!(rule.sit_up(u64::MAX, u64::MAX, 0), None);
}

#[test]
fn savior_removes_memberships_and_borrows_only_active_front_groups() {
    let (mut g, [one, two, _, _, five]) = setup();
    let r = &mut g.session.run;
    let [a, b, hero] = [100502, 200202, 400402].map(|n| r.catalog.s2_trait(n).unwrap());
    let ch = r.unit(one).character;
    let implant = r.add_equipment(353203);
    assert!(r.equip_from_bag(implant, one));
    r.drain_trait_changes().for_each(drop);
    choose(&mut g, SpotlightMode::Boss, 120902, one);
    let r = &mut g.session.run;
    assert_eq!(r.battle_trait_ids(ch), [400402]);
    assert!(r.equipped_implant(one).is_none());
    assert_eq!(
        (
            r.trait_status(a).members,
            r.trait_status(b).members,
            r.trait_status(hero).members
        ),
        (4, 1, 1)
    );
    assert_eq!(r.trait_status(a).active_threshold, 2);
    assert!(!r.has_active_group(ch));
    assert_eq!(r.largest_shared_trait(ch, r.unit(two).character), None);
    assert_eq!(r.borrowed_traits(one), [100502]);
    let changes: Vec<_> = r.drain_trait_changes().collect();
    for (id, previous, current) in [(a, 5, 2), (b, 2, 0), (hero, 0, 1)] {
        assert!(
            changes
                .iter()
                .any(|c| (c.id, c.previous, c.current) == (id, previous, current))
        );
    }
    r.add_extra_trait(r.unit(five).character, b);
    assert_eq!(r.borrowed_traits(one), [100502, 200202]);
    r.swap_positions(Position::Field(1), Position::Field(5))
        .unwrap();
    assert_eq!(r.trait_status(b).active_threshold, 2);
    assert_eq!(r.borrowed_traits(one), [100502]);
    r.swap_positions(Position::Field(1), Position::Field(5))
        .unwrap();
    let follow = r.catalog.s2_trait(200102).unwrap();
    for i in 1..=3 {
        r.add_extra_trait(r.unit(r.field()[i].unwrap()).character, follow);
    }
    let b = start(&mut g);
    let roster = g.session().battle_roster(b.id).unwrap();
    assert_eq!(roster.members[0].trait_ids, [400402]);
    assert_eq!(
        roster.members[0].borrowed_traits(),
        [100502, 200202, 200102]
    );
    assert_eq!(roster.members[0].trait_bonuses.front_power, 20);
    assert_eq!(roster.members[4].trait_bonuses.front_power, 0);
    assert!(roster.members[1].borrowed_traits().is_empty());
    assert_eq!(roster.members[0].spotlight, Some(BattleSpotlight::Savior));
}

#[test]
fn destiny_doubles_each_eligible_trait_once_across_equipment_and_other_sources() {
    let (mut g, [one, _, _, _, five]) = setup_with_first(1);
    let r = &mut g.session.run;
    let [a, b, extra] = [100502, 200202, 200102].map(|n| r.catalog.s2_trait(n).unwrap());
    let ch = r.unit(one).character;
    let unique = r.catalog.get(ch).innate_traits[2];
    let emblem = r.add_equipment(355200102);
    assert!(r.equip_from_bag(emblem, one));
    r.swap_positions(Position::Field(4), Position::Bench(0))
        .unwrap();
    assert_eq!(r.trait_status(a).members, 4);
    choose(&mut g, SpotlightMode::Boss, 130101, one);
    let r = &mut g.session.run;
    assert_eq!(r.trait_status(a).members, 5);
    assert_eq!(r.trait_status(a).active_threshold, 5);
    assert_eq!(r.trait_status(b).members, 3);
    assert_eq!(r.trait_status(unique).members, 2);
    assert_eq!(r.trait_status(extra).members, 2);
    assert_eq!(r.battle_trait_ids(ch), [100502, 200202, 200102]);
    let first = r.spotlight_history()[0].handle;
    let other = r.insert_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.set_position(Position::Bench(1), Some(other)).unwrap();
    r.swap_positions(Position::Field(0), Position::Bench(1))
        .unwrap();
    assert_eq!(r.trait_status(a).members, 5);
    assert_eq!(r.trait_status(extra).members, 0);
    r.swap_positions(Position::Field(0), Position::Bench(1))
        .unwrap();
    assert_eq!(r.trait_status(extra).members, 2);
    r.add_extra_trait(ch, extra);
    assert_eq!(r.trait_status(extra).members, 2);
    assert!(
        r.equipment()
            .iter()
            .any(|e| e.instance_id == emblem && e.location == crate::EquipmentLocation::Bag)
    );
    r.add_extra_trait(ch, a);
    assert_eq!(r.trait_status(a).members, 5);
    r.remove_extra_trait(ch, a);
    r.remove_extra_trait(ch, extra);
    assert_eq!(r.trait_status(extra).members, 0);
    assert!(r.equip_from_bag(emblem, one));
    assert_eq!(r.trait_status(extra).members, 2);
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(r.field()[0], Some(five));
    assert_eq!(r.trait_status(a).members, 4);
    assert_eq!(r.trait_status(extra).members, 0);
    assert!(r.set_effect_active(first, false));
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(r.trait_status(extra).members, 1);
    assert!(r.set_effect_active(first, true));
    assert_eq!(r.trait_status(extra).members, 2);
    assert_eq!(r.spotlight_difficulty(), 8);
}

fn calling_lineup(count: usize) -> crate::RunState {
    let mut r = crate::simulation::s2_fixture();
    let moon = r.catalog().s2_trait(100302).unwrap();
    for i in 0..count {
        let character = r.catalog().character_id(1, i);
        r.add_extra_trait(character, moon);
        let unit = r.insert_unit(Unit {
            character,
            stars: 1,
        });
        r.set_position(Position::Field(i), Some(unit)).unwrap();
    }
    r.enable_spotlights(SpotlightRules::default());
    r.enable_moon_game(crate::MoonRoute::Calling);

    r
}

fn calling_with_apprentice(roles: &[u32]) -> crate::RunState {
    let mut run = crate::simulation::s2_fixture();
    run.companion
        .init(crate::companion::CompanionRoll::fixture(103001).select(false));
    run.start_apprentice();
    for (i, &role) in roles.iter().enumerate() {
        let unit = run.insert_unit(Unit {
            character: run.catalog().s2_character(role).unwrap(),
            stars: 1,
        });
        run.set_position(Position::Field(i), Some(unit)).unwrap();
    }
    run.enable_spotlights(SpotlightRules::default());
    run.enable_moon_game(crate::MoonRoute::Calling);
    run
}

fn calling_decisions(run: crate::RunState) -> DecisionSession {
    MatchSession::new(
        run,
        RouteProgress {
            index: 8,
            ..Default::default()
        },
    )
    .unwrap()
    .into_decisions(|_| 0)
}

#[test]
fn calling_qualifies_with_the_apprentices_original_emblem() {
    // 救世主压低幻月、命定主角抬高花园，都会让三月兔在光环生效后改选花园。
    for (light, slot, members, difficulty) in [(120902, 3, 3, 5), (130101, 4, 4, 8)] {
        let r = calling_with_apprentice(&[150102, 150302, 150402, 150502, 140202, 140402, 140602]);
        let hero = r.field()[slot].unwrap();
        let moon = r.catalog().s2_trait(100302).unwrap();
        assert_eq!(r.npcs()[0].equipment[0], Some(355100302));
        assert_eq!(r.trait_status(moon).members, 5);
        let mut g = calling_decisions(r);
        assert!(matches!(g.decision().1, Decision::Chimeras(_)));
        submit(&mut g, Action::Choose(0));
        choose(&mut g, SpotlightMode::Moon, light, hero);
        if light == 130101 {
            // 额外贡献和三月兔让花园达到五人，先处理这一档的招聘。
            assert!(matches!(g.decision().1, Decision::Chimeras(_)));
            submit(&mut g, Action::Choose(0));
        }
        for _ in 0..3 {
            let r = g.session().run();
            assert_eq!(r.npcs()[0].equipment[0], Some(355100202));
            assert_eq!(r.trait_status(moon).members, members);
            assert!(r.effect_active(r.moon_spotlight().unwrap().handle));
            assert_eq!(r.spotlight_difficulty(), difficulty);
            submit(&mut g, Action::EnemyDifficulty(None));
        }
    }
}

#[test]
fn calling_does_not_qualify_by_lowering_a_competing_emblem_tier() {
    let mut r = calling_with_apprentice(&[
        150102, 150302, 150402, 150502, 150602, 121002, 121402, 121502,
    ]);
    let hero = r.field()[3].unwrap();
    let emblem = r.add_equipment(355100102);
    assert!(r.equip_from_bag(emblem, hero));
    let moon = r.catalog().s2_trait(100302).unwrap();
    let mut g = calling_decisions(r);
    choose(&mut g, SpotlightMode::Moon, 120902, hero);
    let handle = g.session().run().moon_spotlight().unwrap().handle;
    for enabled in [false, true, false] {
        submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
        for _ in 0..2 {
            let r = g.session().run();
            assert_eq!(r.effect_active(handle), enabled);
            assert_eq!(
                r.npcs()[0].equipment[0],
                Some(if enabled { 355100302 } else { 355100102 })
            );
            assert_eq!(r.trait_status(moon).members, if enabled { 5 } else { 4 });
            submit(&mut g, Action::EnemyDifficulty(None));
        }
    }
}

#[test]
fn calling_does_not_restore_a_regular_holders_spotlight_on_a_summon() {
    let mut r = calling_lineup(5);
    let moon = r.catalog().s2_trait(100302).unwrap();
    let ordinary = r.insert_unit(Unit {
        character: r.catalog().s2_character(141402).unwrap(),
        stars: 1,
    });
    r.set_position(Position::Field(5), Some(ordinary)).unwrap();
    let source = r.insert_unit(Unit {
        character: r.catalog().s2_character(121302).unwrap(),
        stars: 1,
    });
    r.set_position(Position::Bench(1), Some(source)).unwrap();
    let mut g = calling_decisions(r);
    choose(&mut g, SpotlightMode::Boss, 120902, ordinary);
    choose(&mut g, SpotlightMode::Moon, 100105, ordinary);
    submit(&mut g, Action::Swap(Position::Field(5), Position::Bench(1)));
    let r = &mut g.session.run;
    let (_, summoned) = r.twin_dragons().unwrap();
    let emblem = r.add_equipment(355100302);
    assert!(r.equip_from_bag(emblem, summoned));
    submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
    for _ in 0..3 {
        let r = g.session().run();
        assert_eq!(r.trait_status(moon).members, 5);
        assert!(r.effect_active(r.moon_spotlight().unwrap().handle));
        assert!(r.holder_spotlight(summoned).is_none());
        submit(&mut g, Action::EnemyDifficulty(None));
    }
}

#[test]
fn calling_still_covers_destiny_after_retreat_expires() {
    let r = calling_lineup(6);
    let moon = r.catalog().s2_trait(100302).unwrap();
    let hero = r.field()[0].unwrap();
    let mut g = calling_decisions(r);
    choose(&mut g, SpotlightMode::Boss, 130101, hero);
    let destiny = g.session().run().spotlight_history()[0].handle;
    choose(&mut g, SpotlightMode::Moon, 110102, hero);
    let retreat = g.session().run().moon_spotlight().unwrap().handle;
    assert_eq!(g.session().run().retreat_remaining(hero), Some(2));
    for _ in 0..2 {
        g.session.run.enter_member_node();
    }
    assert_eq!(g.session().run().retreat_remaining(hero), None);
    for (slot, bench) in [(0, 0), (5, 0), (4, 1)] {
        submit(
            &mut g,
            Action::Swap(Position::Field(slot), Position::Bench(bench)),
        );
    }
    // 试算撤掉闭关时，命定主角能凑齐五人。实际仍是四人，原光环保持被覆盖。
    let states = [(); 3].map(|()| {
        let r = g.session().run();
        assert_eq!(r.field()[0], Some(hero));
        let state = (
            r.trait_status(moon).members,
            r.effect_status(retreat),
            r.effect_status(destiny),
        );
        submit(&mut g, Action::EnemyDifficulty(None));
        state
    });
    assert_eq!(
        states,
        [(
            4,
            Some(crate::EffectStatus::Expired),
            Some(crate::EffectStatus::Suppressed)
        ); 3]
    );
}

#[test]
fn manually_suspended_calling_keeps_covering_destiny() {
    let r = calling_lineup(4);
    let hero = r.field()[0].unwrap();
    let mut g = calling_decisions(r);
    choose(&mut g, SpotlightMode::Boss, 130101, hero);
    choose(&mut g, SpotlightMode::Moon, 100105, hero);
    let extra = g.session().run().moon_spotlight().unwrap().handle;
    assert!(g.session.run.set_effect_active(extra, false));
    for _ in 0..2 {
        submit(&mut g, Action::EnemyDifficulty(None));
        let r = g.session().run();
        assert_eq!(r.effect_status(extra), Some(crate::EffectStatus::Suspended));
        assert_eq!(r.owned_spotlights().count(), 2);
    }
}

#[test]
fn calling_cannot_use_an_emblem_that_the_covered_suit_would_return() {
    for light in [120902, 100105] {
        let mut r = calling_lineup(5);
        let moon = r.catalog().s2_trait(100302).unwrap();
        let unit = r.insert_unit(Unit {
            character: r.catalog().s2_character(150202).unwrap(),
            stars: 1,
        });
        r.set_position(Position::Field(5), Some(unit)).unwrap();
        let mut g = calling_decisions(r);
        choose(&mut g, SpotlightMode::Boss, 100203, unit);
        choose(&mut g, SpotlightMode::Moon, light, unit);
        let extra = g.session().run().moon_spotlight().unwrap().handle;
        let instance = g.session.run.add_equipment(355100302);
        submit(&mut g, Action::Equip { instance, unit });
        assert!(g.session().run().effect_active(extra));
        submit(&mut g, Action::Swap(Position::Field(4), Position::Bench(0)));
        for _ in 0..2 {
            let r = g.session().run();
            assert!(!r.effect_active(extra), "{light}");
            assert!(r.suit_instances(unit).is_some());
            assert_eq!(r.trait_status(moon).members, 4);
            assert!(r.equipment().iter().any(|item| item.instance_id == instance
                && item.location == crate::EquipmentLocation::Bag));
            submit(&mut g, Action::EnemyDifficulty(None));
        }
    }
}

#[test]
fn calling_restores_the_contribution_of_a_covered_spotlight_for_qualification() {
    let r = calling_lineup(4);
    let moon = r.catalog().s2_trait(100302).unwrap();
    let hero = r.field()[0].unwrap();
    let mut g = MatchSession::new(
        r,
        RouteProgress {
            index: 8,
            ..Default::default()
        },
    )
    .unwrap()
    .into_decisions(|_| 0);
    choose(&mut g, SpotlightMode::Boss, 130101, hero);
    let destiny = g.session().run().spotlight_history()[0].handle;
    assert_eq!(g.session().run().trait_status(moon).members, 5);
    choose(&mut g, SpotlightMode::Moon, 120902, hero);
    let savior = g.session().run().moon_spotlight().unwrap().handle;
    for (swap, enabled) in [(false, true), (true, false), (true, true)] {
        if swap {
            submit(&mut g, Action::Swap(Position::Field(3), Position::Bench(0)));
        }
        submit(&mut g, Action::EnemyDifficulty(None));
        let run = g.session().run();
        assert_eq!(run.effect_active(savior), enabled);
        assert_eq!(run.effect_active(destiny), !enabled);
        assert_eq!(run.trait_status(moon).members, if enabled { 3 } else { 4 });
    }
}

#[test]
fn calling_rechecks_the_post_battle_team_before_entry_listeners() {
    for count in [5, 6] {
        let r = calling_lineup(count);
        let moon = r.catalog().s2_trait(100302).unwrap();
        let copy = r.field()[0].unwrap();
        let ch = r.unit(copy).character;
        let source = r.field()[4].unwrap();
        let mut g = MatchSession::new(
            r,
            RouteProgress {
                index: 8,
                ..Default::default()
            },
        )
        .unwrap()
        .into_decisions(|_| 0);
        choose(&mut g, SpotlightMode::Boss, 110902, source);
        choose(&mut g, SpotlightMode::Moon, 100104, copy);
        let b = start(&mut g);
        submit(
            &mut g,
            Action::Finish {
                attempt: b.id,
                result: NodeResult::Loss,
                progress: 0.,
                report: BattleReport::default(),
                drops: &mut vec![],
            },
        );
        let r = g.session().run();
        assert!(!r.has_unit(source));
        assert_eq!(r.trait_status(moon).members, count - 1);
        let active = count == 6;
        assert_eq!(r.effect_active(r.moon_spotlight().unwrap().handle), active);
        assert_eq!(r.positioned_copies(ch, 1).count(), 1 + usize::from(active));
    }
}

#[test]
fn overlapping_savior_and_destiny_restore_exact_counts_after_reselection() {
    for (early, late) in [(130101, 120902), (120902, 130101)] {
        let (mut g, [one, two, ..]) = setup();
        choose(&mut g, SpotlightMode::Boss, early, one);
        let ch = g.session.run.unit(one).character;
        let [a, b, c] =
            [100502, 200102, 400402].map(|id| g.session.run.catalog.s2_trait(id).unwrap());
        let counts = |r: &crate::RunState| [a, b, c].map(|t| r.trait_status(t).members);
        let expected = |n| if n == 130101 { [6, 2, 0] } else { [4, 0, 1] };
        g.session.run.add_extra_trait(ch, b);
        assert_eq!(counts(&g.session.run), expected(early));
        g.session.route.index = 15;
        choose(&mut g, SpotlightMode::Boss, late, one);
        assert_eq!(counts(&g.session.run), expected(late));
        assert_eq!(g.session.run.spotlight_difficulty(), 13);
        let fork = g.clone();
        let later = g.session.run.spotlight_history()[1].handle;
        choose(&mut g, SpotlightMode::Reselect(later), 100900, two);
        assert_eq!(counts(&g.session.run), expected(early));
        assert_eq!(counts(&fork.session.run), expected(late));
        let first = fork.session.run.spotlight_history()[0].handle;
        assert!(!fork.can_offer_spotlights(SpotlightMode::Reselect(first)));
        assert_eq!(counts(&fork.session.run), expected(late));
    }
}

fn dragons() -> (
    DecisionSession,
    UnitId,
    crate::CharacterId,
    [crate::TraitId; 4],
) {
    let mut catalog = CharacterCatalog::new([
        vec![],
        vec![],
        vec![],
        vec![],
        vec![CharacterSpec { max_stars: 3 }; 2],
    ]);
    catalog.bind_s2_roles(&[121302, 141402]).unwrap();
    let source = catalog.character_id(5, 0);
    let other = catalog.character_id(5, 1);
    let options = [200602, 200402, 201002, 200802].map(|n| {
        catalog
            .define_s2_trait(n, TraitKind::Style, [1, 2])
            .unwrap()
    });
    catalog
        .define_s2_trait(400402, TraitKind::Spotlight, [1])
        .unwrap();
    catalog.set_innate_traits(other, [options[2]]);
    let mut run = crate::RunState::empty(
        Layout {
            field: 6,
            bench: 4,
            offers: 1,
        },
        catalog.into(),
    );
    assert!(run.set_shop_progress(6, 0));
    assert!(run.enable_imbibitor(source, options));
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    let unit = run.insert_unit(Unit {
        character: source,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(unit)).unwrap();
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
        unit,
        other,
        options,
    )
}

#[test]
fn savior_suppresses_imbibitor_choice_and_restores_selected_path_on_retirement() {
    let (mut g, unit, _, options) = dragons();
    let mut no_choice = g.clone();
    choose(&mut no_choice, SpotlightMode::Boss, 120902, unit);
    assert!(no_choice.session.run.imbibitor_paths().unwrap().is_empty());
    start(&mut no_choice);
    assert!(g.session.run.choose_imbibitor_trait(options[0]));
    choose(&mut g, SpotlightMode::Boss, 120902, unit);
    let r = &mut g.session.run;
    assert!(r.imbibitor_options().is_empty());
    assert!(r.imbibitor_traits().is_empty());
    assert!(!r.choose_imbibitor_trait(options[1]));
    assert_eq!(r.trait_status(options[0]).members, 0);
    assert_eq!(r.trait_status(options[2]).members, 1);
    g.session.route.index = 15;
    let h = g.session.run.spotlight_history()[0].handle;
    choose(&mut g, SpotlightMode::Reselect(h), 130101, unit);
    let r = &mut g.session.run;
    assert_eq!(r.imbibitor_traits(), [options[0]]);
    assert_eq!(r.trait_status(options[0]).members, 2);
    assert!(r.choose_imbibitor_trait(options[1]));
    assert_eq!(r.trait_status(options[0]).members, 0);
    assert_eq!(r.trait_status(options[1]).members, 2);
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert!(options.iter().all(|&id| r.trait_status(id).members == 0));
    r.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(r.trait_status(options[1]).members, 2);
}

#[test]
fn summoned_twin_never_inherits_regular_copies_contribution_or_battle_rule() {
    for light in [120902, 130101, 120901, 100203, 100110] {
        let (mut g, _, other, options) = dragons();
        let r = &mut g.session.run;
        r.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        let standin = r.insert_unit(Unit {
            character: other,
            stars: 1,
        });
        r.set_position(Position::Field(4), Some(standin)).unwrap();
        choose(&mut g, SpotlightMode::Boss, light, standin);
        let r = &mut g.session.run;
        let target = options[2];
        let own = match light {
            120902 => 0,
            130101 => 2,
            _ => 1,
        };
        assert_eq!(r.trait_status(target).members, own);
        r.swap_positions(Position::Field(4), Position::Bench(1))
            .unwrap();
        r.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        let (_, summon) = r.twin_dragons().unwrap();
        assert_eq!(r.trait_status(target).members, 1);
        assert_eq!(r.battle_trait_ids(other), [201002]);
        assert!(r.holder_spotlight(summon).is_none());
        assert_eq!(
            r.member_investment_bonuses(summon),
            Some(MemberBonuses::ZERO)
        );
        assert!(r.suit_instances(summon).is_none());
        assert_eq!(r.spotlight_population(summon), 1);
        assert_eq!(
            r.trait_status(r.catalog.s2_trait(400402).unwrap()).members,
            0
        );
        r.swap_positions(Position::Field(0), Position::Bench(0))
            .unwrap();
        r.swap_positions(Position::Field(4), Position::Bench(1))
            .unwrap();
        assert_eq!(r.trait_status(target).members, own);
        assert!(r.twin_dragons().is_none());
    }
}

#[test]
fn field_upgrade_checks_the_slot_that_remains_after_dismissing_a_twin() {
    let (mut g, source, ..) = dragons();
    let r = &mut g.session.run;
    assert_eq!(r.field().len(), 7);
    assert_eq!(r.field_upgrade_room(source, 0, None), 6);
    r.swap_positions(Position::Field(0), Position::Field(6))
        .unwrap();
    assert_eq!(r.field_upgrade_room(source, 6, None), 0);
    r.swap_positions(Position::Field(6), Position::Bench(0))
        .unwrap();
    assert_eq!(r.field().len(), 6);
}

#[test]
fn legacy_requires_room_after_reselection_and_never_benches_the_target() {
    for (replacing, giant_on_source, valid) in
        [(0, false, false), (1, false, true), (0, true, true)]
    {
        let (mut g, [one, two, three, four, ..]) = setup();
        submit(&mut g, Action::Swap(Position::Field(2), Position::Bench(0)));
        choose(&mut g, SpotlightMode::Boss, 100400, one);
        g.session.route.index = 15;
        assert!(g.session.run.set_shop_progress(4, 0));
        choose(
            &mut g,
            SpotlightMode::Boss,
            100110,
            if giant_on_source { two } else { four },
        );
        let r = &g.session.run;
        assert_eq!(r.field_overflow(), 1);
        let promoted = r.unit(three).character;
        let before = *r.unit(two);
        let available = r.card_pool().unwrap().remaining(promoted);
        let handle = r.spotlight_history()[replacing].handle;
        let options = [110002, 100900].map(|id| SpotlightOption::s2(id).unwrap());
        submit(
            &mut g,
            Action::OfferSpotlights {
                mode: SpotlightMode::Reselect(handle),
                options,
            },
        );
        let action = || Action::ChooseSpotlight {
            index: 0,
            unit: two,
        };
        if valid {
            assert_eq!(g.check_command(action()), Ok(()));
            submit(&mut g, action());
            let r = &g.session.run;
            assert_eq!(r.field()[1], Some(two));
            assert_eq!(r.field_overflow(), 0);
            assert_eq!(r.unit(two).character, promoted);
        } else {
            let id = g.decision().0;
            let err = ActionError::Spotlight(SpotlightError::InvalidTarget);
            assert_eq!(g.check_command(action()), Err(err));
            assert_eq!(g.step(id, action(), |_| unreachable!()).unwrap_err(), err);
            assert_eq!(g.decision().0, id);
            assert!(
                matches!(g.decision().1, Decision::Spotlights { options: current, .. } if current == options)
            );
            let r = &g.session.run;
            assert_eq!(r.field()[1], Some(two));
            assert_eq!(*r.unit(two), before);
            assert_eq!(r.card_pool().unwrap().remaining(promoted), available);
            assert_eq!(r.spotlight_history().len(), 2);
            submit(
                &mut g,
                Action::ChooseSpotlight {
                    index: 1,
                    unit: one,
                },
            );
        }
    }
}

#[test]
fn legacy_checks_the_giant_restored_by_reselection() {
    let (mut g, [_, two, _, four, ..]) = setup();
    submit(&mut g, Action::Swap(Position::Field(2), Position::Bench(0)));
    choose(&mut g, SpotlightMode::Boss, 100110, four);
    g.session.route.index = 15;
    choose(&mut g, SpotlightMode::Boss, 100400, four);
    let r = &mut g.session.run;
    assert!(r.set_shop_progress(4, 0));
    let mode = SpotlightMode::Reselect(r.spotlight_history()[1].handle);
    let option = SpotlightOption::s2(110002).unwrap();
    assert_eq!(r.field_overflow(), 0);
    assert!(r.validate_spotlight_pick(option, two).is_ok());
    assert_eq!(
        r.validate_spotlight_pick_in(mode, option, two),
        Err(SpotlightError::InvalidTarget)
    );
    assert!(!r.can_pick_spotlight(mode, option, r.coins()));
    assert!(r.set_shop_progress(5, 0));
    choose(&mut g, mode, 110002, two);
    let r = &g.session.run;
    assert_eq!(r.field()[1], Some(two));
    assert_eq!(r.spotlight_population(four), 2);
    assert_eq!(r.field_overflow(), 0);
}

#[test]
fn legacy_can_replace_a_retreat_and_unlock_its_name_in_the_same_choice() {
    let (mut g, [one, two, ..]) = setup_with_first(1);
    choose(&mut g, SpotlightMode::Boss, 110102, two);
    g.session.route.index = 15;
    let r = &g.session.run;
    let next = r.unit(two).character;
    assert!(r.retreat_remaining(two).is_some());
    let mode = SpotlightMode::Reselect(r.spotlight_history()[0].handle);
    let option = SpotlightOption::s2(110002).unwrap();
    assert_eq!(
        r.validate_spotlight_pick(option, one),
        Err(SpotlightError::InvalidTarget)
    );
    assert!(r.validate_spotlight_pick_in(mode, option, one).is_ok());
    choose(&mut g, mode, 110002, one);
    let r = &g.session.run;
    assert_eq!(r.field()[0], Some(one));
    assert_eq!(r.unit(one).character, next);
    assert_eq!(r.retreat_remaining(two), None);
    assert!(!r.retreat_blocks(next));
}

#[test]
fn only_legacy_covers_the_giant_on_an_upgrade_candidate() {
    let (mut g, [_, two, three, ..]) = setup();
    choose(&mut g, SpotlightMode::Boss, 100110, three);
    submit(&mut g, Action::Swap(Position::Field(2), Position::Bench(0)));
    g.session.route.index = 15;
    let r = &mut g.session.run;
    assert!(r.set_shop_progress(4, 0));
    let before = *r.unit(two);
    let new = r.unit(three).character;
    r.promote_field_costs(|_| unreachable!());
    assert_eq!(r.field()[1], Some(two));
    assert_eq!(*r.unit(two), before);
    choose(&mut g, SpotlightMode::Boss, 110002, two);
    let r = &g.session.run;
    assert_eq!(r.field()[1], Some(two));
    assert_eq!(r.unit(two).character, new);
    assert_eq!(r.spotlight_population(two), 1);
    assert_eq!(r.field_overflow(), 0);
}

#[test]
fn all_s2_lights_can_be_selected_and_issued_on_a_valid_lineup() {
    let (mut base, [one, two, _, four, ..]) = setup_with_first(1);
    let r = &mut base.session.run;
    let follow = r.catalog.s2_trait(200102).unwrap();
    r.add_extra_trait(r.unit(one).character, follow);
    let mut issued = 0;
    for (opt, _) in crate::spotlight::lights() {
        let mut g = base.clone();
        let hero = match opt.id {
            110801 => four,
            100002 | 110001 => two,
            110002 => {
                submit(&mut g, Action::Swap(Position::Field(1), Position::Bench(0)));
                one
            }
            _ => one,
        };
        assert_eq!(
            g.session.run.validate_spotlight_pick(opt, hero),
            Ok(()),
            "{opt:?}"
        );
        choose(&mut g, SpotlightMode::Boss, opt.id, hero);
        let r = &g.session.run;
        assert_eq!(r.owned_spotlights().count(), 1);
        assert_eq!(r.spotlight_difficulty(), i16::from(opt.difficulty));
        assert!(r.effect_active(r.spotlight_history()[0].handle));
        let battle = start(&mut g);
        let roster = g.session().battle_roster(battle.id).unwrap();
        let input = g.session().battle_input(battle.id).unwrap();
        assert!(!roster.members.is_empty());
        assert_eq!(roster.members.len(), input.roster.members.len());
        // 闭关使原卡离场。其余光环必须签发持有者编号，其中 34 项还需要动态战斗参数。
        let dynamic = [
            100204, 100205, 100206, 100207, 100208, 100209, 100300, 100301, 100302, 100303, 100304,
            100305, 100306, 100307, 100401, 100403, 100404, 100410, 100411, 100412, 100413, 100600,
            100705, 100800, 100900, 110202, 110301, 110302, 110303, 120201, 120401, 120901, 120902,
            130501,
        ];
        let mut holders = 0;
        for (member, signed) in roster.members.iter().zip(&input.roster.members) {
            let holder = member.unit == hero;
            holders += usize::from(holder);
            assert_eq!(signed.unit, member.unit);
            assert_eq!(member.spotlight_id, holder.then_some(opt.key()), "{opt:?}");
            assert_eq!(signed.spotlight_id, member.spotlight_id);
            assert_eq!(signed.spotlight, member.spotlight_payload());
            assert_eq!(
                signed.spotlight.is_some(),
                holder && dynamic.contains(&opt.id),
                "{opt:?}"
            );
            if let Some(payload) = signed.spotlight {
                assert_eq!(payload.source.number(), opt.id);
                assert_eq!(payload.holder, hero);
            }
        }
        assert_eq!(holders, usize::from(opt.id != 110102), "{opt:?}");
        submit(
            &mut g,
            Action::Finish {
                attempt: battle.id,
                result: NodeResult::Win,
                progress: 100.,
                report: BattleReport {
                    stats: Some(Default::default()),
                    ..Default::default()
                },
                drops: &mut vec![],
            },
        );
        issued += 1;
    }
    assert_eq!(issued, 82);
}
