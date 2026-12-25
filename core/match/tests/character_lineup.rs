//! 从带空位的运营棋盘进入战斗，目录顺序、场格顺序和角色编号各不相同。
use battle_core::{diagnostics::ScenarioFile, engine::simulate, model::*};
use match_core::BattleStartExt;
use run_core::{
    CharacterCatalog, CharacterSpec, Layout,
    Position::{Bench, Field},
    RunState,
    route::session::MatchSession,
};

fn ready() -> MatchSession {
    ready_with_back(131402)
}

fn ready_with_back(back: u32) -> MatchSession {
    ready_with_roles(140202, back)
}

fn ready_with_roles(front: u32, back: u32) -> MatchSession {
    build_session(front, back, true)
}

fn build_session(front: u32, back: u32, with_traits: bool) -> MatchSession {
    let mut roles = vec![100402, 151112, back, front];
    if front == 121302 {
        roles.push(141402);
    }
    let four = usize::from(back == 121502);
    let mut catalog = CharacterCatalog::new(
        [1, 0, 0, 1 + four, roles.len() - 2 - four]
            .map(|n| vec![CharacterSpec { max_stars: 3 }; n]),
    );
    let paths = (front == 121302).then(|| {
        let options = [200602, 200402, 201002, 200802].map(|id| {
            catalog
                .define_s2_trait(id, run_core::TraitKind::Style, [1])
                .unwrap()
        });
        let companion = catalog.character_id(5, 2);
        catalog.set_innate_traits(companion, [options[2]]);
        (catalog.character_id(5, 1), options)
    });
    if front == 140802 {
        let unique = catalog
            .define_s2_trait(300202, run_core::TraitKind::Unique, [1])
            .unwrap();
        catalog.set_innate_traits(catalog.character_id(5, 1 - four), [unique]);
    }
    if front == 121402 && with_traits {
        use run_core::TraitKind::{Faction, Style};
        let break_style = catalog.define_s2_trait(200502, Style, [3]).unwrap();
        catalog.define_trait(Style, [2]);
        let fleet = catalog.define_s2_trait(100102, Faction, [2]).unwrap();
        catalog.set_innate_traits(catalog.character_id(5, 1), [fleet, break_style]);
        catalog.set_innate_traits(catalog.character_id(5, 0), [break_style]);
        catalog.set_innate_traits(catalog.character_id(1, 0), [fleet]);
    }
    let trail = (back == 604202).then(|| {
        let id = catalog.define_trait(run_core::TraitKind::Faction, [2, 4, 6, 8, 10]);
        catalog.set_innate_traits(catalog.character_id(5, 0), [id]);
        id
    });
    catalog.bind_s2_roles(&roles).unwrap();
    let lineup = [
        (4, 0, Field(2)),
        if four == 1 {
            (4, 1, Field(5))
        } else {
            (5, 0, Field(5))
        },
        (5, 1 - four, Field(0)),
        (1, 0, Bench(0)),
    ]
    .map(|(cost, i, p)| (catalog.character_id(cost, i), p));
    let layout = Layout {
        field: 10,
        bench: 9,
        offers: 5,
    };
    let (mut run, mut route) = RunState::start_standard(layout, catalog.into(), 100, lineup, |_| 0);
    if let Some(id) = trail {
        let pool = run_core::ReforgePool::new(vec![], vec![70, 71], vec![80, 81], vec![], [90, 91]);
        run = run.with_equipment_catalog(
            run_core::EquipmentCatalog::new([], pool, [(70, 80), (71, 81)].into()).into(),
        );
        assert!(run.enable_trailblaze_shop(id, vec![]));
    }
    if let Some((id, options)) = paths {
        assert!(run.enable_imbibitor(id, options));
    }
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    MatchSession::new(run, route).unwrap()
}

fn scene() -> Scenario {
    let mut s = ScenarioFile::from_slice(include_bytes!("../../battle/examples/duel.json"))
        .unwrap()
        .battle;
    let mut template = s.allies[0].clone();
    template.actions.clear();
    template.initial_energy = 0.;
    s.allies = ["left", "right", "back"]
        .map(|name| Unit {
            id: name.into(),
            ..template.clone()
        })
        .to_vec();
    s.waves[0][0].stats.max_hp = 1e9;
    s.waves[0][0].initial_hp = 1e9;
    s.waves[0][0].stats.speed = 1.;
    s.max_actions = 10;
    s
}
fn team() -> TeamBuild {
    TeamBuild {
        moment: Some(AhaMoment {
            speed: 100.,
            base_damage: 100.,
            ..Default::default()
        }),
        ..Default::default()
    }
}
// 151302 的费用与 151112 相同；任选一个低费同伴时，备战席始终不参与。
fn wave_session(low_cost: bool) -> MatchSession {
    four_cost_session(151302, low_cost)
}
fn four_cost_session(front: u32, low_cost: bool) -> MatchSession {
    let mut catalog =
        CharacterCatalog::new([2, 0, 0, 2, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 151112, front, 131402])
        .unwrap();
    let lineup = [
        (4, 1, Field(0)),
        (4, 0, Field(1)),
        if low_cost {
            (1, 0, Field(5))
        } else {
            (5, 0, Field(5))
        },
        (1, 1, Bench(0)),
    ]
    .map(|(cost, i, p)| (catalog.character_id(cost, i), p));
    let (mut run, mut route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    MatchSession::new(run, route).unwrap()
}

#[test]
fn waveflair_stars_are_temporary_even_on_retry_and_position_changes() {
    let mut game = wave_session(true);
    let mut start = game.start_battle(|| 42).unwrap();
    for step in 0..3 {
        if step == 1 {
            start = game.restart_battle().unwrap();
        }
        if step == 2 {
            game.leave_battle().unwrap();
            game.reposition(Field(0), Field(4)).unwrap();
            start = game.reenter_battle(|| 43).unwrap();
        }
        let mut s = scene();
        s.allies[2].stats.max_hp = 1000.;
        s.allies[2].initial_hp = 500.;
        s.allies[2].stats.speed = 100.;
        let (preview, builds) = start.prepare_lineup(&game, &s).unwrap();
        assert_eq!(builds[2].id, 100402);
        assert_eq!(builds[2].stars, if step == 2 { 1 } else { 2 });
        if step != 2 {
            assert!(start.prepare_lineup(&game, &preview).is_err());
            let u = &preview.allies[2];
            assert!((u.stats.speed - 110.).abs() < 1e-9);
            assert_eq!((u.stats.max_hp, u.initial_hp), (1300., 650.));
            let panel = &preview.mechanics.currency_wars[2];
            assert_eq!((panel.front.base, panel.back.base), (160., 160.));
        }
        assert_eq!(s.allies[2].stats.speed, 100.);
        let before = serde_json::to_value(&s).unwrap();
        let mut seen = Vec::new();
        // 故意让配置校验失败，在未注册低费角色的情况下独立检查组装输入与回滚。
        let result = start.install_lineup_with(&game, &mut s, team(), |_, b| {
            seen.push((b.id, b.stars));
            b.levels.skill = 0;
        });
        assert!(result.is_err());
        seen.sort_unstable();
        assert_eq!(
            seen,
            [
                (100402, if step == 2 { 1 } else { 2 }),
                (151112, 1),
                (151302, 1)
            ]
        );
        assert_eq!(before, serde_json::to_value(&s).unwrap());
        assert!(
            game.battle_roster(start.id)
                .unwrap()
                .members
                .iter()
                .all(|m| m.stars == 1)
        );
    }
}

#[test]
fn waveflair_skips_equal_or_higher_costs_and_benched_units() {
    let mut game = wave_session(false);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    let mut seen = Vec::new();
    start
        .install_lineup_with(&game, &mut s, team(), |_, b| seen.push((b.id, b.stars)))
        .unwrap();
    assert_eq!(seen, [(151302, 1), (151112, 1), (131402, 1)]);
    assert_eq!(s.mechanics.aha_moment.as_ref().unwrap().performers.len(), 1);
    simulate(&s, start.seed).unwrap();
}

#[test]
fn field_order_s2_binding_and_bench_are_respected() {
    let mut game = ready();
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, build| build.eidolons = 1)
        .unwrap();
    assert_eq!(
        s.mechanics.ally_positions,
        [
            BattlePosition::Line {
                row: BattleRow::Front,
                slot: 0
            },
            BattlePosition::Line {
                row: BattleRow::Front,
                slot: 2
            },
            BattlePosition::Line {
                row: BattleRow::Back,
                slot: 1
            },
        ]
    );
    assert_eq!(s.mechanics.memosprites[0].owner, "left");
    assert_eq!(s.mechanics.aha.as_ref().unwrap().owner, "right");
    assert!(s.mechanics.automatic_allies.contains("back"));
    assert!(s.mechanics.currency_wars.iter().all(|p| p.eidolons == 1));
    let r = simulate(&s, start.seed).unwrap();
    assert_eq!(r.actions, 10);
}

#[test]
fn switching_the_back_row_only_requires_a_catalog_change() {
    let mut game = ready_with_back(150402);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies[2].max_energy, 150.);
    assert_eq!(s.allies[2].initial_energy, 75.);
    assert!(s.mechanics.automatic_allies.contains("back"));
    let result = simulate(&s, start.seed).unwrap();
    assert_eq!(result.actions, 10);
    assert!(
        result
            .units
            .iter()
            .any(|u| u.id == "back" && u.energy != 75.)
    );
}

#[test]
fn imbibitor_lunae_from_the_board_keeps_the_account_and_back_row_bindings() {
    let mut game = ready_with_roles(121302, 150402);
    assert_eq!(
        game.start_battle(|| panic!("incomplete preparation consumed a seed")),
        Err(run_core::route::StartBattleError::MissingImbibitorChoice)
    );
    let run = game.preparation().unwrap();
    let (moon, terra) = run.twin_dragons().unwrap();
    assert_eq!(run.front()[0], Some(moon));
    assert_eq!(run.back()[0], Some(terra));
    assert_eq!(
        run.catalog().s2_role(run.unit(terra).character),
        Some(141402)
    );
    let combo = run.imbibitor_options()[1];
    let healing = run.imbibitor_options()[2];
    assert!(run.choose_imbibitor_trait(combo));
    assert_eq!(run.trait_status(healing).members, 1);
    let count = run.units().count();
    let start = game.start_battle(|| 42).unwrap();
    let roster = game.battle_roster(start.id).unwrap();
    let traits = |owner| {
        &roster
            .members
            .iter()
            .find(|m| m.unit == owner)
            .unwrap()
            .trait_ids
    };
    assert_eq!(*traits(moon), [200402]);
    assert_eq!(*traits(terra), [201002]);
    assert_eq!(roster.imbibitor_paths, [ImbibitorLunaePath::Combo]);
    assert!(
        roster
            .traits
            .iter()
            .any(|t| t.id == Some(200402) && t.members == 1)
    );
    assert_eq!(start.level_base_attack, 5600);
    let mut incomplete = scene();
    let before = format!("{incomplete:?}");
    assert!(
        start
            .install_lineup_with(&game, &mut incomplete, team(), |_, _| {})
            .is_err()
    );
    assert_eq!(format!("{incomplete:?}"), before);
    for restart in [false, true] {
        let attempt = if restart {
            game.restart_battle().unwrap()
        } else {
            start
        };
        let mut s = dragon_scene();
        let mut input = team();
        input.imbibitor_lunae = vec![ImbibitorLunaePath::Counter];
        attempt
            .install_lineup_with(&game, &mut s, input, |id, b| {
                if id == terra {
                    assert_eq!(b.id, 141402);
                    b.eidolons = 2;
                }
            })
            .unwrap();
        assert_eq!(s.allies.len(), 4);
        assert_eq!(s.allies[0].initial_energy, 70.);
        assert_eq!(s.allies[2].initial_energy, 67.5);
        assert_eq!(s.mechanics.currency_wars[2].eidolons, 2);
        assert!(s.mechanics.dynamic_values["left"].contains_key(CURRENCY_WARS_COMBO_RATE));
        assert!(s.mechanics.automatic_allies.contains("terra"));
        assert!(s.mechanics.automatic_allies.contains("back"));
        assert_eq!(s.mechanics.aha.as_ref().unwrap().owner, "right");
        assert_eq!(s.mechanics.trait_status[combo.index()].active_threshold, 1);
        assert_eq!(s.mechanics.trait_status[healing.index()].members, 1);
        assert_eq!(simulate(&s, attempt.seed).unwrap().actions, 10);
        assert_eq!(game.run().units().count(), count);
        assert_eq!(game.run().twin_dragons(), Some((moon, terra)));
    }
}

