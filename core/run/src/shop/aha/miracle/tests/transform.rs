use super::*;
use crate::{
    CardPool, CharacterCatalog, CharacterSpec, EquipmentLocation, Layout, MoonLordRules,
    Position::*, TraitKind, Unit, UnitId,
};

fn game() -> RunState {
    game_with_chance(0)
}

fn game_with_chance(chance: u8) -> RunState {
    let mut tiers = [2, 1, 1, 3, 1].map(|n| vec![CharacterSpec { max_stars: 3 }; n]);
    tiers[2][0].max_stars = 4;
    tiers[3][1].max_stars = 1;
    let mut catalog = CharacterCatalog::new(tiers);
    let aha = catalog.character_id(4, 0);
    let elation = catalog.define_trait(TraitKind::Style, [3, 5, 6, 8]);
    let moon = catalog.define_trait(TraitKind::Faction, [3, 5, 7, 9]);
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 1,
            offers: 5,
        },
        CardPool::new(catalog.into()),
    );
    let mut rules = MoonLordRules::new(aha, elation, moon);
    rules.miracle_chance = chance;
    assert!(run.enable_moon_lord(rules));
    assert!(run.set_shop_progress(10, 0));
    run.set_coins(10);
    let body = run.insert_unit(Unit {
        character: aha,
        stars: 1,
    });
    run.set_position(Field(0), Some(body)).unwrap();
    run
}

fn reserve(run: &mut RunState, cost: u8, stars: u8) -> UnitId {
    let character = run.catalog().character_id(cost, usize::from(cost == 4));
    let id = run.insert_unit(Unit { character, stars });
    let pos = run.board.reward_position();
    run.set_position(pos, Some(id)).unwrap();
    id
}

#[test]
fn single_changes_keep_stars_equipment_and_charge_the_correct_copies() {
    for (first, second) in [(330, 331), (430, 431)] {
        let mut run = game();
        let left = reserve(&mut run, 3, 1);
        let right = reserve(&mut run, 3, 2);
        let gear = run.add_equipment(123);
        assert!(run.equip_from_bag(gear, right));
        let three = run.unit(left).character;
        let four = run.catalog().character_id(4, 2);
        let five = run.catalog().character_id(5, 0);
        offer(&mut run, first);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.unit(left).character, three);
        assert_eq!(run.unit(right).character, four);
        assert_eq!(run.card_pool().unwrap().remaining(three), 17);
        assert_eq!(run.card_pool().unwrap().remaining(four), 7);
        buy(&mut run, second);
        assert_eq!(run.unit(right).character, five);
        assert_eq!(run.unit(right).stars, 2);
        assert_eq!(run.board.unit_at(Overflow(0)), Some(right));
        assert_eq!(
            run.equipment()[0].location,
            EquipmentLocation::Equipped {
                unit: right,
                slot: 0
            }
        );
        assert_eq!(run.card_pool().unwrap().remaining(four), 10);
        assert_eq!(run.card_pool().unwrap().remaining(five), 6);
        run.sell_unit(right);
        assert_eq!(run.card_pool().unwrap().remaining(five), 9);
    }
}

#[test]
fn upgrade_finishes_all_replacements_before_merging_and_skips_boxes_and_fives() {
    for (id, balance) in [(344, 0), (444, 1)] {
        let mut run = game();
        run.grant_reward_box(EquipmentBoxKind::Basic);
        let original = run.bench()[0];
        let a = reserve(&mut run, 1, 1);
        let b = reserve(&mut run, 2, 1);
        let c = reserve(&mut run, 2, 1);
        let d = reserve(&mut run, 5, 1);
        buy(&mut run, id);
        assert_eq!(run.bench()[0], original);
        assert_eq!(run.coins(), balance);
        for (unit, cost) in [(a, 2), (b, 3), (c, 3), (d, 5)] {
            assert_eq!(
                run.unit(unit).character,
                run.catalog().character_id(cost, 0)
            );
            assert_eq!(run.unit(unit).stars, 1);
        }
    }
}

