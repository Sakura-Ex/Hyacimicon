use super::*;

#[test]
fn excess_luck_converts_to_damage() {
    let (run, _) = selected(254101);
    let b = run.investment_bonuses();
    assert_eq!(b.lucky_chance, 12);
    assert_eq!(b.excess_lucky_damage(100.), 0.);
    assert_eq!(b.excess_lucky_damage(112.5), 37.5);
}

#[test]
fn execution_threshold_excludes_the_boundary() {
    let (run, _) = selected(253301);
    let b = run.investment_bonuses();
    assert!(b.should_execute(159, 1000));
    assert!(!b.should_execute(160, 1000) && !b.should_execute(0, 1000));
    let max = u64::MAX / 100 * 100;
    assert!(!b.should_execute(max / 100 * 16, max));
    assert!(b.should_execute(max / 100 * 16 - 1, max));
}

#[test]
fn hammer_distinguishes_boss_and_regular_targets() {
    let (run, _) = selected(351901);
    use crate::route::session::WaveTarget;
    let b = run.investment_bonuses();
    let normal = WaveTarget {
        current_hp: 30.,
        max_hp: 500.,
        boss: false,
    };
    let boss = WaveTarget {
        current_hp: 60.,
        max_hp: 100.,
        boss: true,
    };
    assert_eq!(b.hammer_strike(100., &[normal, boss]), Some((1, 50.)));
    assert_eq!(b.hammer_strike(100., &[normal]), Some((0, 999999.)));
}

#[test]
fn front_row_eidolons_follow_position() {
    let (mut run, _) = selected(253101);
    use crate::Position::Field;
    let unit = run.board.field()[0].unwrap();
    let front = run.member_investment_bonuses(unit).unwrap();
    assert_eq!(
        (front.effective_eidolon(3), front.effective_eidolon(6)),
        (4, 6)
    );
    run.swap_positions(Field(0), Field(4)).unwrap();
    assert_eq!(
        run.member_investment_bonuses(unit).unwrap().eidolon_bonus,
        0
    );
    assert_eq!(run.unit(unit).stars, 1);
}

#[test]
fn entry_luck_uses_the_battle_context() {
    let (run, _) = selected(151201);
    let b = run.investment_bonuses();
    assert_eq!(b.lucky_damage_on_entry(Default::default(), 0.), 25);
}

#[test]
fn speed_boost_selects_the_next_eligible_ally() {
    let (run, _) = selected(351101);
    let b = run.investment_bonuses();
    let (target, boost) = b
        .next_speed_boost(0., &[90., 110.], &[], |_| panic!())
        .unwrap();
    assert_eq!(
        (
            target,
            boost.speed,
            boost.lucky_chance,
            b.entry.boost_interval
        ),
        (1, 8, 12, 20)
    );
}

#[test]
fn team_power_survives_node_entry() {
    let (mut run, _) = selected(351301);
    assert_eq!(run.investment_bonuses().team_power, 15);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.investment_bonuses().team_power, 19);
}

#[test]
fn damage_reduction_applies_to_the_final_amount() {
    let (run, _) = selected(351601);
    let b = run.investment_bonuses();
    assert_eq!(b.damage_reduction.percent(), 33.);
    assert_eq!(b.damage_with_reduction(0., 48.5), 48.5);
}

#[test]
fn lucky_dodge_uses_its_own_damage_multiplier() {
    let (run, _) = selected(351701);
    let b = run.investment_bonuses();
    assert_eq!(b.lucky_chance, 25);
    assert_eq!(b.damage_after_lucky_dodge(500., 25., || 0.074), 1.);
    assert_eq!(b.damage_after_lucky_dodge(500., 25., || 0.075), 500.);
}

#[test]
fn npc_count_changes_the_team_bonus() {
    let (mut run, _) = selected(351801);
    run.add_npc(4, [Some(355100402), None, None]);
    let b = run.investment_bonuses();
    assert_eq!((b.damage, b.damage_reduction.percent()), (5, 3.));
}

#[test]
fn entry_damage_reads_the_signed_member() {
    let (run, _) = selected(350101);
    let bonus = run.investment_bonuses();
    let member = crate::route::session::MemberBonuses {
        lucky_chance: 5,
        ..Default::default()
    };
    assert_eq!(bonus.lucky_chance, 25);
    assert_eq!(bonus.lucky_damage_on_entry(member, 69.9), 0);
    assert_eq!(bonus.lucky_damage_on_entry(member, 70.), 60);
}

#[test]
fn kill_energy_and_recruits_match_the_selected_variant() {
    for number in 350401..=350403 {
        let (run, _) = selected(number);
        use crate::{
            board::BenchOccupant,
            items::EquipmentBoxKind::{Advanced, Basic},
        };
        let bonus = run.investment_bonuses();
        assert_eq!(bonus.energy_on_kill(120., false), 30.);
        assert_eq!(bonus.energy_on_kill(120., true), 90.);
        let boxes = run
            .board
            .bench()
            .iter()
            .flatten()
            .filter_map(|slot| match slot {
                BenchOccupant::Box(b) => Some(b.kind),
                _ => None,
            });
        let expected = match number {
            350402 => Some(Basic),
            350403 => Some(Advanced),
            _ => None,
        };
        assert!(boxes.eq(expected));
    }
}

#[test]
fn leader_damage_uses_current_power() {
    let (run, _) = selected(350501);
    let bonus = run.investment_bonuses();
    assert_eq!(bonus.power_at(100., true), 70);
    assert_eq!(bonus.leader_true_damage(true, 1200.), 0.);
    assert_eq!(bonus.leader_true_damage(false, 1200.), 12.);
}