fn dragon_scene() -> Scenario {
    let mut s = scene();
    let mut back = s.allies[2].clone();
    back.id = "terra".into();
    s.allies.insert(2, back);
    s.mechanics.natural_weaknesses.insert(
        s.waves[0][0].id.clone(),
        vec![battle_core::elements::Element::Imaginary],
    );
    s
}

#[test]
fn companion_follows_star_swaps_and_returns_equipment_when_the_summoner_leaves() {
    // 无卡池局面可同时持有一星和三星，单独检查换星时的装备和羁绊。
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[121302, 141402]).unwrap();
    let paths = std::array::from_fn(|_| catalog.define_trait(run_core::TraitKind::Style, [2]));
    let source = catalog.character_id(5, 0);
    let mut run = RunState::empty(
        Layout {
            field: 10,
            bench: 3,
            offers: 5,
        },
        catalog.into(),
    );
    run.set_shop_progress(3, 0);
    assert!(run.enable_imbibitor(source, paths));
    let holder = run.insert_unit(run_core::Unit {
        character: source,
        stars: 1,
    });
    run.set_position(Field(0), Some(holder)).unwrap();
    let (one, terra) = run.twin_dragons().unwrap();
    let choice = run.imbibitor_options()[1];
    assert!(run.choose_imbibitor_trait(choice));
    assert_eq!(run.trait_status(choice).active_threshold, 0);
    assert_eq!(
        run.imbibitor_paths().unwrap(),
        vec![ImbibitorLunaePath::Combo]
    );
    let character = run.unit(one).character;
    let three = run.insert_unit(run_core::Unit {
        character,
        stars: 3,
    });
    run.set_position(Bench(1), Some(three)).unwrap();
    run.swap_positions(Field(0), Bench(1)).unwrap();
    assert_eq!(run.twin_dragons(), Some((three, terra)));
    assert_eq!(run.unit(terra).stars, 3);
    assert_eq!(run.imbibitor_paths().unwrap().len(), 4);
    for id in [42, 43, 44] {
        let item = run.add_equipment(id);
        assert!(run.equip_from_bag(item, terra));
    }
    assert_eq!(run.battle_equipment(three).len(), 3);
    run.swap_positions(Field(0), Bench(1)).unwrap();
    assert_eq!(run.unit(terra).stars, 1);
    assert_eq!(run.battle_equipment(one).len(), 1);
    assert_eq!(
        run.imbibitor_paths().unwrap(),
        vec![ImbibitorLunaePath::Combo]
    );
    assert_eq!(run.sell_unit(terra), 0);
    assert!(run.swap_positions(Field(4), Bench(2)).is_err());
    run.swap_positions(Field(0), Bench(2)).unwrap();
    assert!(run.twin_dragons().is_none());
    assert!(run.back()[0].is_none());
    assert!(run.imbibitor_paths().unwrap().is_empty());
    assert!(!run.units().any(|(id, _)| id == terra));
    assert!(
        run.equipment()
            .iter()
            .all(|e| e.location == run_core::EquipmentLocation::Bag)
    );
    assert_eq!(run.equipment().len(), 3);
    run.swap_positions(Field(0), Bench(2)).unwrap();
    let (source, new) = run.twin_dragons().unwrap();
    assert_eq!(source, one);
    assert_ne!(new, terra);
    assert!(run.battle_equipment(source).is_empty());
}

#[test]
fn full_back_row_expands_for_companion_without_moving_occupants() {
    let mut catalog =
        CharacterCatalog::new([0, 0, 0, 0, 3].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog.bind_s2_roles(&[121302, 141402, 150402]).unwrap();
    let moon = catalog.character_id(5, 0);
    let other = catalog.character_id(5, 2);
    let mut run = RunState::empty(
        Layout {
            field: 5,
            bench: 3,
            offers: 5,
        },
        catalog.into(),
    );
    run.set_shop_progress(3, 0);
    let id = run.insert_unit(run_core::Unit {
        character: moon,
        stars: 1,
    });
    let occupant = run.insert_unit(run_core::Unit {
        character: other,
        stars: 1,
    });
    run.set_position(Field(4), Some(occupant)).unwrap();
    run.set_position(Bench(0), Some(id)).unwrap();
    run.swap_positions(Bench(0), Field(0)).unwrap();
    let pair = run.twin_dragons().unwrap();
    assert_eq!(run.back(), &[Some(occupant), Some(pair.1)]);
    run.swap_positions(Field(4), Bench(1)).unwrap();
    assert_eq!(run.twin_dragons(), Some(pair));
    assert_eq!(run.twin_dragons().unwrap().0, id);
}

#[test]
fn equipment_and_copy_follow_the_board_member_and_do_not_duplicate_inventory() {
    let mut game = ready_with_roles(121302, 150402);
    let run = game.preparation().unwrap();
    let (moon, terra) = run.twin_dragons().unwrap();
    let first = run.imbibitor_options()[0];
    assert!(run.choose_imbibitor_trait(first));
    let item = run.add_equipment(42);
    let spare = run.add_equipment(43);
    assert!(run.equip_from_bag(item, terra));
    assert!(!run.equip_from_bag(spare, terra));
    assert_eq!(run.battle_equipment(terra), run.battle_equipment(moon));
    assert_eq!(run.battle_equipment(moon)[0].instance_id, item);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = dragon_scene();
    let before = format!("{s:?}");
    for swap in [true, false] {
        let result = start.install_lineup_with_equipment(
            &game,
            &mut s,
            team(),
            |_, _| {},
            |scene, i, _| {
                if i == 0 {
                    if swap {
                        scene.mechanics.ally_positions.swap(0, 1);
                    } else {
                        scene.mechanics.roster_only.insert(1);
                    }
                }
                Ok(())
            },
        );
        assert!(result.is_err());
        assert_eq!(format!("{s:?}"), before);
    }
    let result = start.install_lineup_with_equipment(
        &game,
        &mut s,
        team(),
        |_, _| {},
        |scene, i, _| {
            scene.allies[i].stats.attack += 1.;
            if i == 2 {
                return Err("unavailable effect".into());
            }
            Ok(())
        },
    );
    assert!(result.is_err());
    assert_eq!(format!("{s:?}"), before);
    let attack = s.allies[0].stats.attack;
    start
        .install_lineup_with_equipment(
            &game,
            &mut s,
            team(),
            |_, _| {},
            |scene, i, e| {
                assert_eq!(e.definition_id, 42);
                scene.allies[i].stats.attack += 1.;
                Ok(())
            },
        )
        .unwrap();
    for (i, delta) in [1., 0., 1., 0.].into_iter().enumerate() {
        assert_eq!(s.allies[i].stats.attack, attack + delta);
    }
    assert_eq!(game.run().equipment().len(), 2);
    game.leave_battle().unwrap();
    game.reposition(Field(4), Field(7)).unwrap();
    assert_eq!(game.run().field()[7], Some(terra));
    let next = game.reenter_battle(|| 7).unwrap();
    let mut moved = dragon_scene();
    moved.allies.swap(2, 3);
    next.install_lineup_with(&game, &mut moved, team(), |_, _| {})
        .unwrap();
    assert_eq!(
        moved.mechanics.ally_positions[3],
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 3
        }
    );
    assert_eq!(moved.allies[3].max_energy, 135.);
}

#[test]
fn front_kafka_and_back_ashveil_share_the_field_without_per_character_setup() {
    let mut game = ready_with_roles(100502, 150402);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies[0].initial_energy, 60.);
    assert_eq!(s.allies[0].max_energy, 120.);
    assert_eq!(s.mechanics.mind_control.as_ref().unwrap().owner, "left");
    assert!(!s.mechanics.automatic_allies.contains("left"));
    let r = simulate(&s, start.seed).unwrap();
    assert_eq!(r.actions, 10);
    assert!(
        r.units
            .iter()
            .any(|u| u.id == "left" && u.dynamic_values.contains_key(KAFKA_CHARGE))
    );
}

