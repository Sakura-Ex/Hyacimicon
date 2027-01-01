//! 投资与补给待选的排程、刷新、领取和恢复入场。
use super::*;

impl RouteProgress {
    /// 将普通投资的基础品质转换为本轮实际品质。固定要求已经包含这次提升。
    pub fn investment_quality(&self, base: InvestmentQuality) -> InvestmentQuality {
        if !self.upgrade_investment {
            return base;
        }
        base.promoted()
    }

    /// 仅在当前投资待选有固定品质要求时返回三格的要求。
    pub fn investment_requirements(&self) -> Option<InvestmentRequirements> {
        if self.stage != RouteStage::QualityInvestmentChoice {
            return None;
        }
        if let Some((_, choice)) = self.deferred_choice {
            return Some(InvestmentRequirements {
                qualities: [self.investment_quality(choice.quality); 3],
                extra_refreshes: 0,
            });
        }
        self.fixed_qualities(self.current().key).map(|mut rule| {
            rule.qualities = rule.qualities.map(|q| self.investment_quality(q));
            rule
        })
    }

    /// 当前追加投资各格的剩余次数。普通投资由菜单计次。
    pub fn fixed_investment_refreshes(&self) -> Option<[u8; 3]> {
        self.deferred_choice
            .map(|(_, rule)| rule.refreshes.map(|budget| budget.remaining() as u8))
    }

    /// 在展示追加投资时按本局解锁条件限制额度。重复调用不会补回次数。
    pub fn apply_investment_refresh_unlock(&mut self, unlocked: bool) {
        if !unlocked && let Some((_, choice)) = &mut self.deferred_choice {
            choice.refreshes = [crate::choice::RefreshBudget::new(0); 3];
        }
    }

    /// 投资策略额外提供的三选一是否用尽刷新次数。
    pub fn investment_refresh_locked(&self) -> bool {
        self.fixed_investment_refreshes() == Some([0; 3])
    }

    /// 校验新候选后扣除指定格的一次刷新。
    pub fn spend_investment_refresh(&mut self, index: usize) -> bool {
        self.deferred_choice
            .as_mut()
            .and_then(|(_, choice)| choice.refreshes.get_mut(index))
            .is_some_and(crate::choice::RefreshBudget::spend)
    }

    pub(super) fn resolve_choices(
        &mut self,
        run: &mut RunState,
        stage: RouteStage,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        self.stage = stage;
        if stage != RouteStage::SupplyChoice
            && let Some(index) = self
                .scheduled_choices
                .iter()
                .position(|choice| choice.due <= self.entered_nodes)
        {
            let choice = self.scheduled_choices.remove(index);
            self.deferred_choice = Some((stage, choice));
            self.stage = RouteStage::QualityInvestmentChoice;
        }
        let choosing = matches!(
            self.stage,
            RouteStage::InvestmentChoice
                | RouteStage::QualityInvestmentChoice
                | RouteStage::InvestmentGrant
        );
        self.upgrade_investment = choosing && run.effects.upgrade_pending();
        if choosing
            && self.deferred_choice.is_none()
            && let Some(quality) = run.effects.node().auto_investment
        {
            self.grant_random_investment(run, self.investment_quality(quality), &mut below);
            return self.finish_choice(run, below);
        }
        if self.stage == RouteStage::NodeEntered {
            self.deal_shop(run, below);
            return RouteChange::Entered(self.current());
        }
        RouteChange::ChoiceRequired {
            node: self.current(),
            stage: self.stage,
        }
    }
    // 仅标准路线原有的三次投资计入，追加选择可能与常规选择发生在同一节点。
    pub(super) fn regular_investment(&self) -> bool {
        let node = ROUTE[self.index];
        if self.companion().is_some_and(|pal| pal.early(node.plane())) {
            node.key.1 == 1
        } else {
            node.investment_on_entry
        }
    }

    pub(super) fn record_quality(&self, run: &mut RunState, quality: InvestmentQuality) {
        if self.deferred_choice.is_some() || !self.regular_investment() {
            return;
        }
        let rate = run.shop.difficulty().investment_difficulty_rate();
        let points = match quality {
            InvestmentQuality::Silver => 0,
            InvestmentQuality::Gold => 1,
            InvestmentQuality::Prismatic => 2,
        };
        run.battle_effects.quality_increase = run
            .battle_effects
            .quality_increase
            .saturating_add(points * rate);
    }
    pub(super) fn finish_choice(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        if self.environment == EnvironmentRoute::StrategyMaster {
            let known = u32::try_from(run.investments().len()).unwrap_or(u32::MAX);
            self.reward_master(run, self.master_owned.saturating_add(1).max(known));
        }
        self.resume_after_investment(run, below)
    }

