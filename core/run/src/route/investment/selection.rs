use super::*;
use crate::environment::InvestmentChoiceError;
impl RouteProgress {
    /// 本轮独家代言的三个进阶装备编号。选择前重复读取保留原候选。
    pub fn endorsement_options(&self) -> Option<[u32; 3]> {
        match self.stage {
            RouteStage::EndorsementChoice { options, .. } => Some(options),
            _ => None,
        }
    }

    /// 领取所选成品，将以后获得的对应材料替换为该成品，继续之前的路线。
    pub fn take_endorsement(
        &mut self,
        run: &mut RunState,
        index: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        use InvestmentChoiceError::*;
        self.require_current(run).map_err(WrongStage)?;
        let RouteStage::EndorsementChoice { source, options } = self.stage else {
            return Err(InvalidChoice);
        };
        let &product = options.get(index).ok_or(InvalidChoice)?;
        let materials = run.items.basic_materials(product).ok_or(InvalidChoice)?;
        let rule = crate::effect::Replacement::Endorsement { materials, product };
        run.bind_effects(source.into(), &[crate::effect::Effect::Replace(rule)]);
        run.grant_equipment(product);
        self.stage = RouteStage::NodeEntered;
        Ok(self.resume_after_investment(run, below))
    }

    /// 从本次三个可见候选中选择一项。验证通过后发放奖励并继续路线。
    pub fn take_investment(
        &mut self,
        run: &mut RunState,
        options: [InvestmentId; 3],
        choice: usize,
        below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.check_investment_options(run, options, None)?;
        let &id = options
            .get(choice)
            .ok_or(InvestmentChoiceError::InvalidChoice)?;
        self.grant_investment(run, id, below)
    }

    /// 策略大师按已揭晓的策略和实际持有数发奖，包括 3-5 额外获得的策略。
    pub fn take_counted_investment(
        &mut self,
        run: &mut RunState,
        id: InvestmentId,
        owned_count: u32,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.require_stage(RouteStage::InvestmentGrant)
            .map_err(InvestmentChoiceError::WrongStage)?;
        self.require_current(run)
            .map_err(InvestmentChoiceError::WrongStage)?;
        if !id.available_in(self.current().plane()) {
            return Err(InvestmentChoiceError::WrongPlane(id));
        }
        self.check_quality(0, id.quality())?;
        self.apply_investment(run, id, Some(owned_count), &mut below)?;
        self.record_quality(run, id.quality());
        Ok(self.resume_after_investment(run, below))
    }

    /// 外部提供整组三选一时，三格都须能被选中。
    pub(in crate::route) fn check_investment_menu(
        &self,
        run: &RunState,
        options: [InvestmentId; 3],
        refreshed: Option<[InvestmentQuality; 3]>,
    ) -> Result<(), InvestmentChoiceError> {
        self.check_investment_options(run, options, refreshed)?;
        for (index, id) in options.into_iter().enumerate() {
            if options[..index].contains(&id) {
                return Err(InvestmentChoiceError::Duplicate(id));
            }
            id.check_grant(run)?;
        }
        Ok(())
    }

    fn check_investment_options(
        &self,
        run: &RunState,
        options: [InvestmentId; 3],
        refreshed: Option<[InvestmentQuality; 3]>,
    ) -> Result<(), InvestmentChoiceError> {
        use InvestmentChoiceError::*;
        if !matches!(
            self.stage,
            RouteStage::QualityInvestmentChoice | RouteStage::InvestmentGrant
        ) {
            self.require_stage(RouteStage::InvestmentChoice)
                .map_err(WrongStage)?;
        }
        self.require_current(run).map_err(WrongStage)?;
        let plane = self.current().plane();
        for (index, option) in options.into_iter().enumerate() {
            if !option.available_in(plane) {
                return Err(WrongPlane(option));
            }
            // 首屏按原路线校验。之后只允许按实际显示的格位品质和本次升档变化。
            if let Some(qualities) = refreshed {
                let expected = qualities[index];
                let actual = option.quality();
                if actual != expected {
                    return Err(WrongQuality {
                        index,
                        expected,
                        actual,
                    });
                }
            } else {
                self.check_quality(index, option.quality())?;
            }
        }
        Ok(())
    }

