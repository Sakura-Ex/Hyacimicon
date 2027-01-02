impl CompanionRoll {
    pub(crate) fn fixture(effect: u32) -> Self {
        let i = EFFECTS
            .iter()
            .position(|pool| pool.contains(&effect))
            .expect("eligible companion");
        Self {
            regular: Companion {
                id: CompanionId(i as u8 + 2),
                effect: CompanionEffectId(effect),
            },
            hack: false,
        }
    }
}
use super::*;
use crate::simulation::{Operation, RunSession};

fn fixture(effect: u32) -> RunState {
    // 使用无开局奖励、无占位的伙伴和固定环境，避免测试继承其他变体的 NPC。
    let (mut g, index) = (0..10000)
        .find_map(|seed| {
            let game = RunSession::new(seed);
            if !matches!(game.companion().effect.0, 103002 | 103004) {
                return None;
            }
            let crate::simulation::View::Environments { options, .. } = game.decision().1 else {
                return None;
            };
            let i = options.iter().position(|id| id.number() == 135)?;
            Some((game, i))
        })
        .unwrap();
    g.submit(g.decision().0, Operation::Choose(index)).unwrap();
    let mut run = g.game().unwrap().run().clone();
    run.companion = State::default();
    run.companion.init(Companion {
        id: CompanionId(((effect - 100000) / 1000) as u8),
        effect: CompanionEffectId(effect),
    });
    run
}

