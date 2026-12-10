//! 4.7 S2 route positions and mandatory entry choices.

use crate::{CompletedNode, NodeResult, NodeSettlement, OrdinaryTimedNodeHpRule, RunState};
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NodeKind {
    Reward,
    Battle,
    Encounter,
    Boss,
    Supply,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RouteNode {
    pub id: &'static str,
    pub kind: NodeKind,
    pub investment_before_entry: bool,
}

impl RouteNode {
    fn hp_loss(self, progress: f64) -> u32 {
        // 标准路线的编号首位为位面；前两个位面的首领提前进入下一档基础失血。
        let plane = u32::from(self.id.as_bytes()[0] - b'0');
        let rule = OrdinaryTimedNodeHpRule {
            base_loss: 5 * (plane + u32::from(self.kind == NodeKind::Boss)).min(3),
            progress_loss_coefficient: 5 * (plane + 1),
        };
        let (base, variable) = rule.losses(progress);
        let double = match self.kind {
            NodeKind::Encounter => progress < 25.0,
            NodeKind::Boss => progress < 33.0,
            _ => false,
        };
        (base + variable) * if double { 2 } else { 1 }
    }
}

const fn node(id: &'static str, kind: NodeKind) -> RouteNode {
    RouteNode {
        id,
        kind,
        investment_before_entry: false,
    }
}

const fn investment_battle(id: &'static str) -> RouteNode {
    RouteNode {
        id,
        kind: NodeKind::Battle,
        investment_before_entry: true,
    }
}

pub const ROUTE: [RouteNode; 23] = {
    use NodeKind::*;
    [
        node("1-1", Reward),
        node("1-2", Reward),
        investment_battle("1-3"),
        node("1-4", Battle),
        node("1-5", Supply),
        node("1-6", Battle),
        node("1-7", Encounter),
        node("1-8", Reward),
        node("1-9", Boss),
        node("2-1", Battle),
        investment_battle("2-2"),
        node("2-3", Supply),
        node("2-4", Battle),
        node("2-5", Encounter),
        node("2-6", Reward),
        node("2-7", Boss),
        node("3-1", Battle),
        investment_battle("3-2"),
        node("3-3", Supply),
        node("3-4", Battle),
        node("3-5", Encounter),
        node("3-6", Reward),
        node("3-7", Boss),
    ]
};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum RouteStage {
    NodeEntered,
    InvestmentChoice,
    SupplyChoice,
    Finished,
}

/// Notifications for applying node-entry effects and updating the visible route.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RouteChange {
    Entered(RouteNode),
    ChoiceRequired { node: RouteNode, stage: RouteStage },
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WrongRouteStage {
    pub expected: RouteStage,
    pub actual: RouteStage,
}

/// 调用方提供当前节点的结束方式；路线负责确定节点类型。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NodeOutcome {
    Combat {
        result: NodeResult,
        progress_percent: f64,
    },
    RewardClaimed,
    TeaBreakClaimed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishNodeError {
    WrongStage(WrongRouteStage),
    InvalidOutcome,
    InvalidProgress,
    OverflowOccupied,
}

/// Route position after the opening environment has been selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RouteProgress {
    index: usize,
    stage: RouteStage,
    entered_nodes: usize,
    tea_break_claimed: bool,
}

impl Default for RouteProgress {
    fn default() -> Self {
        Self {
            index: 0,
            stage: RouteStage::NodeEntered,
            entered_nodes: 1,
            tea_break_claimed: false,
        }
    }
}

impl RouteProgress {
    pub fn current(&self) -> RouteNode {
        ROUTE[self.index]
    }

    pub fn stage(&self) -> RouteStage {
        self.stage
    }

