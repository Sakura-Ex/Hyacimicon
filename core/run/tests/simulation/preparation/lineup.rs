use super::*;

#[test]
fn phainon_uses_the_chosen_material_once_per_preparation() {
    let mut g = preparation(&[140802], &[]);
    let owner = field(&mut g, 140802, 0);
    let obs = g.observe();
    let op = obs
        .actions
        .operations
        .iter()
        .find(|op| matches!(op, Op::Lineup(LineupAction::SacrificeToPhainon { owner:id,.. }) if *id==owner))
        .unwrap();
    let Op::Lineup(LineupAction::SacrificeToPhainon { source, .. }) = *op else {
        unreachable!()
    };
    let amount = obs
        .run
        .unwrap()
        .board
        .cards
        .into_iter()
        .find(|c| c.id == source)
        .unwrap()
        .phainon_flame
        .unwrap();
    rejected(
        &mut g,
        Op::Lineup(LineupAction::SacrificeToPhainon {
            owner,
            source: owner,
        }),
    );
    verify_actions(&g, op);
    step(&mut g, op.clone());
    let after = g.observe();
    assert!(
        !after
            .actions
            .operations
            .iter()
            .any(|op| matches!(op, Op::Lineup(LineupAction::SacrificeToPhainon { .. })))
    );
    let run = after.run.unwrap();
    assert_eq!(run.traits.phainon_flame, amount);
    assert!(run.traits.phainon_sacrifice_used);
    assert!(!run.board.cards.iter().any(|c| c.id == source));
    rejected(&mut g, op.clone());
    check_replay(&g);
}

#[test]
fn dance_and_ranger_validate_fielded_units_and_follow_battle_positions() {
    let mut g = preparation(&[130602, 130702, 150402], &[Reward::Coins(50)]);
    while g.observe().run.unwrap().board.population_limit < 3 {
        step(&mut g, Op::Shop(ShopAction::BuyXp));
    }
    let first = field(&mut g, 130602, 0);
    let second = field(&mut g, 130702, 1);
    let other = field(&mut g, 150402, 2);
    rejected(
        &mut g,
        Op::Lineup(LineupAction::ChooseRanger { target: other }),
    );
    let pair = Op::Lineup(LineupAction::ChooseDancePartners { first, second });
    verify_actions(&g, &pair);
    rejected(
        &mut g,
        Op::Lineup(LineupAction::ChooseDancePartners {
            first,
            second: first,
        }),
    );
    rejected(
        &mut g,
        Op::Lineup(LineupAction::ChooseDancePartners {
            first,
            second: other,
        }),
    );
    step(&mut g, pair);
    step(
        &mut g,
        Op::Lineup(LineupAction::ChooseRanger { target: first }),
    );
    let check = |g: &RunSession, expected| {
        let mut fork = g.fork().unwrap();
        let roster = lineup(&mut fork);
        assert_eq!(roster.dance_partners, Some([first, second]));
        assert_eq!(roster.ranger, expected);
    };
    check(&g, Some(first));
    let back = g.observe().run.unwrap().board.front_len;
    let swap = Op::Lineup(LineupAction::Swap(
        Position::Field(0),
        Position::Field(back),
    ));
    step(&mut g, swap.clone());
    rejected(
        &mut g,
        Op::Lineup(LineupAction::ChooseRanger { target: first }),
    );
    check(&g, None);
    step(&mut g, swap);
    check(&g, Some(first));
    let free = g
        .observe()
        .run
        .unwrap()
        .board
        .bench
        .iter()
        .position(Option::is_none)
        .unwrap();
    step(
        &mut g,
        Op::Lineup(LineupAction::Swap(
            Position::Field(1),
            Position::Bench(free),
        )),
    );
    rejected(
        &mut g,
        Op::Lineup(LineupAction::ChooseDancePartners { first, second }),
    );
    assert!(lineup(&mut g.fork().unwrap()).dance_partners.is_none());
    check_replay(&g);
}

#[test]
fn switching_three_garden_members_in_shows_recruits_only_when_the_menu_opens() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[140502, 140402, 140602], &[Reward::Coins(50)]);
    while g.observe().run.unwrap().board.population_limit < 3 {
        step(&mut g, Op::Shop(ShopAction::BuyXp));
    }
    reposition_before_spotlight(&mut g);
    step(&mut g, Op::ReturnToPreparation);
    for (i, role) in [140502, 140402, 140602].into_iter().enumerate() {
        field(&mut g, role, i);
    }
    let pending = g
        .game()
        .unwrap()
        .run()
        .traits()
        .garden()
        .unwrap()
        .offer()
        .unwrap();
    let visible = |g: &RunSession| g.observe().run.unwrap().traits.garden.unwrap().visible_ids;
    assert!(visible(&g).is_empty());
    step(&mut g, Op::ReturnToSelection);
    assert!(visible(&g).is_empty());
    let pick = g
        .observe()
        .actions
        .operations
        .into_iter()
        .find(|op| matches!(op, Op::ChooseSpotlight { .. }))
        .unwrap();
    step(&mut g, pick);
    assert_eq!(g.observe().menu, Menu::Chimeras(pending));
    let ids: Vec<_> = visible(&g).into_iter().map(|i| i.0).collect();
    assert_eq!(ids, pending.choices.map(|o| o.chimera().unwrap()));
    step(&mut g, Op::Choose(0));
    assert_eq!(visible(&g).len(), 1);
    check_replay(&g);
}

#[test]
fn every_opening_role_keeps_its_identity_in_the_battle_input() {
    use run_core::simulation::observation::Menu;
    let roster = opening(135).observe().run.unwrap().board.characters;
    assert_eq!(roster.len(), 61);
    let mut ids = std::collections::BTreeSet::new();
    for entry in roster {
        let form = entry.form;
        let role = form.role.unwrap().number();
        assert!(ids.insert(role));
        let mut g = preparation(&[role], &[Reward::Coins(40)]);
        // 帕姆王和丹恒·腾荒需要额外的后排位置，保留开局前台。
        while g.observe().run.unwrap().board.population_limit < 5 {
            step(&mut g, Op::Shop(ShopAction::BuyXp));
        }
        let slot = if currency_wars_rules::requires_back_row(role) {
            g.observe().run.unwrap().board.front_len
        } else {
            0
        };
        let unit = field(&mut g, role, slot);
        // 银狼、克拉拉和饮月的首次上场会产生选择。
        match g.observe().menu {
            Menu::SilverWolf { .. } | Menu::Svarog(_) => {
                step(&mut g, Op::Choose(0));
            }
            Menu::Preparation => {}
            menu => panic!("unexpected menu for {role}: {menu:?}"),
        }
        let obs = g.observe();
        if let Some(op) = obs
            .actions
            .operations
            .into_iter()
            .find(|op| matches!(op, Op::Lineup(LineupAction::ChooseImbibitorTrait(_))))
        {
            step(&mut g, op);
        }
        let run = g.game().unwrap().run();
        assert_eq!(run.catalog().s2_character(role), Some(form.character));
        assert_eq!(run.character_form(run.unit(unit).character), form);
        let input = lineup(&mut g);
        let member = input
            .members
            .iter()
            .find(|member| member.unit == unit)
            .unwrap();
        assert_eq!(member.field, slot);
        assert_eq!(member.role.number(), role);
        assert_eq!(member.cost, form.cost);
    }
    assert!(ids.contains(&151112));
    assert!(!ids.contains(&151122) && !ids.contains(&151132));
}
