use super::*;

#[test]
fn participating_units_stay_on_the_field_and_keep_growing() {
    let (mut run, _) = selected(253901);
    use crate::{
        Position::{Bench, Field},
        board::PositionError::MovementLocked,
    };
    let first = run.board.front()[0].unwrap();
    let ch = run.unit(first).character;
    assert!(run.can_sell_unit(first));
    run.finish_member_battle(true, false, &mut |_| 0);
    assert!(run.effects.is_retained(first));
    assert_eq!(run.sell_unit(first), 0);
    assert_eq!(run.set_position(Field(0), None), Err(MovementLocked));
    assert_eq!(run.swap_positions(Bench(0), Field(0)), Err(MovementLocked));
    run.swap_positions(Field(0), Field(1)).unwrap();
    run.grant_reward_character(ch);
    let copy = run.board.bench()[0].unwrap().unit().unwrap();
    assert!(run.can_sell_unit(copy));
    assert_eq!(run.swap_positions(Field(1), Bench(0)), Err(MovementLocked));
    run.grant_reward_character(ch);
    assert_eq!(run.unit(first).stars, 2);
    assert!(!run.can_sell_unit(first));
    for expected in [0, 5, 10] {
        let bonus = run.investment_bonuses();
        assert_eq!((bonus.hp, bonus.team_power), (expected, expected));
        run.enter_investment_node(&mut |_| 0);
    }
}

#[test]
fn high_cost_recruits_arrive_on_scheduled_entries() {
    let (mut run, mut route) = selected(305101);
    let copies = |run: &RunState| {
        run.units()
            .filter(|(_, u)| run.character_cost(u.character) == 4)
            .map(|(_, u)| u.copies())
            .sum::<u32>()
    };
    assert_eq!(copies(&run), 3);
    run.enter_investment_node(&mut |_| 0);
    assert_eq!(copies(&run), 3);
    route.index = crate::route::ROUTE.len() - 1;
    route.apply_entry(&mut run, |_| 0);
    assert_eq!(copies(&run), 9);
}

#[test]
fn projectors_and_team_bonuses_depend_on_the_selected_cost() {
    for number in [104301, 254001] {
        let (mut run, _) = selected(number);
        use crate::{Position::Field, items::ProjectorKind::Intern};
        let interns = number == 104301;
        let cost = if interns { 1 } else { 5 };
        assert!(run.set_shop_progress(5, 0));
        let ch = run.catalog().character_id(cost, 0);
        let unit = crate::tests::place_unit(&mut run, Field(1), ch, 1);
        let b = run.member_investment_bonuses(unit).unwrap();
        assert_eq!((b.power, b.damage), if interns { (8, 0) } else { (15, 15) });
        assert_eq!(
            run.member_investment_bonuses(run.board.front()[0].unwrap())
                .unwrap()
                .power,
            0
        );
        for _ in 0..4 {
            assert_eq!(run.items.projector_uses(Intern), u32::from(interns));
            run.enter_investment_node(&mut |_| 0);
        }
        assert_eq!(
            (run.items.projector_uses(Intern), run.economy.experience()),
            if interns { (3, 0) } else { (0, 8) }
        );
    }
}

#[test]
fn refresh_credit_and_transformation_follow_the_current_lineup() {
    for number in [352101, 352102] {
        let (mut run, _) = selected(number);
        let (gold, rolls) = if number == 352101 { (10, 5) } else { (14, 7) };
        assert_eq!(
            (run.economy.coins(), run.free_shop_refreshes()),
            (100 + gold, rolls)
        );
        let original = run.catalog().character_id(2, 1);
        let a = run.grant_reward_unit(crate::Unit {
            character: original,
            stars: 2,
        });
        let b = run.grant_reward_unit(crate::Unit {
            character: original,
            stars: 2,
        });
        run.swap_positions(crate::Position::Bench(1), crate::Position::Bench(6))
            .unwrap();
        run.enter_investment_node(&mut |_| 0);
        assert_ne!(run.unit(a).character, original);
        assert_eq!(
            (run.character_cost(run.unit(a).character), run.unit(a).stars),
            (2, 2)
        );
        assert_eq!(run.unit(b).character, original);
    }
}

#[test]
fn four_star_promotion_pays_the_projector_bonus() {
    let (mut run, _) = selected(104001);
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        1
    );
    let character = run.catalog().character_id(2, 1);
    for stars in [3, 3, 2, 2, 2] {
        run.grant_reward_unit(crate::Unit { character, stars });
    }
    assert_eq!(run.economy.coins(), 105);
    assert!(
        run.units()
            .any(|(_, u)| u.character == character && u.stars == 4)
    );
}

#[test]
fn recruit_value_scales_with_the_first_eligible_plane() {
    let baseline = catalog_state();
    for number in 204801..=204803 {
        let id = InvestmentId::from_id(number).unwrap();
        let plane = first_plane(id);
        let (run, _) = select_first(baseline.clone(), id);
        let value = |r: &RunState| {
            r.units()
                .map(|(_, u)| u.copies() * u32::from(r.character_cost(u.character)))
                .sum::<u32>()
        };
        assert_eq!(
            value(&run) - value(&baseline),
            [12, 18, 26][usize::from(plane - 1)]
        );
    }
}