#[test]
fn forked_sessions_reject_foreign_attempts_before_callbacks_and_settlement() {
    use run_core::route::FinishNodeError::StaleAttempt;
    let mut a = ready();
    let run = a.preparation().unwrap();
    let unit = run.field()[0].unwrap();
    let item = run.add_equipment(42);
    assert!(run.equip_from_bag(item, unit));
    let mut b = a.clone();
    b.reposition(Field(0), Field(2)).unwrap();
    let first = a.start_battle(|| 42).unwrap();
    let other = b.start_battle(|| 43).unwrap();
    for (game, foreign, own) in [(&mut a, other, first), (&mut b, first, other)] {
        assert_eq!(game.battle_affixes(foreign.id), Err(StaleAttempt));
        assert_eq!(
            game.battle_roster(foreign.id).unwrap_err(),
            "stale battle attempt"
        );
        let mut s = scene();
        let before = serde_json::to_value(&s).unwrap();
        let result = foreign.install_lineup_with_equipment(
            game,
            &mut s,
            team(),
            |_, _| panic!("foreign build"),
            |_, _, _| panic!("foreign equipment"),
        );
        assert_eq!(result.unwrap_err(), "stale battle attempt");
        assert_eq!(serde_json::to_value(&s).unwrap(), before);
        assert_eq!(
            game.finish_battle(
                foreign.id,
                run_core::NodeResult::Win,
                100.,
                &mut vec![],
                |_| panic!("foreign settlement")
            ),
            Err(StaleAttempt)
        );
        game.battle_roster(own.id).unwrap();
        let mut equipped = Vec::new();
        own.install_lineup_with_equipment(
            game,
            &mut s,
            team(),
            |_, _| {},
            |_, _, e| {
                equipped.push(e.instance_id);
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(equipped, [item]);
    }
}

#[test]
fn identical_inputs_do_not_share_new_attempts() {
    let mut a = ready();
    let mut b = a.clone();
    let mut independent = ready();
    let first = a.start_battle(|| 42).unwrap();
    for game in [&mut b, &mut independent] {
        let other = game.start_battle(|| 42).unwrap();
        assert_ne!(first.id, other.id);
        assert_eq!(first.seed, other.seed);
    }
    let mut fork = a.clone();
    assert_ne!(
        a.restart_battle().unwrap().id,
        fork.restart_battle().unwrap().id
    );
    a.leave_battle().unwrap();
    fork.leave_battle().unwrap();
    assert_ne!(
        a.reenter_battle(|| 42).unwrap().id,
        fork.reenter_battle(|| 42).unwrap().id
    );
}

#[test]
fn failed_or_stale_attempt_leaves_the_scene_untouched() {
    let mut game = ready();
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    s.mechanics.ally_positions = vec![BattlePosition::Beyond; 3];
    let misaligned = serde_json::to_value(&s).unwrap();
    assert!(
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), misaligned);
    s.mechanics.ally_positions.clear();
    let before = serde_json::to_value(&s).unwrap();
    assert!(
        start
            .install_lineup_with(&game, &mut s, team(), |_, b| b.stars = 3)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    assert!(
        start
            .install_lineup_with(&game, &mut s, team(), |_, b| b.levels.basic = 0)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    let next = game.restart_battle().unwrap();
    assert!(
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    next.install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
}

#[test]
fn clara_uses_the_same_role_id_in_either_row() {
    for (front, back, index) in [(110702, 150402, 0), (140202, 110702, 2)] {
        let mut game = ready_with_roles(front, back);
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        let c = &s.allies[index];
        assert_eq!(c.initial_energy, 55.);
        assert_eq!(c.max_energy, 110.);
        assert_eq!(s.mechanics.automatic_allies.contains(&c.id), index == 2);
        assert_eq!(
            s.mechanics.currency_wars[index].row,
            if index == 0 {
                BattleRow::Front
            } else {
                BattleRow::Back
            }
        );
        assert_eq!(
            c.actions.iter().any(|a| a.kind == ActionKind::Basic),
            index == 0
        );
        let r = simulate(&s, start.seed).unwrap();
        assert_eq!(r.actions, 10);
    }
}

#[test]
fn svarog_upgrades_survive_field_moves_and_retries_without_duplicate_rewards() {
    let mut game = ready_with_roles(110702, 150402);
    let before = game.run().svarog_progress().clone();
    assert!(before.active);
    assert_eq!((before.entered_nodes, before.pending), (2, 3));
    let coins = game.run().coins();
    let run = game.preparation().unwrap();
    assert!(run.choose_svarog_enhancement(1002).is_err());
    assert_eq!(run.svarog_progress(), &before);
    run.choose_svarog_enhancement(1001).unwrap();
    assert!(run.choose_svarog_enhancement(1001).is_err());
    run.choose_svarog_enhancement(1002).unwrap();
    run.choose_svarog_enhancement(4001).unwrap();
    assert!(run.choose_svarog_enhancement(4001).is_err());
    assert_eq!(run.coins(), coins - 1);
    let selected = run.svarog_progress().clone();
    let first = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    let mut chosen = team();
    chosen.svarog.enhancements = vec![1001, 4001];
    first
        .install_lineup_with(&game, &mut s, chosen, |_, _| {})
        .unwrap();
    let panel = &s.mechanics.currency_wars[0];
    assert!((panel.damage_bonus - 0.18).abs() < 1e-9);
    assert!((panel.front.bonus - 0.1).abs() < 1e-9);
    game.restart_battle().unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(1)).unwrap();
    assert!(game.run().svarog_progress().active);
    game.reenter_battle(|| 91).unwrap();
    assert_eq!(game.run().svarog_progress(), &selected);
}
#[test]
fn ultra_module_consumes_one_selection_and_grants_five() {
    let mut game = ready_with_roles(140202, 110702);
    let run = game.preparation().unwrap();
    let n = run.svarog_progress().pending;
    run.choose_svarog_enhancement(5001).unwrap();
    assert_eq!(run.svarog_progress().pending, n + 4);
    assert!(run.choose_svarog_enhancement(5001).is_err());
    assert_eq!(run.svarog_progress().pending, n + 4);
}

#[test]
fn svarog_moves_from_each_new_node_to_every_other_node() {
    let mut game = ready_with_roles(110702, 150402);
    for (nodes, pending) in [(3, 4), (4, 4), (5, 5)] {
        let start = game.start_battle(|| 42).unwrap();
        game.finish_battle(
            start.id,
            run_core::NodeResult::Win,
            100.,
            &mut vec![],
            |_| 0,
        )
        .unwrap();
        if nodes == 4 {
            assert_eq!(game.route().current().id, "1-5");
            assert_eq!(game.run().svarog_progress().entered_nodes, 3);
            let option = run_core::SupplyOption {
                character: game.run().catalog().character_id(1, 0),
                equipment: &[10],
            };
            game.take_supply(&[option], 0, |_| 0).unwrap();
            assert_eq!(game.route().current().id, "1-6");
        }
        let progress = game.run().svarog_progress();
        assert_eq!((progress.entered_nodes, progress.pending), (nodes, pending));
    }
}

#[test]
fn empty_run_traits_replace_stale_template_counts_before_xueyi_installation() {
    let mut game = build_session(121402, 131402, false);
    let start = game.start_battle(|| 42).unwrap();
    assert!(game.battle_roster(start.id).unwrap().traits.is_empty());
    let mut clean = scene();
    let mut stale = clean.clone();
    stale.mechanics.trait_status.push(LineupTrait {
        id: Some(200502),
        members: 1,
        active_threshold: 0,
    });
    let mut failed = stale.clone();
    let before = serde_json::to_value(&failed).unwrap();
    assert!(
        start
            .install_lineup_with(&game, &mut failed, team(), |_, b| b.levels.basic = 0)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&failed).unwrap(), before);
    for s in [&mut clean, &mut stale] {
        start
            .install_lineup_with(&game, s, team(), |_, _| {})
            .unwrap();
        assert!(s.mechanics.trait_status.is_empty());
    }
    assert_eq!(
        serde_json::to_value(&clean).unwrap(),
        serde_json::to_value(&stale).unwrap()
    );
    assert_eq!(
        format!("{:?}", simulate(&clean, start.seed).unwrap()),
        format!("{:?}", simulate(&stale, start.seed).unwrap())
    );
}

#[test]
fn xueyi_receives_trait_ids_in_catalog_order_with_inactive_counts_and_no_bench() {
    let mut game = ready_with_roles(121402, 131402);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    let traits = &s.mechanics.trait_status;
    assert_eq!(traits.len(), 3);
    assert_eq!(
        traits[0],
        LineupTrait {
            id: Some(200502),
            members: 2,
            active_threshold: 0
        }
    );
    assert_eq!(traits[1].id, None);
    assert_eq!(
        traits[2],
        LineupTrait {
            id: Some(100102),
            members: 1,
            active_threshold: 0
        }
    );
    assert!(s.allies[0].actions.iter().any(|a| a.id == "xueyi.ultimate"));
    assert!(simulate(&s, start.seed).is_ok());
}

#[test]
fn phainon_permanent_absorption_returns_cards_and_gear_without_sale_or_retry_reset() {
    let mut game = ready_with_roles(140802, 131402);
    let run = game.preparation().unwrap();
    let owner = run.field()[0].unwrap();
    let ally = run.field()[2].unwrap();
    let source = run.bench()[0].unwrap().unit().unwrap();
    let card = run.unit(source).character;
    let old = run.card_pool().unwrap().remaining(card);
    let cash = run.coins();
    let item = run.add_equipment(42);
    assert!(run.equip_from_bag(item, source));
    assert_eq!(run.catalog().get(run.unit(owner).character).max_stars, 4);
    assert!(game.phainon_sacrifices().contains(&(owner, source, 2)));
    assert_eq!(game.sacrifice_to_phainon(owner, owner), None);
    assert_eq!(game.sacrifice_to_phainon(ally, source), None);
    assert_eq!(game.sacrifice_to_phainon(owner, source), Some(2));
    let run = game.run();
    assert_eq!(run.phainon_flame(), 2);
    assert_eq!(run.card_pool().unwrap().remaining(card), old + 1);
    assert!(run.bench()[0].is_none());
    assert_eq!(run.coins(), cash);
    assert!(
        run.equipment()
            .iter()
            .any(|e| e.instance_id == item && e.location == run_core::EquipmentLocation::Bag)
    );
    assert!(game.phainon_sacrifices().is_empty());
    assert_eq!(game.sacrifice_to_phainon(owner, ally), None);
    game.start_battle(|| 42).unwrap();
    game.restart_battle().unwrap();
    game.leave_battle().unwrap();
    assert_eq!(game.sacrifice_to_phainon(owner, ally), None);
    let retry = game.reenter_battle(|| 43).unwrap();
    game.finish_battle(
        retry.id,
        run_core::NodeResult::Win,
        100.,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    assert_eq!(game.run().phainon_flame(), 2);
    assert_eq!(game.sacrifice_to_phainon(owner, ally), Some(5));
    assert_eq!(game.run().phainon_flame(), 7);
}

#[test]
fn phainon_backline_does_not_consume_the_front_and_cannot_feed_during_battle() {
    let mut game = ready_with_roles(140202, 140802);
    let owner = game.run().field()[5].unwrap();
    let ally = game.run().field()[0].unwrap();
    assert!(game.phainon_sacrifices().contains(&(owner, ally, 8)));
    let start = game.start_battle(|| 42).unwrap();
    assert!(game.phainon_sacrifices().is_empty());
    assert_eq!(game.sacrifice_to_phainon(owner, ally), None);
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies.len(), 3);
    assert_eq!(s.mechanics.memosprites[0].owner, "left");
    assert!(s.mechanics.automatic_allies.contains("back"));
    assert!(s.mechanics.trait_status.is_empty());
    assert!(simulate(&s, 42).is_ok());
}

#[test]
fn phainon_temporary_conversion_is_not_a_sale_or_a_permanent_board_change() {
    let mut game = ready_with_roles(140802, 131402);
    let run = game.preparation().unwrap();
    let ally = run.field()[2].unwrap();
    let item = run.add_equipment(42);
    assert!(run.equip_from_bag(item, ally));
    let original = run.field().to_vec();
    let start = game.start_battle(|| 42).unwrap();
    let install = |start: &run_core::route::session::BattleStart, run: &MatchSession| {
        let mut s = scene();
        start
            .install_lineup_with_equipment(
                run,
                &mut s,
                team(),
                |_, _| {},
                |_, _, e| {
                    assert_ne!(e.instance_id, item, "off-field gear must not install");
                    Ok(())
                },
            )
            .unwrap();
        assert_eq!(
            s.allies.iter().map(|u| u.id.as_str()).collect::<Vec<_>>(),
            ["left", "back"]
        );
        assert!(
            s.mechanics
                .trait_status
                .iter()
                .any(|t| t.id == Some(300202) && t.members == 1 && t.active_threshold == 1)
        );
        assert_eq!(
            s.mechanics.ally_positions[1],
            BattlePosition::Line {
                row: BattleRow::Back,
                slot: 1
            }
        );
        let run = run.run();
        assert_eq!(run.field(), original);
        assert_eq!(run.phainon_flame(), 0);
        assert_eq!(run.battle_equipment(ally)[0].instance_id, item);
        assert!(s.mechanics.aha.is_none());
        simulate(&s, 42).unwrap()
    };
    let r = install(&start, &game);
    let retry = game.restart_battle().unwrap();
    let again = install(&retry, &game);
    assert_eq!(format!("{r:?}"), format!("{again:?}"));
    game.leave_battle().unwrap();
    assert_eq!(game.run().field(), original);
    assert!(!game.run().phainon_sacrifice_used());
}
#[test]
fn pom_pom_uses_the_operational_back_slot_and_coexists_with_aha() {
    let mut game = ready_with_roles(140202, 604202);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies[2].id, "back");
    assert!(s.mechanics.automatic_allies.contains("back"));
    assert_eq!(s.allies[2].max_energy, 120.);
    assert_eq!(s.allies[2].initial_energy, 60.);
    assert!(s.mechanics.aha.is_some());
    assert_eq!(s.mechanics.memosprites[0].owner, "left");
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 10);
    assert!(
        r.units
            .iter()
            .find(|u| u.id == "back")
            .unwrap()
            .dynamic_values
            .contains_key("pam.record_damage")
    );
}
#[test]
fn pom_pom_implants_restrict_the_wearer_and_upgrade_only_the_first_advanced_item() {
    let mut game = ready_with_back(604202);
    let run = game.preparation().unwrap();
    let king = run.field()[5].unwrap();
    let other = run.field()[0].unwrap();
    let implant = run.add_equipment(353202);
    assert!(!run.equip_from_bag(implant, other));
    assert!(run.equip_from_bag(implant, king));
    let first = run.add_equipment(70);
    let second = run.add_equipment(71);
    assert!(run.equip_from_bag(first, king));
    assert!(run.equip_from_bag(second, king));
    let original = run.equipment().to_vec();
    let start = game.start_battle(|| 42).unwrap();
    let mut applied = vec![];
    let mut s = scene();
    start
        .install_lineup_with_equipment(
            &game,
            &mut s,
            team(),
            |_, _| {},
            |_, _, e| {
                applied.push((e.instance_id, e.definition_id));
                Ok(())
            },
        )
        .unwrap();
    assert!(applied.contains(&(first, 80)));
    assert!(applied.contains(&(second, 71)));
    assert_eq!(game.run().equipment(), original);
    assert!((s.mechanics.currency_wars[2].back.bonus - 0.2).abs() < 1e-9);
    assert!(simulate(&s, 42).is_ok());
    game.leave_battle().unwrap();
    assert_eq!(game.run().equipment(), original);
}

