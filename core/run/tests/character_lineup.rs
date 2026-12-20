//! 从带空位的运营棋盘进入战斗，目录顺序、场格顺序和角色编号各不相同。
use battle_core::{diagnostics::ScenarioFile, engine::simulate, model::*};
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
    let mut catalog =
        CharacterCatalog::new([1, 0, 0, 1, 2].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let paths = (front == 121302).then(|| {
        let options =
            std::array::from_fn(|_| catalog.define_trait(run_core::TraitKind::Style, [1]));
        (catalog.character_id(5, 1), options)
    });
    catalog
        .bind_s2_roles(&[100402, 151112, back, front])
        .unwrap();
    let lineup = [
        (4, 0, Field(2)),
        (5, 0, Field(5)),
        (5, 1, Field(0)),
        (1, 0, Bench(0)),
    ]
    .map(|(cost, i, p)| (catalog.character_id(cost, i), p));
    let layout = Layout {
        field: 10,
        bench: 9,
        offers: 5,
    };
    let (mut run, mut route) = RunState::start_standard(layout, catalog.into(), 100, lineup, |_| 0);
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
#[test]
fn field_order_s2_binding_and_bench_are_respected() {
    let mut game = ready();
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(game.run(), &mut s, team(), |_, build| build.eidolons = 1)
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
        .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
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
    let run = game.preparation().unwrap();
    let combo = run.imbibitor_options()[1];
    assert!(run.choose_imbibitor_trait(combo));
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    s.mechanics.natural_weaknesses.insert(
        s.waves[0][0].id.clone(),
        vec![battle_core::elements::Element::Imaginary],
    );
    start
        .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
        .unwrap();
    assert_eq!(s.allies[0].max_energy, 140.);
    assert_eq!(s.allies[0].initial_energy, 70.);
    assert!(s.mechanics.skill_point_substitutes.contains_key("left"));
    assert!(s.mechanics.dynamic_values["left"].contains_key(CURRENCY_WARS_COMBO_RATE));
    assert!(s.mechanics.automatic_allies.contains("back"));
    assert_eq!(s.mechanics.aha.as_ref().unwrap().owner, "right");
    let r = simulate(&s, start.seed).unwrap();
    assert_eq!(r.actions, 10);
}

#[test]
fn front_kafka_and_back_ashveil_share_the_field_without_per_character_setup() {
    let mut game = ready_with_roles(100502, 150402);
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    start
        .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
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
fn failed_or_stale_attempt_leaves_the_scene_untouched() {
    let mut game = ready();
    let start = game.start_battle(|| 42).unwrap();
    let mut s = scene();
    s.mechanics.ally_positions = vec![BattlePosition::Beyond; 3];
    let misaligned = serde_json::to_value(&s).unwrap();
    assert!(
        start
            .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), misaligned);
    s.mechanics.ally_positions.clear();
    let before = serde_json::to_value(&s).unwrap();
    assert!(
        start
            .install_lineup_with(game.run(), &mut s, team(), |_, b| b.stars = 3)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    assert!(
        start
            .install_lineup_with(game.run(), &mut s, team(), |_, b| b.levels.basic = 0)
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    let next = game.restart_battle().unwrap();
    assert!(
        start
            .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
            .is_err()
    );
    assert_eq!(serde_json::to_value(&s).unwrap(), before);
    next.install_lineup_with(game.run(), &mut s, team(), |_, _| {})
        .unwrap();
}

#[test]
fn clara_uses_the_same_role_id_in_either_row() {
    for (front, back, index) in [(110702, 150402, 0), (140202, 110702, 2)] {
        let mut game = ready_with_roles(front, back);
        let start = game.start_battle(|| 42).unwrap();
        let mut s = scene();
        start
            .install_lineup_with(game.run(), &mut s, team(), |_, _| {})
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
fn svarog_upgrades_survive_bench_reentry_and_retries_without_duplicate_rewards() {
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
        .install_lineup_with(game.run(), &mut s, chosen, |_, _| {})
        .unwrap();
    let panel = &s.mechanics.currency_wars[0];
    assert!((panel.damage_bonus - 0.18).abs() < 1e-9);
    assert!((panel.front.bonus - 0.1).abs() < 1e-9);
    game.restart_battle().unwrap();
    game.leave_battle().unwrap();
    game.reposition(Field(0), Bench(1)).unwrap();
    assert!(!game.run().svarog_progress().active);
    game.reposition(Bench(1), Field(0)).unwrap();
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