#[test]
fn post_battle_recruit_roll_selects_the_cost_before_the_character() {
    let (run, _) = selected(204901);
    for (roll, expected) in [(0, 2), (1, 1)] {
        let mut r = run.clone();
        let mut bounds = Vec::new();
        r.recruit_after_battle(&mut |bound| {
            bounds.push(bound);
            roll
        });
        assert_eq!(bounds, [2, run.recruitable(expected, 1).count()]);
        let id = r.board.bench()[0].unwrap().unit().unwrap();
        assert_eq!(r.character_cost(r.unit(id).character), expected);
    }
}

#[test]
fn network_progress_counts_real_members() {
    let (mut run, _) = selected(340301);
    assert!(run.set_shop_progress(4, 0));
    let first = run.unit(run.board.front()[0].unwrap()).character;
    let other = run.catalog().character_id(2, 1);
    crate::tests::place_unit(&mut run, crate::Position::Field(1), other, 1);
    for number in [100102, 100402, 100502] {
        let group = run.catalog().s2_trait(number).unwrap();
        for ch in [first, other] {
            run.add_extra_trait(ch, group);
        }
    }
    assert_eq!(run.network_progress(), Some((3, 2)));
    run.record_battle_goals(&mut |_| 0);
    assert_eq!(run.network_progress(), Some((3, 3)));
    assert_eq!(run.crystals.next_investment().unwrap().orb_id, Some(121012));
}

#[test]
fn extra_recruits_arrive_as_a_batch() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(240301).unwrap();
    let (mut run, _) = select_first(baseline.clone(), id);
    let before = baseline.units().count();
    assert_eq!(run.units().count(), before + 3);
    for _ in 0..3 {
        run.enter_investment_node(&mut |_| 0);
    }
    assert_eq!(run.units().count(), before + 7);
}

#[test]
fn recurring_recruits_follow_the_required_cost() {
    let (mut run, _) = selected(304901);
    run.enter_investment_node(&mut |_| 0);
    assert_eq!(
        run.units()
            .filter(|(_, u)| run.character_cost(u.character) == 3)
            .count(),
        2
    );
}

#[test]
fn recruits_cover_the_entire_cost_pool() {
    let (run, _) = selected(203601);
    let mut recruited = run
        .board
        .bench()
        .iter()
        .chain(run.board.overflow())
        .flatten()
        .filter_map(|v| v.unit())
        .map(|unit| run.unit(unit).character)
        .collect::<Vec<_>>();
    for character in run.characters_at_cost(2) {
        let index = recruited.iter().position(|&id| id == character).unwrap();
        recruited.swap_remove(index);
    }
    assert!(recruited.is_empty());
}

#[test]
fn supply_group_count_and_duration_depend_on_the_contract() {
    for number in [131001, 203501] {
        let (mut run, _) = selected(number);
        assert_eq!(
            (
                run.effects.supply_group_count(false),
                run.effects.supply_group_count(true)
            ),
            (2, 3)
        );
        let rounds = if number == 131001 { 1 } else { 2 };
        for remaining in (1..=rounds).rev() {
            assert_eq!(run.effects.remaining_full_supplies(), remaining);
            run.finish_supply();
        }
        assert_eq!(run.effects.remaining_full_supplies(), 0);
        assert_eq!(run.effects.supply_group_count(true), 3);
    }
}

#[test]
fn gem_choice_grants_the_expected_color_and_recruits() {
    for number in [231201, 231301] {
        let (mut run, _) = selected(number);
        let expected = if number == 231201 { 350601 } else { 350602 };
        assert_eq!(run.items.equipment()[0].definition_id, expected);
        for boxes in [0, 0, 1, 1] {
            run.enter_investment_node(&mut |_| panic!());
            assert_eq!(run.board.bench().iter().flatten().count(), boxes);
        }
    }
}

#[test]
fn suppression_pauses_recurring_recruits() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(302601).unwrap();
    let (mut run, _) = select_first(baseline.clone(), id);
    let recruit = run.effects.recurring_recruits()[0];
    assert_eq!(run.character_cost(recruit), 2);
    let copies = |run: &RunState| {
        run.units()
            .filter(|(_, u)| u.character == recruit)
            .map(|(_, u)| u.copies())
            .sum::<u32>()
    };
    let before = copies(&baseline);
    assert_eq!(copies(&run), before + 3);
    let handle = run.effects.records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    run.finish_supply();
    run.grant_entry_recruits();
    assert_eq!(copies(&run), before + 3);
    assert!(run.effects.recurring_recruits().is_empty());
    assert!(run.set_effect_active(handle, true));
    assert_eq!(run.effects.recurring_recruits(), &[recruit]);
    assert_eq!(copies(&run), before + 3);
    run.finish_supply();
    run.grant_entry_recruits();
    assert_eq!(copies(&run), before + 6);
}

#[test]
fn refresh_limits_the_tier_of_offered_characters() {
    let (mut run, _) = selected(303101);
    let ch = run.catalog().character_id(2, 1);
    run.grant_reward_character(ch);
    for _ in 0..3 {
        run.refresh_shop(|_| 0);
    }
    assert!(
        run.shop
            .offers()
            .iter()
            .flatten()
            .all(|&ch| run.character_cost(ch) == 1)
    );
    run.refresh_shop(|_| 0);
    assert_eq!(run.shop.offers().iter().flatten().count(), 5);
    assert!(
        run.shop
            .offers()
            .iter()
            .flatten()
            .all(|&ch| run.character_cost(ch) == 2)
    );
}