#[test]
fn portraits_rank_all_slots_and_keep_distinct_prompts_on_ties() {
    use crate::Position;
    use TeaOption::Copy;
    let mut run = fixture(112001);
    run.set_shop_progress(9, 0);
    for i in 0..run.board.field().len() {
        if run.board.field()[i].is_some() {
            run.set_position(Position::Field(i), None).unwrap();
        }
    }
    for (i, (role, stars)) in [(100402, 1), (131002, 2), (110702, 1), (131502, 1)]
        .into_iter()
        .enumerate()
    {
        let character = run.catalog().s2_character(role).unwrap();
        let unit = crate::tests::place_unit(&mut run, Position::Field(i), character, stars);
        if i == 0 {
            assert_eq!(run.portraits().len(), 3);
            assert!(
                run.portraits()
                    .iter()
                    .all(|o| matches!(o, Copy { role: 100402, .. }))
            );
        }
        if i == 3 {
            let piece = run.add_equipment(350201);
            assert!(run.equip_from_bag(piece, unit));
        }
    }
    let choices = run.tea_options();
    assert_eq!(
        choices,
        [
            Copy {
                basis: Portrait::Stars,
                role: 131002
            },
            Copy {
                basis: Portrait::Cost,
                role: 110702
            },
            Copy {
                basis: Portrait::Equipment,
                role: 131502
            },
            TeaOption::Heal
        ]
    );
    let count = run.units().count();
    run.tea_event(choices[1], &mut |_| 0);
    assert_eq!(run.units().count(), count + 1);
}
#[test]
fn support_can_draw_every_eligible_character_once_per_delivery() {
    for (effect, node, cost, stars, count) in [
        (105006, NodeId(1, 4), 2, 1, 1),
        (105006, NodeId(1, 7), 1, 1, 2),
        (105006, NodeId(2, 2), 2, 2, 1),
        (105006, NodeId(3, 2), 5, 1, 1),
        (105006, NodeId(3, 6), 5, 1, 1),
        (105007, NodeId(1, 4), 2, 2, 1),
        (105007, NodeId(1, 7), 1, 1, 4),
        (105007, NodeId(2, 2), 5, 1, 1),
        (105007, NodeId(3, 2), 5, 1, 1),
        (105007, NodeId(3, 6), 5, 2, 1),
    ] {
        let base = fixture(effect);
        let roles: Vec<_> = base.characters_at_cost(cost).collect();
        for (index, &character) in roles.iter().enumerate() {
            let mut run = base.clone();
            let copies = |state: &RunState| {
                state
                    .units()
                    .filter(|(_, u)| u.character == character)
                    .map(|(_, u)| u.copies())
                    .sum::<u32>()
            };
            let mut draws = 0;
            run.mechanical_support(node, &mut |n| {
                assert_eq!(n, roles.len());
                draws += 1;
                index
            });
            assert_eq!(draws, 1);
            assert_eq!(
                copies(&run) - copies(&base),
                count * crate::Unit { character, stars }.copies()
            );
        }
    }
}
#[test]
fn support_matches_recorded_nodes_and_sends_four_separate_copies() {
    for high in [false, true] {
        let mut run = fixture(if high { 105007 } else { 105006 });
        let value = |run: &RunState| {
            run.units()
                .map(|(_, unit)| {
                    unit.copies() * u32::from(run.actual_cost(unit.character).number())
                })
                .sum::<u32>()
        };
        let mut changes = Vec::new();
        for node in crate::route::ROUTE {
            let before = value(&run);
            run.mechanical_support(node.key, &mut |n| n - 1);
            let delta = value(&run) - before;
            if delta > 0 {
                changes.push((node.key, delta));
            }
            if high && node.key == NodeId(1, 7) {
                let role = run.catalog().s2_character(150302).unwrap();
                assert!(
                    run.units()
                        .any(|(_, unit)| unit.character == role && unit.stars == 2)
                );
            }
        }
        let amounts = if high {
            [6, 4, 5, 5, 15]
        } else {
            [2, 2, 6, 5, 5]
        };
        assert_eq!(
            changes,
            [(1, 4), (1, 7), (2, 2), (3, 2), (3, 6)]
                .map(|(a, b)| NodeId(a, b))
                .into_iter()
                .zip(amounts)
                .collect::<Vec<_>>()
        );
    }
}
#[test]
fn trio_uses_role_tags_and_correct_stars() {
    let mut run = fixture(103008);
    let copies = |run: &RunState| {
        [122402, 800902, 121302].map(|id| {
            run.units()
                .filter(|(_, u)| run.catalog().s2_role(u.character) == Some(id))
                .map(|(_, u)| u.copies())
                .sum::<u32>()
        })
    };
    let [a, b, c] = copies(&run);
    run.tea_event(TeaOption::Event, &mut |_| 0);
    assert_eq!(copies(&run), [a + 3, b + 1, c + 1]);
}
#[test]
fn protection_once_per_game_or_plane() {
    for (effect, plane) in [(102001, 1), (102002, 2), (102003, 3), (102007, 1)] {
        let mut state = fixture(effect).companion;
        assert_eq!(state.protects(), plane == 1);
        state.set_plane(plane);
        assert!(state.protects());
        state.protected = true;
        assert!(!state.protects());
        state.set_plane(plane);
        assert!(!state.protects());
        if plane < 3 {
            state.set_plane(plane + 1);
            assert_eq!(state.protects(), effect == 102007);
        }
    }
}
#[test]
fn xp_bonus_only_for_purchases_in_target_plane() {
    let mut run = fixture(103002);
    run.set_coins(100);
    run.set_shop_progress(6, 0);
    let mut other = run.clone();
    run.companion.set_plane(2);
    assert_eq!(
        run.buy_shop_xp().unwrap().1,
        other.buy_shop_xp().unwrap().1 + 1
    );
    run.companion.set_plane(3);
    assert_eq!(run.companion.xp(), 0);
}
#[test]
fn contract_tracks_paid_and_free_manual_rolls_once() {
    let mut run = fixture(108001);
    run.companion.accept(ContractId(10800105));
    run.set_coins(100);
    run.refresh_shop(|_| 0);
    assert_eq!(run.companion.contract().unwrap().progress, 0);
    for _ in 0..10 {
        run.buy_shop_refresh_at(0, |_| 0).unwrap();
    }
    let before = run.economy.coins();
    run.check_contract(false);
    run.check_contract(false);
    assert_eq!(run.economy.coins(), before + 8);
    assert!(run.companion.contract().unwrap().complete);
}
#[test]
fn hole_replaces_exactly_one_purchase() {
    for effect in [105003, 105004] {
        let mut run = fixture(effect);
        run.set_coins(100);
        run.refresh_shop(|_| 0);
        let i = run.companion.black_hole_slot().unwrap();
        let cost = run
            .actual_cost(run.shop.unit(i).unwrap().character)
            .number();
        run.buy_with_companion(i, &mut |_| 0).unwrap();
        assert_eq!(
            run.actual_cost(run.shop.unit(i).unwrap().character)
                .number(),
            if effect == 105003 { cost } else { 3 }
        );
        assert_eq!(run.companion.black_hole_slot(), None);
    }
}
#[test]
fn market_rolls_only_seven_times_at_its_reward_node() {
    let mut run = fixture(107002);
    let node = crate::route::ROUTE[7];
    run.enter_companion(node, &mut |_| 0);
    assert_eq!(run.market_timer(3999, &mut |_| 0), 0);
    assert_eq!(
        run.companion.market_refreshes(),
        Some(MarketTimer {
            remaining: 7,
            next_ms: 1
        })
    );
    run.set_coins(11);
    assert_eq!(
        run.buy_shop_refresh(|_| panic!()),
        Err(crate::shop::PurchaseError::ShopBlocked)
    );
    assert!(run.preview_shop_refresh(0).is_err());
    assert_eq!(run.market_timer(1, &mut |_| 0), 1);
    assert_eq!(
        run.companion.market_refreshes(),
        Some(MarketTimer {
            remaining: 6,
            next_ms: 4000
        })
    );
    assert_eq!(run.market_timer(u32::MAX, &mut |_| 0), 6);
    assert_eq!(run.companion.market_refreshes(), None);
    assert_eq!(run.market_timer(4000, &mut |_| 0), 0);
    assert_eq!(run.economy.coins(), 11);
    run.buy_shop_refresh(|_| 0).unwrap();
    assert_eq!(run.economy.coins(), 9);
    run.enter_companion(crate::route::ROUTE[8], &mut |_| 0);
    assert_eq!(run.companion.market_refreshes(), None);
}
#[test]
fn hidden_coffee_preserves_last_hp_and_uses_visible_recipe() {
    let mut run = fixture(104001);
    run.health.current = 4;
    let mut visible = run.clone();
    run.tea_event(TeaOption::Mystery, &mut |_| 0);
    visible.tea_event(TeaOption::Emblem, &mut |_| 0);
    assert_eq!(run.health.current, 1);
    assert_eq!(run.items.equipment(), visible.items.equipment());
    assert_eq!(run.cumulative_health_loss, 3);
}
#[test]
fn treasury_refresh_requires_a_coin_and_keeps_its_kind() {
    let mut run = fixture(112007);
    run.enter_companion(crate::route::ROUTE[14], &mut |_| 0);
    let first = run.companion.treasury().unwrap();
    assert_eq!(first.id, TreasuryId(1004));
    assert!(run.tea_options().is_empty());
    run.set_coins(1);
    run.refresh_treasury(&mut |n| n - 1);
    assert_eq!(run.economy.coins(), 0);
    assert!(!run.can_refresh_treasury());
    assert_ne!(first.ores, run.companion.treasury().unwrap().ores);
    assert_eq!(run.companion.treasury().unwrap().id, first.id);
}
#[test]
fn fishing_gifts_and_affix_removal() {
    let mut run = fixture(102004);
    let n = run.enemy_affixes().unwrap().len();
    run.tea_event(TeaOption::Event, &mut |_| 0);
    assert_eq!(run.enemy_affixes().unwrap().len(), n.saturating_sub(1));
    let mut run = fixture(112002);
    let before = run
        .items
        .projector_uses(crate::items::ProjectorKind::Intern);
    run.tea_event(TeaOption::Event, &mut |_| 0);
    assert_eq!(
        run.items
            .projector_uses(crate::items::ProjectorKind::Intern),
        before + 3
    );
}
