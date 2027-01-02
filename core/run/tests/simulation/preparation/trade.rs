use super::*;

#[test]
fn train_inventory_and_buying_are_replayable_through_visible_actions() {
    use run_core::items::ProjectorKind;
    let mut g = preparation(
        &[100402, 122402, 131302, 111202],
        &[
            Reward::Coins(50),
            Reward::Item(Consumable::InternTrailblazeProjector),
        ],
    );
    while g.observe().run.unwrap().board.population_limit < 3 {
        step(&mut g, Op::Shop(ShopAction::BuyXp));
    }
    let welt = field(&mut g, 100402, 0);
    field(&mut g, 122402, 1);
    let sunday = field(&mut g, 131302, 2);
    let use_copy = |target| {
        Op::Gear(GearAction::UseProjector {
            kind: ProjectorKind::InternTrailblaze,
            target,
        })
    };
    rejected(&mut g, use_copy(sunday));
    let outside = g
        .game()
        .unwrap()
        .run()
        .catalog()
        .s2_character(111202)
        .unwrap();
    let outside = g
        .observe()
        .run
        .unwrap()
        .board
        .cards
        .into_iter()
        .find(|c| c.unit.character == outside)
        .unwrap();
    rejected(&mut g, use_copy(outside.id));
    step(&mut g, use_copy(welt));
    let ActionResult::Battle(s) = step(&mut g, Op::Start) else {
        panic!()
    };
    step(
        &mut g,
        Op::Finish {
            attempt: s.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![],
        },
    );
    for _ in 0..8 {
        let view = g.observe();
        if view
            .actions
            .operations
            .contains(&Op::Shop(ShopAction::OpenTrailblaze))
        {
            break;
        }
        step(&mut g, crate::observation::choose(&view));
    }
    step(&mut g, Op::Shop(ShopAction::OpenTrailblaze));
    let train = |g: &RunSession| g.observe().run.unwrap().shop.train.unwrap();
    let before = train(&g);
    assert_eq!(before.pam_remaining, Some(500));
    assert_eq!(before.enhancement_price, Some(40));
    assert_eq!(before.attachment_price, Some(100));
    assert_eq!(before.offers.len(), 4);
    let (i, item) = before
        .offers
        .iter()
        .find(|(_, item)| item.price <= before.power)
        .unwrap();
    let op = Op::Shop(ShopAction::BuyTrailblaze(*i));
    assert!(g.observe().actions.operations.contains(&op));
    let mut fork = g.fork().unwrap();
    step(&mut fork, op.clone());
    assert_eq!(train(&g), before);
    step(&mut g, op);
    let bought = train(&g);
    assert_eq!(train(&fork), bought);
    assert_eq!(bought.spent, item.price);
    assert_eq!(bought.pam_remaining, Some(500 - item.price));
    assert_eq!(bought.offers.len(), 4);
    step(&mut g, Op::Shop(ShopAction::CloseTrailblaze));
    assert!(train(&g).offers.is_empty());
    step(&mut g, Op::Shop(ShopAction::OpenTrailblaze));
    assert_eq!(train(&g), bought);
    check_replay(&g);
}

#[test]
fn ordinary_privilege_card_selects_bag_and_equipped_gear_by_instance() {
    let mut g = preparation(
        &[],
        &[
            Reward::Item(Consumable::PrivilegeCard),
            Reward::Equipment(47030101),
            Reward::Equipment(47030101),
            Reward::Equipment(350201),
        ],
    );
    let obs = g.observe().run.unwrap();
    let gear = &obs.inventory.equipment;
    let card = obs
        .inventory
        .consumables
        .iter()
        .find(|x| x.kind == Consumable::PrivilegeCard)
        .unwrap()
        .id;
    let unit = obs.board.cards[0].id;
    let [first, second, basic] = gear[gear.len() - 3..]
        .iter()
        .map(|x| x.item.instance_id)
        .collect::<Vec<_>>()
        .try_into()
        .unwrap();
    step(
        &mut g,
        Op::Gear(GearAction::Equip {
            instance: second,
            unit,
        }),
    );
    let upgrade = |instance| Op::Gear(GearAction::UsePrivilege { card, instance });
    rejected(&mut g, upgrade(basic));
    verify_actions(&g, &upgrade(first));
    assert!(g.observe().actions.operations.contains(&upgrade(second)));
    step(&mut g, upgrade(second));
    let inventory = g.observe().run.unwrap().inventory;
    let item = |id| {
        inventory
            .equipment
            .iter()
            .find(|x| x.item.instance_id == id)
            .unwrap()
            .item
    };
    assert_eq!(item(second).location, EquipmentLocation::Bag);
    assert_eq!(item(second).definition_id, 47040101);
    assert_eq!(item(first).definition_id, 47030101);
    assert!(!inventory.consumables.iter().any(|x| x.id == card));
    rejected(&mut g, upgrade(first));
    check_replay(&g);
}

#[test]
fn jade_purchase_and_reroll_round_trip_through_legal_actions_forks_and_trace() {
    let mut g = preparation(&[131402; 9], &[Reward::Coins(100)]);
    let market = |game: &RunSession| game.observe().run.unwrap().shop.jade;
    assert!(market(&g).is_none());
    field(&mut g, 131402, 0);
    let before = market(&g).unwrap();
    assert_eq!(before.rank, 3);
    let sku = before.rotating[0].unwrap().sku;
    let op = Op::Shop(ShopAction::BuyJade(sku));
    let offers = g.legal_actions();
    assert!(offers.operations.contains(&op));
    assert!(
        offers
            .operations
            .contains(&Op::Shop(ShopAction::RefreshJade))
    );
    g.validate_action(offers.step, &op).unwrap();
    assert_eq!(market(&g), Some(before));
    let mut fork = g.fork().unwrap();
    for game in [&mut g, &mut fork] {
        step(game, op.clone());
        rejected(game, op.clone());
        assert_eq!(market(game).unwrap().rotating[0], None);
        step(game, Op::Shop(ShopAction::RefreshJade));
        let new = market(game).unwrap();
        assert_eq!(new.signature, before.signature);
        assert_eq!(new.offers().count(), 4);
    }
    assert_eq!(market(&g), market(&fork));
    check_replay(&g);
}
