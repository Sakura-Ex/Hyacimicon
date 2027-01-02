//! 4.8 GridFightTrailblazeGoods 的 101 随羁绊启动，400 单独领取，其余 45 行走普通货架。
use super::*;
use crate::route::session::DamageReduction;

// 在真实抽取路径上枚举首格。抽到改件、下阶段列车和帕姆王均须已满足前置。
fn each_first(run: &RunState) -> Vec<RunState> {
    let mut count = 0;
    let mut first = run.clone();
    first.traits.close_trailblaze_shop();
    first.traits.trailblaze.as_mut().unwrap().slots = Some([None; data::TRAILBLAZE_SLOTS]);
    let mut sample = first.clone();
    assert!(sample.show_trailblaze_shop(&mut |n| {
        if count == 0 {
            count = n;
        }
        0
    }));
    (0..count)
        .map(|roll| {
            let mut branch = first.clone();
            let mut choice = Some(roll);
            assert!(branch.show_trailblaze_shop(&mut |_| choice.take().unwrap_or(0)));
            branch
        })
        .collect()
}

fn configured_price(run: &RunState, product: TrailblazeProduct) -> u32 {
    match product {
        Refresh | Power(30 | 60) => 1,
        TrainUpgrade(201 | 301) => 10,
        TrainUpgrade(203..=205) => 40,
        Attachment(353201..=353206) => 100,
        Item(Consumable::TrailblazeProjector) => 30,
        Item(Consumable::PerfectTrailblazeProjector) => 60,
        Character(ch) => match run.catalog().s2_role(ch).unwrap() {
            122402 | 100402 => 15,
            131302 => 35,
            800902 => 50,
            151002 => 75,
            121302 | 604202 => 100,
            other => panic!("unknown role {other}"),
        },
        StatBonus(402 | 403 | 414 | 418 | 422) => 15,
        StatBonus(404 | 405 | 415 | 419 | 423) => 30,
        StatBonus(406 | 407 | 410 | 416 | 420 | 421 | 424) => 50,
        StatBonus(408 | 409 | 411 | 412 | 417) => 100,
        other => panic!("unpriced {other:?}"),
    }
}

fn buy(run: &mut RunState, product: TrailblazeProduct) {
    let i = force_first(run, product);
    assert!(run.buy_trailblaze_offer_with(i, |_| 0));
}

fn add_members(run: &mut RunState, count: usize) {
    let key = run.catalog().s2_trait(100502).unwrap();
    // 饮月已召唤腾荒占据一个后台格，按实际空位放置其余四名成员。
    assert!(run.twin_dragons().is_some());
    for role in [120302, 120402, 120502, 121002].into_iter().take(count) {
        let character = run.catalog().s2_character(role).unwrap();
        run.add_extra_trait(character, key);
        let unit = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        let slot = run.board.field_slots().position(|m| m.is_none()).unwrap();
        run.set_position(Field(slot), Some(unit)).unwrap();
    }
}

fn evolved() -> RunState {
    let mut run = rail(6);
    buy(&mut run, TrainUpgrade(201));
    buy(&mut run, TrainUpgrade(301));
    add_members(&mut run, 4);
    let slot = goods_on_display(&run)[0];
    assert_eq!(slot.1, TrainUpgrade(400));
    assert!(run.buy_trailblaze_offer_with(slot.0, |_| panic!()));
    run
}

#[test]
fn new_stat_goods_follow_the_shop_stage_instead_of_the_price() {
    let grades = |run: &RunState| {
        let mut ids = Vec::new();
        for branch in each_first(run) {
            if let StatBonus(id) = goods_on_display(&branch)[0].1 {
                ids.push(id);
            }
        }
        ids.sort_unstable();
        ids
    };
    assert_eq!(grades(&rail(2)), [402, 403, 414, 418, 422]);
    assert_eq!(
        grades(&rail(4)),
        [402, 403, 404, 405, 414, 415, 418, 419, 422, 423]
    );
    let mut run = rail(6);
    let middle = [404, 405, 406, 407, 415, 416, 419, 420, 423, 424];
    assert_eq!(grades(&run), middle);
    add_members(&mut run, 2);
    assert_eq!(grades(&run), middle);
    let mut run = evolved();
    // 幸运一击率 IV 和幸运一击伤害 IV 同为 50，不能按价格与 III 合并。
    let fourth = [408, 409, 410, 411, 412, 417, 421];
    assert_eq!(grades(&run), fourth);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(grades(&run), fourth);
    for branch in each_first(&run) {
        let (_, product, _) = goods_on_display(&branch)[0];
        match product {
            Character(ch) => assert!(matches!(
                run.catalog().s2_role(ch),
                Some(151002 | 121302 | 604202)
            )),
            Item(item) => assert_eq!(item, Consumable::PerfectTrailblazeProjector),
            Power(n) => assert_eq!(n, 60),
            _ => {}
        }
    }
}