#[test]
fn pom_pom_implant_grants_power_on_the_next_node_once() {
    let mut game = ready_with_back(604202);
    let run = game.preparation().unwrap();
    let king = run.field()[5].unwrap();
    let other = run.field()[0].unwrap();
    let implant = run.add_equipment(353201);
    assert!(!run.equip_from_bag(implant, other));
    assert!(run.equip_from_bag(implant, king));
    let before = run.trailblaze_shop().unwrap().power();
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert!((s.mechanics.currency_wars[2].back.bonus - 0.2).abs() < 1e-9);
    let retry = game.restart_battle().unwrap();
    assert_eq!(game.run().trailblaze_shop().unwrap().power(), before);
    game.finish_battle(
        retry.id,
        run_core::NodeResult::Win,
        100.,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    assert_eq!(game.run().trailblaze_shop().unwrap().power(), before + 10);
}
#[test]
fn pom_pom_node_power_uses_the_wearers_actual_stars() {
    for (stars, expected) in [(2, 20), (3, 100)] {
        let mut game = ready_with_back(604202);
        let run = game.preparation().unwrap();
        let old = run.field()[5].unwrap();
        let character = run.unit(old).character;
        run.sell_unit(old);
        let king = run.insert_unit(run_core::Unit { character, stars });
        run.set_position(Field(5), Some(king)).unwrap();
        let implant = run.add_equipment(353201);
        assert!(run.equip_from_bag(implant, king));
        let before = run.trailblaze_shop().unwrap().power();
        let start = game.start_battle(|| 42).unwrap();
        game.finish_battle(
            start.id,
            run_core::NodeResult::Win,
            100.,
            &mut vec![],
            |_| 0,
        )
        .unwrap();
        assert_eq!(
            game.run().trailblaze_shop().unwrap().power(),
            before + expected
        );
    }
}
#[test]
fn pom_pom_s2_privilege_skips_trash_and_keeps_real_equipment_ids() {
    for (advanced, privileged) in [(47030101, 47040101), (35030104, 35040104)] {
        let mut game = ready_with_back(604202);
        let run = game.preparation().unwrap();
        let king = run.field()[5].unwrap();
        let ally = run.field()[0].unwrap();
        let gear = run.add_equipment(353202);
        let slot = run
            .equipment()
            .iter()
            .position(|e| e.instance_id == gear)
            .unwrap();
        run.set_equipment_location(
            slot,
            run_core::EquipmentLocation::Equipped {
                unit: ally,
                slot: 0,
            },
        );
        assert_eq!(
            run.equipment()[slot].location,
            run_core::EquipmentLocation::Bag
        );
        for id in [352101, advanced] {
            let item = run.add_equipment(id);
            assert!(run.equip_from_bag(item, king));
        }
        assert!(run.equip_from_bag(gear, king));
        let effective = run.battle_equipment(king);
        assert_eq!(effective[0].definition_id, 352101);
        assert_eq!(effective[1].definition_id, privileged);
        assert!(
            run.equipment()
                .iter()
                .any(|e| e.instance_id == effective[1].instance_id && e.definition_id == advanced)
        );
    }
}
#[test]
fn hanya_receives_stage_attack_from_the_route_and_acts_from_back_row() {
    let mut game = ready_with_back(121502);
    let start = game.start_battle(|| 42).unwrap();
    assert!(start.level_base_attack > 0);
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies[2].max_energy, 140.);
    assert_eq!(s.allies[2].initial_energy, 70.);
    assert!(s.mechanics.automatic_allies.contains("back"));
    let r = simulate(&s, start.seed).unwrap();
    assert_eq!(r.actions, 10);
}

#[test]
fn tribbie_uses_the_same_catalog_entry_for_both_rows() {
    for (field, row) in [(1, BattleRow::Front), (5, BattleRow::Back)] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 0, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        let faction = catalog
            .define_s2_trait(100902, run_core::TraitKind::Faction, [2, 3, 4, 5, 6])
            .unwrap();
        let style = catalog
            .define_s2_trait(200102, run_core::TraitKind::Style, [2])
            .unwrap();
        catalog.set_innate_traits(catalog.character_id(4, 0), [faction, style]);
        catalog.set_innate_traits(catalog.character_id(5, 0), [faction]);
        catalog
            .bind_s2_roles(&[100402, 111202, 140302, 140202])
            .unwrap();
        let mut game = paired_with_aglaea(catalog, field);
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.allies.truncate(2);
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.mechanics.currency_wars[1].row, row);
        assert!(
            s.mechanics
                .trait_status
                .iter()
                .any(|t| t.id == Some(100902) && t.active_threshold == 2)
        );
        assert!(
            s.mechanics
                .trait_status
                .iter()
                .any(|t| t.id == Some(200102) && t.active_threshold == 0)
        );
        assert_eq!(
            s.mechanics.automatic_allies.contains("right"),
            row == BattleRow::Back
        );
        assert_eq!(s.allies[1].max_energy, 120.);
        assert_eq!(
            s.allies[1].initial_energy,
            if row == BattleRow::Back { 90. } else { 60. }
        );
        let r = simulate(&s, start.seed).unwrap();
        assert_eq!(r.actions, 10);
    }
}
fn paired_with_aglaea(catalog: CharacterCatalog, field: usize) -> MatchSession {
    paired_at_cost(catalog, field, 4)
}
fn paired_at_cost(catalog: CharacterCatalog, field: usize, cost: u8) -> MatchSession {
    let lineup = [
        (catalog.character_id(5, 0), Field(0)),
        (catalog.character_id(cost, 0), Field(field)),
        (catalog.character_id(1, 0), Bench(0)),
        (catalog.character_id(1, 1), Bench(1)),
    ];
    let (mut run, mut route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    MatchSession::new(run, route).unwrap()
}

#[test]
fn hyacine_binds_two_styles_and_shares_the_field_with_garmentmaker() {
    for (field, row) in [(1, BattleRow::Front), (5, BattleRow::Back)] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 0, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        let other = catalog
            .define_s2_trait(201002, run_core::TraitKind::Style, [2])
            .unwrap();
        let summon = catalog
            .define_s2_trait(200602, run_core::TraitKind::Style, [2])
            .unwrap();
        let faction = catalog
            .define_s2_trait(100202, run_core::TraitKind::Faction, [2])
            .unwrap();
        catalog.set_innate_traits(catalog.character_id(4, 0), [faction, other, summon]);
        catalog.set_innate_traits(catalog.character_id(5, 0), [faction]);
        catalog
            .bind_s2_roles(&[100402, 111202, 140902, 140202])
            .unwrap();
        let mut game = paired_with_aglaea(catalog, field);
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.allies.truncate(2);
        s.max_actions = 16;
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        for (id, count) in [(100202, 2), (200602, 1), (201002, 1)] {
            assert!(
                s.mechanics
                    .trait_status
                    .iter()
                    .any(|t| t.id == Some(id) && t.members == count)
            );
        }
        assert_eq!(s.mechanics.currency_wars[1].row, row);
        assert_eq!(
            s.mechanics.automatic_allies.contains("right"),
            row == BattleRow::Back
        );
        assert_eq!(s.allies[1].initial_energy, 70.);
        assert_eq!(s.allies[1].max_energy, 140.);
        assert_eq!(s.mechanics.memosprites.len(), 2);
        let r = simulate(&s, start.seed).unwrap();
        assert_eq!(r.actions, 16);
    }
}
#[test]
fn explicit_s2_style_bindings_reject_duplicate_or_mismatched_numbers() {
    let mut c =
        CharacterCatalog::new([1, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    use run_core::TraitKind::Style;
    assert!(c.define_s2_trait(100202, Style, [2]).is_err());
    assert!(c.define_s2_trait(200601, Style, [2]).is_err());
    let first = c.define_s2_trait(200602, Style, [2]).unwrap();
    assert!(c.define_s2_trait(200602, Style, [3]).is_err());
    let second = c.define_s2_trait(201002, Style, [2]).unwrap();
    assert_eq!(first.index(), 0);
    assert_eq!(second.index(), 1);
    assert_eq!(c.trait_definition(first).s2_id, Some(200602));
    assert_eq!(c.trait_definition(second).s2_id, Some(201002));
}

#[test]
fn blade_sp_uses_two_factions_and_equipment_in_either_row() {
    use run_core::TraitKind::{Faction, Style};
    for (field, row) in [(1, BattleRow::Front), (5, BattleRow::Back)] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 0, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        let traits = [(100802, Faction), (200302, Style), (100302, Faction)]
            .map(|(id, k)| catalog.define_s2_trait(id, k, [2]).unwrap());
        catalog.set_innate_traits(catalog.character_id(4, 0), traits);
        catalog
            .bind_s2_roles(&[100402, 111202, 150702, 140202])
            .unwrap();
        let mut game = paired_with_aglaea(catalog, field);
        let run = game.preparation().unwrap();
        let owner = run.field()[0].unwrap();
        let item = run.add_equipment(42);
        assert!(run.equip_from_bag(item, owner));
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.allies.truncate(2);
        s.max_actions = 30;
        s.max_av = 2000.;
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.mechanics.currency_wars[1].row, row);
        assert_eq!(
            s.mechanics.automatic_allies.contains("right"),
            row == BattleRow::Back
        );
        for (status, id) in s
            .mechanics
            .trait_status
            .iter()
            .zip([100802, 200302, 100302])
        {
            assert_eq!(status.id, Some(id));
            assert_eq!(status.members, 1);
            assert_eq!(status.active_threshold, 0);
        }
        assert_eq!(s.mechanics.trait_status.len(), 3);
        let result = simulate(&s, 42).unwrap();
        assert_eq!(result.actions, 30);
    }
}

#[test]
fn paused_battle_locks_the_roster_in_both_directions() {
    use run_core::{Position::Overflow, PositionError::MovementLocked};
    let mut game = ready_with_roles(121302, 150402);
    game.reposition(Field(0), Bench(1)).unwrap();
    assert!(game.run().twin_dragons().is_none());
    game.start_battle(|| 42).unwrap();
    game.leave_battle().unwrap();
    let field = game.run().field().to_vec();
    let bench = game.run().bench().to_vec();
    for (a, b) in [
        (Bench(1), Field(0)),
        (Field(2), Bench(0)),
        (Field(2), Bench(2)),
        (Bench(0), Bench(1)),
        (Field(2), Overflow(0)),
        (Overflow(0), Field(2)),
    ] {
        assert_eq!(game.reposition(a, b), Err(MovementLocked));
        assert_eq!(game.run().field(), field);
        assert_eq!(game.run().bench(), bench);
        assert!(game.run().twin_dragons().is_none());
    }
    game.reposition(Field(2), Field(0)).unwrap();
    assert_eq!(game.run().field()[0], field[2]);
    game.reposition(Field(0), Field(4)).unwrap();
    assert_eq!(
        game.reenter_battle(|| panic!("empty front consumed a seed")),
        Err(run_core::route::StartBattleError::EmptyFront)
    );
    game.reposition(Field(4), Field(0)).unwrap();
    game.reenter_battle(|| 43).unwrap();
}

#[test]
fn paused_field_swap_preserves_imbibitor_choice_equipment_and_companion() {
    let mut game = ready_with_roles(121302, 150402);
    let run = game.preparation().unwrap();
    let pair = run.twin_dragons().unwrap();
    let choice = run.imbibitor_options()[1];
    assert!(run.choose_imbibitor_trait(choice));
    let item = run.add_equipment(42);
    assert!(run.equip_from_bag(item, pair.0));
    let gear = run.battle_equipment(pair.0);
    let allies = run.field().to_vec();
    game.start_battle(|| 42).unwrap();
    game.leave_battle().unwrap();
    assert!(game.preparation().is_err());
    game.reposition(Field(0), Field(2)).unwrap();
    assert_eq!(game.run().field()[0], allies[2]);
    assert_eq!(game.run().field()[2], allies[0]);
    let start = game.reenter_battle(|| 43).unwrap();
    assert_eq!(game.run().imbibitor_traits(), &[choice]);
    assert_eq!(game.run().twin_dragons(), Some(pair));
    assert_eq!(game.run().battle_equipment(pair.0), gear);
    let mut s = dragon_scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.mechanics.trait_status[choice.index()].members, 1);
}

