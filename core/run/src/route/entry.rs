//! 正式入场、额外补给和战后推进的事件顺序。
use super::*;

impl RouteProgress {
    /// 到期付款、赛飞儿与投资的入场金币。招募返金在实际获得角色时结算。
    pub(super) fn entry_gold(&self, run: &RunState) -> u32 {
        let node = self.next_entry();
        // 额外的首领前补给也算补给阶段，在最后一次打开选择界面时发放。
        let final_kind = if self.environment == EnvironmentRoute::SupplyBeforeBoss {
            NodeKind::Boss
        } else {
            NodeKind::Supply
        };
        let final_supply = self
            .future_nodes()
            .next()
            .is_some_and(|next| next.plane() == 3 && next.kind == final_kind);
        let boss = node.filter(|n| n.kind == NodeKind::Boss);
        let mut direct = run.effects.entry_gold(
            boss.is_some(),
            final_supply,
            self.stage != RouteStage::SupplyChoice,
        );
        if boss.is_some() {
            direct = direct.saturating_add(run.cipher_gold(run.cipher_coins()));
        }
        direct
    }

    /// 补给与首领共用下标。投资在入场之后选择，补给仍在入场之前领取。
    pub(super) fn next_entry(&self) -> Option<RouteNode> {
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return Some(ROUTE[self.index]);
        }
        let node = self.future_nodes().next()?;
        if node.kind == NodeKind::Supply
            || (node.kind == NodeKind::Boss
                && self.environment == EnvironmentRoute::SupplyBeforeBoss)
        {
            return None;
        }
        Some(node)
    }

    pub(super) fn advance(
        &mut self,
        run: &mut RunState,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        let entry_gold = self.entry_gold(run);
        if self.stage != RouteStage::SupplyChoice {
            run.dispatch(RunEvent::NodeCompleted {
                kind: self.current().kind,
                draw: &mut below,
            });
        } else {
            run.dispatch(RunEvent::SupplyTaken);
        }
        self.enter_next(run, entry_gold, below)
    }

    pub(super) fn enter_next(
        &mut self,
        run: &mut RunState,
        entry_gold: u32,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        run.economy.credit(entry_gold);
        self.record_step(run);
        // 额外补给和首领共用一个位置。末关也要先进入首领战，再判断路线结束。
        if self.stage == RouteStage::SupplyChoice && ROUTE[self.index].kind == NodeKind::Boss {
            return self.enter(run, RouteStage::NodeEntered, below);
        }
        if self.index + 1 == ROUTE.len() {
            self.stage = RouteStage::Finished;
            return RouteChange::Finished;
        }

        self.index += 1;
        let node = self.current();
        run.companion.set_plane(node.plane());
        let stage = match node.kind {
            NodeKind::Boss if self.environment == EnvironmentRoute::SupplyBeforeBoss => {
                RouteStage::SupplyChoice
            }
            NodeKind::Supply => RouteStage::SupplyChoice,
            _ if node.investment_on_entry && self.fixed_qualities(node.key).is_some() => {
                RouteStage::QualityInvestmentChoice
            }
            _ if node.investment_on_entry
                && self.environment == EnvironmentRoute::StrategyMaster =>
            {
                RouteStage::InvestmentGrant
            }
            _ if node.investment_on_entry => RouteStage::InvestmentChoice,
            _ => RouteStage::NodeEntered,
        };
        self.enter(run, stage, below)
    }

    pub(super) fn enter(
        &mut self,
        run: &mut RunState,
        stage: RouteStage,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        if self.at_early_supply() {
            // 提前补给允许回到备战，先重置本位面合成机会和资源。正式入场留给下一格。
            run.prepare_first_craft(&mut below);
            run.enter_plane(self.plane(), self.coin_blessing, &mut below);
            run.resolve_shop_rewards(&mut below);
        }
        if stage != RouteStage::SupplyChoice {
            self.stage = stage;
            self.entered_nodes += 1;
            self.apply_entry(run, &mut below);
        }
        self.resolve_choices(run, stage, below)
    }

    pub(super) fn apply_entry(&self, run: &mut RunState, mut below: impl FnMut(usize) -> usize) {
        if self.current().key.1 == 1 {
            run.prepare_first_craft(&mut below);
        }
        run.begin_contract(&mut below);
        run.enter_companion(self.current(), &mut below);
        let draw = &mut below;
        run.dispatch(RunEvent::NodeEntered {
            node: self.current(),
            number: self.entered_nodes,
            coin_blessing: self.coin_blessing,
            draw,
        });
    }

    // 所有追加选择完成后再发牌，刚选的商店规则参与本次刷新。
    pub(super) fn deal_shop(&self, run: &mut RunState, mut below: impl FnMut(usize) -> usize) {
        run.items
            .roll_dice_gear(run.effects.modifiers().recommended_dice, &mut below);
        if let Some(rule) = run.effects.take_curated_shop(self.first_shop()) {
            run.open_curated_shop(rule, below);
        } else {
            run.shop_for_march(&mut below);
            run.automatic_deal(true, below);
        }
    }
}