    fn check_quality(
        &self,
        index: usize,
        actual: InvestmentQuality,
    ) -> Result<(), InvestmentChoiceError> {
        // 普通回放只知道最终品质。升档后可以出现黄金或棱彩，固定轮逐格核对。
        let expected = match self.investment_requirements() {
            Some(rule) => rule.qualities[index],
            None if self.upgrade_investment && actual == InvestmentQuality::Silver => {
                InvestmentQuality::Gold
            }
            None => return Ok(()),
        };
        if expected != actual {
            return Err(InvestmentChoiceError::WrongQuality {
                index,
                expected,
                actual,
            });
        }
        Ok(())
    }

    pub(in crate::route) fn grant_investment(
        &mut self,
        run: &mut RunState,
        id: InvestmentId,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<RouteChange, InvestmentChoiceError> {
        self.apply_investment(run, id, None, &mut below)?;
        self.record_quality(run, id.quality());
        Ok(self.resume_after_investment(run, below))
    }

    // 自动发放与玩家选择共用资格检查和奖励流程，省去三格候选和刷新。
    pub(in crate::route) fn grant_random_investment(
        &mut self,
        run: &mut RunState,
        quality: InvestmentQuality,
        below: crate::effect::Draw<'_>,
    ) {
        let chosen = crate::sampling::pick(run.investment_candidates(self.plane(), quality), below);
        if let Some(id) = chosen {
            // 抽取期间局面保持不变，候选已通过领取校验。
            let result = self.apply_investment(run, id, None, below);
            debug_assert!(result.is_ok());
        }
    }

    fn apply_investment(
        &mut self,
        run: &mut RunState,
        id: InvestmentId,
        owned_count: Option<u32>,
        below: crate::effect::Draw<'_>,
    ) -> Result<(), InvestmentChoiceError> {
        let effects = id.effects_for(run)?;
        use crate::transaction::ExtraChoice;
        let next = run.apply_effects(id, effects, below)?;
        run.investments.push(id);
        // 远见等策略可立即追加发放。先结算当前一项，追加项通过同一入口独立计奖。
        self.reward_acquisition(run, owned_count);
        match next {
            Some(ExtraChoice::Random(quality)) => self.grant_random_investment(run, quality, below),
            None => {}
            Some(ExtraChoice::Endorsement) => {
                let pool = run.items.endorsement_pool();
                let options =
                    crate::sampling::distinct_indices(pool.len(), below).map(|index| pool[index]);
                self.stage = RouteStage::EndorsementChoice {
                    source: id,
                    options,
                };
            }
            Some(ExtraChoice::Investment {
                nodes,
                quality,
                refreshes,
                now,
            }) => {
                let choice = crate::route::ScheduledChoice {
                    due: self.entered_nodes + usize::from(nodes),
                    quality,
                    refreshes: [crate::choice::RefreshBudget::new(u32::from(refreshes)); 3],
                };
                if now {
                    self.scheduled_choices.push(crate::route::ScheduledChoice {
                        due: self.entered_nodes,
                        ..choice
                    });
                }
                self.scheduled_choices.push(choice);
            }
        }
        Ok(())
    }
}

impl InvestmentId {
    pub(in crate::route) fn check_grant(self, run: &RunState) -> Result<(), InvestmentChoiceError> {
        run.validate_effects(self.effects_for(run)?)
    }

    fn effects_for(
        self,
        run: &RunState,
    ) -> Result<&'static [crate::effect::Effect], InvestmentChoiceError> {
        if run.investments.contains(&self) {
            return Err(InvestmentChoiceError::AlreadyOwned(self));
        }
        Ok(self.definition().effects)
    }
}