#[test]
fn random_tier_then_character_keeps_stars_and_excludes_the_original() {
    for id in [343, 443] {
        let mut run = game();
        let unit = reserve(&mut run, 1, 2);
        let next = run.catalog().character_id(1, 1);
        offer(&mut run, id);
        run.buy_aha_offer(|n| {
            assert_eq!(n, 5);
            0
        })
        .unwrap();
        assert_eq!(run.unit(unit).character, next);
        assert_eq!(run.unit(unit).stars, 2);
        assert_eq!(run.card_pool().unwrap().remaining(next), 27);
        offer(&mut run, id);
        run.buy_aha_offer(|n| n - 1).unwrap();
        assert_eq!(run.character_cost(run.unit(unit).character), 5);
        assert_eq!(run.coins(), 10);
    }
}

#[test]
fn transformation_merges_onto_field_and_tracks_overdrawn_stock() {
    let mut run = game();
    let field = reserve(&mut run, 5, 1);
    run.swap_positions(Bench(0), Field(1)).unwrap();
    let five = run.unit(field).character;
    reserve(&mut run, 5, 1);
    let old = reserve(&mut run, 4, 1);
    let gear = run.add_equipment(77);
    assert!(run.equip_from_bag(gear, old));
    run.pool.as_mut().unwrap().reserve(five, 7);
    buy(&mut run, 331);
    assert_eq!(run.unit(field).stars, 2);
    assert_eq!(
        run.equipment()[0].location,
        EquipmentLocation::Equipped {
            unit: field,
            slot: 0
        }
    );
    assert!(!run.has_overflow_occupants());
    run.sell_unit(field);
    assert_eq!(run.card_pool().unwrap().remaining(five), 2);
}

#[test]
fn no_eligible_unit_keeps_the_shelf_gold_and_random_state() {
    let mut run = game();
    reserve(&mut run, 5, 1);
    for id in [330, 331, 344] {
        let product = offer(&mut run, id);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
        assert_eq!(run.coins(), 10);
    }
}

#[test]
fn high_star_sources_only_change_when_the_target_supports_their_stars() {
    let mut run = game();
    let three = run.catalog().character_id(3, 0);
    // 使用奖励规则在空池后继续获得角色，合成四星。
    for _ in 0..27 {
        run.grant_reward_character(three);
    }
    let id = run.board.unit_at(Bench(0)).unwrap();
    assert_eq!(run.unit(id).stars, 4);
    let product = offer(&mut run, 330);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCandidates)
    );
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(run.unit(id).character, three);
    assert_eq!(run.unit(id).stars, 4);
    run.sell_unit(id);
    let two = reserve(&mut run, 3, 2);
    buy(&mut run, 330);
    assert_eq!(run.unit(two).character, run.catalog().character_id(4, 2));
}

#[test]
fn replacing_the_aha_body_preserves_power_and_only_one_body_can_return() {
    let mut run = game();
    let body = run.field()[0].unwrap();
    let aha = run.unit(body).character;
    run.grant_reward_character(aha);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    buy(&mut run, 331);
    assert_eq!(run.character_cost(run.unit(body).character), 5);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 10);
    let next = reserve(&mut run, 3, 1);
    offer(&mut run, 330);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 3);
        0
    })
    .unwrap();
    assert_eq!(run.unit(next).character, aha);
    assert_eq!(run.moon_lord_progress().unwrap().power, 2);
    let other = reserve(&mut run, 3, 1);
    offer(&mut run, 330);
    run.buy_aha_offer(|n| {
        assert_eq!(n, 2);
        0
    })
    .unwrap();
    assert_ne!(run.unit(other).character, aha);
    assert_eq!(run.card_pool().unwrap().remaining(aha), 9);
    run.grant_reward_character(aha);
    assert_eq!(run.moon_lord_progress().unwrap().power, 3);
}

