use super::*;
use crate::route::session::Reroll;
use crate::{
    Layout,
    Position::*,
    Unit,
    board::CharacterSpec,
    route::{NodeResult, session::MatchSession},
    traits::TraitKind,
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
    assert!(run.traits.open_recruitment(|_| unreachable!()).is_none());
    run.add_extra_trait(character, id);
    let first = run.traits.open_recruitment(|_| 0).unwrap();
    assert_eq!(
        first.choices.map(|o| o.chimera().unwrap().index()),
        [0, 1, 2]
    );
    assert!(!first.can_refresh);
    assert!(run.traits.refresh_recruitment(|_| unreachable!()).is_none());
    assert!(!run.recruit_chimera(ChimeraId(3)));
    run.enter_garden_node();
    run.remove_extra_trait(character, id);
    run.enter_garden_node();
    assert!(!run.choose_recruitment(first.choices[0]));
    assert_eq!(run.traits.garden().unwrap().energy(), 1);
    run.add_extra_trait(character, id);
    assert_eq!(run.traits.open_recruitment(|_| unreachable!()), Some(first));
    assert!(run.choose_recruitment(first.choices[0]));
    assert!(!run.choose_recruitment(first.choices[0]));
    assert_eq!(run.traits.garden().unwrap().pending(), 0);
}

#[test]
fn expanded_pool_and_one_refresh_per_choice() {
    let (mut run, _) = fielded(5);
    assert_eq!(run.traits.garden().unwrap().pending(), 2);
    let first = run.traits.open_recruitment(|_| 0).unwrap();
    assert!(first.can_refresh);
    let next = run.traits.refresh_recruitment(|n| n - 1).unwrap();
    assert_eq!(
        next.choices.map(|o| o.chimera().unwrap().index()),
        [3, 2, 1]
    );
    assert!(!run.choose_recruitment(first.choices[0]));
    assert_eq!(run.traits.garden().unwrap().offer(), Some(next));
    assert!(run.traits.refresh_recruitment(|_| unreachable!()).is_none());
    assert!(run.choose_recruitment(next.choices[0]));
    assert!(run.traits.open_recruitment(|_| 0).unwrap().can_refresh);
}