#[test]
fn promoted_aha_keeps_catalog_identity_and_uses_current_battle_form_on_retry() {
    for (cost, role, power, flame) in [
        (4, 151112, 175., 5),
        (5, 151122, 200., 6),
        (7, 151132, 250., 6),
    ] {
        let mut c =
            CharacterCatalog::new([2, 0, 0, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        let aha = c.character_id(4, 0);
        let elation = c.define_trait(run_core::TraitKind::Style, [1]);
        let moon = c.define_trait(run_core::TraitKind::Faction, [2]);
        c.set_innate_traits(aha, [elation]);
        c.bind_s2_roles(&[100402, 111202, 151112, 140202]).unwrap();
        let mut game = paired_with_aglaea(c, 1);
        let run = game.preparation().unwrap();
        let mut rules = run_core::MoonLordRules::new(aha, elation, moon);
        if cost == 7 {
            rules.elation_required = 1;
        }
        assert!(run.enable_moon_lord(rules));
        let body = run.field()[1].unwrap();
        if cost > 4 {
            run.set_coins(100);
            for _ in 0..4 {
                run.set_offer(0, Some(aha));
                assert_eq!(run.buy_shop_offer(0).unwrap(), body);
            }
        }
        assert_eq!(run.character_cost(aha), cost);
        assert_eq!(run.catalog().s2_role(aha), Some(151112));
        assert_eq!(run.phainon_flame_value(body), Some(flame));
        let first = game.start_battle(|| 42).unwrap();
        for retry in [false, true] {
            let start = if retry {
                game.restart_battle().unwrap()
            } else {
                first
            };
            let mut s = scene();
            s.allies.truncate(2);
            start
                .install_lineup_with(&game, &mut s, team(), |id, b| {
                    if id == body {
                        assert_eq!(b.id, role)
                    }
                })
                .unwrap();
            assert_eq!(s.mechanics.currency_wars[1].front.base, power);
            assert_eq!(s.mechanics.aha.as_ref().unwrap().owner, "right");
        }
    }
}
#[test]
fn opening_effects_replace_previous_attempt_and_follow_field_order() {
    let mut game = ready();
    let mut start = game.start_battle(|| 7).unwrap();
    let mut scene = ScenarioFile::from_slice(include_bytes!(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../battle/examples/duel.json"
    )))
    .unwrap()
    .battle;
    scene.max_actions = 1;
    scene.allies[0].actions[0].effects = vec![Effect::Energy {
        target: Target::SelfUnit,
        amount: 0.0,
    }];

    for (loss, shield, hp) in [
        (12, 0, 132.0),
        (18, 0, 123.0),
        (0, 25, 150.0),
        (0, 50, 150.0),
        (0, 0, 150.0),
    ] {
        start.opening_enemy_loss = loss;
        start.opening_front_shield = shield;
        start.apply_to(&game, &mut scene.mechanics, &[0]).unwrap();
        let result = simulate(&scene, start.seed).unwrap();
        assert_eq!(result.units[0].shield, f64::from(shield));
        assert_eq!(result.units[1].hp, hp);
    }
    start.opening_front_shield = 50;
    let mut mechanics = Mechanics::default();
    mechanics.ally_damage_percent.push(DamagePercent {
        dealt: 200,
        taken: 150,
    });
    start.apply_to(&game, &mut mechanics, &[0, 4]).unwrap();
    assert_eq!(mechanics.opening_ally_shield_percent, [50, 0]);
    assert!(mechanics.ally_damage_percent.is_empty());
    start.apply_to(&game, &mut mechanics, &[4, 0]).unwrap();
    use battle_core::model::{BattlePosition::Line, BattleRow};
    assert_eq!(
        mechanics.ally_positions,
        [
            Line {
                row: BattleRow::Back,
                slot: 0
            },
            Line {
                row: BattleRow::Front,
                slot: 0
            }
        ]
    );
    assert_eq!(mechanics.opening_ally_shield_percent, [0, 50]);
}

#[test]
fn paused_receipt_cannot_install_a_different_board_even_in_the_same_row() {
    let mut game = ready();
    let start = game.start_battle(|| 42).unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(1)).unwrap();
    let mut s = scene();
    let before = format!("{s:?}");
    assert!(
        start
            .install_lineup_with(&game, &mut s, team(), |_, _| panic!("stale"))
            .is_err()
    );
    assert!(start.apply_to(&game, &mut s.mechanics, &[1, 2, 5]).is_err());
    assert_eq!(format!("{s:?}"), before);
    let new = game.reenter_battle(|| 43).unwrap();
    new.install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
}

#[test]
fn red_imbibitor_keeps_slot_and_traits_while_permansor_stays_active() {
    let mut game = ready_with_roles(121302, 150402);
    let run = game.preparation().unwrap();
    let pair = run.twin_dragons().unwrap();
    let choice = run.imbibitor_options()[0];
    assert!(run.choose_imbibitor_trait(choice));
    let count = run.trait_status(choice).members;
    game.start_battle(|| 42).unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(6)).unwrap();
    assert_eq!(game.run().twin_dragons(), Some(pair));
    assert_eq!(game.run().trait_status(choice).members, count);
    let start = game.reenter_battle(|| 43).unwrap();
    let mut s = dragon_scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies.len(), 4);
    assert_eq!(
        s.mechanics.ally_positions[3],
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 2
        }
    );
    assert!(s.allies[3].actions.is_empty());
    assert!(!s.allies[1].actions.is_empty());
    let r = simulate(&s, 43).unwrap();
    assert!(r.units[3].absent);
    assert!(!r.units[1].absent);
    assert!(r.units[3].hp > 0.);
    assert!(r.actions > 0);
}

#[test]
fn back_specialists_use_base_actions_in_front_and_can_be_converted() {
    for role in [121502, 131402, 150402] {
        for front in [140202, 140802] {
            let mut game = ready_with_roles(front, role);
            game.start_battle(|| 42).unwrap();
            game.leave_battle().unwrap();
            game.reposition(Field(5), Field(3)).unwrap();
            let start = game.reenter_battle(|| 43).unwrap();
            let mut s = scene();
            start
                .install_lineup_with(&game, &mut s, team(), |_, _| {})
                .unwrap();
            if front == 140802 {
                assert_eq!(s.allies.len(), 1);
            } else {
                assert_eq!(
                    s.mechanics.ally_positions[2],
                    BattlePosition::Line {
                        row: BattleRow::Front,
                        slot: 3
                    }
                );
                assert!(!s.mechanics.automatic_allies.contains("back"));
                for kind in [ActionKind::Basic, ActionKind::Skill, ActionKind::Ultimate] {
                    assert!(
                        s.allies[2].actions.iter().any(|a| a.kind == kind),
                        "{role} {kind:?}"
                    );
                }
            }
            simulate(&s, 43).unwrap();
        }
    }
}

#[test]
fn serval_uses_front_panel_and_moves_to_roster_only_on_retry() {
    let mut game = four_cost_session(110302, false);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.mechanics.currency_wars[0].front.base, 175.);
    assert_eq!(s.mechanics.currency_wars[0].base_correction, 4.);
    assert!(s.is_participant(0));
    simulate(&s, start.seed).unwrap();

    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(4)).unwrap();
    let retry = game.reenter_battle(|| 43).unwrap();
    let mut s = scene();
    retry
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert!(!s.is_participant(1));
    assert!(s.is_participant(0));
    simulate(&s, retry.seed).unwrap();
}

#[test]
fn blade_reentry_replaces_front_cost_conversion_with_back_line_skill_set() {
    let mut game = four_cost_session(120502, false);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.mechanics.currency_wars[0].front.base, 175.);
    assert_eq!(s.mechanics.currency_wars[0].base_correction, 0.5);
    assert!(s.mechanics.support_costs.contains_key("left"));
    simulate(&s, start.seed).unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(4)).unwrap();
    let retry = game.reenter_battle(|| 43).unwrap();
    let mut s = scene();
    retry
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert!(s.is_participant(1));
    assert_eq!(s.mechanics.currency_wars[1].back.base, 175.);
    assert!(!s.mechanics.support_costs.contains_key("right"));
    simulate(&s, retry.seed).unwrap();
}

#[test]
fn huohuo_keeps_her_identity_and_changes_skills_on_reentry() {
    let mut game = four_cost_session(121702, false);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.mechanics.currency_wars[0].front.base, 100.);
    assert!(!s.mechanics.automatic_allies.contains("left"));
    assert!(
        s.allies[0]
            .actions
            .iter()
            .any(|a| a.kind == ActionKind::Basic)
    );
    simulate(&s, start.seed).unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Field(4)).unwrap();
    let retry = game.reenter_battle(|| 43).unwrap();
    let mut s = scene();
    retry
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert!(s.is_participant(1));
    assert_eq!(s.mechanics.currency_wars[1].back.base, 175.);
    assert!(s.mechanics.automatic_allies.contains("right"));
    simulate(&s, retry.seed).unwrap();
}

#[test]
fn aventurine_moves_to_back_with_automatic_shields_and_no_basic() {
    let mut game = four_cost_session(130402, false);
    for (slot, name) in [(0, "left"), (1, "right")] {
        let ticket = if slot == 0 {
            game.start_battle(|| 42).unwrap()
        } else {
            game.leave_battle().unwrap();
            game.reposition(Field(0), Field(4)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        };
        let mut s = scene();
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert!(s.is_participant(slot));
        assert_eq!(s.mechanics.automatic_allies.contains(name), slot == 1);
        assert_eq!(
            s.allies[slot]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Basic),
            slot == 0
        );
        assert_eq!(s.mechanics.currency_wars[slot].front.base, 175.);
        let mut stale = scene();
        stale.mechanics.trait_status.push(LineupTrait {
            id: Some(100902),
            members: 6,
            active_threshold: 6,
        });
        ticket
            .install_lineup_with(&game, &mut stale, team(), |_, _| {})
            .unwrap();
        assert_eq!(
            serde_json::to_value(&s).unwrap(),
            serde_json::to_value(&stale).unwrap()
        );
        assert_eq!(
            serde_json::to_value(simulate(&s, ticket.seed).unwrap()).unwrap(),
            serde_json::to_value(simulate(&stale, ticket.seed).unwrap()).unwrap()
        );
    }
}

#[test]
fn acheron_changes_participation_on_reentry_and_preserves_her_roster_slot() {
    let mut game = four_cost_session(130802, false);
    for (slot, id) in [(0, "left"), (1, "right")] {
        let ticket = if slot == 0 {
            game.start_battle(|| 42).unwrap()
        } else {
            game.leave_battle().unwrap();
            game.reposition(Field(0), Field(4)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        };
        let mut s = scene();
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, b| {
                if b.id == 130802 {
                    b.ex_rank = true
                }
            })
            .unwrap();
        assert_eq!(s.allies[slot].id, id);
        assert_eq!(s.is_participant(slot), slot == 0);
        assert_eq!(s.mechanics.resources.contains_key(id), slot == 0);
        if slot == 0 {
            assert_eq!(s.mechanics.currency_wars[slot].front.base, 210.);
        }
        let r = simulate(&s, ticket.seed).unwrap();
        if slot == 1 {
            assert_eq!(r.units[slot].speed, 0.);
        }
    }
}

#[test]
fn cyrene_changes_participation_on_reentry_and_preserves_her_roster_slot() {
    let mut game = four_cost_session(141502, false);
    for (slot, id) in [(0, "left"), (1, "right")] {
        let ticket = if slot == 0 {
            game.start_battle(|| 42).unwrap()
        } else {
            game.leave_battle().unwrap();
            game.reposition(Field(0), Field(4)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        };
        let mut s = scene();
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.allies[slot].id, id);
        assert_eq!(s.is_participant(slot), slot == 0);
        assert_eq!(s.mechanics.resources.contains_key(id), slot == 0);
        if slot == 0 {
            assert_eq!(s.mechanics.currency_wars[slot].front.base, 175.);
        }
        let r = simulate(&s, ticket.seed).unwrap();
        if slot == 1 {
            assert_eq!(r.units[slot].speed, 0.);
        }
    }
}

#[test]
fn himeko_nova_changes_participation_on_reentry_and_preserves_her_roster_slot() {
    let mut game = four_cost_session(151002, false);
    for (slot, id) in [(0, "left"), (1, "right")] {
        let ticket = if slot == 0 {
            game.start_battle(|| 42).unwrap()
        } else {
            game.leave_battle().unwrap();
            game.reposition(Field(0), Field(4)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        };
        let mut s = scene();
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.allies[slot].id, id);
        assert_eq!(s.is_participant(slot), slot == 0);
        assert_eq!(s.allies[slot].max_energy == 150., slot == 0);
        if slot == 0 {
            assert_eq!(s.mechanics.currency_wars[slot].front.base, 175.);
        }
        let r = simulate(&s, ticket.seed).unwrap();
        if slot == 1 {
            assert_eq!(r.units[slot].speed, 0.);
        }
    }
}

