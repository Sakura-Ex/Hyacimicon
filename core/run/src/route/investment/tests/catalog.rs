//! 逐项核对注册表。专项测试和全目录测试使用相同的角色、首个可选位面和两个陪选项。
use super::*;

mod bonuses;
mod events;
mod gear;
mod income;
mod lineup;

fn catalog_state() -> RunState {
    let mut run = investment_run();
    run.add_npc(1, [None; 3]);
    run
}

fn first_plane(id: InvestmentId) -> u8 {
    (1..=3).find(|&plane| id.available_in(plane)).unwrap()
}

fn select_first(mut run: RunState, id: InvestmentId) -> (RunState, RouteProgress) {
    let plane = first_plane(id);
    let mut others = (0..CATALOG.len())
        .map(|i| InvestmentId(i as u16))
        .filter(|&other| other != id && other.available_in(plane));
    let options = [id, others.next().unwrap(), others.next().unwrap()];
    if id.id() == 104101 {
        use crate::{
            route::session::MatchSession,
            spotlight::{Round, SpotlightMode, SpotlightOption, SpotlightRules},
        };
        assert!(
            !run.investment_candidates(2, id.quality())
                .any(|candidate| candidate == id)
        );
        run.enable_spotlights(SpotlightRules {
            reselection: true,
            ..Default::default()
        });
        let target = run.board.front()[0].unwrap();
        for (index, plane) in [(8, 1), (15, 2)] {
            let mut session = MatchSession::new(
                run,
                RouteProgress {
                    index,
                    ..Default::default()
                },
            )
            .unwrap();
            let options = [1, 2].map(|id| SpotlightOption {
                id,
                difficulty: 3,
                bonuses: Default::default(),
            });
            let round = Round::open(&mut session, SpotlightMode::Boss, options).unwrap();
            round
                .choose(session.preparation().unwrap(), plane, 0, target, &mut |_| 0)
                .unwrap();
            run = session.run().clone();
            assert_eq!(run.spotlights.vacancies(), 0);
        }
        assert_eq!(run.spotlight_difficulty(), 6);
    }
    if matches!(id.id(), 240401 | 240402) {
        run.enable_s2_trailblaze_shop();
    }
    if id.id() == 103701 {
        assert!(run.set_shop_progress(7, 0));
    }
    if id.id() == 330301 {
        run.add_npc(4, [Some(355100402), None, None]);
    }
    let mut route = RouteProgress {
        index: [2, 10, 17][usize::from(plane - 1)],
        stage: RouteStage::InvestmentChoice,
        ..Default::default()
    };
    route
        .take_investment(&mut run, options, 0, |_| 0)
        .unwrap_or_else(|err| panic!("{} {err:?}", id.id()));

    (run, route)
}

fn selected(number: u32) -> (RunState, RouteProgress) {
    let id = InvestmentId::from_id(number).unwrap();
    select_first(catalog_state(), id)
}

#[test]
fn every_registered_strategy_can_be_selected_on_its_first_eligible_plane() {
    let baseline = catalog_state();
    assert_eq!(CATALOG.len(), 298);
    for index in 0..CATALOG.len() {
        let id = InvestmentId(index as u16);
        let (mut run, mut route) = select_first(baseline.clone(), id);
        if id.id() == 303601 {
            assert_eq!(run.investments()[0], id);
            assert_eq!(run.investments().len(), 2);
            assert_eq!(run.investments()[1].quality(), InvestmentQuality::Gold);
            let difficulty = run.battle_effects.quality_increase;
            route.index = 13;
            route.environment =
                crate::route::EnvironmentRoute::ExtraInvestment(crate::route::NodeId(2, 6));
            route.scheduled_choices.push(crate::route::ScheduledChoice {
                due: route.entered_nodes() + 1,
                quality: InvestmentQuality::Silver,
                refreshes: [crate::choice::RefreshBudget::new(1); 3],
            });
            route.advance(&mut run, |_| 0);
            assert_eq!(route.fixed_investment_refreshes(), Some([1; 3]));
            assert_eq!(run.investments().len(), 2);
            route
                .complete_quality_investment(&mut run, [InvestmentQuality::Silver; 3], 0, |_| 0)
                .unwrap();
            assert_eq!(run.investments()[2].quality(), InvestmentQuality::Prismatic);
            route.index = 16;
            route.advance(&mut run, |_| 0);
            assert_eq!(run.investments()[3].quality(), InvestmentQuality::Prismatic);
            assert_eq!(run.battle_effects.quality_increase, difficulty);
        } else {
            assert_eq!(run.investments(), &[id]);
        }
    }
}