    /// 校验结束方式后，一次性发放收益并推进当前路线。
    pub fn finish_node(
        &mut self,
        run: &mut RunState,
        opening_coins: u32,
        outcome: NodeOutcome,
        below: impl FnMut(usize) -> usize,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        let node = self.current();
        if !matches!(outcome, NodeOutcome::TeaBreakClaimed) && run.has_overflow_units() {
            return Err(FinishNodeError::OverflowOccupied);
        }
        let event = match (node.kind, outcome) {
            (
                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss,
                NodeOutcome::Combat {
                    result,
                    progress_percent,
                },
            ) => {
                if !(0.0..=100.0).contains(&progress_percent) {
                    return Err(FinishNodeError::InvalidProgress);
                }
                let loss = node.hp_loss(progress_percent);
                run.settle_combat_health(loss);
                CompletedNode::Battle(result)
            }
            (NodeKind::Reward, NodeOutcome::RewardClaimed) => {
                run.settle_combat_health(0);
                CompletedNode::Reward(node)
            }
            (NodeKind::Reward, NodeOutcome::TeaBreakClaimed)
                if !self.tea_break_claimed && matches!(node.id, "1-8" | "2-6" | "3-6") =>
            {
                CompletedNode::TeaBreak
            }
            _ => return Err(FinishNodeError::InvalidOutcome),
        };
        let settlement = run.settle_node(event, opening_coins);
        if outcome == NodeOutcome::TeaBreakClaimed {
            self.tea_break_claimed = true;
        }
        let next = if matches!(outcome, NodeOutcome::Combat { .. }) && run.health.current == 0 {
            self.stage = RouteStage::Finished;
            RouteChange::Finished
        } else {
            self.advance(run, below)
        };
        Ok((settlement, next))
    }

    /// Counts formal node entries, including the opening node and excluding supplies.
    pub fn entered_nodes(&self) -> usize {
        self.entered_nodes
    }

    /// Called after the selected strategy is applied. The result signals node entry.
    pub fn complete_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentChoice)?;
        Ok(self.enter(run, below))
    }

    /// 选择可见候选中的一组，发放后直接进入下一位置。
    pub fn take_supply(
        &mut self,
        run: &mut RunState,
        options: &[crate::SupplyOption<'_>],
        choice: usize,
        recipe: impl Fn(u32, u32) -> Option<u32>,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, crate::TakeSupplyError> {
        use crate::TakeSupplyError;
        self.require_stage(RouteStage::SupplyChoice)
            .map_err(TakeSupplyError::WrongStage)?;
        let option = options.get(choice).ok_or(TakeSupplyError::InvalidChoice)?;
        option.grant(run, &recipe);
        Ok(self.advance(run, below))
    }

    /// Called after one supply option has been granted.
    pub fn complete_supply(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::SupplyChoice)?;
        Ok(self.advance(run, below))
    }

    /// Called after the currently entered node has settled.
    pub fn complete_node(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::NodeEntered)?;
        Ok(self.advance(run, below))
    }

    fn require_stage(&self, expected: RouteStage) -> Result<(), WrongRouteStage> {
        if self.stage == expected {
            return Ok(());
        }
        Err(WrongRouteStage {
            expected,
            actual: self.stage,
        })
    }

    fn advance(&mut self, run: &mut RunState, below: impl FnMut(usize) -> usize) -> RouteChange {
        if self.index + 1 == ROUTE.len() {
            self.stage = RouteStage::Finished;
            return RouteChange::Finished;
        }

        self.index += 1;
        let node = self.current();
        self.stage = match node {
            RouteNode {
                kind: NodeKind::Supply,
                ..
            } => RouteStage::SupplyChoice,
            RouteNode {
                investment_before_entry: true,
                ..
            } => RouteStage::InvestmentChoice,
            _ => return self.enter(run, below),
        };
        RouteChange::ChoiceRequired {
            node,
            stage: self.stage,
        }
    }

    fn enter(&mut self, run: &mut RunState, below: impl FnMut(usize) -> usize) -> RouteChange {
        self.stage = RouteStage::NodeEntered;
        self.entered_nodes += 1;
        run.auto_refresh_shop(below);
        RouteChange::Entered(self.current())
    }
}

