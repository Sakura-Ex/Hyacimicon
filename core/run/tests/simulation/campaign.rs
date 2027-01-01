use super::*;

#[test]
fn every_environment_can_reach_the_final_boss() {
    for portal in [
        101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118,
        119, 120, 121, 122, 123, 124, 131, 132, 133, 134, 135, 136, 137, 138, 144, 145, 146, 147,
        149, 150, 151, 152, 2101, 2102, 2103, 2104, 2105, 2107, 2108, 2109, 2110, 2111, 2112, 2113,
        2114, 2115, 2116, 2117, 2118, 2119, 2201, 2202, 2203, 2204, 2205, 2206, 2207, 2208, 2209,
        2210, 2211, 2212, 2213, 2214,
    ] {
        play_to_end(portal, opening(portal));
    }
}

#[test]
fn all_enabled_companions_finish_and_replay() {
    // GridFightPetPal.EffIDList，跳过三月兔的空号 103003，覆盖全部 70 项。
    let expected: std::collections::BTreeSet<_> = [7, 8, 4, 7, 9, 5, 5, 7, 4, 7, 8]
        .into_iter()
        .enumerate()
        .flat_map(|(i, n)| (1..=n).map(move |j| 102001 + i as u32 * 1000 + j - 1))
        .filter(|&id| id != 103003)
        .collect();
    assert_eq!(expected.len(), 70);
    let mut seen = std::collections::BTreeSet::new();
    for seed in 0..12000 {
        #[cfg(feature = "diagnostics")]
        let mut g = RunSession::with_trace(seed, true);
        #[cfg(not(feature = "diagnostics"))]
        let mut g = RunSession::new(seed);
        if g.companion().id.0 == 11 {
            step(
                &mut g,
                Op::SetDifficulty(run_core::Difficulty::A7.stage(1).unwrap()),
            );
        }
        let pal = g.companion();
        if seen.contains(&pal.effect.0) {
            continue;
        }
        let View::Environments { options, .. } = g.decision().1 else {
            panic!()
        };
        let Some(i) = options
            .iter()
            .position(|p| matches!(p.number(), 101 | 102 | 135 | 146))
        else {
            continue;
        };
        let portal = options[i].number();
        seen.insert(pal.effect.0);
        step(&mut g, Op::Choose(i));
        assert_eq!(g.companion(), pal);
        play_to_end(portal, g);
        if seen == expected {
            break;
        }
    }
    assert_eq!(seen, expected);
}

