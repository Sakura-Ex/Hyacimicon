use super::*;
use crate::{
    Health, Layout,
    Position::*,
    Unit,
    board::{CharacterCatalog, CharacterSpec},
    route::{
        CompletedNode, NodeResult,
        session::{BattleReport, BattleStats, MatchSession},
    },
    route::{FinishNodeError, RouteProgress},
    shop::CardPool,
    traits::TraitKind,
};
use TrailblazeProduct::*;

mod catalog;

fn setup(n: usize) -> (RunState, TraitId) {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 11],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    catalog
        .bind_s2_roles(&data::ROLES_BY_COST[0][..11])
        .unwrap();
    let id = catalog
        .define_s2_trait(100502, TraitKind::Faction, TIERS)
        .unwrap();
    for i in 0..10 {
        catalog.set_innate_traits(catalog.character_id(1, i), [id]);
    }
    let mut run = RunState::with_card_pool(
        Layout {
            offers: 0,
            field: 10,
            bench: 1,
        },
        CardPool::new(catalog.into()),
    );
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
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

fn offer(
    required_tier: usize,
    price: u32,
    stock: u32,
    product: TrailblazeProduct,
) -> TrailblazeOffer {
    TrailblazeOffer {
        required_tier,
        price,
        stock,
        product,
    }
}

#[test]
fn only_battles_pay_power_at_the_current_threshold() {
    for (n, expected) in [
        (1, 0),
        (2, 20),
        (3, 20),
        (4, 45),
        (6, 75),
        (8, 125),
        (10, 225),
    ] {
        let (mut run, id) = setup(n);
        assert!(run.enable_trailblaze_shop(id, []));
        assert_eq!(
            run.preview_node(CompletedNode::Battle(NodeResult::Win), 0)
                .trailblaze_power,
            expected
        );
        run.settle_node(CompletedNode::TeaBreak, 0);
        run.settle_node(CompletedNode::Supply, 0);
        assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 0);
        run.settle_node(CompletedNode::Battle(NodeResult::Loss), 0);
        assert_eq!(run.traits.trailblaze_shop().unwrap().power(), expected);
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
        assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 2 * expected);
    }
}