#[cfg(test)]
mod settlement_tests {
    use super::*;

    #[test]
    fn shop_draws_once_on_entry_after_investment_or_supply() {
        use crate::{CardPool, Layout, SupplyOption};
        for locked in [false, true] {
            let pool = CardPool::new(crate::tests::catalog([2, 0, 0, 0, 0], 3));
            let first = pool.character_id(1, 0);
            let last = pool.character_id(1, 1);
            let mut run = RunState::with_card_pool(
                Layout {
                    field: 1,
                    bench: 1,
                    offers: 1,
                    crystal_kinds: 0,
                },
                pool,
            );
            run.set_health(crate::Health {
                current: 100,
                maximum: 100,
            });
            let mut route = RouteProgress::default();
            let mut draws = 0;
            route
                .finish_node(&mut run, 0, NodeOutcome::RewardClaimed, |_| {
                    draws += 1;
                    0
                })
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-2", 2));
            route
                .finish_node(&mut run, 0, NodeOutcome::RewardClaimed, |_| {
                    panic!("investment pending")
                })
                .unwrap();
            route
                .complete_investment(&mut run, |_| {
                    draws += 1;
                    0
                })
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-3", 4));
            let win = NodeOutcome::Combat {
                result: NodeResult::Win,
                progress_percent: 100.0,
            };
            route
                .finish_node(&mut run, 0, win, |_| {
                    draws += 1;
                    0
                })
                .unwrap();
            assert_eq!((route.current().id, draws), ("1-4", 6));
            run.set_shop_locked(locked);
            route
                .finish_node(&mut run, 0, win, |_| panic!("supply pending"))
                .unwrap();
            assert_eq!((route.current().id, run.shop_locked()), ("1-5", locked));
            assert_eq!(run.offers(), &[Some(first)]);
            let coins = run.coins();
            let option = SupplyOption {
                character: first,
                equipment: &[],
            };
            route
                .take_supply(
                    &mut run,
                    &[option],
                    0,
                    |_, _| None,
                    |n| {
                        draws += 1;
                        n - 1
                    },
                )
                .unwrap();
            assert_eq!(
                (route.current().id, run.coins(), run.shop_locked()),
                ("1-6", coins, false)
            );
            let (expected_draws, offer, last_stock) = if locked {
                (6, first, 30)
            } else {
                (8, last, 29)
            };
            assert_eq!(draws, expected_draws);
            assert_eq!(run.offers(), &[Some(offer)]);
            assert_eq!(run.card_pool().unwrap().remaining(last), last_stock);
        }
    }

    #[test]
    fn combat_writes_hp_and_ends_the_route_at_zero() {
        for (hp, progress, after) in [(12, 85.0, 5), (7, 85.01, 1), (7, 85.0, 0), (7, 100.0, 7)] {
            let mut run = crate::tests::state();
            run.set_health(crate::Health {
                current: hp,
                maximum: 100,
            });
            let mut route = RouteProgress::default();
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_node(&mut run, |_| 0).unwrap();
            route.complete_investment(&mut run, |_| 0).unwrap();
            let (_, change) = route
                .finish_node(
                    &mut run,
                    0,
                    NodeOutcome::Combat {
                        result: if progress == 100.0 {
                            NodeResult::Win
                        } else {
                            NodeResult::Loss
                        },
                        progress_percent: progress,
                    },
                    |_| 0,
                )
                .unwrap();
            assert_eq!(run.health().current, after);
            if after == 0 {
                assert_eq!(
                    (change, route.stage()),
                    (RouteChange::Finished, RouteStage::Finished)
                );
            } else {
                assert_eq!(change, RouteChange::Entered(ROUTE[3]));
            }
        }
    }

