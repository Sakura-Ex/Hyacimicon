//! 4.7 S2 route positions and mandatory entry choices.

use crate::{CompletedNode, NodeResult, NodeSettlement, RunState};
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

/// 开战时记录，正式领取收益时原样传回。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct NodeOpening {
    node_index: usize,
    coins: u32,
}

/// 调用方提供当前节点的结束方式；路线负责确定节点类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NodeOutcome {
    Combat(NodeResult),
    RewardClaimed,
    TeaBreakClaimed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FinishNodeError {
    StaleOpening,
    WrongStage(WrongRouteStage),
    InvalidOutcome,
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

    /// 在开战时固定路线位置和计息余额。
    pub fn node_opening(&self, run: &RunState) -> Result<NodeOpening, WrongRouteStage> {
        self.require_stage(RouteStage::NodeEntered)?;
        Ok(NodeOpening {
            node_index: self.index,
            coins: run.coins(),
        })
    }

    /// 校验结束方式后，一次性发放收益并推进当前路线。
    pub fn finish_node(
        &mut self,
        run: &mut RunState,
        opening: NodeOpening,
        outcome: NodeOutcome,
    ) -> Result<(NodeSettlement, RouteChange), FinishNodeError> {
        if opening.node_index != self.index {
            return Err(FinishNodeError::StaleOpening);
        }
        self.require_stage(RouteStage::NodeEntered)
            .map_err(FinishNodeError::WrongStage)?;
        let node = self.current();
        let event = match (node.kind, outcome) {
            (
                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss,
                NodeOutcome::Combat(result),
            ) => CompletedNode::Battle(result),
            (NodeKind::Reward, NodeOutcome::RewardClaimed) => CompletedNode::Reward(node),
            (NodeKind::Reward, NodeOutcome::TeaBreakClaimed)
                if !self.tea_break_claimed && matches!(node.id, "1-8" | "2-6" | "3-6") =>
            {
                CompletedNode::TeaBreak
            }
            _ => return Err(FinishNodeError::InvalidOutcome),
        };
        let settlement = run.settle_node(event, opening.coins);
        if outcome == NodeOutcome::TeaBreakClaimed {
            self.tea_break_claimed = true;
        }
        Ok((settlement, self.advance()))
    }

    /// Counts formal node entries, including the opening node and excluding supplies.
    pub fn entered_nodes(&self) -> usize {
        self.entered_nodes
    }

    /// Called after the selected strategy is applied. The result signals node entry.
    pub fn complete_investment(&mut self) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentChoice)?;
        Ok(self.enter())
    }

    /// Called after one supply option has been granted.
    pub fn complete_supply(&mut self) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::SupplyChoice)?;
        Ok(self.advance())
    }

    /// Called after the currently entered node has settled.
    pub fn complete_node(&mut self) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::NodeEntered)?;
        Ok(self.advance())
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

    fn advance(&mut self) -> RouteChange {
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
            _ => return self.enter(),
        };
        RouteChange::ChoiceRequired {
            node,
            stage: self.stage,
        }
    }

    fn enter(&mut self) -> RouteChange {
        self.stage = RouteStage::NodeEntered;
        self.entered_nodes += 1;
        RouteChange::Entered(self.current())
    }
}

#[cfg(test)]
mod settlement_tests {
    use super::*;

    #[test]
    fn complete_route_pays_once_and_honors_choice_stages() {
        let mut route = RouteProgress::default();
        let mut run = crate::tests::state();
        run.set_coins(40);
        for node in ROUTE {
            assert_eq!(route.current(), node);
            let before = (
                run.coins(),
                run.shop_level(),
                run.shop_experience(),
                run.win_streak(),
            );
            if node.kind == NodeKind::Supply {
                assert_eq!(
                    route.node_opening(&run).unwrap_err().actual,
                    RouteStage::SupplyChoice
                );
                route.complete_supply().unwrap();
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
                assert_eq!(
                    route.node_opening(&run).unwrap_err().actual,
                    RouteStage::InvestmentChoice
                );
                route.complete_investment().unwrap();
            }
            let opening = route.node_opening(&run).unwrap();
            let original_route = route.clone();
            let outcome = match node.kind {
                NodeKind::Reward if node.id == "1-8" => NodeOutcome::TeaBreakClaimed,
                NodeKind::Reward => {
                    assert_eq!(
                        route.finish_node(&mut run, opening, NodeOutcome::TeaBreakClaimed),
                        Err(FinishNodeError::InvalidOutcome)
                    );
                    NodeOutcome::RewardClaimed
                }
                _ => NodeOutcome::Combat(NodeResult::Win),
            };
            let wrong = if node.kind == NodeKind::Reward {
                NodeOutcome::Combat(NodeResult::Loss)
            } else {
                NodeOutcome::RewardClaimed
            };
            assert_eq!(
                route.finish_node(&mut run, opening, wrong),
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
            let (paid, next) = route.finish_node(&mut run, opening, outcome).unwrap();
            assert_eq!(paid.gold.interest, (before.0 / 10).min(5));
            assert_eq!(paid.shop_xp, if node.id == "1-8" { 0 } else { 2 });
            assert_eq!(run.coins(), paid.gold.total());
            assert_eq!(
                run.win_streak(),
                before.3 + u32::from(node.kind != NodeKind::Reward)
            );
            let after = (
                run.coins(),
                run.shop_level(),
                run.shop_experience(),
                run.win_streak(),
            );
            let advanced = route.clone();
            let expected_error = if next == RouteChange::Finished {
                FinishNodeError::WrongStage(WrongRouteStage {
                    expected: RouteStage::NodeEntered,
                    actual: RouteStage::Finished,
                })
            } else {
                FinishNodeError::StaleOpening
            };
            assert_eq!(
                route.finish_node(&mut run, opening, outcome),
                Err(expected_error)
            );
            assert_eq!(route, advanced);
            assert_eq!(
                (
                    run.coins(),
                    run.shop_level(),
                    run.shop_experience(),
                    run.win_streak()
                ),
                after
            );
        }
        assert_eq!(route.stage(), RouteStage::Finished);
        assert_eq!((run.shop_level(), run.shop_experience()), (6, 8));
    }
}