    pub(super) fn resume_after_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        self.record_step(run);
        if std::mem::take(&mut self.upgrade_investment) {
            run.effects.spend_upgrade();
        }
        if matches!(self.stage, RouteStage::EndorsementChoice { .. }) {
            return RouteChange::ChoiceRequired {
                node: self.current(),
                stage: self.stage,
            };
        }
        let stage = self
            .deferred_choice
            .take()
            .map_or(RouteStage::NodeEntered, |(stage, _)| stage);
        self.resolve_choices(run, stage, below)
    }
    pub(super) fn fixed_qualities(&self, node: NodeId) -> Option<InvestmentRequirements> {
        let node = if self.companion().is_some_and(|pal| pal.early(node.0)) && node.1 == 1 {
            NodeId(node.0, 2)
        } else {
            node
        };
        let base = match self.environment {
            EnvironmentRoute::Quality(rule) => rule.for_node(node),
            _ => None,
        };
        // 泡泡狼暂按一彩两金三选一。先覆盖常规品质，保留环境刷新额度和后续投资升档。
        if self.companion().is_some_and(|pal| pal.hacks_investments()) && self.regular_investment()
        {
            use InvestmentQuality::{Gold, Prismatic};
            return Some(InvestmentRequirements {
                qualities: [Prismatic, Gold, Gold],
                extra_refreshes: base.map_or(0, |rule| rule.extra_refreshes),
            });
        }
        base
    }

    /// 由策略服务传入本次已核对的三个可见选项的实际品质和所选格位。
    pub fn complete_quality_investment(
        &mut self,
        run: &mut RunState,
        qualities: [InvestmentQuality; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        use InvestmentChoiceError::*;
        let Some(required) = self.investment_requirements() else {
            return Err(WrongStage(WrongRouteStage {
                expected: RouteStage::QualityInvestmentChoice,
                actual: self.stage,
            }));
        };
        self.require_current(run).map_err(WrongStage)?;
        if choice >= qualities.len() {
            return Err(InvalidChoice);
        }
        for (index, (expected, actual)) in required.qualities.into_iter().zip(qualities).enumerate()
        {
            if actual != expected {
                return Err(WrongQuality {
                    index,
                    expected,
                    actual,
                });
            }
        }
        self.record_quality(run, qualities[choice]);
        Ok(self.finish_choice(run, below))
    }

    /// 外部已应用所选策略，继续本轮尚未完成的选择或发牌。
    pub fn complete_investment(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentChoice)?;
        self.require_current(run)?;
        Ok(self.resume_after_investment(run, below))
    }

    /// 147 的计奖策略数由策略服务按实际获得结果提供。不能按第几次选择推算。
    pub fn complete_counted_investment(
        &mut self,
        run: &mut RunState,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::InvestmentGrant)?;
        self.require_current(run)?;
        Ok(self.finish_counted_investment(run, owned_count, below))
    }

    pub(super) fn finish_counted_investment(
        &mut self,
        run: &mut RunState,
        owned_count: u32,
        below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        self.reward_master(run, owned_count);
        self.resume_after_investment(run, below)
    }

    pub(super) fn reward_master(&mut self, run: &mut RunState, owned_count: u32) {
        self.master_owned = owned_count;
        run.economy.credit(owned_count.saturating_mul(2));
    }

    /// 传入已扣除投资减项的可见候选。发放所选组及投资追加的组后进入正式节点。
    pub fn take_supply(
        &mut self,
        run: &mut RunState,
        options: &[crate::route::SupplyOption<'_>],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, crate::route::TakeSupplyError> {
        use crate::route::TakeSupplyError;
        self.require_stage(RouteStage::SupplyChoice)
            .map_err(TakeSupplyError::WrongStage)?;
        self.require_current(run)
            .map_err(TakeSupplyError::WrongStage)?;
        if choice >= options.len() {
            return Err(TakeSupplyError::InvalidChoice);
        }
        self.check_supply_options(run, options, Some(choice))?;
        Ok(self.grant_supply(run, choice, options.len(), |i| options[i], below))
    }

    // 完整呈现候选时检查全部角色和装备。外部回放可沿用自有的装备目录。
    pub(super) fn check_supply_options(
        &self,
        run: &RunState,
        options: &[crate::route::SupplyOption<'_>],
        choice: Option<usize>,
    ) -> Result<(), crate::route::TakeSupplyError> {
        use crate::route::TakeSupplyError;
        // 回放可以少于满解锁组数，不能把本屏隐藏的选项一并发放。
        if options.is_empty()
            || options.len() > run.effects.supply_group_count(run.account.extra_supply)
        {
            return Err(TakeSupplyError::InvalidChoice);
        }
        let required = self.required_supply_equipment();
        let extra =
            run.effects.modifiers().extra_supply || run.effects.remaining_full_supplies() > 0;
        for (index, group) in options.iter().enumerate() {
            if (choice.is_none_or(|i| i == index) || extra)
                && group.character.index() >= run.catalog().tier_range(4).end
            {
                return Err(TakeSupplyError::UnknownCharacter(group.character));
            }
            if let Some(expected) = required
                && group.equipment.len() != expected
            {
                return Err(TakeSupplyError::InvalidEquipmentCount {
                    index,
                    expected,
                    actual: group.equipment.len(),
                });
            }
            if choice.is_none()
                && let Some(&id) = group.equipment.iter().find(|&&id| {
                    !(run.items.knows_equipment(id)
                        || (run.account.diamond_supply
                            && self.plane() == 3
                            && id == crate::items::WEALTH_DIAMOND))
                })
            {
                return Err(TakeSupplyError::UnknownEquipment(id));
            }
        }
        Ok(())
    }

    pub(super) fn grant_supply<'a>(
        &mut self,
        run: &mut RunState,
        choice: usize,
        count: usize,
        at: impl Fn(usize) -> crate::route::SupplyOption<'a>,
        mut below: impl FnMut(usize) -> usize,
    ) -> RouteChange {
        at(choice).grant(run);
        if run.effects.remaining_full_supplies() > 0 {
            for index in 0..count {
                if index != choice {
                    at(index).grant(run);
                }
            }
        } else if run.effects.modifiers().extra_supply && count > 1 {
            let index = below(count - 1);
            at(index + usize::from(index >= choice)).grant(run);
        }
        self.advance(run, below)
    }

    /// 外部已校验补给候选并发放本轮奖励后，只推进路线。由本模块发放时使用 take_supply。
    pub fn complete_supply(
        &mut self,
        run: &mut RunState,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, WrongRouteStage> {
        self.require_stage(RouteStage::SupplyChoice)?;
        self.require_current(run)?;
        Ok(self.advance(run, below))
    }
}
