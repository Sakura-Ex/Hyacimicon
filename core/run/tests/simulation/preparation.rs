//! 通过整局的晶矿、换位和道具操作构造局面，并复核诊断回放。
use super::*;
use run_core::route::session::{GearAction, LineupAction, ShopAction};
use run_core::{
    Position, UnitId,
    board::FieldOccupant,
    items::{Consumable, CrystalDrop, CrystalQuality, CrystalReward as Reward, EquipmentLocation},
    simulation::observation::Reserve,
};

pub(super) fn preparation(roles: &[u32], extras: &[Reward]) -> RunSession {
    let mut g = opening(135);
    let mut contents = extras.to_vec();
    for &role in roles {
        contents.push(Reward::Character(
            g.game()
                .unwrap()
                .run()
                .catalog()
                .s2_character(role)
                .unwrap(),
        ));
    }
    let ActionResult::Battle(first) = step(&mut g, Op::Start) else {
        panic!()
    };
    step(
        &mut g,
        Op::Finish {
            attempt: first.id,
            result: NodeResult::Win,
            progress: 100.,
            report: BattleReport::default(),
            drops: vec![CrystalDrop {
                quality: CrystalQuality::Gold,
                contents: contents.into_boxed_slice(),
            }],
        },
    );
    let (id, _) = *g.observe().run.unwrap().inventory.crystals.last().unwrap();
    step(&mut g, Op::OpenCrystal(id));
    g
}

pub(super) fn field(g: &mut RunSession, role: u32, slot: usize) -> UnitId {
    let run = g.game().unwrap().run();
    let target = run.catalog().s2_character(role).unwrap();
    let board = g.observe().run.unwrap().board;
    let unit = board
        .cards
        .iter()
        .find(|c| c.unit.character == target)
        .unwrap()
        .id;
    let position = board
        .field
        .iter()
        .position(|&x| x == Some(FieldOccupant::Unit(unit)))
        .map(Position::Field)
        .or_else(|| {
            board
                .bench
                .iter()
                .position(|&x| x == Some(Reserve::Unit(unit)))
                .map(Position::Bench)
        })
        .unwrap();
    if position != Position::Field(slot) {
        step(
            g,
            Op::Lineup(LineupAction::Swap(Position::Field(slot), position)),
        );
    }
    unit
}

fn check_replay(g: &RunSession) {
    #[cfg(feature = "diagnostics")]
    {
        let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
        let replay = RunSession::replay_all(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(g.trace(), replay.trace());
        // 回放重新签发光环句柄，按操作记录中的选择顺序关联同一枚光环。
        let mut expected = g.observe().run.unwrap();
        let history = g.game().unwrap().run().spotlights().history();
        let replayed = replay.game().unwrap().run().spotlights().history();
        assert_eq!(history.len(), replayed.len());
        for entry in &mut expected.spotlights {
            let index = history
                .iter()
                .position(|row| row.handle == entry.handle)
                .unwrap();
            entry.handle = replayed[index].handle;
        }
        assert_eq!(expected, replay.observe().run.unwrap());
    }
    #[cfg(not(feature = "diagnostics"))]
    assert_eq!(g.observe(), g.fork().unwrap().observe());
}

fn rejected(g: &mut RunSession, op: Op) {
    let before = g.observe();
    assert!(!before.actions.operations.contains(&op));
    let err = g.validate_action(before.actions.step, &op).unwrap_err();
    assert_eq!(g.submit(before.actions.step, op).unwrap_err(), err);
    assert_eq!(before, g.observe());
}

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
        step(&mut g, super::observation::choose(&view));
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

fn lineup(
    g: &mut RunSession,
) -> run_core::route::session::BattleRoster<run_core::route::session::BattleUnitInput> {
    let ActionResult::Battle(start) = step(g, Op::Start) else {
        panic!()
    };
    g.game().unwrap().battle_input(start.id).unwrap().roster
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

fn only_choices(g: &mut RunSession, expected: usize) {
    let actions = g.observe().actions;
    assert_eq!(actions.parameterized, None);
    assert_eq!(actions.operations.len(), expected);
    assert!(
        actions
            .operations
            .iter()
            .all(|op| matches!(op, Op::Choose(_)))
    );
    rejected(g, Op::Start);
    rejected(g, Op::Shop(ShopAction::Refresh));
    rejected(g, Op::Wait(1));
    rejected(
        g,
        Op::Lineup(LineupAction::Swap(Position::Field(0), Position::Bench(0))),
    );
    rejected(g, Op::ReturnToSelection);
    rejected(g, Op::Choose(usize::MAX));
    verify_actions(g, &actions.operations[0]);
}

#[test]
fn silver_wolf_unlocks_in_star_order_and_cannot_skip_the_console() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[150602; 9], &[]);
    let wolf = field(&mut g, 150602, 0);
    let mut chosen = Vec::new();
    for expected in 1..=3 {
        let Menu::SilverWolf { star, options } = g.observe().menu else {
            panic!("{:?}", g.observe().menu)
        };
        assert_eq!(star, expected);
        assert_ne!(options[0], options[1]);
        for id in options {
            assert_eq!(
                currency_wars_rules::silver_wolf_console_star(id.number()),
                Some(star)
            );
        }
        only_choices(&mut g, 2);
        assert_eq!(g.observe(), g.fork().unwrap().observe());
        #[cfg(feature = "diagnostics")]
        {
            let mut trace = g.trace().unwrap().clone();
            trace.events.last_mut().unwrap().visible.swap(0, 1);
            assert!(matches!(
                RunSession::replay_all(trace),
                Err(Error::ReplayMismatch { .. })
            ));
        }
        let mut fork = g.fork().unwrap();
        step(&mut fork, Op::Choose(1));
        assert_eq!(
            fork.observe()
                .run
                .unwrap()
                .traits
                .silver_wolf_console
                .last(),
            Some(&options[1].number())
        );
        step(&mut g, Op::Choose(0));
        chosen.push(options[0].number());
        assert_eq!(g.observe().run.unwrap().traits.silver_wolf_console, chosen);
    }
    check_replay(&g);
    let team = lineup(&mut g);
    assert_eq!(
        team.members
            .iter()
            .find(|m| m.unit == wolf)
            .unwrap()
            .silver_wolf_console,
        chosen
    );
}

