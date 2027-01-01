use super::*;

#[test]
fn aha_rewards_gain_power_then_refund_and_moon_membership_can_ascend() {
    let (mut run, rules) = setup_with_miracles(100);
    crate::tests::place_unit(&mut run, Field(0), rules.aha, 1);
    for _ in 0..5 {
        fight(&mut run);
        run.refresh_shop(|n| if n == 57 { 45 } else { 0 });
        assert_eq!(miracle(&run).id(), 346);
        run.buy_aha_offer(|_| unreachable!()).unwrap();
    }
    assert_eq!(run.character_cost(rules.aha), 5);
    assert_eq!(run.economy.coins(), 80);
    for (slot, i) in (4..8).enumerate() {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(slot + 1), ch, if i == 7 { 2 } else { 3 });
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().moon_stars, 11);
    fight(&mut run);
    run.refresh_shop(|n| if n == 57 { 34 } else { 0 });
    run.buy_aha_offer(|_| unreachable!()).unwrap();
    assert_eq!(run.traits.extra_traits(rules.aha), &[rules.moon_game]);
    assert_eq!(run.character_cost(rules.aha), 7);
    assert_eq!(run.economy.coins(), 68);
}

#[test]
fn crystal_pays_refunds_and_other_rewards_at_the_coin_limit() {
    use crate::items::{CrystalQuality, CrystalReward};
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    let id = run.add_crystal(
        CrystalQuality::Gold,
        [CrystalReward::Character(rules.aha), CrystalReward::Coins(2)],
    );
    run.set_coins(u32::MAX - 6);
    run.open_crystal(id).unwrap();
    assert_eq!(run.economy.coins(), u32::MAX);
}

#[test]
fn gift_restores_sold_aha_before_recurring_boss_recruitment() {
    use crate::items::CrystalReward;
    let (mut run, rules) = setup();
    let body = reach_five(&mut run, rules.aha);
    run.sell_unit(body);
    run.bind_effects(
        crate::effect::EffectSource::Trait(rules.elation),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::RecurringRecruit {
                character: rules.aha,
                after_supply: 0,
            },
        )],
    );
    let gift = [CrystalReward::Character(rules.aha)];
    run.set_coins(0);
    run.grant_bundle(gift.into());
    run.grant_entry_recruits();
    assert_eq!(run.economy.coins(), 5);
}

#[test]
fn entry_refunds_before_investment_and_lethal_defeat_skips_the_next_entry() {
    use crate::{
        Health,
        route::{CompletedNode, NodeOutcome, NodeResult, RouteChange, RouteProgress, RouteStage},
    };
    let (mut run, rules) = setup();
    reach_five(&mut run, rules.aha);
    run.set_health(Health {
        current: 1,
        maximum: 100,
    });
    let mut route = RouteProgress::default();
    route.complete_node(&mut run, |_| 0).unwrap();
    run.bind_effects(
        crate::effect::EffectSource::Trait(rules.elation),
        &[crate::effect::Effect::On(
            crate::effect::Trigger::RecurringRecruit {
                character: rules.aha,
                after_supply: 0,
            },
        )],
    );
    run.set_coins(u32::MAX - 4);
    route.complete_node(&mut run, |_| 0).unwrap();
    assert_eq!(route.stage(), RouteStage::InvestmentChoice);
    assert_eq!(run.economy.coins(), u32::MAX);
    run.set_coins(0);
    route.complete_investment(&mut run, |_| 0).unwrap();
    assert_eq!(run.economy.coins(), 0);
    let income = run
        .preview_node(CompletedNode::Battle(NodeResult::Loss), u32::MAX)
        .gold
        .total();
    run.set_coins(u32::MAX - income);
    route.start_battle(&run).unwrap();
    let (_, next) = route
        .finish_node(
            &mut run,
            NodeOutcome::Combat {
                result: NodeResult::Loss,
                progress_percent: 0.,
            },
            |_| 0,
        )
        .unwrap();
    assert_eq!(next, RouteChange::Finished);
    assert_eq!(run.economy.coins(), u32::MAX);
}

#[test]
fn crystal_can_promote_aha_straight_to_seven_without_a_refund() {
    use crate::items::{CrystalQuality, CrystalReward};
    let (mut run, rules) = setup();
    let aha = rules.aha;
    crate::tests::place_unit(&mut run, Field(0), aha, 1);
    for _ in 0..3 {
        run.grant_reward_character(aha);
    }
    for i in 0..3 {
        let ch = run.catalog().character_id(1, i);
        crate::tests::place_unit(&mut run, Field(i + 1), ch, 3);
    }
    assert_eq!(run.traits.moon_lord_progress().unwrap().power, 4);
    assert_eq!(run.character_cost(aha), 4);
    let id = run.add_crystal(
        CrystalQuality::Gold,
        [CrystalReward::Character(aha), CrystalReward::Character(aha)],
    );
    run.set_coins(u32::MAX);
    run.open_crystal(id).unwrap();
    assert_eq!(run.character_cost(aha), 7);
    assert_eq!(run.economy.coins(), u32::MAX);
    assert_eq!(run.units().filter(|(_, u)| u.character == aha).count(), 2);
}