#[test]
fn trailblaze_counts_each_roster_member_once_after_soulglad() {
    use run_core::TraitKind::Faction;
    let mut catalog =
        CharacterCatalog::new([1, 0, 1, 2, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let trail = catalog.define_s2_trait(100502, Faction, [2]).unwrap();
    let local = catalog.define_trait(Faction, [1]);
    let himeko = catalog.character_id(4, 0);
    let jiaoqiu = catalog.character_id(3, 0);
    catalog.set_innate_traits(himeko, [trail, local]);
    catalog
        .bind_s2_roles(&[100402, 121802, 151002, 151302])
        .unwrap();
    let lineup = [
        (himeko, Field(0)),
        (catalog.character_id(4, 1), Field(1)),
        (jiaoqiu, Field(5)),
        (catalog.character_id(1, 0), Bench(0)),
    ];
    let (mut run, mut route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    run.add_extra_trait(himeko, trail);
    run.add_extra_trait(jiaoqiu, trail);
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    let ticket = game.start_battle(|| 42).unwrap();
    let roster = game.battle_roster(ticket.id).unwrap();
    assert_eq!(roster.members[0].trait_ids, [100502]);
    assert!(roster.members[1].trait_ids.is_empty());
    assert_eq!(roster.members[2].trait_ids, [100502]);
    assert_eq!(roster.traits[trail.index()].members, 2);
    assert_eq!(roster.traits[local.index()].id, None);
    assert_eq!(roster.traits[local.index()].members, 1);
    let mut s = scene();
    let (_, preview) = ticket.prepare_lineup(&game, &s).unwrap();
    assert_eq!(preview[2].stars, 2);
    ticket
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert!(!s.is_participant(2));
    assert!((s.mechanics.currency_wars[0].front.bonus - 0.24).abs() < 1e-9);
    assert_eq!(game.battle_roster(ticket.id).unwrap().members[2].stars, 1);
}

#[test]
fn himeko_nova_uses_actual_trailblaze_members_and_discards_stale_template_totals() {
    for extra in [false, true] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 0, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        let trail = catalog
            .define_s2_trait(100502, run_core::TraitKind::Faction, [2])
            .unwrap();
        let h = catalog.character_id(4, 0);
        let other = catalog.character_id(5, 0);
        catalog.set_innate_traits(h, [trail]);
        catalog
            .bind_s2_roles(&[100402, 111202, 151002, 140202])
            .unwrap();
        let mut game = paired_with_aglaea(catalog, 1);
        if extra {
            game.preparation().unwrap().add_extra_trait(other, trail);
        }
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.allies.truncate(2);
        let mut t = team();
        t.trailblaze_stars = Some(99);
        start
            .install_lineup_with(&game, &mut s, t, |_, _| {})
            .unwrap();
        assert!(
            (s.mechanics.currency_wars[1].front.bonus - if extra { 0.16 } else { 0. }).abs() < 1e-9
        );
    }
}

#[test]
fn jingliu_changes_kit_when_repositioned_and_reuses_her_account() {
    let mut catalog =
        CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 121202, 140202])
        .unwrap();
    let mut game = paired_at_cost(catalog, 1, 3);
    for back in [false, true] {
        let ticket = if back {
            game.leave_battle().unwrap();
            game.reposition(Field(1), Field(5)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        } else {
            game.start_battle(|| 42).unwrap()
        };
        let mut s = scene();
        s.allies.truncate(2);
        let (_, roster) = ticket.prepare_lineup(&game, &s).unwrap();
        assert_eq!(roster[1].id, 121202);
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert!(s.is_participant(1));
        assert_eq!(
            s.mechanics.currency_wars[1].row,
            if back {
                BattleRow::Back
            } else {
                BattleRow::Front
            }
        );
        assert_eq!(
            s.allies[1]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Ultimate),
            !back
        );
        let r = simulate(&s, ticket.seed).unwrap();
        assert!(r.actions >= 2);
    }
}

#[test]
fn dual_row_reposition_rebuilds_kit_and_drops_stale_counter_trait() {
    for role in [120802, 131702, 132102, 140702, 800902] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, role, 140202])
            .unwrap();
        let mut game = paired_at_cost(catalog, 1, 3);
        for back in [false, true] {
            let ticket = if back {
                game.leave_battle().unwrap();
                game.reposition(Field(1), Field(5)).unwrap();
                game.reenter_battle(|| 43).unwrap()
            } else {
                game.start_battle(|| 42).unwrap()
            };
            let prepare = |stale: bool| {
                let mut s = scene();
                s.allies.truncate(2);
                if stale {
                    s.mechanics.trait_status.push(LineupTrait {
                        id: Some(200802),
                        members: 6,
                        active_threshold: 6,
                    });
                }
                let (_, roster) = ticket.prepare_lineup(&game, &s).unwrap();
                assert_eq!(roster[1].id, role);
                if matches!(role, 131702 | 132102) {
                    for foe in &mut s.waves[0] {
                        foe.stats.toughness_broken = false;
                        s.mechanics.natural_weaknesses.insert(
                            foe.id.clone(),
                            vec![
                                battle_core::elements::Element::Imaginary,
                                battle_core::elements::Element::Fire,
                            ],
                        );
                        s.mechanics.toughness.insert(foe.id.clone(), 500.);
                        s.mechanics.max_toughness.insert(foe.id.clone(), 500.);
                    }
                }
                ticket
                    .install_lineup_with(&game, &mut s, team(), |_, b| {
                        if matches!(b.id, 131702 | 132102) {
                            b.break_damage = Some(BreakDamage {
                                level_multiplier: 100.,
                                stance_unit: 10.,
                                break_effect: 0.,
                            });
                        }
                    })
                    .unwrap();
                s
            };
            let s = prepare(false);
            let stale = prepare(true);
            assert_eq!(
                serde_json::to_value(&s).unwrap(),
                serde_json::to_value(&stale).unwrap()
            );
            assert!(s.is_participant(1));
            assert_eq!(
                s.mechanics.currency_wars[1].row,
                if back {
                    BattleRow::Back
                } else {
                    BattleRow::Front
                }
            );
            assert_eq!(
                s.allies[1]
                    .actions
                    .iter()
                    .any(|a| a.kind == ActionKind::Skill),
                !back || matches!(role, 140702 | 800902)
            );
            if role == 800902 {
                assert_eq!(s.mechanics.automatic_allies.contains("right"), back);
                assert_eq!(
                    s.mechanics
                        .aha_moment
                        .as_ref()
                        .unwrap()
                        .performers
                        .iter()
                        .filter(|p| p.owner == "right")
                        .count(),
                    1
                );
            }
            if role == 140702 {
                assert_eq!(s.mechanics.automatic_allies.contains("right"), back);
                assert_eq!(s.mechanics.resources.contains_key("right"), !back);
                assert_eq!(
                    s.mechanics.breath_sequences.contains_key("right/dragon"),
                    !back
                );
                assert_eq!(s.mechanics.front_lethal_guards.contains_key("right"), back);
                assert_eq!(s.mechanics.memosprites.len(), 2);
            }
            let r = simulate(&s, ticket.seed).unwrap();
            assert!(r.actions >= 2);
            if matches!(role, 131702 | 132102) {
                assert!(
                    r.units
                        .iter()
                        .any(|u| u.id == s.waves[0][0].id && u.toughness < 500.)
                );
            }
            assert_eq!(
                serde_json::to_value(r).unwrap(),
                serde_json::to_value(simulate(&stale, ticket.seed).unwrap()).unwrap()
            );
        }
    }
}

#[test]
fn yao_guang_and_silver_wolf_rebuild_performers_on_reentry() {
    for role in [150202, 150602] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, role, 140202])
            .unwrap();
        let mut game = paired_at_cost(catalog, 1, 3);
        if role == 150602 {
            let prep = game.preparation().unwrap();
            prep.choose_silver_wolf_console(353302).unwrap();
            assert!(prep.choose_silver_wolf_console(353401).is_err());
        }
        for back in [false, true] {
            let ticket = if back {
                game.leave_battle().unwrap();
                game.reposition(Field(1), Field(5)).unwrap();
                game.reenter_battle(|| 43).unwrap()
            } else {
                game.start_battle(|| 42).unwrap()
            };
            let mut s = scene();
            s.allies.truncate(2);
            let (_, roster) = ticket.prepare_lineup(&game, &s).unwrap();
            if role == 150602 {
                assert_eq!(roster[1].silver_wolf_console, [353302]);
                assert!(roster[0].silver_wolf_console.is_empty());
            }
            ticket
                .install_lineup_with(&game, &mut s, team(), |_, _| {})
                .unwrap();
            let participant = role == 150202 || !back;
            assert_eq!(s.is_participant(1), participant);
            assert_eq!(s.mechanics.aha_moment.is_some(), participant);
            if let Some(m) = &s.mechanics.aha_moment {
                assert_eq!(m.performers.len(), 1);
                assert_eq!(m.performers[0].owner, s.allies[1].id);
            }
            if role == 150202 {
                assert_eq!(s.mechanics.automatic_allies.contains(&s.allies[1].id), back);
            }
            let restored: Scenario =
                serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
            let r = simulate(&restored, ticket.seed).unwrap();
            assert!(r.actions >= 2);
        }
    }
}

fn silver_wolf_attempt() -> (MatchSession, match_core::BattleStart) {
    let mut catalog =
        CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 150602, 140202])
        .unwrap();
    let character = catalog.character_id(3, 0);
    let mut game = paired_at_cost(catalog, 1, 3);
    let prep = game.preparation().unwrap();
    prep.swap_positions(Field(1), Bench(2)).unwrap();
    let wolf = prep.insert_unit(run_core::Unit {
        character,
        stars: 3,
    });
    prep.set_position(Field(1), Some(wolf)).unwrap();
    for choice in [353301, 353405, 353503] {
        prep.choose_silver_wolf_console(choice).unwrap();
    }
    let ticket = game.start_battle(|| 17).unwrap();
    (game, ticket)
}

#[test]
fn silver_wolf_scales_shared_base_speed_just_once_for_two_waves() {
    let (game, ticket) = silver_wolf_attempt();
    let mut s = scene();
    s.allies.truncate(2);
    let id = s.waves[0][0].id.clone();
    s.waves[0][0].stats.speed = 100.;
    s.waves.push(s.waves[0].clone());
    s.mechanics.base_speed.insert(id.clone(), 100.);
    s.mechanics.challenge_weights.insert(id.clone(), 17);
    ticket
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    for wave in &s.waves {
        assert_eq!(wave[0].stats.speed, 84.);
    }
    assert_eq!(s.mechanics.base_speed[&id], 84.);
    simulate(&s, ticket.seed).unwrap();
}

#[test]
fn silver_wolf_second_wave_trotter_does_not_inherit_first_wave_death() {
    let (mut game, ticket) = silver_wolf_attempt();
    let mut s = scene();
    s.allies.truncate(2);
    let id = s.waves[0][0].id.clone();
    s.waves[0][0].initial_hp = 0.01;
    s.waves.push(s.waves[0].clone());
    s.mechanics.base_speed.insert(id.clone(), 100.);
    s.mechanics.challenge_weights.insert(id.clone(), 17);
    let mut rolls = [99, 0].into_iter();
    let drops = match_core::ConsoleTrotters::prepare(
        &game,
        &ticket,
        &mut s,
        |_| rolls.next().unwrap(),
        |enemy| {
            let mut t = enemy.clone();
            t.initial_hp = t.stats.max_hp;
            t
        },
    )
    .unwrap();
    assert_eq!(drops.ids().len(), 1);
    assert_eq!(s.mechanics.challenge_weights[&drops.ids()[0]], 17);
    assert!(s.mechanics.base_speed.contains_key(&id));
    ticket
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    let r = simulate(&s, ticket.seed).unwrap();
    assert!(r.units.iter().any(|u| !u.ally && u.id == id && !u.alive));
    assert!(
        drops
            .drops(&mut game, &r.units, |_| panic!(
                "ordinary enemy awarded a trotter drop"
            ))
            .unwrap()
            .is_empty()
    );
}