pub(super) fn play_to_end(portal: u32, mut g: RunSession) {
    let mut tea = 0;
    for _ in 0..180 {
        let (id, View::Playing(view)) = g.decision() else {
            panic!()
        };
        let session = g.game().unwrap();
        let node = session.route().current();
        if view == Decision::Preparation && session.run().has_overflow_occupants() {
            clear_overflow(&mut g);
            continue;
        }
        if view == Decision::Preparation
            && session.run().board().front().iter().all(Option::is_none)
        {
            use run_core::Position::{Bench, Field};
            let run = session.run();
            let Some(i) = run.board().bench().iter().position(|item| {
                item.is_some_and(|v| {
                    v.unit().is_some_and(|u| {
                        !currency_wars_rules::requires_back_row(
                            run.catalog().s2_role(run.unit(u).character).unwrap(),
                        )
                    })
                })
            }) else {
                if let Some(i) = run.shop().offers().iter().position(|o| {
                    o.is_some_and(|c| {
                        !currency_wars_rules::requires_back_row(run.catalog().s2_role(c).unwrap())
                    })
                }) {
                    step(&mut g, Op::Shop(ShopAction::Buy(i)));
                } else {
                    step(&mut g, Op::Shop(ShopAction::Refresh));
                }
                continue;
            };
            let pos = run
                .board()
                .field()
                .iter()
                .position(Option::is_some)
                .unwrap_or(0);
            step(&mut g, Op::Lineup(LineupAction::Swap(Bench(i), Field(pos))));
            if pos != 0 {
                step(&mut g, Op::Lineup(LineupAction::Swap(Field(pos), Field(0))));
            }
            continue;
        }
        let account = g.account();
        use run_core::simulation::EnemyPreview;
        if let Decision::Encounters {
            options,
            refresh_available,
            ..
        } = view
        {
            let Some(EnemyPreview::Encounters(previews)) = g.enemy_preview() else {
                panic!("missing branches")
            };
            assert_eq!(previews.each_ref().map(|b| b.difficulty), options);
            for (i, branch) in previews.iter().enumerate() {
                let mut fork = g.fork().unwrap();
                let ActionResult::Battle(start) = step(&mut fork, Op::Choose(i)) else {
                    panic!()
                };
                assert_eq!(start.encounter_difficulty, Some(branch.difficulty));
                assert_eq!(
                    fork.game()
                        .unwrap()
                        .battle_input(start.id)
                        .unwrap()
                        .opponents
                        .as_ref(),
                    Some(&branch.lineup)
                );
                step(&mut fork, Op::Pause);
                assert_eq!(
                    fork.enemy_preview(),
                    Some(EnemyPreview::Current(branch.lineup.clone()))
                );
            }
            if refresh_available {
                let mut fork = g.fork().unwrap();
                step(&mut fork, Op::Refresh);
                let Some(EnemyPreview::Encounters(fresh)) = fork.enemy_preview() else {
                    panic!()
                };
                for (i, branch) in fresh.iter().enumerate() {
                    if let Some(old) = previews.iter().find(|b| b.difficulty == branch.difficulty) {
                        assert_eq!(old, branch);
                    }
                    let mut chosen = fork.fork().unwrap();
                    let ActionResult::Battle(start) = step(&mut chosen, Op::Choose(i)) else {
                        panic!()
                    };
                    assert_eq!(
                        chosen
                            .game()
                            .unwrap()
                            .battle_input(start.id)
                            .unwrap()
                            .opponents
                            .as_ref(),
                        Some(&branch.lineup)
                    );
                }
            }
            assert_eq!(g.decision().0, id);
        }
        if portal == 135 {
            match view {
                Decision::Supply(groups) | Decision::RefreshableSupply(groups) => {
                    assert_eq!(
                        groups.len(),
                        session
                            .run()
                            .effects()
                            .supply_group_count(account.extra_supply)
                    );
                    assert_eq!(
                        matches!(view, Decision::RefreshableSupply(_)),
                        account.group_refresh
                    );
                    assert_eq!(
                        g.legal_actions().operations.contains(&Op::Refresh),
                        account.group_refresh
                    );
                }
                Decision::InvestmentSlots { refreshes, .. } if !account.investment_refresh => {
                    assert_eq!(refreshes, [0; 3]);
                    assert!(g.validate_action(id, &Op::RefreshSlot(0)).is_err());
                }
                Decision::Encounters {
                    pool,
                    refresh_available,
                    ..
                } => {
                    assert_eq!(
                        pool == run_core::route::session::EncounterPool::AllFour,
                        account.risk_hedge
                    );
                    assert!(!refresh_available || account.group_refresh);
                }
                _ => {}
            }
        }
        let op = match view {
            Decision::Finished => break,
            Decision::NeedInvestments { .. }
            | Decision::NeedSupply { .. }
            | Decision::InvestmentCrystal(_)
            | Decision::Loot { .. }
            | Decision::Mining { .. } => Op::Reveal,
            Decision::InvestmentSlots { .. }
            | Decision::Endorsement { .. }
            | Decision::Supply(_)
            | Decision::RefreshableSupply(_)
            | Decision::Encounters { .. } => Op::Choose(0),
            Decision::SilverWolf { .. } | Decision::AhaTemplates(_) => Op::Choose(0),
            Decision::Svarog(_) => g
                .legal_actions()
                .operations
                .into_iter()
                .next()
                .expect("at least one affordable upgrade"),
            Decision::Preparation if session.can_offer_spotlights(SpotlightMode::Boss) => {
                Op::OpenSpotlight(SpotlightMode::Boss)
            }
            Decision::Spotlights { options, .. } => {
                let run = session.run();
                options
                    .iter()
                    .enumerate()
                    .find_map(|(index, &option)| {
                        run.board()
                            .field()
                            .iter()
                            .flatten()
                            .copied()
                            .find(|&unit| run.validate_spotlight_pick(option, unit).is_ok())
                            .map(|unit| Op::ChooseSpotlight { index, unit })
                    })
                    .expect("至少有一组合法的光环和场上角色")
            }
            Decision::Preparation if node.kind == NodeKind::Encounter => Op::Reveal,
            Decision::Preparation if session.run().companion().treasury().is_some() => {
                Op::ClaimTreasury
            }
            Decision::Preparation if session.route().tea_due() => Op::TeaBreak,
            Decision::Preparation if session.can_skip_battle() => Op::SkipBattle,
            Decision::Preparation => Op::Start,
            Decision::Battle(attempt) => g
                .finish_with_loot(
                    attempt,
                    NodeResult::Win,
                    100.,
                    BattleReport {
                        stats: Some(Default::default()),
                        ..Default::default()
                    },
                )
                .unwrap(),
            _ => panic!("{portal} {view:?}"),
        };
        if let Decision::Battle(attempt) = view {
            let input = session.battle_input(attempt).unwrap();
            assert_eq!(input.id, attempt);
            assert_eq!(input.kind, node.kind);
            let rival = g.rivals()[usize::from(input.plane - 1)];
            let group = input.opponents.as_ref().unwrap();
            assert_eq!(group.rival, rival.id);
            assert!(!group.members.is_empty());
            for spawn in &group.members {
                assert!((1..=4).contains(&spawn.stars));
                if group.hacked_trotters.contains(&spawn.id) {
                    assert_eq!(
                        session.run().companion().chosen_tea_event().unwrap().0,
                        111003
                    );
                    assert!(matches!(node.kind, NodeKind::Battle | NodeKind::Encounter));
                    assert_eq!(spawn.monster.0, 800205075);
                    assert_ne!(Some(spawn.id), group.bonus_trotter);
                    assert!(
                        input.drop_rules.iter().any(|rule| rule.trigger
                            == run_core::simulation::DropTrigger::Defeat(spawn.id))
                    );
                    continue;
                }
                if Some(spawn.id) == group.bonus_trotter {
                    assert!(account.fantastic_animals);
                    assert_ne!(node.kind, NodeKind::Boss);
                    assert_eq!(spawn.monster.0, 800205075);
                    continue;
                }
                match node.kind {
                    NodeKind::Boss => assert_eq!(spawn.monster, rival.boss),
                    NodeKind::Battle | NodeKind::Encounter => assert!(
                        rival.normals.contains(&spawn.monster)
                            || rival.elites.contains(&spawn.monster)
                            || matches!(spawn.monster.0, 4032028 | 403202801)
                    ),
                    NodeKind::Reward => assert!(matches!(
                        spawn.monster.0,
                        800205801..=800205803 | 800210901 | 800210902
                    )),
                    NodeKind::Supply => unreachable!(),
                }
            }
            assert_eq!(input.affixes.as_deref(), session.run().enemy_affixes());
            assert_eq!(
                input.encounter_difficulty.is_some(),
                node.kind == NodeKind::Encounter
            );
            let actual = input.roster.members.iter().map(|m| (m.field, m.unit));
            let expected = session
                .run()
                .board()
                .field()
                .iter()
                .enumerate()
                .filter_map(|(i, &u)| u.map(|id| (i, id)));
            assert!(actual.eq(expected), "{portal} {node:?}");
            for member in &input.roster.members {
                let character = session.run().unit(member.unit).character;
                let form = session.run().character_form(character);
                assert_eq!(Some(member.role), form.role);
                assert_eq!(member.cost, form.cost);
            }
        }
        if op == Op::ClaimTreasury {
            let mut fork = g.fork().unwrap();
            let old = session.run().economy().coins();
            assert!(!session.route().tea_due());
            assert!(g.legal_actions().operations.contains(&Op::ClaimTreasury));
            assert!(g.validate_action(id, &Op::Start).is_err());
            assert!(g.validate_action(id, &Op::TeaBreak).is_err());
            if old > 0 {
                step(&mut fork, Op::RefreshTreasury);
                assert_eq!(fork.game().unwrap().run().economy().coins(), old - 1);
            }
            let before = fork.game().unwrap().run().crystals().pending().len();
            let ores = fork
                .game()
                .unwrap()
                .run()
                .companion()
                .treasury()
                .unwrap()
                .ores;
            step(&mut fork, Op::ClaimTreasury);
            assert!(fork.game().unwrap().run().companion().treasury().is_none());
            assert!(
                fork.game()
                    .unwrap()
                    .run()
                    .crystals()
                    .pending()
                    .skip(before)
                    .map(|(_, q)| q)
                    .eq(ores)
            );
            assert!(fork.submit(fork.decision().0, Op::ClaimTreasury).is_err());
            #[cfg(feature = "diagnostics")]
            RunSession::replay_all(fork.trace().unwrap().clone()).unwrap();
        }
        if op == Op::TeaBreak {
            tea += 1;
            assert!(g.validate_action(id, &Op::Start).is_err());
            verify_actions(&g, &op);
        }
        if portal == 135 {
            verify_actions(&g, &op);
        }
        assert_eq!(
            g.validate_action(id, &op),
            Ok(()),
            "{portal} {node:?} {op:?}"
        );
        let preview = g.enemy_preview();
        let starts = matches!(op, Op::Start);
        if op == Op::Reveal && node.kind == NodeKind::Encounter && view == Decision::Preparation {
            assert!(preview.is_none());
        }
        if let Err(e) = g.submit(id, op) {
            panic!("{portal} {node:?} {:?} {e:?}", g.decision())
        }
        if starts {
            assert!(matches!(preview, Some(EnemyPreview::Current(_))));
            assert_eq!(preview, g.enemy_preview());
        }
    }
    assert_eq!(
        g.decision().1,
        View::Playing(Decision::Finished),
        "{portal}"
    );
    assert_eq!(g.game().unwrap().route().entered_nodes(), 20, "{portal}");
    if g.companion().effect.0 == 112001 {
        assert_eq!(tea, 3);
    }
    let final_menu = g.legal_actions();
    assert_eq!(final_menu.parameterized, None);
    assert!(final_menu.operations.is_empty());
    assert_eq!(
        g.validate_action(final_menu.step, &Op::Start),
        Err(Error::Finished)
    );
    #[cfg(feature = "diagnostics")]
    {
        let bytes = serde_json::to_vec(g.trace().unwrap()).unwrap();
        let replay = RunSession::replay_all(serde_json::from_slice(&bytes).unwrap()).unwrap();
        assert_eq!(replay.decision().1, View::Playing(Decision::Finished));
        assert_eq!(replay.trace(), g.trace(), "{portal}");
    }
}