#[test]
fn reward_battle_pays_once_after_retry() {
    let (mut run, id) = setup(6);
    let goods = [
        (2, 10, 201),
        (6, 10, 301),
        (4, 40, 203),
        (4, 40, 204),
        (4, 40, 205),
    ]
    .map(|(tier, cost, id)| offer(tier, cost, 1, TrainUpgrade(id)));
    assert!(run.enable_trailblaze_shop(id, goods));
    run.traits.grant_trailblaze_power(140);
    assert!(run.traits.open_trailblaze_shop());
    assert!(!run.buy_trailblaze_offer(1));
    let initial = run.traits.trailblaze_shop().unwrap().train().unwrap();
    assert_eq!(initial.base_multiplier(), 2.5);
    assert_eq!(initial.speed, None);
    assert!(!run.required_battle_stats().train_strikes);
    for i in [4, 0, 1, 2, 3] {
        assert!(run.buy_trailblaze_offer(i));
    }
    for (index, definition) in (353203..=353206).enumerate() {
        let gear = run.add_equipment(definition);
        assert!(run.equip_from_bag(gear, run.board.field()[index].unwrap()));
    }
    let mut game = MatchSession::new(run, RouteProgress::default()).unwrap();
    let old = game.start_battle(|| 1).unwrap();
    assert!(!game.run().traits.trailblaze_shop().unwrap().is_open());
    let last = game.restart_battle().unwrap();
    assert_eq!(
        game.finish_battle(old.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(game.run().traits.trailblaze_shop().unwrap().power(), 0);
    assert_eq!(old.investment, last.investment);
    let train = game
        .run()
        .traits
        .trailblaze_shop()
        .unwrap()
        .train()
        .unwrap();
    assert_eq!(last.investment.traits.train_multiplier(&train), 7.5);
    assert_eq!((train.speed, train.spent), (Some(500), 140));
    assert_eq!(
        [0, 1, 2, 3].map(|n| train.power_after_strikes(n)),
        [0, 30, 60, 60]
    );
    let roster = game.battle_roster(last.id).unwrap();
    let mounted = roster.train.unwrap();
    assert_eq!(
        (mounted.track_limit, mounted.power_after_strikes(5)),
        (4, 120)
    );
    let implant = |index: usize| roster.members[index].trailblaze_implant().unwrap();
    assert_eq!(implant(0).base.ultimate_damage, 30);
    assert_eq!(implant(0).trigger.extra_ultimate_damage(7), 60);
    assert_eq!(implant(1).trigger.extra_basic_lucky_damage(9), 30);
    assert!(!implant(2).trigger.should_execute(12, 100));
    assert!(implant(2).trigger.should_execute(11, 100));
    assert_eq!(implant(3).base.speed, 10);
    assert!(roster.members.iter().all(|m| m.equipment.is_empty()));
    assert!(last.required_stats.train_strikes);
    assert_eq!(
        game.finish_battle(last.id, NodeResult::Win, 100., &mut vec![], |_| 0),
        Err(FinishNodeError::MissingBattleStats(last.required_stats))
    );
    assert_eq!(game.run().traits.trailblaze_shop().unwrap().power(), 0);
    let report = BattleReport {
        stats: Some(BattleStats {
            train_strikes: 3,
            ..Default::default()
        }),
        ..Default::default()
    };
    let (paid, _) = game
        .finish_battle_with_report(last.id, NodeResult::Win, 100., report, &mut vec![], |_| 0)
        .unwrap();
    assert_eq!(paid.trailblaze_power, 90);
    assert_eq!(game.run().traits.trailblaze_shop().unwrap().power(), 90);
    assert_eq!(
        game.finish_battle(last.id, NodeResult::Win, 100.0, &mut vec![], |_| 0),
        Err(FinishNodeError::StaleAttempt)
    );
    assert_eq!(game.run().traits.trailblaze_shop().unwrap().power(), 90);
}

#[test]
fn stock_and_balance_survive_closing_and_losing_the_trait() {
    let (mut run, id) = setup(2);
    let product = Item(Consumable::EmployeeProjector);
    assert!(!run.enable_trailblaze_shop(id, [offer(4, 100, 1, Attachment(115))]));
    assert!(run.enable_trailblaze_shop(id, [offer(2, 30, 2, product), offer(2, 1, 1, Power(60))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    let gold = run.economy.coins();
    assert!(!run.buy_trailblaze_offer(1));
    assert!(run.traits.open_trailblaze_shop());
    assert!(!run.buy_trailblaze_offer(0));
    assert!(!run.buy_trailblaze_offer(2));
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        0
    );
    assert!(run.buy_trailblaze_offer(1));
    assert!(!run.buy_trailblaze_offer(1));
    assert!(run.buy_trailblaze_offer(0));
    run.traits.close_trailblaze_shop();
    assert!(!run.buy_trailblaze_offer(0));
    assert!(run.traits.open_trailblaze_shop());
    run.swap_positions(Field(1), Bench(0)).unwrap();
    assert!(!run.traits.open_trailblaze_shop());
    assert!(!run.buy_trailblaze_offer(0));
    run.swap_positions(Field(1), Bench(0)).unwrap();
    assert!(!run.enable_trailblaze_shop(id, []));
    assert!(run.traits.open_trailblaze_shop());
    let shop = run.traits.trailblaze_shop().unwrap();
    assert_eq!((shop.power(), shop.spent()), (49, 31));
    assert_eq!(
        shop.offers().collect::<Vec<_>>(),
        [(0, &offer(2, 30, 1, product))]
    );
    assert!(run.buy_trailblaze_offer(0));
    assert!(!run.buy_trailblaze_offer(0));
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Employee),
        2
    );
    assert_eq!(run.economy.coins(), gold);
    assert_eq!(run.traits.trailblaze_shop().unwrap().offers().count(), 0);
}

#[test]
fn changing_tiers_gates_mods_and_keeps_upgrade_history() {
    let (mut run, id) = setup(6);
    assert!(run.enable_trailblaze_shop(
        id,
        [
            offer(6, 100, 1, Attachment(115)),
            offer(4, 30, 1, StatBonus(404)),
            offer(2, 10, 1, TrainUpgrade(201))
        ]
    ));
    for _ in 0..2 {
        run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    }
    assert!(run.traits.open_trailblaze_shop());
    run.swap_positions(Field(5), Bench(0)).unwrap();
    assert!(!run.buy_trailblaze_offer(0));
    assert_eq!(run.traits.trailblaze_shop().unwrap().offers().count(), 2);
    assert!(run.items.equipment().is_empty());
    assert!(run.buy_trailblaze_offer(1));
    assert!(run.buy_trailblaze_offer(2));
    let extra = run.catalog().character_id(1, 10);
    let unit = run.insert_unit(Unit {
        character: extra,
        stars: 1,
    });
    run.set_position(Field(5), Some(unit)).unwrap();
    let power = |r: &RunState| r.member_investment_bonuses(unit).unwrap().front_power;
    assert_eq!(power(&run), 0);
    run.add_extra_trait(extra, id);
    assert_eq!(power(&run), 10);
    assert_eq!(run.investment_bonuses().front_power, 0);
    let handle = run
        .effects
        .records()
        .find(|r| r.source == crate::effect::EffectSource::TrailblazeGood(404))
        .unwrap()
        .handle;
    assert!(run.set_effect_active(handle, false));
    assert_eq!(power(&run), 0);
    assert!(run.set_effect_active(handle, true));
    assert_eq!(power(&run), 10);
    run.remove_extra_trait(extra, id);
    assert_eq!(power(&run), 0);
    assert!(!run.buy_trailblaze_offer(0));
    run.add_extra_trait(extra, id);
    assert!(run.buy_trailblaze_offer(0));
    assert_eq!(run.items.equipment()[0].definition_id, 115);
    let shop = run.traits.trailblaze_shop().unwrap();
    assert_eq!(shop.upgrades(), [StatBonus(404), TrainUpgrade(201)]);
    assert_eq!((shop.power(), shop.spent()), (10, 140));
}

#[test]
fn character_purchase_reserves_copies_and_promotes_through_overflow() {
    let (mut run, id) = setup(4);
    let ch = run.catalog().character_id(1, 0);
    let original = run.board.field()[0].unwrap();
    let before = run.card_pool().unwrap().remaining(ch);
    assert!(run.enable_trailblaze_shop(id, [offer(2, 15, 2, Character(ch))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert!(run.traits.open_trailblaze_shop());
    assert!(run.buy_trailblaze_offer(0));
    assert!(run.board.bench()[0].is_some());
    assert!(run.buy_trailblaze_offer(0));
    assert_eq!(run.unit(original).stars, 2);
    assert!(!run.has_overflow_occupants());
    assert_eq!(run.card_pool().unwrap().remaining(ch), before - 2);
    assert_eq!(run.traits.trailblaze_shop().unwrap().spent(), 30);
}

#[test]
fn full_bench_without_a_merge_keeps_the_purchase_in_overflow() {
    let (mut run, id) = setup(4);
    let character = run.catalog().character_id(1, 7);
    assert!(run.enable_trailblaze_shop(id, [offer(2, 15, 2, Character(character))]));
    run.settle_node(CompletedNode::Battle(NodeResult::Win), 0);
    assert!(run.traits.open_trailblaze_shop());
    assert!(run.buy_trailblaze_offer(0));
    assert!(run.buy_trailblaze_offer(0));
    let unit = run.board.overflow()[0].unwrap().unit().unwrap();
    assert_eq!(run.unit(unit).character, character);
    assert_eq!(run.unit(unit).stars, 1);
    assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 15);
    assert_eq!(run.traits.trailblaze_shop().unwrap().offers().count(), 0);
}

fn rail(count: usize) -> RunState {
    let mut run = crate::simulation::s2_fixture();
    run.enable_s2_trailblaze_shop();
    for (slot, role) in [100402, 122402, 131302, 800902, 151002, 121302]
        .into_iter()
        .take(count)
        .enumerate()
    {
        let character = run.catalog().s2_character(role).unwrap();
        let id = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Field(slot), Some(id)).unwrap();
    }
    run.traits.grant_trailblaze_power(1200);
    assert!(run.show_trailblaze_shop(&mut |_| 0));
    run
}

fn goods_on_display(run: &RunState) -> Vec<(usize, TrailblazeProduct, u32)> {
    run.traits
        .trailblaze_shop()
        .unwrap()
        .offers()
        .map(|(i, g)| (i, g.product, g.price))
        .collect()
}

fn force_first(run: &mut RunState, product: TrailblazeProduct) -> usize {
    let shop = run.traits.trailblaze.as_mut().unwrap();
    let item = shop
        .offers
        .iter()
        .position(|o| o.product == product)
        .unwrap();
    shop.slots = Some([Some(item), None, None, None]);
    shop.restock(run.pool.as_ref(), &mut |_| 0);
    assert_eq!(goods_on_display(run)[0].1, product);
    item
}

#[test]
fn repeating_character_offer_only_replaces_its_own_slot_and_refresh_is_a_purchase() {
    let mut run = rail(2);
    let ch = run.catalog().s2_character(800902).unwrap();
    let himeko = run.catalog().s2_character(151002).unwrap();
    let mut stock = run.card_pool().unwrap().remaining(ch);
    assert!(
        !run.traits
            .trailblaze_shop()
            .unwrap()
            .offers
            .iter()
            .any(|o| o.product == Character(himeko) && o.required_tier == 2)
    );
    assert!(
        rail(4)
            .traits
            .trailblaze_shop()
            .unwrap()
            .offers
            .iter()
            .any(|o| o.product == Character(himeko) && o.required_tier == 4)
    );
    let index = force_first(&mut run, Character(ch));
    let original = goods_on_display(&run);
    assert_eq!(original[0].2, 50);
    for _ in 0..2 {
        // 开拓者是该档最后一个普通候选。再选中同一件，证明购买后没有整局售罄。
        let shop = run.traits.trailblaze_shop().unwrap();
        let rank = shop
            .offers
            .iter()
            .enumerate()
            .take(index)
            .filter(|(i, o)| shop.eligible(o) && !shop.slots.unwrap().contains(&Some(*i)))
            .count();
        assert!(run.buy_trailblaze_offer_with(index, |n| {
            assert!(rank < n);
            rank
        }));
        stock -= 1;
        assert_eq!(run.card_pool().unwrap().remaining(ch), stock);
        assert_eq!(goods_on_display(&run), original);
    }
    let refresh = force_first(&mut run, Refresh);
    let mut calls = 0;
    let coins = run.economy.coins();
    assert!(run.buy_trailblaze_offer_with(refresh, |_| {
        calls += 1;
        0
    }));
    assert_eq!(calls, 4);
    assert_eq!(run.economy.coins(), coins);
    assert_eq!(run.traits.trailblaze_shop().unwrap().spent(), 101);
    assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 1099);
    assert_eq!(
        run.traits.trailblaze_shop().unwrap().pam_remaining(),
        Some(399)
    );
    let after = goods_on_display(&run);
    assert_eq!(after.len(), 4);
    assert!(!after.iter().any(|(_, p, _)| *p == Refresh));
    assert!(!run.buy_trailblaze_offer_with(refresh, |_| panic!()));
    run.traits.close_trailblaze_shop();
    assert!(run.show_trailblaze_shop(&mut |_| panic!()));
    assert_eq!(goods_on_display(&run), after);
}

#[test]
fn crossing_nodes_keeps_all_four_goods_and_the_unlocking_sale_refills_one() {
    let mut run = rail(6);
    let original = [
        StatBonus(414),
        StatBonus(415),
        StatBonus(423),
        StatBonus(405),
    ];
    let shop = run.traits.trailblaze.as_mut().unwrap();
    shop.slots = Some(original.map(|p| shop.offers.iter().position(|o| o.product == p)));
    shop.power = 65;
    shop.train.spent = 475;
    let before = goods_on_display(&run);
    assert_eq!(before.iter().map(|v| v.1).collect::<Vec<_>>(), original);
    run.traits.close_trailblaze_shop();
    run.enter_trailblaze_node();
    assert!(run.show_trailblaze_shop(&mut |_| panic!("unexpected redraw")));
    assert_eq!(goods_on_display(&run), before);
    let mut draws = 0;
    assert!(run.buy_trailblaze_offer_with(before[2].0, |_| {
        draws += 1;
        0
    }));
    assert_eq!(draws, 1);
    let after = goods_on_display(&run);
    for i in [0, 1, 3] {
        assert_eq!(after[i], before[i]);
    }
    let shop = run.traits.trailblaze_shop().unwrap();
    assert_eq!(
        (shop.spent(), shop.power(), shop.pam_remaining()),
        (505, 35, Some(0))
    );
    let pam = run.catalog().s2_character(crate::items::PAM).unwrap();
    assert!(
        run.board
            .bench()
            .iter()
            .flatten()
            .any(|s| s.unit().is_some_and(|id| run.unit(id).character == pam))
    );
}

#[test]
fn a_purchased_implant_stops_contributing_after_the_emblem_is_removed() {
    let mut run = rail(5);
    let unit = run.insert_unit(Unit {
        character: run.catalog().s2_character(120302).unwrap(),
        stars: 1,
    });
    run.set_position(Field(5), Some(unit)).unwrap();
    let badge = run.add_equipment(355100502);
    assert!(run.equip_from_bag(badge, unit));
    let offer = force_first(&mut run, Attachment(353206));
    assert!(run.buy_trailblaze_offer_with(offer, |_| 0));
    let implant = run
        .items
        .equipment()
        .iter()
        .find(|p| p.definition_id == 353206)
        .unwrap()
        .instance_id;
    assert!(run.equip_from_bag(implant, unit));
    let battle = |r: RunState| {
        let mut game = MatchSession::new(r, RouteProgress::default()).unwrap();
        let start = game.start_battle(|| 7).unwrap();
        game.battle_input(start.id).unwrap().roster
    };
    let before = battle(run.clone());
    assert_eq!(before.train.unwrap().track_limit, 2);
    let member = before.members.iter().find(|m| m.unit == unit).unwrap();
    assert_eq!(member.implant.unwrap().instance_id, implant);
    assert!(member.implant_trigger.is_some());

    run.grant_consumable(Consumable::PrecisionWrench);
    assert!(run.use_wrench(unit));
    let after = battle(run);
    assert_eq!(after.train.unwrap().track_limit, 0);
    let bare = after.members.iter().find(|m| m.unit == unit).unwrap();
    assert!(bare.implant.is_none() && bare.implant_trigger.is_none());
    assert_eq!(bare.bonuses.speed + 10, member.bonuses.speed);
}

#[test]
fn a_purchase_reprices_the_other_attachment_in_place() {
    let mut run = rail(6);
    let shop = run.traits.trailblaze.as_mut().unwrap();
    let products = [
        Attachment(353203),
        Attachment(353204),
        Attachment(353205),
        Attachment(353206),
    ];
    shop.slots = Some(products.map(|p| shop.offers.iter().position(|o| o.product == p)));
    shop.power = 2172;
    let mut before = goods_on_display(&run);
    assert_eq!(before[0].2, 100);
    for (pos, price) in [160, 220, 280].into_iter().enumerate() {
        assert!(run.buy_trailblaze_offer_with(before[pos].0, |_| 0));
        let current = goods_on_display(&run);
        for (i, &(index, product, _)) in before.iter().enumerate() {
            if i != pos {
                if matches!(product, Attachment(_)) {
                    assert_eq!(current[i], (index, product, price));
                } else {
                    assert_eq!(current[i], before[i]);
                }
            }
        }
        before = current;
    }
    assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 1692);
}

#[test]
fn purchases_unlock_pam_exactly_once_and_keep_the_regular_card_pool_consistent() {
    let mut run = rail(6);
    let pam = run.catalog().s2_character(crate::items::PAM).unwrap();
    let pool = run.card_pool().unwrap();
    let copies = pool.capacity(pam);
    assert_eq!((pool.remaining(pam), pool.drawable(pam)), (copies, 0));
    assert_eq!(
        run.traits.trailblaze_shop().unwrap().pam_remaining(),
        Some(500)
    );
    let can_offer = |run: &RunState| {
        let shop = run.traits.trailblaze_shop().unwrap();
        shop.offers
            .iter()
            .any(|o| o.product == Character(pam) && shop.eligible(o))
    };
    assert!(!can_offer(&run));
    let i = force_first(&mut run, Attachment(353203));
    assert!(run.buy_trailblaze_offer_with(i, |_| 0));
    assert_eq!(
        run.traits.trailblaze_shop().unwrap().attachment_price(),
        Some(160)
    );
    let next = force_first(&mut run, Attachment(353204));
    assert_eq!(goods_on_display(&run)[0].2, 160);
    assert!(run.buy_trailblaze_offer_with(next, |_| 0));
    for _ in 0..4 {
        let i = force_first(&mut run, StatBonus(406));
        assert!(run.buy_trailblaze_offer_with(i, |_| 0));
    }
    let one = force_first(&mut run, TrainUpgrade(203));
    assert_eq!(
        run.traits.trailblaze_shop().unwrap().pam_remaining(),
        Some(40)
    );
    assert_eq!(run.card_pool().unwrap().drawable(pam), 0);
    let mut fork = run.clone();
    assert!(run.buy_trailblaze_offer_with(one, |_| 0));
    assert!(can_offer(&run));
    assert_eq!(
        run.traits.trailblaze_shop().unwrap().pam_remaining(),
        Some(0)
    );
    assert_eq!(run.card_pool().unwrap().drawable(pam), copies - 1);
    let item = force_first(&mut run, StatBonus(406));
    assert!(run.buy_trailblaze_offer_with(item, |_| 0));
    assert_eq!(run.card_pool().unwrap().drawable(pam), copies - 1);
    let card = force_first(&mut run, Character(pam));
    assert!(run.buy_trailblaze_offer_with(card, |_| 0));
    assert_eq!(run.card_pool().unwrap().drawable(pam), copies - 2);
    let id = run.units().find(|(_, u)| u.character == pam).unwrap().0;
    assert_eq!(run.sell_unit(id), 5);
    assert_eq!(run.card_pool().unwrap().drawable(pam), copies - 1);
    let card = force_first(&mut run, Character(pam));
    assert!(run.buy_trailblaze_offer_with(card, |_| 0));
    assert_eq!(run.card_pool().unwrap().drawable(pam), copies - 2);
    assert!(!can_offer(&fork));
    let dan_heng = fork.catalog().s2_character(121302).unwrap();
    let over = force_first(&mut fork, Character(dan_heng));
    assert!(fork.buy_trailblaze_offer_with(over, |_| 0));
    assert_eq!(fork.card_pool().unwrap().drawable(pam), copies - 1);
    assert_eq!(fork.traits.trailblaze_shop().unwrap().spent(), 560);
}

#[test]
fn fixed_catalog_cannot_charge_for_a_random_refresh() {
    let (mut run, id) = setup(2);
    assert!(!run.enable_trailblaze_shop(id, [offer(2, 1, 1, Refresh)]));
    assert!(run.traits.trailblaze_shop().is_none());
}

#[test]
fn train_refunds_never_repeat_and_an_unaffordable_refresh_preserves_the_shelf() {
    let mut run = rail(2);
    let i = force_first(&mut run, Power(30));
    assert!(run.buy_trailblaze_offer_with(i, |_| 0));
    assert_eq!(run.traits.trailblaze_shop().unwrap().power(), 1229);
    assert_eq!(run.traits.trailblaze_shop().unwrap().offers[i].stock, 0);
    let i = force_first(&mut run, Refresh);
    run.traits.trailblaze.as_mut().unwrap().power = 0;
    let before = goods_on_display(&run);
    assert!(!run.buy_trailblaze_offer_with(i, |_| panic!()));
    assert_eq!(goods_on_display(&run), before);
    assert_eq!(run.traits.trailblaze_shop().unwrap().spent(), 1);
}
