use super::*;
use crate::route::session::Offer;
use crate::{
    Position::{Bench, Field},
    Unit,
    companion::{Companion, CompanionEffectId, CompanionId, TeaOption},
    route::{
        NodeResult, ROUTE, RouteProgress,
        session::{Action, ActionResult, BattleReport, MatchSession},
    },
    simulation::s2_fixture,
    spotlight::{SpotlightMode, SpotlightOption, SpotlightRules},
};

fn pal(effect: u32) -> RunState {
    let mut run = s2_fixture();
    run.companion.init(Companion {
        id: CompanionId(8),
        effect: CompanionEffectId(effect),
    });
    run
}
fn field(run: &mut RunState, slot: usize, role: u32, stars: u8) -> UnitId {
    let character = run.catalog().s2_character(role).unwrap();
    let id = run.insert_unit(Unit { character, stars });
    run.set_position(Field(slot), Some(id)).unwrap();
    id
}
fn complete(run: &RunState) -> bool {
    run.companion.contract().unwrap().complete
}
fn wear(run: &mut RunState, id: UnitId, equipment: u32) {
    let item = run.add_equipment(equipment);
    assert!(run.equip_from_bag(item, id));
}

#[test]
fn all_contract_ids_reachable_and_no_duplicates_in_tea_pair() {
    let mut seen = std::collections::BTreeSet::new();
    for (effect, plane, goals) in [
        (108001, 1, &[1, 50, 6, 5, 10][..]),
        (108002, 2, &[8, 1, 8, 5, 12]),
        (108003, 3, &[9, 1, 1, 70]),
    ] {
        for (i, &goal) in goals.iter().enumerate() {
            let mut run = pal(effect);
            run.companion.set_plane(plane);
            run.begin_contract(&mut |n| {
                assert_eq!(n, goals.len());
                i
            });
            let q = run.companion.contract().unwrap();
            assert_eq!(q.goal, goal);
            assert_eq!(q.id.number(), effect * 100 + 1 + i as u32);
            assert!(seen.insert(q.id.number()));
            run.begin_contract(&mut |_| panic!());
        }
    }
    for (effect, node) in [(108004, 7), (108005, 14)] {
        for i in 0..9 {
            let mut run = pal(effect);
            run.enter_companion(ROUTE[node], &mut |n| i % n);
            let tea = run.tea_options();
            assert_eq!(tea, run.clone().tea_options());
            let [
                TeaOption::Contract(a),
                TeaOption::Contract(b),
                TeaOption::Heal,
            ] = tea[..]
            else {
                panic!()
            };
            assert_ne!(a, b);
            assert_eq!(a.number(), effect * 100 + i as u32 + 1);
            assert!(seen.insert(a.number()));
            let mut skip = run.clone();
            skip.tea_event(TeaOption::Heal, &mut |_| panic!());
            assert_eq!(skip.companion.contract(), None);
            run.tea_event(tea[0], &mut |_| panic!());
            assert_eq!(run.companion.contract().unwrap().id, a);
        }
    }
    assert_eq!(seen.len(), 32);
}

#[test]
fn merge_is_an_event_and_reward_is_paid_once() {
    let mut run = pal(108001);
    run.companion.accept(ContractId(10800101));
    let character = run.catalog().character_id(2, 1);
    run.grant_reward_unit(Unit {
        character,
        stars: 2,
    });
    for _ in 0..2 {
        run.grant_reward_character(character);
    }
    run.check_contract(false);
    assert!(!complete(&run));
    let before = run.economy.coins();
    run.grant_reward_character(character);
    run.check_contract(false);
    run.check_contract(true);
    assert!(complete(&run));
    assert_eq!(run.economy.coins(), before + 8);
}

#[test]
fn gold_threshold_and_actual_battle_position() {
    let mut run = pal(108002);
    let garden = run.catalog().s2_trait(100202).unwrap();
    run.companion.accept(ContractId(10800202));
    for i in 0..7 {
        let role = crate::generated_run_catalog::ROLES_BY_COST[0][i];
        let id = field(&mut run, i, role, 1);
        run.add_extra_trait(run.unit(id).character, garden);
        run.check_contract(false);
        assert_eq!(complete(&run), i == 6);
    }
    let mut run = pal(108003);
    run.companion.accept(ContractId(10800302));
    let target = run.catalog().s2_character(150402).unwrap();
    run.grant_reward_character(target);
    run.check_contract(false);
    assert!(!complete(&run));
    run.swap_positions(Bench(0), Field(0)).unwrap();
    run.check_contract(false);
    assert!(complete(&run));
}