#[test]
fn all_gather_once_and_only_exclusives_merge_up_to_three_stars() {
    let (mut run, _) = fielded(10);
    run.swap_positions(Field(9), Bench(0)).unwrap();
    run.swap_positions(Bench(0), Field(9)).unwrap();
    assert_eq!(run.traits.garden().unwrap().pending(), 4);
    assert_eq!(run.traits.garden().unwrap().residents().len(), 4);
    for choice in [0, 0, 0, 1] {
        let options = run.traits.open_recruitment(|_| 0).unwrap();
        assert!(run.choose_recruitment(options.choices[choice]));
    }
    for _ in 0..4 {
        run.enter_garden_node();
        run.enter_garden_node();
        let options = run.traits.open_recruitment(|_| 0).unwrap();
        assert!(run.choose_recruitment(options.choices[0]));
    }
    let residents = run.traits.garden().unwrap().residents();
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
    for (n, cost, free) in [(3, 4, 1), (5, 3, 2), (7, 2, 3), (10, 1, 4)] {
        let (mut run, _) = fielded(n);
        for _ in 1..cost {
            run.enter_garden_node();
        }
        assert_eq!(run.traits.garden().unwrap().pending(), free);
        run.enter_garden_node();
        assert_eq!(run.traits.garden().unwrap().pending(), free + 1);
        assert_eq!(run.traits.garden().unwrap().energy(), 0);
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
    assert_eq!(run.traits.garden().unwrap().energy(), 2);
    assert_eq!(run.traits.garden().unwrap().pending(), 4);
}

#[test]
fn entry_grants_energy_before_investment_and_skips_supplies_and_retries() {
    let (catalog, _) = catalog();
    let lineup = std::array::from_fn(|i| {
        (
            catalog.character_id(1, i),
            if i == 3 { Bench(0) } else { Field(i) },
        )
    });
    let (run, route) = RunState::start_standard(LAYOUT, catalog.into(), 100, lineup, |_| 0);
    let mut game = MatchSession::new(run, route).unwrap();
    assert_eq!(game.run().traits.garden().unwrap().energy(), 1);
    for expected in [2, 3, 0, 0] {
        game.start_battle(|| 1).unwrap();
        let retry = game.restart_battle().unwrap();
        game.finish_battle(retry.id, NodeResult::Win, 100.0, &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(game.run().traits.garden().unwrap().energy(), expected);
        if game.route().stage() == crate::route::RouteStage::InvestmentChoice {
            game.complete_investment(|_| 0).unwrap();
            assert_eq!(game.run().traits.garden().unwrap().energy(), 3);
        }
    }
    assert_eq!(game.route().current().id, "1-5");
    assert_eq!(game.run().traits.garden().unwrap().pending(), 2);
}

fn give_items<const N: usize>(
    run: &mut RunState,
    items: [Consumable; N],
) -> [crate::items::ConsumableId; N] {
    let crystal = run.add_crystal(
        crate::items::CrystalQuality::Blue,
        items.map(crate::items::CrystalReward::Item),
    );
    run.open_crystal(crystal).unwrap();
    std::array::from_fn(|i| run.items.consumables()[i].id)
}

fn recruit_first(run: &mut RunState) -> Chimera {
    let id = run.traits.open_recruitment(|_| 0).unwrap().choices[0]
        .chimera()
        .unwrap();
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
    assert_eq!(run.traits.garden().unwrap().residents(), &[two, one]);
    assert!(!run.use_garden_item(second, two));
    assert!(run.use_garden_item(first, two));
    assert_eq!(run.traits.garden().unwrap().residents(), &[three]);
    assert!(run.use_garden_item(third, three));
    assert_eq!(run.traits.garden().unwrap().residents(), &[three, one]);
    assert!(run.items.consumables().is_empty());
}

#[test]
fn snack_promotes_selected_star_then_merges_with_matching_resident() {
    let (mut run, _) = fielded(7);
    let one = recruit_first(&mut run);
    let [upgrade, merge, spare] = give_items(&mut run, [Consumable::ChimeraSnack; 3]);
    assert!(run.use_garden_item(upgrade, one));
    let two = Chimera { stars: 2, ..one };
    assert_eq!(run.traits.garden().unwrap().residents(), &[two]);
    recruit_first(&mut run);
    let offer = run.traits.open_recruitment(|_| 0);
    assert!(run.use_garden_item(merge, one));
    let three = Chimera { stars: 3, ..one };
    assert!(!run.use_garden_item(spare, three));
    assert!(!run.use_garden_item(spare, one));
    let garden = run.traits.garden().unwrap();
    assert_eq!(garden.residents(), &[three]);
    assert_eq!(garden.pending(), 1);
    assert_eq!(garden.offer(), offer);
    assert_eq!(run.items.consumables().len(), 1);
    assert_eq!(run.items.consumables()[0].id, spare);
}

#[test]
fn s2_rotation_includes_projector_snack_and_coins_without_making_fake_residents() {
    use crate::route::session::{Action, Decision};
    let mut run = crate::simulation::s2_fixture();
    let trait_id = run.catalog().s2_trait(100202).unwrap();
    for i in 0..5 {
        let character = run.catalog().character_id(1, i);
        run.add_extra_trait(character, trait_id);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
        if i == 2 {
            let offer = run.traits.open_recruitment(|n| n - 1).unwrap();
            assert!(!offer.can_refresh);
            assert!(offer.choices.iter().all(|o| o.chimera().is_some()));
            assert!(!run.choose_recruitment(RecruitmentChoice::Coins(3)));
            assert!(run.recruit_chimera(offer.choices[0].chimera().unwrap()));
        }
    }
    let mut game = MatchSession::new(run, Default::default())
        .unwrap()
        .into_decisions(|_| 0);
    let (id, Decision::Chimeras(before)) = game.decision() else {
        panic!()
    };
    assert!(before.can_refresh);
    game.step(id, Action::Reroll(Reroll::Chimeras), |n| n - 1)
        .unwrap();
    let (id, Decision::Chimeras(offer)) = game.decision() else {
        panic!()
    };
    assert_eq!(
        offer.choices,
        [
            RecruitmentChoice::Coins(3),
            RecruitmentChoice::Snack,
            RecruitmentChoice::Projector
        ]
    );
    assert!(!offer.can_refresh);
    assert!(game.step(id, Action::Choose(3), |_| panic!()).is_err());
    let gold = game.session().run().economy.coins();
    for i in 0..3 {
        let mut fork = game.clone();
        fork.step(fork.decision().0, Action::Choose(i), |_| 0)
            .unwrap();
        let r = fork.session().run();
        assert_eq!(r.traits.garden().unwrap().pending(), 0);
        assert_eq!(r.traits.garden().unwrap().residents().len(), 1);
        assert_eq!(r.economy.coins(), gold + if i == 0 { 3 } else { 0 });
        if i > 0 {
            assert_eq!(
                r.items.consumables().last().unwrap().kind,
                if i == 1 {
                    Consumable::ChimeraSnack
                } else {
                    Consumable::ChimeraProjector
                }
            );
        }
    }
    assert_eq!(game.decision().1, Decision::Chimeras(offer));
}

#[test]
fn ordinary_absent_and_inactive_targets_preserve_bag_and_garden() {
    let (mut run, _) = fielded(5);
    let exclusive = recruit_first(&mut run);
    let id = run.traits.open_recruitment(|_| 0).unwrap().choices[1]
        .chimera()
        .unwrap();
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
    let before = run.items.consumables().to_vec();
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
    assert_eq!(run.items.consumables(), before);
    assert_eq!(
        run.traits.garden().unwrap().residents(),
        &[exclusive, ordinary]
    );
    run.swap_positions(Bench(2), Field(2)).unwrap();
    assert!(run.use_garden_item(snack, exclusive));
    assert_eq!(run.items.consumables(), &[before[0], before[2]]);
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
        assert_eq!(run.traits.garden_lucky_hit_rate(), rate);
        assert_eq!(run.cipher_bonus_coins(), 0);
    }
    run.swap_positions(Field(2), Bench(0)).unwrap();
    assert_eq!(run.traits.garden_lucky_hit_rate(), 0.);
    run.swap_positions(Bench(0), Field(2)).unwrap();
    assert_eq!(run.traits.garden_lucky_hit_rate(), 0.3);
}

#[test]
fn full_garden_keeps_gather_and_recruitment_effects_separate() {
    use crate::{Health, generated_run_catalog as data, route::CompletedNode};
    let mut catalog =
        CharacterCatalog::new([10, 0, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    catalog
        .bind_s2_roles(&data::ROLES_BY_COST[0][..10])
        .unwrap();
    let id = catalog
        .define_s2_trait(100202, TraitKind::Faction, TIERS)
        .unwrap();
    for i in 0..10 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let (ids, kinds): (Vec<_>, Vec<_>) = data::CHIMERAS.iter().copied().unzip();
    assert!(catalog.set_garden(id, &kinds[..7], &kinds[7..]));
    assert!(catalog.bind_s2_chimeras(&ids));
    let mut run = RunState::empty(LAYOUT, catalog.into());
    run.set_health(Health {
        current: 70,
        maximum: 100,
    });
    run.set_coins(7);
    assert!(run.set_shop_progress(10, 0));
    let odds = *run.shop_cost_odds();
    for i in 0..10 {
        let character = run.catalog().character_id(1, i);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(i), Some(unit)).unwrap();
    }
    assert_eq!((run.health().current, run.economy.coins()), (70, 7));
    let squad = run.traits.battle_garden(&[]).unwrap();
    assert_eq!(squad.residents.len(), 14);
    assert_eq!((squad.speed, squad.damage_percent), (2120, 52000));
    assert_eq!(
        (squad.energy, squad.advance, squad.countdown_loss),
        (20, 100, 20)
    );
    assert_eq!(squad.bonuses_for(140502).skill_damage, 36);
    assert_eq!(squad.bonuses_for(140402).lucky_damage, 15);
    assert_eq!(
        squad.triggers_for(141002).next(),
        Some(ChimeraTrigger::UltimateEnergy(5))
    );
    assert_eq!(run.shop_cost_odds()[4], odds[4] + 3);
    assert_eq!(run.shop_cost_odds().iter().sum::<u8>(), 100);
    let mut income = run.clone();
    for _ in 0..14 {
        income.enter_garden_node();
    }
    assert_eq!(income.traits.garden().unwrap().promised_gold(), [(1, 99)]);
    assert_eq!(income.economy.coins(), 35);
    income.enter_garden_node();
    assert_eq!(income.economy.coins(), 136);
    income.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert_eq!(income.free_shop_refreshes(), 0);
    income.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
    assert_eq!(income.free_shop_refreshes(), 3);
    let recruit = |r: &mut RunState, number| {
        let i = ids.iter().position(|&n| n == number).unwrap();
        let chosen = r.traits.open_recruitment(|n| i % n).unwrap().choices[0]
            .chimera()
            .unwrap();
        assert!(r.recruit_chimera(chosen));
        assert!(!r.recruit_chimera(chosen));
    };
    let mut exchange = run.clone();
    exchange.set_coins(0);
    recruit(&mut exchange, 406);
    assert_eq!(
        (exchange.health().current, exchange.economy.coins()),
        (1, 70)
    );
    recruit(&mut run, 409);
    assert_eq!(run.economy.coins(), 63);
    assert!(run.traits.garden().unwrap().promised_gold().is_empty());
    assert_eq!(run.shop_cost_odds(), &odds);
    let released = run.traits.battle_garden(&[]).unwrap();
    assert_eq!((released.residents.len(), released.team.damage), (1, 140));
}