#[test]
fn reopening_below_the_required_tier_preserves_the_dormant_slot() {
    let mut run = rail(6);
    let idx = force_first(&mut run, Attachment(353204));
    let old = goods_on_display(&run);
    run.traits.close_trailblaze_shop();
    run.swap_positions(Field(5), Bench(0)).unwrap();
    assert!(run.show_trailblaze_shop(&mut |_| panic!("free reroll")));
    assert!(!run.buy_trailblaze_offer_with(idx, |_| panic!()));
    assert!(goods_on_display(&run).iter().all(|v| v.0 != idx));
    run.traits.close_trailblaze_shop();
    run.swap_positions(Field(5), Bench(0)).unwrap();
    assert!(run.show_trailblaze_shop(&mut |_| panic!()));
    assert_eq!(goods_on_display(&run), old);
}

#[test]
fn every_s2_product_can_be_drawn_paid_for_and_restocked() {
    let base = rail(6);
    let mut unlocked = base.clone();
    buy(&mut unlocked, TrainUpgrade(201));
    for _ in 0..10 {
        buy(&mut unlocked, StatBonus(406));
    }
    assert_eq!(
        unlocked.traits.trailblaze_shop().unwrap().pam_remaining(),
        Some(0)
    );
    let mut seen = Vec::new();
    for mut run in [&rail(2), &rail(4), &base, &unlocked, &evolved()]
        .into_iter()
        .flat_map(each_first)
    {
        let original = goods_on_display(&run);
        let (index, product, cost) = original[0];
        if seen.contains(&product) {
            continue;
        }
        seen.push(product);
        assert_eq!(cost, configured_price(&run, product), "{product:?}");
        let before = run.traits.trailblaze_shop().unwrap();
        let (balance, spent) = (before.power(), before.spent());
        let mut insufficient = run.clone();
        insufficient.traits.trailblaze.as_mut().unwrap().power = cost - 1;
        assert!(!insufficient.buy_trailblaze_offer_with(index, |_| panic!()));
        assert_eq!(goods_on_display(&insufficient), original);
        assert_eq!(
            insufficient.traits.trailblaze_shop().unwrap().spent(),
            spent
        );
        let mut draws = 0;
        assert!(run.buy_trailblaze_offer_with(index, |_| {
            draws += 1;
            0
        }));
        let shop = run.traits.trailblaze_shop().unwrap();
        let refund = if let Power(n) = product { n } else { 0 };
        assert_eq!(
            (shop.power(), shop.spent()),
            (balance - cost + refund, spent + cost)
        );
        let current = goods_on_display(&run);
        assert_eq!(current.len(), 4);
        for (i, offer) in current.iter().enumerate() {
            assert!(current[..i].iter().all(|v| v.1 != offer.1));
        }
        if product == Refresh {
            assert_eq!(draws, 4);
        } else {
            assert_eq!(draws, 1, "{product:?}");
            assert!(
                current[1..]
                    .iter()
                    .zip(&original[1..])
                    .all(|(now, old)| now.0 == old.0)
            );
        }
        match product {
            Character(ch) => {
                assert_eq!(
                    run.card_pool().unwrap().remaining(ch) + 1,
                    insufficient.card_pool().unwrap().remaining(ch)
                );
                assert!(
                    run.board
                        .bench()
                        .iter()
                        .flatten()
                        .any(|s| s.unit().is_some_and(|id| run.unit(id).character == ch))
                );
            }
            Item(Consumable::TrailblazeProjector) => {
                assert_eq!(
                    run.items
                        .projector_uses(crate::items::ProjectorKind::Trailblaze),
                    1
                )
            }
            Item(Consumable::PerfectTrailblazeProjector) => assert_eq!(
                run.items
                    .projector_uses(crate::items::ProjectorKind::PerfectTrailblaze),
                1
            ),
            Attachment(id) => {
                assert!(run.items.equipment().iter().any(|e| e.definition_id == id));
                assert_eq!(shop.attachment_price(), Some(160));
            }
            TrainUpgrade(_) | StatBonus(_) => assert_eq!(shop.upgrades().last(), Some(&product)),
            Power(_) | Refresh => {}
            Item(_) => unreachable!(),
        }
    }
    assert_eq!(seen.len(), 45);
    assert_eq!(
        seen.len() + 1,
        base.traits.trailblaze_shop().unwrap().offers.len()
    );
}

#[test]
fn all_stat_categories_stack_for_active_members_and_reactivate_once() {
    let mut run = rail(6);
    run.traits.grant_trailblaze_power(500);
    let unit = run.board.field()[0].unwrap();
    for id in (402..=424).filter(|&id| id != 413) {
        buy(&mut run, StatBonus(id));
    }
    buy(&mut run, StatBonus(402));
    let stats = |r: &RunState| r.member_investment_bonuses(unit).unwrap();
    let expected = crate::route::session::MemberBonuses {
        front_power: 110,
        back_power: 105,
        speed: 42,
        damage: 30,
        lucky_chance: 42,
        lucky_damage: 42,
        damage_reduction: DamageReduction::from_percent(30),
        ..crate::route::session::MemberBonuses::ZERO
    };
    assert_eq!(stats(&run), expected);
    for i in 1..6 {
        run.swap_positions(Field(i), Bench(i)).unwrap();
    }
    assert_eq!(stats(&run), crate::route::session::MemberBonuses::ZERO);
    run.swap_positions(Field(1), Bench(1)).unwrap();
    assert_eq!(stats(&run), expected);
}

