use super::*;
use crate::{
    CharacterSpec, Layout, NodeResult, Position::*, TraitKind, Unit, session::MatchSession,
};
use ChimeraKind::*;

const LAYOUT: Layout = Layout {
    field: 10,
    bench: 9,
    offers: 0,
};

fn catalog() -> (CharacterCatalog, TraitId) {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 11],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let id = catalog.define_trait(TraitKind::Faction, TIERS);
    for i in 0..10 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let basic = [Exclusive, Ordinary, Exclusive];
    let other = catalog.define_trait(TraitKind::Style, [3, 5, 7, 9]);
    assert!(!catalog.set_garden(other, &basic, &[]));
    assert!(!catalog.set_garden(id, &basic[..2], &[]));
    assert!(catalog.set_garden(id, &basic, &[Ordinary]));
    assert!(!catalog.set_garden(id, &basic, &[]));
    (catalog, id)
}

fn fielded(n: usize) -> (RunState, TraitId) {
    let (catalog, id) = catalog();
    let mut run = RunState::empty(LAYOUT, catalog.into());
    assert!(run.set_shop_progress(10, 0));
    for i in 0..n {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    (run, id)
}

#[test]
fn first_activation_and_reactivation_keep_pending_choices() {
    let (mut run, id) = fielded(2);
    let character = run.catalog().character_id(1, 10);
    let unit = run.insert_unit(Unit {
        character,
        stars: 1,
    });
    run.set_position(Field(2), Some(unit)).unwrap();
    assert!(run.open_recruitment(|_| unreachable!()).is_none());
    run.add_extra_trait(character, id);
    let first = run.open_recruitment(|_| 0).unwrap();
    assert_eq!(first.choices.map(ChimeraId::index), [0, 1, 2]);
    assert!(!first.can_refresh);
    assert!(run.refresh_recruitment(|_| unreachable!()).is_none());
    assert!(!run.recruit_chimera(ChimeraId(3)));
    run.enter_garden_node();
    run.remove_extra_trait(character, id);
    run.enter_garden_node();
    assert!(!run.recruit_chimera(first.choices[0]));
    assert_eq!(run.garden().unwrap().energy(), 1);
    run.add_extra_trait(character, id);
    assert_eq!(run.open_recruitment(|_| unreachable!()), Some(first));
    assert!(run.recruit_chimera(first.choices[0]));
    assert!(!run.recruit_chimera(first.choices[0]));
    assert_eq!(run.garden().unwrap().pending(), 0);
}

#[test]
fn expanded_pool_and_one_refresh_per_choice() {
    let (mut run, _) = fielded(5);
    assert_eq!(run.garden().unwrap().pending(), 2);
    let first = run.open_recruitment(|_| 0).unwrap();
    assert!(first.can_refresh);
    let next = run.refresh_recruitment(|n| n - 1).unwrap();
    assert_eq!(next.choices.map(ChimeraId::index), [3, 2, 1]);
    assert!(!run.recruit_chimera(first.choices[0]));
    assert_eq!(run.garden().unwrap().offer(), Some(next));
    assert!(run.refresh_recruitment(|_| unreachable!()).is_none());
    assert!(run.recruit_chimera(next.choices[0]));
    assert!(run.open_recruitment(|_| 0).unwrap().can_refresh);
}

#[test]
fn all_gather_once_and_only_exclusives_merge_up_to_three_stars() {
    let (mut run, _) = fielded(10);
    run.swap_positions(Field(9), Bench(0)).unwrap();
    run.swap_positions(Bench(0), Field(9)).unwrap();
    assert_eq!(run.garden().unwrap().pending(), 4);
    assert_eq!(run.garden().unwrap().residents().len(), 4);
    for choice in [0, 0, 0, 1] {
        let options = run.open_recruitment(|_| 0).unwrap();
        assert!(run.recruit_chimera(options.choices[choice]));
    }
    for _ in 0..4 {
        run.enter_garden_node();
        run.enter_garden_node();
        let options = run.open_recruitment(|_| 0).unwrap();
        assert!(run.recruit_chimera(options.choices[0]));
    }
    let residents = run.garden().unwrap().residents();
    assert_eq!(
        residents
            .iter()
            .filter(|c| c.id.index() == 0 && c.stars == 3)
            .count(),
        2
    );
    assert_eq!(
        residents
            .iter()
            .filter(|c| c.id.index() == 1 && c.stars == 1)
            .count(),
        2
    );
    assert_eq!(residents.len(), 6);
}

#[test]
fn energy_cost_changes_once_per_entry_and_keeps_surplus() {
    for (n, cost, free) in [(3, 4, 1), (5, 3, 2), (7, 2, 3), (10, 2, 4)] {
        let (mut run, _) = fielded(n);
        for _ in 1..cost {
            run.enter_garden_node();
        }
        assert_eq!(run.garden().unwrap().pending(), free);
        run.enter_garden_node();
        assert_eq!(run.garden().unwrap().pending(), free + 1);
        assert_eq!(run.garden().unwrap().energy(), 0);
    }
    let (mut run, _) = fielded(7);
    for i in 3..7 {
        run.swap_positions(Field(i), Bench(i)).unwrap();
    }
    for _ in 0..3 {
        run.enter_garden_node();
    }
    for i in 3..7 {
        run.swap_positions(Bench(i), Field(i)).unwrap();
    }
    run.enter_garden_node();
    assert_eq!(run.garden().unwrap().energy(), 2);
    assert_eq!(run.garden().unwrap().pending(), 4);
}

#[test]
fn opening_counts_once_and_supply_investment_and_retries_grant_no_energy() {
    let (catalog, _) = catalog();
    let lineup = std::array::from_fn(|i| {
        (
            catalog.character_id(1, i),
            if i == 3 { Bench(0) } else { Field(i) },
        )
    });
    let (run, route) = RunState::start_standard(LAYOUT, catalog.into(), 100, lineup, |_| 0);
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(game.run().garden().unwrap().energy(), 1);
    for expected in [2, 2, 0, 0] {
        game.start_battle(|| 1).unwrap();
        let retry = game.restart_battle().unwrap();
        game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().garden().unwrap().energy(), expected);
        if game.route().stage() == crate::route::RouteStage::InvestmentChoice {
            game.complete_investment(|_| 0).unwrap();
            assert_eq!(game.run().garden().unwrap().energy(), 3);
        }
    }
    assert_eq!(game.route().current().id, "1-5");
    assert_eq!(game.run().garden().unwrap().pending(), 2);
}