    #[test]
    fn insurance_is_spent_only_after_healing_and_only_once() {
        let mut run = crate::tests::state();
        run.set_health(crate::Health {
            current: 5,
            maximum: 10,
        });
        run.set_health_bonuses(true, true);
        run.set_investment_loss_multiplier(2);
        run.settle_combat_health(3);
        assert_eq!((run.health().current, run.insurance_available()), (1, true));
        run.settle_combat_health(3);
        assert_eq!(
            (run.health().current, run.insurance_available()),
            (1, false)
        );
        run.settle_combat_health(3);
        assert_eq!(run.health().current, 0);
    }

    #[test]
    fn plane_rates_and_special_node_thresholds_use_actual_progress() {
        assert_eq!(ROUTE[6].hp_loss(24.99), 26);
        assert_eq!(ROUTE[6].hp_loss(25.0), 13);
        assert_eq!(ROUTE[8].hp_loss(32.99), 34);
        assert_eq!(ROUTE[8].hp_loss(33.0), 17);
        assert_eq!(ROUTE[9].hp_loss(50.0), 18);
        assert_eq!(ROUTE[15].hp_loss(50.0), 23);
        assert_eq!(ROUTE[16].hp_loss(50.0), 25);
    }

    #[test]
    fn standard_route_settles_in_order() {
        let mut route = RouteProgress::default();
        let mut run = crate::tests::state();
        run.set_coins(40);
        run.set_health(crate::Health {
            current: 100,
            maximum: 100,
        });
        for node in ROUTE {
            assert_eq!(route.current(), node);
            let before = (
                run.coins(),
                run.shop_level(),
                run.shop_experience(),
                run.win_streak(),
            );
            if node.kind == NodeKind::Supply {
                assert_eq!(route.stage(), RouteStage::SupplyChoice);
                route.complete_supply(&mut run, |_| 0).unwrap();
                assert_eq!(
                    (
                        run.coins(),
                        run.shop_level(),
                        run.shop_experience(),
                        run.win_streak()
                    ),
                    before
                );
                continue;
            }
            if node.investment_before_entry {
                assert_eq!(route.stage(), RouteStage::InvestmentChoice);
                route.complete_investment(&mut run, |_| 0).unwrap();
            }
            let opening = run.coins();
            let original_route = route.clone();
            let outcome = match node.kind {
                NodeKind::Reward if node.id == "1-8" => NodeOutcome::TeaBreakClaimed,
                NodeKind::Reward => {
                    assert_eq!(
                        route.finish_node(&mut run, opening, NodeOutcome::TeaBreakClaimed, |_| 0),
                        Err(FinishNodeError::InvalidOutcome)
                    );
                    NodeOutcome::RewardClaimed
                }
                _ => NodeOutcome::Combat {
                    result: NodeResult::Win,
                    progress_percent: 100.0,
                },
            };
            let wrong = if node.kind == NodeKind::Reward {
                NodeOutcome::Combat {
                    result: NodeResult::Loss,
                    progress_percent: 0.0,
                }
            } else {
                NodeOutcome::RewardClaimed
            };
            assert_eq!(
                route.finish_node(&mut run, opening, wrong, |_| 0),
                Err(FinishNodeError::InvalidOutcome)
            );
            assert_eq!(route, original_route);
            assert_eq!(
                (
                    run.coins(),
                    run.shop_level(),
                    run.shop_experience(),
                    run.win_streak()
                ),
                before
            );
            run.set_coins(0);
            let (paid, _) = route
                .finish_node(&mut run, opening, outcome, |_| 0)
                .unwrap();
            assert_eq!(paid.gold.interest, (before.0 / 10).min(5));
            assert_eq!(paid.shop_xp, if node.id == "1-8" { 0 } else { 2 });
            assert_eq!(run.coins(), paid.gold.total());
            assert_eq!(
                run.win_streak(),
                before.3 + u32::from(node.kind != NodeKind::Reward)
            );
        }
        assert_eq!(route.stage(), RouteStage::Finished);
        assert_eq!((run.shop_level(), run.shop_experience()), (6, 8));
    }
}