#[test]
fn silver_wolf_weakening_and_trotter_drops_follow_the_current_attempt() {
    use match_core::ConsoleTrotters;
    use run_core::{CrystalDrop, CrystalQuality, CrystalReward};
    let (mut game, ticket) = silver_wolf_attempt();
    let mut s = scene();
    s.allies.truncate(2);
    let original = s.waves[0][0].id.clone();
    s.mechanics.elite_enemies.insert(original.clone());
    s.mechanics.toughness.insert(original.clone(), 90.);
    s.mechanics.max_toughness.insert(original.clone(), 120.);
    let ally = s.allies[0].id.clone();
    s.mechanics.turn_ticks_on_actor.insert(ally.clone());
    s.mechanics.turn_ticks_on_actor.insert(original.clone());
    for p in [-60, 0, 20] {
        s.mechanics.register_trigger_at(
            p,
            Trigger::new(
                &original,
                BattleEvent::BattleStart,
                vec![Effect::Energy {
                    amount: 10.,
                    target: Target::SelfUnit,
                }],
            ),
        );
    }
    let mut preview = s.clone();
    let prepare = |game: &MatchSession, ticket: &match_core::BattleStart, s: &mut Scenario| {
        ConsoleTrotters::prepare(
            game,
            ticket,
            s,
            |_| 14,
            |enemy| {
                let mut t = enemy.clone();
                t.stats.max_hp = 100.;
                t.initial_hp = 0.01;
                t.stats.speed = 10.;
                t
            },
        )
        .unwrap()
    };
    let empty = prepare(&game, &ticket, &mut preview.clone());
    assert!(
        empty
            .drops(&mut game, &[], |_| panic!())
            .unwrap()
            .is_empty()
    );
    let duplicate = prepare(&game, &ticket, &mut preview.clone());
    let stale = prepare(&game, &ticket, &mut preview.clone());
    let drops = prepare(&game, &ticket, &mut s);
    assert!(!s.mechanics.elite_enemies.contains(&original));
    assert!(!s.mechanics.toughness.contains_key(&original));
    assert!(!s.mechanics.max_toughness.contains_key(&original));
    assert!(s.mechanics.turn_ticks_on_actor.contains(&ally));
    assert!(!s.mechanics.turn_ticks_on_actor.contains(&original));
    assert!(
        !s.mechanics
            .triggers_by_priority()
            .any(|t| t.owner == original)
    );
    assert_eq!(drops.ids(), [original]);
    ticket
        .install_lineup_with(&game, &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.waves[0][0].stats.max_hp, 84.);
    assert_eq!(s.waves[0][0].stats.speed, 8.4);
    let r = simulate(&s, ticket.seed).unwrap();
    let reward = |_: &str| CrystalDrop {
        quality: CrystalQuality::White,
        contents: Box::new([CrystalReward::Coins(1)]),
    };
    let mut trial = game.clone();
    let trial_drops = prepare(&trial, &ticket, &mut preview.clone());
    assert_eq!(
        trial_drops
            .drops(&mut trial, &r.units, reward)
            .unwrap()
            .len(),
        1
    );
    assert_eq!(drops.drops(&mut game, &r.units, reward).unwrap().len(), 1);
    assert!(duplicate.drops(&mut game, &r.units, |_| panic!()).is_err());
    let retry = game.restart_battle().unwrap();
    assert!(stale.drops(&mut game, &r.units, |_| panic!()).is_err());
    let after = prepare(&game, &retry, &mut preview);
    assert_eq!(after.drops(&mut game, &r.units, reward).unwrap().len(), 1);
    assert!(ConsoleTrotters::prepare(&game, &ticket, &mut s, |_| panic!(), |_| panic!()).is_err());
}

#[test]
fn luocha_and_jiaoqiu_reentry_uses_current_positions_and_clears_template_traits() {
    for role in [120302, 121802] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, role, 140202])
            .unwrap();
        let mut game = paired_at_cost(catalog, 1, 3);
        for (step, back) in [false, true, false].into_iter().enumerate() {
            let ticket = if step > 0 {
                game.leave_battle().unwrap();
                game.reposition(Field(1), Field(5)).unwrap();
                game.reenter_battle(|| 43).unwrap()
            } else {
                game.start_battle(|| 42).unwrap()
            };
            let make = |stale| {
                let mut s = scene();
                s.allies.truncate(2);
                if stale {
                    s.mechanics.trait_status.push(LineupTrait {
                        id: Some(200502),
                        members: 6,
                        active_threshold: 6,
                    });
                }
                ticket
                    .install_lineup_with(&game, &mut s, team(), |_, _| {})
                    .unwrap();
                s
            };
            let s = make(false);
            assert_eq!(
                serde_json::to_value(&s).unwrap(),
                serde_json::to_value(make(true)).unwrap()
            );
            assert_eq!(s.is_participant(1), !back || role == 120302);
            assert_eq!(
                s.allies[1]
                    .actions
                    .iter()
                    .any(|a| a.kind == ActionKind::Basic),
                !back
            );
            assert_eq!(
                s.mechanics.automatic_allies.contains(&s.allies[1].id),
                back && role == 120302
            );
            if !back {
                use battle_core::engine::{BattleSession, BattleStep};
                let mut external = s.clone();
                external.allies[1].stats.speed = 999.;
                let mut session = BattleSession::new(&external, 42).unwrap();
                let mut seen = false;
                while let BattleStep::Decision(d) = session.advance().unwrap() {
                    if d.point == battle_core::decision::DecisionPoint::Insert {
                        let id = d.id;
                        session.submit(id, None).unwrap();
                    } else {
                        seen = d.legal.iter().any(|op| {
                            op.actor == 1
                                && s.allies[1].actions[op.action].kind == ActionKind::Skill
                        });
                        break;
                    }
                }
                assert!(seen, "front role {role} should be playable");
            }
            let restored: Scenario =
                serde_json::from_value(serde_json::to_value(&s).unwrap()).unwrap();
            let r = simulate(&restored, ticket.seed).unwrap();
            assert!(r.actions >= 2);
            if role == 121802 {
                let foe = r.units.iter().find(|u| !u.ally).unwrap();
                assert_eq!(
                    foe.modifiers.iter().any(|m| m.id == "jiaoqiu/ashen_roast"),
                    !back
                );
            }
        }
    }
}

fn feixiao_session() -> MatchSession {
    let mut catalog =
        CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 122002, 140202])
        .unwrap();
    paired_at_cost(catalog, 1, 3)
}

#[test]
fn feixiao_merit_is_committed_once_by_the_completed_attempt_and_restored_next_battle() {
    use run_core::route::FinishNodeError::{InvalidOutcome, StaleAttempt};
    const MERIT: &str = "feixiao/merit";
    let mut game = feixiao_session();
    let make_scene = |start: &match_core::BattleStart, game: &MatchSession| {
        let mut s = scene();
        s.allies.truncate(2);
        s.max_actions = 200;
        s.waves[0][0].initial_hp = 20000.;
        let mut t = team();
        t.feixiao_merit = 999;
        start
            .install_lineup_with(game, &mut s, t, |_, b| {
                if b.id == 122002 {
                    b.initial_energy = Some(6.);
                }
            })
            .unwrap();
        s
    };
    let first = game.start_battle(|| 42).unwrap();
    let old = make_scene(&first, &game);
    assert_eq!(old.mechanics.dynamic_values["right"][MERIT], 0.);
    let abandoned = simulate(&old, first.seed).unwrap();
    let retry = game.restart_battle().unwrap();
    assert!(matches!(
        first.finish_battle(&mut game, &old, &abandoned, 100., &mut vec![], |_| 0),
        Err(StaleAttempt)
    ));
    assert_eq!(game.run().feixiao_merit(), 0);
    let s = make_scene(&retry, &game);
    let mut r = simulate(&s, retry.seed).unwrap();
    assert_eq!(r.outcome, Outcome::Victory);
    let owner = r.units.iter().position(|u| u.id == "right").unwrap();
    let total = r.units[owner].dynamic_values[MERIT];
    assert!(total >= 1.);
    for invalid in [Some(-1.), Some(0.5), Some(f64::NAN), None] {
        let values = &mut r.units[owner].dynamic_values;
        if let Some(value) = invalid {
            values.insert(MERIT.into(), value);
        } else {
            values.remove(MERIT);
        }
        assert!(matches!(
            retry.finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0),
            Err(InvalidOutcome)
        ));
        assert_eq!(game.run().feixiao_merit(), 0);
    }
    r.units[owner].dynamic_values.insert(MERIT.into(), total);
    retry
        .finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(f64::from(game.run().feixiao_merit()), total);
    assert!(
        retry
            .finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0)
            .is_err()
    );
    let next = game.start_battle(|| 43).unwrap();
    let s = make_scene(&next, &game);
    assert_eq!(s.mechanics.dynamic_values["right"][MERIT], total);
}

#[test]
fn feixiao_reentry_checks_active_position_and_settlement_before_saving_merit() {
    use run_core::{
        NodeResult,
        route::FinishNodeError::{InvalidOutcome, InvalidProgress},
    };
    let mut game = feixiao_session();
    let start = game.start_battle(|| 42).unwrap();
    assert_eq!(game.run().feixiao_field(), Some(1));
    assert!(matches!(
        game.finish_battle_with_merit(start.id, NodeResult::Win, 101., 7, &mut vec![], |_| 0),
        Err(InvalidProgress)
    ));
    assert_eq!(game.run().feixiao_merit(), 0);
    game.leave_battle().unwrap();
    game.reposition(Field(1), Field(5)).unwrap();
    let back = game.reenter_battle(|| 43).unwrap();
    assert_eq!(game.run().feixiao_field(), None);
    assert!(matches!(
        game.finish_battle_with_merit(back.id, NodeResult::Win, 100., 7, &mut vec![], |_| 0),
        Err(InvalidOutcome)
    ));
    game.leave_battle().unwrap();
    game.reposition(Field(5), Field(2)).unwrap();
    let front = game.reenter_battle(|| 44).unwrap();
    assert_eq!(game.run().feixiao_field(), Some(2));
    game.finish_battle_with_merit(front.id, NodeResult::Loss, 50., 7, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().feixiao_merit(), 7);
}

#[test]
fn feixiao_abstract_node_without_a_battle_log_preserves_recorded_merit() {
    let mut game = feixiao_session();
    let first = game.start_battle(|| 42).unwrap();
    game.finish_battle_with_merit(
        first.id,
        run_core::NodeResult::Win,
        100.,
        5,
        &mut vec![],
        |_| 0,
    )
    .unwrap();
    let next = game.start_battle(|| 43).unwrap();
    game.finish_battle(next.id, run_core::NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.run().feixiao_merit(), 5);
}

#[test]
fn cipher_commits_only_the_retried_backline_battle_and_restores_its_total() {
    use run_core::route::FinishNodeError::{InvalidOutcome, StaleAttempt};
    const KEY: &str = "cipher/coins";
    for field in [1, 5] {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, 140602, 140202])
            .unwrap();
        let mut game = paired_at_cost(catalog, field, 3);
        let make = |start: &match_core::BattleStart, game: &MatchSession| {
            let mut s = scene();
            s.allies.truncate(2);
            s.waves[0][0].initial_hp = 1.;
            let mut t = team();
            t.cipher_coins = 999;
            start
                .install_lineup_with(game, &mut s, t, |_, _| {})
                .unwrap();
            s
        };
        let first = game.start_battle(|| 42).unwrap();
        let old = make(&first, &game);
        let discarded = simulate(&old, first.seed).unwrap();
        let retry = game.restart_battle().unwrap();
        assert!(matches!(
            first.finish_battle(&mut game, &old, &discarded, 100., &mut vec![], |_| 0),
            Err(StaleAttempt)
        ));
        assert_eq!(game.run().cipher_coins(), 0);
        let s = make(&retry, &game);
        let mut r = simulate(&s, retry.seed).unwrap();
        assert_eq!(r.outcome, Outcome::Victory);
        let owner = r.units.iter().position(|u| u.id == "right").unwrap();
        if field == 5 {
            assert_eq!(s.mechanics.dynamic_values["right"][KEY], 0.);
            assert_eq!(r.units[owner].dynamic_values[KEY], 1.);
            for invalid in [Some(-1.), Some(0.5), Some(f64::NAN), None] {
                let map = &mut r.units[owner].dynamic_values;
                if let Some(value) = invalid {
                    map.insert(KEY.into(), value);
                } else {
                    map.remove(KEY);
                }
                assert!(matches!(
                    retry.finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0),
                    Err(InvalidOutcome)
                ));
                assert_eq!(game.run().cipher_coins(), 0);
            }
            r.units[owner].dynamic_values.insert(KEY.into(), 1.);
        } else {
            assert!(!r.units[owner].dynamic_values.contains_key(KEY));
        }
        retry
            .finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0)
            .unwrap();
        assert!(
            retry
                .finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0)
                .is_err()
        );
        assert_eq!(game.run().cipher_coins(), u32::from(field == 5));
        let next = game.start_battle(|| 43).unwrap();
        let fresh = make(&next, &game);
        if field == 5 {
            assert_eq!(fresh.mechanics.dynamic_values["right"][KEY], 1.);
        }
    }
}