#[test]
fn svarog_starts_with_three_colors_and_keeps_the_next_choices_on_fork() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[110702], &[]);
    field(&mut g, 110702, 0);
    let Menu::Svarog(first) = g.observe().menu else {
        panic!()
    };
    assert_eq!(
        first
            .iter()
            .map(|(id, cost)| (id.number(), *cost))
            .collect::<Vec<_>>(),
        [(1001, 0), (2001, 0), (3001, 0)]
    );
    only_choices(&mut g, 3);
    step(&mut g, Op::Choose(0));
    assert_eq!(lineup(&mut g).svarog, [1001]);
    win(&mut g);
    let Menu::Svarog(next) = g.observe().menu else {
        panic!("{:?}", g.observe().menu)
    };
    assert_eq!(next.len(), 4);
    assert_eq!(next[3].0.number(), 4001);
    assert_eq!(next[3].1, 0);
    assert!(
        !next
            .iter()
            .any(|(id, _)| matches!(id.number(), 1001 | 1003 | 5001))
    );
    assert_eq!(g.observe(), g.fork().unwrap().observe());
    let coins = g.observe().run.unwrap().coins;
    let available = next.iter().filter(|(_, cost)| *cost <= coins).count();
    only_choices(&mut g, available);
    for (i, (id, price)) in next.iter().enumerate() {
        let mut fork = g.fork().unwrap();
        if *price > coins {
            rejected(&mut fork, Op::Choose(i));
            continue;
        }
        step(&mut fork, Op::Choose(i));
        let state = fork.observe().run.unwrap();
        assert_eq!(state.coins, coins - price);
        assert_eq!(state.traits.svarog_enhancements, [1001, id.number()]);
        check_replay(&fork);
    }
}

#[test]
fn three_star_clara_can_unlock_five_more_selections_once() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[110702; 9], &[]);
    field(&mut g, 110702, 0);
    step(&mut g, Op::Choose(2));
    step(&mut g, Op::Start);
    win(&mut g);
    let Menu::Svarog(next) = g.observe().menu else {
        panic!()
    };
    let ultimate = next.iter().position(|(id, _)| id.number() == 5001).unwrap();
    step(&mut g, Op::Choose(ultimate));
    for remaining in (1..=5).rev() {
        let obs = g.observe();
        assert_eq!(obs.run.unwrap().traits.svarog_pending, remaining);
        let Menu::Svarog(choices) = obs.menu else {
            panic!()
        };
        assert_eq!(choices.len(), 4);
        assert!(choices.iter().all(|(id, _)| id.number() != 5001));
        rejected(&mut g, Op::Gear(GearAction::SellEquipment(0)));
        step(&mut g, Op::Choose(3));
    }
    assert_eq!(g.observe().run.unwrap().traits.svarog_pending, 0);
    check_replay(&g);
}

fn reposition_before_spotlight(g: &mut RunSession) {
    use run_core::simulation::observation::Menu;
    for _ in 0..90 {
        let view = g.observe();
        let open = Op::OpenSpotlight(SpotlightMode::Boss);
        if view.actions.operations.contains(&open) {
            step(g, open);
            return;
        }
        if matches!(view.menu, Menu::Battle(_)) {
            win(g);
        } else {
            step(g, super::observation::choose(&view));
        }
    }
    panic!("boss spotlight not reached");
}

#[test]
fn console_interrupts_spotlight_repositioning_and_resumes_the_saved_pair() {
    use run_core::simulation::observation::Menu;
    let mut g = preparation(&[150602], &[]);
    reposition_before_spotlight(&mut g);
    let saved = g.observe().menu;
    step(&mut g, Op::ReturnToPreparation);
    let previous = g.observe().menu;
    field(&mut g, 150602, 0);
    assert!(matches!(g.observe().menu, Menu::SilverWolf { .. }));
    only_choices(&mut g, 2);
    step(&mut g, Op::Choose(0));
    assert_eq!(g.observe().menu, previous);
    step(&mut g, Op::ReturnToSelection);
    assert_eq!(g.observe().menu, saved);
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