fn give_items<const N: usize>(
    run: &mut RunState,
    items: [Consumable; N],
) -> [crate::ConsumableId; N] {
    let crystal = run.add_crystal(
        crate::CrystalQuality::Blue,
        items.map(crate::CrystalReward::Item),
    );
    run.open_crystal(crystal).unwrap();
    std::array::from_fn(|i| run.consumables()[i].id)
}

fn recruit_first(run: &mut RunState) -> Chimera {
    let id = run.open_recruitment(|_| 0).unwrap().choices[0];
    assert!(run.recruit_chimera(id));
    Chimera { id, stars: 1 }
}

#[test]
fn projector_copies_one_star_and_chains_promotions() {
    let (mut run, _) = fielded(5);
    let one = recruit_first(&mut run);
    recruit_first(&mut run);
    let two = Chimera { stars: 2, ..one };
    let three = Chimera { stars: 3, ..one };
    let [first, second, third] = give_items(&mut run, [Consumable::ChimeraProjector; 3]);
    assert!(run.use_garden_item(second, two));
    assert_eq!(run.garden().unwrap().residents(), &[two, one]);
    assert!(!run.use_garden_item(second, two));
    assert!(run.use_garden_item(first, two));
    assert_eq!(run.garden().unwrap().residents(), &[three]);
    assert!(run.use_garden_item(third, three));
    assert_eq!(run.garden().unwrap().residents(), &[three, one]);
    assert!(run.consumables().is_empty());
}

#[test]
fn snack_promotes_selected_star_then_merges_with_matching_resident() {
    let (mut run, _) = fielded(7);
    let one = recruit_first(&mut run);
    let [upgrade, merge, spare] = give_items(&mut run, [Consumable::ChimeraSnack; 3]);
    assert!(run.use_garden_item(upgrade, one));
    let two = Chimera { stars: 2, ..one };
    assert_eq!(run.garden().unwrap().residents(), &[two]);
    recruit_first(&mut run);
    let offer = run.open_recruitment(|_| 0);
    assert!(run.use_garden_item(merge, one));
    let three = Chimera { stars: 3, ..one };
    assert!(!run.use_garden_item(spare, three));
    assert!(!run.use_garden_item(spare, one));
    let garden = run.garden().unwrap();
    assert_eq!(garden.residents(), &[three]);
    assert_eq!(garden.pending(), 1);
    assert_eq!(garden.offer(), offer);
    assert_eq!(run.consumables().len(), 1);
    assert_eq!(run.consumables()[0].id, spare);
}

#[test]
fn ordinary_absent_and_inactive_targets_preserve_bag_and_garden() {
    let (mut run, _) = fielded(5);
    let exclusive = recruit_first(&mut run);
    let id = run.open_recruitment(|_| 0).unwrap().choices[1];
    assert!(run.recruit_chimera(id));
    let ordinary = Chimera { id, stars: 1 };
    let [projector, snack, wrench] = give_items(
        &mut run,
        [
            Consumable::ChimeraProjector,
            Consumable::ChimeraSnack,
            Consumable::PrecisionWrench,
        ],
    );
    let before = run.consumables().to_vec();
    assert!(!run.use_garden_item(wrench, exclusive));
    for item in [projector, snack] {
        assert!(!run.use_garden_item(item, ordinary));
        assert!(!run.use_garden_item(
            item,
            Chimera {
                id: ChimeraId(2),
                stars: 1
            }
        ));
    }
    for i in 2..5 {
        run.swap_positions(Field(i), Bench(i)).unwrap();
    }
    assert!(!run.use_garden_item(projector, exclusive));
    assert!(!run.use_garden_item(snack, exclusive));
    assert_eq!(run.consumables(), before);
    assert_eq!(run.garden().unwrap().residents(), &[exclusive, ordinary]);
    run.swap_positions(Bench(2), Field(2)).unwrap();
    assert!(run.use_garden_item(snack, exclusive));
    assert_eq!(run.consumables(), &[before[0], before[2]]);
}

#[test]
fn cat_thief_tracks_live_residents_after_merges_and_reactivation() {
    let (mut catalog, _) = catalog();
    assert!(catalog.bind_s2_chimeras(&[511, 303, 501, 307]));
    let mut run = RunState::empty(LAYOUT, catalog.into());
    assert!(run.set_shop_progress(10, 0));
    for i in 0..3 {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    for (qty, rate) in [(1, 0.1), (1, 0.2), (2, 0.3)] {
        for _ in 0..qty {
            run.traits.garden.as_mut().unwrap().grant(ChimeraId(0), 1);
        }
        assert_eq!(run.garden_lucky_hit_rate(), rate);
        assert_eq!(run.cipher_bonus_coins(), 0);
    }
    run.swap_positions(Field(2), Bench(0)).unwrap();
    assert_eq!(run.garden_lucky_hit_rate(), 0.);
    run.swap_positions(Bench(0), Field(2)).unwrap();
    assert_eq!(run.garden_lucky_hit_rate(), 0.3);
}