#[test]
fn pair_reuses_old_reservations_without_drawing_a_second_miracle() {
    for (id, coins) in [(304, 9), (404, 10)] {
        let mut run = game_with_chance(100);
        run.settle_shop_effects(crate::CompletedNode::Battle(crate::NodeResult::Win));
        reserve(&mut run, 4, 1); // 星级上限为一
        let eligible = reserve(&mut run, 5, 2);
        let ch = run.unit(eligible).character;
        run.pool.as_mut().unwrap().reserve(ch, 4);
        run.set_offer(2, Some(ch));
        run.set_offer(3, Some(ch));
        assert_eq!(run.card_pool().unwrap().remaining(ch), 0);
        run.set_shop_locked(true);
        let product = offer(&mut run, id);
        assert_eq!(run.buy_aha_offer(|_| 0), Ok(product));
        assert_eq!(run.coins(), coins);
        assert!(!run.shop_locked());
        assert_eq!(run.offers()[..2], [Some(ch); 2]);
        assert_eq!(run.card_pool().unwrap().remaining(ch), 0);
        assert!(matches!(run.shop_offer(4), Some(ShopOffer::Character(_))));
        assert!(!run.miracle_ready());
    }
}

#[test]
fn pair_avoids_capped_heroes_and_does_not_overdraw() {
    let mut run = game();
    reserve(&mut run, 3, 3); // 支持四星，但已经拥有九张
    let target = reserve(&mut run, 5, 2);
    let ch = run.unit(target).character;
    run.pool.as_mut().unwrap().reserve(ch, 5);
    run.set_offer(2, Some(ch));
    let old = run.offers().to_vec();
    let product = offer(&mut run, 304);
    run.set_shop_locked(true);
    assert_eq!(
        run.buy_aha_offer(|_| unreachable!()),
        Err(PurchaseError::InsufficientCandidates)
    );
    assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
    assert_eq!(run.offers(), old);
    assert_eq!(run.coins(), 10);
    assert!(run.shop_locked());
    assert_eq!(run.card_pool().unwrap().remaining(ch), 0);
}

#[test]
fn pair_chooses_a_reserve_instance_and_leaves_free_rolls_alone() {
    let mut run = game();
    buy(&mut run, 302);
    reserve(&mut run, 2, 1);
    let chosen = reserve(&mut run, 3, 1);
    let ch = run.unit(chosen).character;
    offer(&mut run, 304);
    let mut first = true;
    run.buy_aha_offer(|n| {
        if first {
            first = false;
            assert_eq!(n, 2);
            1
        } else {
            0
        }
    })
    .unwrap();
    assert_eq!(&run.offers()[..2], &[Some(ch); 2]);
    assert_eq!(run.free_shop_refreshes(), 2);
    assert_eq!(run.coins(), 7);
    assert!(matches!(run.shop_offer(4), Some(ShopOffer::Character(_))));
}

#[test]
fn same_cost_returns_high_star_copies_and_rolls_three_independent_units() {
    for (id, coins) in [(310, 5), (410, 6)] {
        let mut run = game();
        run.grant_reward_box(EquipmentBoxKind::Basic);
        let box_slot = run.bench()[0];
        let original = reserve(&mut run, 1, 3);
        let old = run.unit(original).character;
        let other = run.catalog().character_id(1, 1);
        let later = reserve(&mut run, 5, 1);
        let item = run.add_equipment(12);
        assert!(run.equip_from_bag(item, original));
        offer(&mut run, id);
        let mut rolls = [0, 1, 1].into_iter();
        run.buy_aha_offer(|n| {
            assert_eq!(n, 2);
            rolls.next().unwrap()
        })
        .unwrap();
        assert_eq!(rolls.len(), 0);
        assert_eq!(run.coins(), coins);
        assert_eq!(run.bench()[0], box_slot);
        assert_eq!(run.board.unit_at(Overflow(1)), Some(later));
        assert!(!run.has_unit(original));
        assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
        assert_eq!(run.card_pool().unwrap().remaining(old), 29);
        assert_eq!(run.card_pool().unwrap().remaining(other), 28);
        assert_eq!(
            run.units()
                .filter(|(_, u)| u.character == other && u.stars == 1)
                .count(),
            2
        );
    }
}

