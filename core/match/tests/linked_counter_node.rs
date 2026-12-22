//! 合成 1-3 普通战斗。站位充能、忆灵计数、击杀权重均为本例假设。

use battle_core::{
    diagnostics::ScenarioFile,
    engine::simulate,
    expression::Expression,
    model::{BattlePosition, BattleRow, Effect, Outcome, Scenario, Termination},
};
use match_core::{
    BattleStartExt,
    progress::{DefeatProgressPlan, EnemyDefeatWeight},
};
use run_core::{
    CharacterCatalog, CharacterSpec, Health, Layout, NodeResult,
    Position::{Bench, Field},
    RunState,
    route::session::MatchSession,
};

fn preparation() -> MatchSession {
    let catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 4],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let lineup = [(0, Field(0)), (1, Field(1)), (2, Field(4)), (3, Bench(0))]
        .map(|(id, pos)| (catalog.character_id(1, id), pos));
    let layout = Layout {
        field: 10,
        bench: 9,
        offers: 5,
    };
    let (mut run, mut route) = RunState::start_standard(layout, catalog.into(), 100, lineup, |_| 0);
    for _ in 0..2 {
        let coins = run.coins();
        route
            .finish_reward_node(&mut run, coins, &mut vec![], |_| 0)
            .unwrap();
    }
    route.complete_investment(&mut run, |_| 0).unwrap();
    assert_eq!(route.current().id, "1-3");
    run.set_health(Health {
        current: 92,
        maximum: 100,
    });
    run.set_health_bonuses(true, false); // 战后恢复 2 点，无保险。
    MatchSession::new(run, route).unwrap()
}

fn play(mut game: MatchSession, mut scene: Scenario, move_owner: bool) -> (NodeResult, f64, f64) {
    // 保留 owner、observer、guard 的实例顺序。后台 0、1 留给守卫和忆灵。
    let allies = [0, 1, 4].map(|i| game.run().field()[i].unwrap());
    if move_owner {
        game.reposition(Field(0), Field(6)).unwrap();
    }
    let start = game.start_battle(|| 42).unwrap();
    let board = game.run().field();
    let fields = allies.map(|id| board.iter().position(|&unit| unit == Some(id)).unwrap());
    let mechanics = &mut scene.mechanics;
    start.apply_to(&game, mechanics, &fields).unwrap();
    let BattlePosition::Line { row, .. } = mechanics.ally_positions[0] else {
        panic!("主人应在场上")
    };
    let trigger = mechanics
        .triggers
        .iter_mut()
        .find(|t| t.subject.as_deref() == Some("owner"))
        .unwrap();
    let Effect::UltimateResource { amount, .. } = &mut trigger.effects[0] else {
        panic!("缺少主人攻击后的充能效果")
    };
    *amount = Expression::Constant {
        value: match row {
            BattleRow::Front => 0.5,
            BattleRow::Back => 1.0,
        },
    };

    let weights =
        [("raider", 2), ("scout", 5), ("tower", 2)].map(|(id, weight)| EnemyDefeatWeight {
            enemy_id: id.into(),
            weight,
        });
    let plan = DefeatProgressPlan::new(&scene, &weights).unwrap();
    let battle = simulate(&scene, start.seed).unwrap();
    let result = match (battle.outcome, battle.termination) {
        (Outcome::Victory, Termination::EnemiesDefeated) => NodeResult::Win,
        (Outcome::Defeat, Termination::AvBudgetExhausted) => NodeResult::Loss,
        other => panic!("意外战果 {other:?}"),
    };
    let (actual, progress) = plan.ordinary_result(&battle).unwrap().unwrap();
    assert_eq!(actual, result);
    let percent = progress.exact_percent();
    game.finish_battle(start.id, actual, percent, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(game.route().current().id, "1-4");
    let hp = game.run().health().current;
    if result == NodeResult::Loss {
        assert_eq!(progress.defeated_ids, ["scout"]);
        assert_eq!((progress.percent, percent), (55, 500.0 / 9.0));
        // 5/9 的进度扣 4 点，误传显示值 55% 则扣 5 点。
        assert_eq!(hp, 92 - 5 - 4 + 2);
    } else {
        assert_eq!(percent, 100.0);
        assert_eq!(hp, 92 + 2);
    }
    let owner = &battle.units[0];
    let observer = &battle.units[1];
    assert_eq!(owner.hp == 100.0, move_owner);
    assert_eq!((owner.energy, observer.energy), (10.0, 100.0));
    assert_eq!(battle.ally_skill_points, 1);
    assert_eq!(battle.remaining_av, scene.max_av - battle.elapsed_av);
    let balance = observer.ultimate_resource.unwrap();
    (result, battle.elapsed_av, balance)
}

#[test]
fn owner_row_changes_clear_time_when_sprite_attacks_count() {
    use NodeResult::{Loss, Win};

    let game = preparation();
    let fixture = include_bytes!("../../battle/examples/linked-counter.json");
    let mut scene = ScenarioFile::from_slice(fixture).unwrap().battle;
    #[expect(deprecated, reason = "回归旧终结技余额的装配与结算")]
    let resources = &mut scene.mechanics.ultimate_resources;
    resources.get_mut("observer").unwrap().initial = 3.5;
    scene.waves[0][1].initial_hp = 40.0; // 自动选中 scout，主人和忆灵合计造成 30 + 10。
    let pair = |budget, count_sprite: bool| {
        let mut scene = scene.clone();
        scene.max_av = budget;
        if !count_sprite {
            scene
                .mechanics
                .triggers
                .retain(|t| t.subject.as_deref() != Some("sprite"));
        }
        [false, true].map(|moved| play(game.clone(), scene.clone(), moved))
    };
    // 每组依次为前台、后台。分别核对战果、用时与终结技专属余额。
    assert_eq!(pair(90.0, true), [(Loss, 90.0, 5.5), (Win, 80.0, 0.0)]);
    assert_eq!(pair(110.0, true), [(Win, 100.0, 0.5), (Win, 80.0, 0.0)]);
    assert_eq!(pair(90.0, false), [(Loss, 90.0, 5.0), (Loss, 90.0, 5.5)]);
    assert_eq!(pair(110.0, false), [(Win, 100.0, 0.0), (Win, 100.0, 0.5)]);
}