#[test]
fn train_upgrades_have_a_shared_price_separate_from_engines_and_implants() {
    let mut run = rail(6);
    let shop = run.traits.trailblaze.as_mut().unwrap();
    let products = [
        TrainUpgrade(203),
        TrainUpgrade(204),
        TrainUpgrade(205),
        TrainUpgrade(201),
    ];
    shop.slots = Some(products.map(|p| shop.offers.iter().position(|o| o.product == p)));
    let choices = goods_on_display(&run);
    assert_eq!(choices.len(), 4);
    for (pos, expected) in [40, 80, 120].into_iter().enumerate() {
        let before = goods_on_display(&run);
        assert_eq!(before[pos].2, expected);
        assert_eq!(
            run.traits.trailblaze_shop().unwrap().enhancement_price(),
            Some(expected)
        );
        assert_eq!(before[3].2, 10);
        assert_eq!(
            run.traits.trailblaze_shop().unwrap().attachment_price(),
            Some(100)
        );
        assert!(run.buy_trailblaze_offer_with(choices[pos].0, |_| 0));
        assert!(!run.buy_trailblaze_offer_with(choices[pos].0, |_| panic!()));
    }
    let shop = run.traits.trailblaze_shop().unwrap();
    assert_eq!((shop.power(), shop.spent()), (960, 240));
    assert_eq!(shop.enhancement_price(), None);
    assert!(run.buy_trailblaze_offer_with(choices[3].0, |_| 0));
    buy(&mut run, TrainUpgrade(301));
    assert_eq!(run.traits.trailblaze_shop().unwrap().spent(), 260);
}

#[test]
fn upgrades_survive_engine_changes_and_reaching_ten_twice() {
    let mut run = rail(6);
    for n in [203, 204, 205, 201, 301] {
        buy(&mut run, TrainUpgrade(n));
    }
    let train = |r: &RunState| r.traits.trailblaze_shop().unwrap().train().unwrap();
    assert_eq!((train(&run).id, train(&run).speed), (301, Some(500)));
    assert_eq!(train(&run).fuel, 5);
    assert_eq!(train(&run).power_after_strikes(3), 60);
    let old = goods_on_display(&run);
    let key = run.catalog().s2_trait(100502).unwrap();
    add_members(&mut run, 4);
    assert_eq!(run.traits.status(key).active_threshold, 10);
    assert_eq!(train(&run).id, 301);
    let pending = goods_on_display(&run);
    assert_eq!(pending.len(), 1);
    let index = pending[0].0;
    assert_eq!(pending, [(index, TrainUpgrade(400), 0)]);
    assert!(!run.buy_trailblaze_offer_with(old[0].0, |_| panic!()));
    run.traits.close_trailblaze_shop();
    assert!(!run.buy_trailblaze_offer_with(index, |_| panic!()));
    assert!(run.show_trailblaze_shop(&mut |_| panic!()));
    assert_eq!(goods_on_display(&run), pending);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(goods_on_display(&run), old);
    assert!(!run.buy_trailblaze_offer_with(index, |_| panic!()));
    run.swap_positions(Field(0), Bench(0)).unwrap();
    run.traits.trailblaze.as_mut().unwrap().power = 0;
    let mut fork = run.clone();
    for branch in [&mut run, &mut fork] {
        assert!(branch.buy_trailblaze_offer_with(index, |_| panic!()));
        assert_eq!(goods_on_display(branch), old);
        assert!(!branch.buy_trailblaze_offer_with(index, |_| panic!()));
        assert_eq!(branch.traits.trailblaze_shop().unwrap().power(), 0);
        assert_eq!((train(branch).id, train(branch).speed), (400, Some(1199)));
    }
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.traits.status(key).active_threshold, 8);
    run.swap_positions(Field(0), Bench(0)).unwrap();
    assert_eq!(run.traits.status(key).active_threshold, 10);
    assert_eq!(train(&run).spent, 260);
    assert_eq!(train(&run).fuel, 5);
    assert_eq!(train(&run).power_after_strikes(3), 60);
    let shop = run.traits.trailblaze_shop().unwrap();
    assert_eq!(
        shop.upgrades()
            .iter()
            .filter(|&&p| p == TrainUpgrade(400))
            .count(),
        1
    );
    assert!(
        shop.offers
            .iter()
            .all(|off| !matches!(off.product, TrainUpgrade(_)) || !shop.eligible(off))
    );
}