#[test]
fn entry_uses_equipped_advanced_only_and_static_luck_in_percentage_points() {
    let mut run = pal(108002);
    run.companion.accept(ContractId(10800203));
    let units = [100402, 111202, 120402]
        .into_iter()
        .enumerate()
        .map(|(i, r)| field(&mut run, i, r, 1))
        .collect::<Vec<_>>();
    let advanced = crate::generated_run_catalog::PRIVILEGE_UPGRADES[0].0;
    for i in 0..7 {
        wear(&mut run, units[i / 3], advanced);
    }
    run.add_equipment(advanced);
    run.check_contract(true);
    assert_eq!(run.companion.contract().unwrap().progress, 7);
    wear(&mut run, units[2], advanced);
    run.check_contract(false);
    assert!(!complete(&run));
    run.check_contract(true);
    assert!(complete(&run));

    let mut run = pal(108003);
    run.companion.accept(ContractId(10800303));
    let id = field(&mut run, 0, 100402, 1);
    wear(&mut run, id, 35030204);
    wear(&mut run, id, 35030405);
    run.add_equipment(35040204);
    run.check_contract(true);
    assert!(!complete(&run));
    wear(&mut run, id, 35030104);
    run.check_contract(false);
    assert!(!complete(&run));
    run.check_contract(true);
    assert!(complete(&run));
}

#[test]
fn life_boundaries_apply_even_at_acceptance() {
    for base in [10800400, 10800500] {
        for (n, before, after) in [(5, 89, 90), (6, 40, 39)] {
            let mut run = pal(base / 100);
            run.health.current = before;
            run.tea_event(TeaOption::Contract(ContractId(base + n)), &mut |_| panic!());
            assert!(!complete(&run));
            run.health.current = after;
            run.check_contract(false);
            assert!(complete(&run));
            let mut other = pal(base / 100);
            other.health.current = after;
            other.tea_event(TeaOption::Contract(ContractId(base + n)), &mut |_| panic!());
            assert!(complete(&other));
        }
    }
}

#[test]
fn encounter_grade_and_streaks_advance_only_for_committed_battles() {
    use BattleOutcome::*;
    for base in [10800400, 10800500] {
        let mut r = pal(base / 100);
        r.companion.accept(ContractId(base + 1));
        for grade in [None, Some(2), Some(3)] {
            r.contract_attempt(grade, &[]);
            r.contract_battle(Win);
            assert_eq!(complete(&r), grade == Some(3));
        }
        r.companion.accept(ContractId(base + 8));
        for result in [Loss, Perfect, Win, Perfect] {
            r.contract_battle(result);
        }
        assert_eq!(r.companion.contract().unwrap().progress, 2);
        r.contract_battle(Win);
        assert!(complete(&r));
        r.companion.accept(ContractId(base + 9));
        for result in [
            Perfect, Perfect, Win, Perfect, Loss, Perfect, Perfect, Perfect,
        ] {
            r.contract_battle(result);
        }
        assert_eq!(r.companion.contract().unwrap().progress, 3);
        r.contract_battle(Perfect);
        assert!(complete(&r));
    }
}

#[test]
fn formation_goals_consume_only_the_last_attempt_and_include_promotions() {
    let mut r = pal(108005);
    r.companion.accept(ContractId(10800502));
    field(&mut r, 0, 100402, 3);
    let unit = field(&mut r, 1, 111202, 1);
    let promotion = BattlePromotion {
        unit,
        stars: 3,
        power: 0,
    };
    r.contract_attempt(None, &[promotion]);
    r.contract_attempt(None, &[]);
    r.contract_battle(BattleOutcome::Win);
    assert!(!complete(&r));
    r.contract_attempt(None, &[promotion]);
    r.contract_battle(BattleOutcome::Win);
    assert!(complete(&r));
}

#[test]
fn three_star_spotlight_and_restart_require_successful_report() {
    let mut r = pal(108004);
    r.companion.accept(ContractId(10800402));
    r.enable_spotlights(SpotlightRules::default());
    let moon = r.catalog().s2_trait(100302).unwrap();
    for (i, role) in [100402, 111202, 120402, 121002, 122202]
        .into_iter()
        .enumerate()
    {
        let u = field(&mut r, i, role, if i == 0 { 3 } else { 1 });
        r.add_extra_trait(r.unit(u).character, moon);
    }
    r.enable_moon_game(crate::traits::MoonRoute::Calling);
    let unit = r.board.field()[0].unwrap();
    let mut g = MatchSession::new(r, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    for action in [
        Action::Offer(Offer::Spotlights {
            mode: SpotlightMode::Moon,
            options: [100100, 100400].map(|id| SpotlightOption::s2(id).unwrap()),
        }),
        Action::ChooseSpotlight { index: 0, unit },
    ] {
        g.step(g.decision().0, action, |_| 0).unwrap();
    }
    let ActionResult::Battle(first) = g
        .step(g.decision().0, Action::Start { seed: 2 }, |_| 0)
        .unwrap()
    else {
        panic!()
    };
    let ActionResult::Battle(last) = g.step(g.decision().0, Action::Restart, |_| 0).unwrap() else {
        panic!()
    };
    assert!(!complete(g.session().run()));
    for attempt in [first.id, last.id] {
        let mut drops = Vec::new();
        let test = g.step(
            g.decision().0,
            Action::Finish {
                attempt,
                result: NodeResult::Win,
                progress: 100.,
                report: BattleReport::default(),
                drops: &mut drops,
            },
            |_| 0,
        );
        if attempt == first.id {
            assert!(test.is_err());
            assert!(!complete(g.session().run()));
        } else {
            test.unwrap();
            assert!(complete(g.session().run()));
        }
    }
}