#[test]
fn cipher_last_reward_battle_can_cross_the_gold_threshold_only_once() {
    use run_core::{
        NodeResult, SupplyOption,
        route::{NodeKind, session::BattleCounters},
    };
    let at_boss = |total| {
        let mut catalog =
            CharacterCatalog::new([2, 0, 1, 0, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
        catalog
            .bind_s2_roles(&[100402, 111202, 140602, 140202])
            .unwrap();
        let supply = [SupplyOption {
            character: catalog.character_id(1, 0),
            equipment: &[10],
        }];
        let mut game = paired_at_cost(catalog, 5, 3);
        while game.route().current().kind != NodeKind::Boss {
            let node = game.route().current();
            if node.kind == NodeKind::Supply {
                game.take_supply(&supply, 0, |_| 0).unwrap();
                continue;
            }
            let first = game.start_battle(|| 42).unwrap();
            let count = BattleCounters {
                cipher_coins: if node.kind == NodeKind::Reward {
                    total
                } else {
                    14
                },
                ..Default::default()
            };
            game.finish_battle_with_counters(
                first.id,
                NodeResult::Win,
                100.,
                count,
                &mut vec![],
                |_| 0,
            )
            .unwrap();
        }
        let balance = game.run().coins();
        assert_eq!(game.run().cipher_coins(), total);
        game.start_battle(|| 42).unwrap();
        game.restart_battle().unwrap();
        assert_eq!(game.run().coins(), balance);
        balance
    };
    let base = at_boss(14);
    assert_eq!(at_boss(15), base + 1);
    assert_eq!(at_boss(29), base + 1);
    assert_eq!(at_boss(30), base + 2);
}

#[test]
fn garden_cat_adds_luck_and_temporary_coins_without_polluting_the_next_battle() {
    use run_core::ChimeraKind::{Exclusive, Ordinary};
    let mut catalog =
        CharacterCatalog::new([1, 0, 1, 1, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let id = catalog
        .define_s2_trait(100202, run_core::TraitKind::Faction, [3, 5, 7, 10])
        .unwrap();
    assert!(catalog.set_garden(id, &[Ordinary, Exclusive, Exclusive], &[]));
    for invalid in [
        &[303, 501][..],
        &[511, 303, 501],
        &[303, 511, 511],
        &[303, 501, 999],
    ] {
        assert!(!catalog.bind_s2_chimeras(invalid));
    }
    assert!(catalog.bind_s2_chimeras(&[303, 501, 511]));
    assert!(!catalog.bind_s2_chimeras(&[303, 511, 501]));
    catalog
        .bind_s2_roles(&[100402, 140602, 151112, 140202])
        .unwrap();
    let lineup = [(5, Field(0)), (4, Field(2)), (3, Field(5)), (1, Bench(0))].map(|(cost, p)| {
        let character = catalog.character_id(cost, 0);
        catalog.set_innate_traits(character, [id]);
        (character, p)
    });
    let (mut run, mut route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    assert_eq!(run.cipher_bonus_coins(), 0);
    let offer = run.open_recruitment(|_| 0).unwrap();
    assert!(run.recruit_chimera(offer.choices.into_iter().find(|i| i.index() == 2).unwrap()));
    assert_eq!(run.cipher_bonus_coins(), 10);
    assert_eq!(run.garden_lucky_hit_rate(), 0.1);
    let mut game = MatchSession::new(run, route).unwrap();
    for count in 0..2 {
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.waves[0][0].initial_hp = 1.;
        let mut t = team();
        t.cipher_bonus_coins = 999;
        start
            .install_lineup_with(&game, &mut s, t, |_, _| {})
            .unwrap();
        assert_eq!(
            s.mechanics.dynamic_values["back"]["cipher/coins"],
            f64::from(count)
        );
        assert!(
            s.mechanics
                .currency_wars
                .iter()
                .all(|panel| panel.lucky_hit_rate >= 0.1)
        );
        let r = simulate(&s, start.seed).unwrap();
        start
            .finish_battle(&mut game, &s, &r, 100., &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().cipher_coins(), count + 1);
        assert_eq!(game.run().cipher_bonus_coins(), 10);
    }
}

#[test]
fn natasha_uses_her_base_actions_after_repositioning_and_keeps_kafka_in_front() {
    let mut catalog =
        CharacterCatalog::new([2, 1, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 4 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 110502, 100502])
        .unwrap();
    let mut game = paired_at_cost(catalog, 5, 2);
    for front in [false, true] {
        let ticket = if front {
            game.leave_battle().unwrap();
            game.reposition(Field(5), Field(1)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        } else {
            game.start_battle(|| 42).unwrap()
        };
        let mut s = scene();
        s.allies.truncate(2);
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.allies[1].max_energy, 90.);
        assert_eq!(s.mechanics.automatic_allies.contains("right"), !front);
        assert_eq!(
            s.allies[1]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Skill),
            front
        );
        assert_eq!(s.mechanics.mind_control.as_ref().unwrap().owner, "left");
        let r = simulate(&s, ticket.seed).unwrap();
        assert!(r.actions >= 2);
    }
}

#[test]
fn bailu_switches_from_permanent_invigoration_to_base_kit_beside_clara() {
    let mut catalog =
        CharacterCatalog::new([2, 1, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 4 }; n]));
    catalog
        .bind_s2_roles(&[100402, 111202, 121102, 110702])
        .unwrap();
    let mut game = paired_at_cost(catalog, 5, 2);
    for front in [false, true] {
        let ticket = if front {
            game.leave_battle().unwrap();
            game.reposition(Field(5), Field(1)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        } else {
            game.start_battle(|| 42).unwrap()
        };
        let mut s = scene();
        s.allies.truncate(2);
        s.max_actions = 1;
        ticket
            .install_lineup_with(&game, &mut s, team(), |_, _| {})
            .unwrap();
        assert_eq!(s.allies[0].max_energy, 110.);
        assert_eq!(s.mechanics.automatic_allies.contains("right"), !front);
        assert_eq!(
            s.allies[1]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Ultimate),
            front
        );
        let hp = s.allies[0].stats.max_hp;
        let r = simulate(&s, ticket.seed).unwrap();
        assert_eq!(r.actions, 1);
        let clara = &r.units[0];
        assert_eq!(clara.max_hp > hp, !front);
    }
}

#[test]
fn bailu_uses_live_membership_even_below_activation_and_replaces_stale_bindings() {
    let bonus = |shared: bool| {
        let mut catalog =
            CharacterCatalog::new([2, 1, 0, 0, 1].map(|n| vec![CharacterSpec { max_stars: 4 }; n]));
        let link = catalog
            .define_s2_trait(100702, run_core::TraitKind::Faction, [3])
            .unwrap();
        let source = catalog.character_id(2, 0);
        let other = if shared {
            catalog.character_id(5, 0)
        } else {
            catalog.character_id(1, 0)
        };
        catalog.set_innate_traits(source, [link]);
        catalog.set_innate_traits(other, [link]);
        catalog
            .bind_s2_roles(&[100402, 111202, 121102, 110702])
            .unwrap();
        let mut game = paired_at_cost(catalog, 5, 2);
        let ticket = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        s.allies.truncate(2);
        let mut input = team();
        input.member_traits.insert("right".into(), vec![100702]);
        input.member_traits.insert("left".into(), vec![100702]);
        ticket
            .install_lineup_with(&game, &mut s, input, |_, _| {})
            .unwrap();
        s.mechanics.currency_wars[0].damage_bonus
    };
    assert!((bonus(true) - bonus(false) - 0.6).abs() < 1e-9);
}

#[test]
fn yunli_counts_the_actual_equipment_of_both_dragons_and_changes_kit_on_swap() {
    check_two_cost_partner(122102, |s, y, front| {
        assert_eq!(s.allies[y].max_energy, if front { 240. } else { 120. });
    });
}

#[test]
fn sparkle_capacity_follows_the_current_position_with_both_dragons() {
    check_two_cost_partner(130602, |s, _, front| {
        assert_eq!(s.ally_skill_points.maximum, if front { 7 } else { 5 });
    });
}

#[test]
fn robin_aria_follows_her_front_position_and_preserves_equipment_copies() {
    check_two_cost_partner(130902, |s, i, front| {
        if front {
            assert_eq!(s.allies[i].max_energy, 160.);
            assert_eq!(s.allies[i].initial_energy, 80.);
        } else {
            assert_eq!(s.allies.len(), 3);
            assert_eq!(s.participants().count(), 2);
            assert!(!s.is_participant(i));
            assert!(s.allies[i].actions.is_empty());
        }
    });
}

#[test]
fn firefly_activation_follows_reposition_and_reentry() {
    check_two_cost_partner(131002, |s, i, front| {
        assert_eq!(s.is_participant(i), front);
        if front {
            assert_eq!(s.allies[i].max_energy, 240.);
            assert!(
                s.allies[i]
                    .actions
                    .iter()
                    .any(|a| a.kind == battle_core::model::ActionKind::Ultimate)
            );
        } else {
            assert!(s.allies[i].actions.is_empty());
        }
    });
}

#[test]
fn mydei_stays_in_combat_but_only_front_uses_the_regular_ultimate() {
    check_two_cost_lineup(140402, |s, i, front| {
        assert!(s.is_participant(i));
        assert_eq!(
            s.mechanics.automatic_allies.contains(&s.allies[i].id),
            !front
        );
        assert_eq!(
            s.allies[i]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Ultimate),
            front
        );
    });
}

#[test]
fn the_herta_only_participates_after_moving_to_the_front() {
    check_two_cost_lineup(140102, |s, i, front| {
        assert_eq!(s.is_participant(i), front);
        if front {
            assert_eq!(s.allies[i].max_energy, 220.);
        }
    });
}

#[test]
fn sunday_remains_active_and_changes_kit_when_repositioned() {
    check_two_cost_lineup(131302, |s, i, front| {
        assert!(s.is_participant(i));
        assert_eq!(s.allies[i].max_energy, 130.);
        assert_eq!(
            s.allies[i]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Basic),
            front
        );
        assert!(
            s.allies[i]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Skill)
        );
    });
}
fn check_two_cost_partner(id: u32, check: impl Fn(&Scenario, usize, bool)) {
    check_two_cost_lineup(id, |s, y, front| {
        check(s, y, front);
        assert_eq!(
            s.allies[y]
                .actions
                .iter()
                .any(|a| a.kind == ActionKind::Skill),
            front
        );
    });
}
fn check_two_cost_lineup(id: u32, check: impl Fn(&Scenario, usize, bool)) {
    let mut catalog =
        CharacterCatalog::new([2, 1, 0, 0, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let paths = [200602, 200402, 201002, 200802].map(|id| {
        catalog
            .define_s2_trait(id, run_core::TraitKind::Style, [1])
            .unwrap()
    });
    catalog
        .bind_s2_roles(&[100402, 111202, id, 121302, 141402])
        .unwrap();
    let source = catalog.character_id(5, 0);
    let lineup = [
        (source, Field(0)),
        (catalog.character_id(2, 0), Field(5)),
        (catalog.character_id(1, 0), Bench(0)),
        (catalog.character_id(1, 1), Bench(1)),
    ];
    let (mut run, mut route) = RunState::start_standard(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        catalog.into(),
        100,
        lineup,
        |_| 0,
    );
    assert!(run.enable_imbibitor(source, paths));
    let (moon, terra) = run.twin_dragons().unwrap();
    let choice = run.imbibitor_options()[3];
    assert!(run.choose_imbibitor_trait(choice));
    let item = run.add_equipment(353005);
    assert!(run.equip_from_bag(item, terra));
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    let mut game = MatchSession::new(run, route).unwrap();
    for front in [false, true] {
        let start = if front {
            game.leave_battle().unwrap();
            game.reposition(Field(5), Field(1)).unwrap();
            game.reenter_battle(|| 43).unwrap()
        } else {
            game.start_battle(|| 42).unwrap()
        };
        let mut s = scene();
        s.mechanics.natural_weaknesses.insert(
            s.waves[0][0].id.clone(),
            vec![battle_core::elements::Element::Imaginary],
        );
        let mut copies = Vec::new();
        start
            .install_lineup_with_equipment(
                &game,
                &mut s,
                team(),
                |_, _| {},
                |_, i, e| {
                    copies.push((i, e.instance_id));
                    Ok(())
                },
            )
            .unwrap();
        let y = if front { 1 } else { 2 };
        assert_eq!(copies, vec![(0, item), (3 - y, item)]);
        check(&s, y, front);
        assert_eq!(game.run().twin_dragons(), Some((moon, terra)));
        assert_eq!(game.run().equipment().len(), 1);
        assert!(simulate(&s, start.seed).unwrap().actions > 0);
    }
}
