use super::*;

#[test]
fn two_extra_slots_and_their_bonus_expire_together() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(352901).unwrap();
    let (mut run, _) = select_first(baseline.clone(), id);
    assert_eq!(run.population_limit(), baseline.population_limit() + 2);
    assert_eq!(run.field_slot_limit(), baseline.field_slot_limit() + 2);
    assert_eq!(
        crate::effect::CombatHealth::preview(&run, 10, 0, 0).remaining,
        70
    );
    assert!((run.investment_bonuses().damage_reduction.percent() - 4.).abs() < 1e-5);
    let handle = run.effects.records().last().unwrap().handle;
    assert!(run.set_effect_active(handle, false));
    assert_eq!(run.population_limit(), baseline.population_limit());
    assert!(run.board.field_slots().eq(baseline.board.field_slots()));
}

#[test]
fn coins_and_difficulty_use_separate_modifiers() {
    let (run, _) = selected(260601);
    assert_eq!(run.economy.coins(), 108);
    assert_eq!(
        run.enemy_difficulty_delta(NodeKind::Battle),
        run.shop.difficulty().investment_difficulty_rate() - 5
    );
}

#[test]
fn sale_and_refresh_credits_follow_settlement() {
    let (mut run, _) = selected(303701);
    let character = run.catalog().character_id(5, 1);
    let extra = run.grant_reward_unit(crate::Unit {
        character,
        stars: 4,
    });
    let value = run.sale_price(run.board.field()[0].unwrap()) + run.sale_price(extra);
    let boss = crate::route::CompletedNode::Boss(crate::route::NodeResult::Win);
    assert_eq!(run.preview_node(boss, 0).gold.investment_gold, value);
    assert_eq!(run.settle_node(boss, 0).gold.investment_gold, value);
    assert_eq!(run.settle_node(boss, 0).gold.investment_gold, 0);
    assert!(run.units.contains(extra));
    let before = run.free_shop_refreshes();
    run.enter_investment_node(&mut |_| 0);
    assert_eq!(run.free_shop_refreshes(), before + 1);
}

#[test]
fn health_recovery_scales_with_available_coins() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(303801).unwrap();
    let (run, _) = select_first(baseline.clone(), id);
    assert_eq!((run.economy.coins(), run.health().current), (90, 100));
    for (balance, expected) in [(0, 1), (23, 23), (u32::MAX, 100)] {
        let mut r = baseline.clone();
        r.set_coins(balance);
        pick(&mut r, 2, [303801, 100101, 100201]);
        assert_eq!((r.economy.coins(), r.health().current), (90, expected));
    }
}

#[test]
fn npc_and_gear_arrive_with_the_cash_grant() {
    let (run, _) = selected(332401);
    assert_eq!(run.economy.coins(), 568);
    let npc = run.board.npcs().last().unwrap();
    assert_eq!((npc.npc_id, npc.equipment), (903, [Some(352201); 3]));
    assert!(
        run.items
            .equipment()
            .iter()
            .map(|e| e.definition_id)
            .eq([352201; 6])
    );
}

#[test]
fn experience_discount_starts_at_level_eight() {
    let (mut run, _) = selected(103701);
    assert_eq!((run.economy.level(), run.economy.experience()), (7, 4));
    for (level, coins) in [(7, 4), (8, 3), (9, 3)] {
        assert!(run.set_shop_progress(level, 0));
        assert_eq!(
            run.shop_xp_price(),
            crate::transaction::ShopXpPrice::Coins(coins)
        );
    }
}

#[test]
fn summoned_ally_keeps_its_field_slot_across_nodes() {
    let (mut run, _) = selected(303201);
    let npc = run.board.npcs()[1];
    assert_eq!((npc.npc_id, npc.equipment), (901, [None; 3]));
    assert_eq!(npc.field, run.board.field().len() - 1);
    assert_eq!(run.economy.coins(), 300);
    run.enter_investment_node(&mut |_| panic!());
    assert_eq!(run.economy.coins(), 500);
}

#[test]
fn diamond_income_counts_the_new_npc() {
    let baseline = catalog_state();
    let id = InvestmentId::from_id(305201).unwrap();
    let (mut run, _) = select_first(baseline.clone(), id);
    let npc = run.board.npcs()[1];
    assert_eq!((npc.npc_id, npc.field), (902, run.board.field().len() - 1));
    assert_eq!(npc.equipment, [Some(350701); 3]);
    assert_eq!(run.population_limit(), baseline.population_limit() + 4);
    assert_eq!(run.items.equipment().len(), 9);
    assert!(
        run.items
            .equipment()
            .iter()
            .all(|e| e.definition_id == crate::generated_run_catalog::STAR_EMBLEMS[0])
    );
    let coins = run.economy.coins();
    run.economy.credit(run.items.advance_diamonds());
    assert_eq!(run.economy.coins(), coins);
    run.economy.credit(run.items.advance_diamonds());
    assert_eq!(run.economy.coins(), coins);
    run.economy.credit(run.items.advance_diamonds());
    assert_eq!(run.economy.coins(), coins + 3);
}
