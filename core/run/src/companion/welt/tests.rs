use super::*;
use crate::{
    Position::{Bench, Field},
    Unit,
    companion::CompanionRoll,
    items::EquipmentBoxKind,
    route::{NodeResult, ROUTE, RouteProgress, session::MatchSession},
    simulation::s2_fixture,
};

fn start(effect: u32) -> RunState {
    let mut run = s2_fixture();
    run.companion
        .init(CompanionRoll::fixture(effect).select(false));
    run.start_welt(&mut |_| 0);
    run
}

#[test]
fn singularity_tracks_its_instance_during_battle_retries_and_equipment_moves() {
    let mut r = start(105001);
    let piece = r.singularity().unwrap();
    assert_eq!(piece.bonus_percent, 10);
    let ch = r.catalog().s2_character(100402).unwrap();
    let unit = r.grant_reward_unit(Unit {
        character: ch,
        stars: 1,
    });
    r.settle_singularity(BattleOutcome::Perfect);
    assert_eq!(r.singularity(), Some(piece));
    assert!(r.equip_from_bag(piece.instance, unit));
    r.settle_singularity(BattleOutcome::Perfect);
    assert_eq!(r.battle_singularity(), None);
    r.swap_positions(Bench(0), Field(0)).unwrap();
    let mut g = MatchSession::new(r, RouteProgress::default()).unwrap();
    let stale = g.start_battle(|| 15).unwrap();
    assert_eq!(g.battle_input(stale.id).unwrap().singularity, Some(piece));
    let second = g.restart_battle().unwrap();
    g.leave_battle().unwrap();
    let last = g.reenter_battle(|| 16).unwrap();
    for id in [stale.id, second.id] {
        assert!(
            g.finish_battle(id, NodeResult::Win, 100., &mut vec![], |_| panic!())
                .is_err()
        );
    }
    let input = g.battle_input(last.id).unwrap();
    assert_eq!(input.singularity, Some(piece));
    assert_eq!(
        input.roster.members[0].equipment[0].definition_id,
        SINGULARITY
    );
    g.finish_battle(last.id, NodeResult::Win, 100., &mut vec![], |_| 0)
        .unwrap();
    let r = g.preparation().unwrap();
    assert_eq!(r.singularity().unwrap().bonus_percent, 12);
    for (outcome, expected) in [
        (BattleOutcome::Win, 12),
        (BattleOutcome::Loss, 7),
        (BattleOutcome::Loss, 2),
        (BattleOutcome::Loss, 0),
    ] {
        r.settle_singularity(outcome);
        assert_eq!(r.singularity().unwrap().bonus_percent, expected);
    }
    r.swap_positions(Field(0), Bench(0)).unwrap();
    r.settle_singularity(BattleOutcome::Perfect);
    assert_eq!(r.singularity().unwrap().bonus_percent, 0);
    r.remove_equipment(0);
    assert_eq!(r.singularity(), None);
}

#[test]
fn turbulence_marks_a_slot_not_a_unit_and_exchanges_stock_at_the_same_cost() {
    let mut r = start(105002);
    let first = r.catalog().character_id(2, 1);
    let second = r.catalog().character_id(3, 1);
    let target = r.catalog().character_id(3, 0);
    let copies = |r: &RunState, ch| r.card_pool().unwrap().remaining(ch);
    let before = (copies(&r, second), copies(&r, target));
    let a = r.grant_reward_unit(Unit {
        character: first,
        stars: 1,
    });
    let b = r.grant_reward_unit(Unit {
        character: second,
        stars: 2,
    });
    r.swap_positions(Bench(0), Bench(1)).unwrap();
    assert_eq!(r.companion.turbulent_bench(), Some(0));
    let size = r.board.bench().len();
    r.enter_companion(ROUTE[1], &mut |n| if n == size { n - 1 } else { 0 });
    assert_eq!(r.companion.turbulent_bench(), Some(size - 1));
    assert_eq!(r.board.unit_at(Bench(0)), Some(b));
    assert_eq!(r.unit(b).character, target);
    assert_eq!(r.unit(b).stars, 2);
    assert_eq!(r.unit(a).character, first);
    assert_eq!(
        (copies(&r, second), copies(&r, target)),
        (before.0, before.1 - 3)
    );
    r.enter_companion(ROUTE[2], &mut |_| 0);
    assert_eq!(r.unit(b).character, target);
}

#[test]
fn boxes_and_empty_slots_survive_while_eligible_copies_merge() {
    let mut r = start(105002);
    r.enter_companion(ROUTE[1], &mut |_| 0);
    assert_eq!(r.board.bench()[0], None);
    r.grant_reward_box(EquipmentBoxKind::Basic);
    let before = r.board.bench()[0];
    assert!(before.is_some());
    r.enter_companion(ROUTE[2], &mut |_| 0);
    assert_eq!(r.board.bench()[0], before);
    let mut r = start(105002);
    let a = r.catalog().character_id(2, 1);
    let b = r.catalog().character_id(2, 0);
    for ch in [a, b, b] {
        r.grant_reward_character(ch);
    }
    r.enter_companion(ROUTE[1], &mut |_| 0);
    let units: Vec<_> = r
        .board
        .bench()
        .iter()
        .filter_map(|b| b.and_then(|v| v.unit()))
        .collect();
    assert_eq!(units.len(), 1);
    assert_eq!(
        *r.unit(units[0]),
        Unit {
            character: b,
            stars: 2
        }
    );
}

#[test]
fn only_robot_variant_has_a_battle_action_and_the_others_deliver_cards() {
    for (effect, npc) in [(105005, 204), (105006, 202), (105007, 203)] {
        let mut r = start(effect);
        let member = r.catalog().s2_character(100402).unwrap();
        r.grant_reward_character(member);
        r.swap_positions(Bench(0), Field(0)).unwrap();
        r.enter_companion(ROUTE[3], &mut |_| 0);
        assert_eq!(
            r.board.bench().iter().flatten().count(),
            usize::from(effect != 105005)
        );
        let mut g = MatchSession::new(r, RouteProgress::default()).unwrap();
        let start = g.start_battle(|| 8).unwrap();
        let input = g.battle_input(start.id).unwrap();
        assert_eq!(input.roster.npcs.len(), 1);
        let support = input.roster.npcs[0];
        assert!(support.field >= crate::board::FRONT_SLOTS);
        assert_eq!(support.npc_id, npc);
        assert_eq!(
            support.robot_support(),
            (npc == 204).then_some(RobotSupport {
                speed: 150,
                fire_damage_percent: 400
            })
        );
    }
}