#[test]
fn three_identical_results_merge_immediately() {
    let mut run = game();
    reserve(&mut run, 2, 1);
    buy(&mut run, 310);
    let survivor = run.board.unit_at(Bench(0)).unwrap();
    assert_eq!(run.unit(survivor).stars, 2);
    assert_eq!(
        run.card_pool()
            .unwrap()
            .remaining(run.unit(survivor).character),
        22
    );
    assert!(!run.has_overflow_occupants());
}

#[test]
fn projectors_count_units_not_copies_and_leave_field_boxes_and_insurance_alone() {
    for id in [345, 445] {
        let mut run = game();
        run.set_health(Health {
            current: 25,
            maximum: 30,
        });
        run.set_health_bonuses(true, true);
        let body = run.field()[0];
        run.grant_reward_box(EquipmentBoxKind::Basic);
        let box_slot = run.bench()[0];
        let units = [(1, 2), (2, 1), (3, 3), (4, 1), (5, 2)]
            .map(|(cost, stars)| reserve(&mut run, cost, stars));
        let chars = units.map(|unit| run.unit(unit).character);
        let item = run.add_equipment(77);
        assert!(run.equip_from_bag(item, units[0]));
        buy(&mut run, id);
        assert_eq!(run.coins(), 10);
        assert_eq!((run.health().current, run.health().maximum), (1, 30));
        assert!(run.insurance_available());
        assert_eq!(run.projector_uses(ProjectorKind::Intern), 1);
        assert_eq!(run.projector_uses(ProjectorKind::Employee), 2);
        assert_eq!(run.projector_uses(ProjectorKind::Perfect), 2);
        assert_eq!(run.field()[0], body);
        assert_eq!(run.bench()[0], box_slot);
        assert!(!run.has_overflow_occupants());
        assert_eq!(run.equipment()[0].location, EquipmentLocation::Bag);
        let pool = run.card_pool().unwrap();
        for ch in chars {
            assert_eq!(pool.remaining(ch), pool.capacity(ch));
        }
    }
}

#[test]
fn exchanging_reserves_for_projectors_keeps_nonbattle_loss_rewards() {
    use crate::{
        EquipmentCatalog, InvestmentId, ReforgePool,
        effect::{Effect, Trigger},
    };

    for id in [345, 445] {
        let mut run = game().with_equipment_catalog(
            EquipmentCatalog::new(
                [],
                ReforgePool::new(vec![1, 2, 3, 4], vec![], vec![], vec![], [10, 11]),
                Default::default(),
            )
            .into(),
        );
        run.set_health(Health {
            current: 25,
            maximum: 30,
        });
        run.bind_effects(
            InvestmentId::from_id(130501).unwrap().into(),
            &[Effect::On(Trigger::HealthLoss {
                every: 20,
                gold: 5,
                items: 1,
            })],
        );
        reserve(&mut run, 1, 1);
        buy(&mut run, id);
        run.resolve_shop_rewards(|_| 0);
        assert_eq!(run.health().current, 1);
        assert_eq!(run.coins(), 15);
        assert_eq!(run.equipment().len(), 1);
        assert_eq!(run.effects.loss_gold(15), 0);
        assert_eq!(run.effects.loss_gold(16), 5);
    }
}

#[test]
fn no_target_keeps_health_and_the_offer() {
    let mut run = game();
    run.set_health(Health {
        current: 25,
        maximum: 30,
    });
    run.grant_reward_box(EquipmentBoxKind::Basic);
    for id in [304, 310, 345] {
        let product = offer(&mut run, id);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        assert_eq!(run.shop_offer(4), Some(ShopOffer::Aha(product)));
        assert_eq!(run.coins(), 10);
        assert_eq!(run.health().current, 25);
    }
}

#[test]
fn unascended_aha_cannot_be_the_pair_target() {
    let mut run = game();
    run.swap_positions(Field(0), Bench(0)).unwrap();
    let aha = run.catalog().character_id(4, 0);
    for cost in [4, 5] {
        assert_eq!(run.character_cost(aha), cost);
        offer(&mut run, 304);
        assert_eq!(
            run.buy_aha_offer(|_| unreachable!()),
            Err(PurchaseError::InsufficientCandidates)
        );
        if cost == 4 {
            for _ in 0..4 {
                run.grant_reward_character(aha);
            }
        }
    }
}
