//! 在当前决策内校验操作。查询保留会话身份，不签发战斗、发放掉落或推进随机流。
use super::{Action, ActionError, Decision, DecisionSession, GearAction, LineupAction, ShopAction};
use crate::route::NodeOutcome;

impl DecisionSession {
    pub(crate) fn check_command(&self, action: Action<'_>) -> Result<(), ActionError> {
        use Action as A;
        use ActionError as E;
        use Decision as D;
        let game = &self.session;
        let run = game.run();
        let route = game.route();
        match (self.next_decision(), action) {
            (D::Preparation, A::Start { .. }) | (D::Paused, A::Reenter { .. }) => {
                route.check_attempt(run).map_err(E::Start)
            }
            (D::Encounters { options, .. }, A::ChooseEncounter { index, .. }) => {
                options.get(index).ok_or(E::InvalidChoice)?;
                route.check_attempt(run).map_err(E::Start)
            }
            (D::Preparation, A::SkipBattle) => route.check_skip(run).map_err(E::Start),
            (D::Battle(_), A::Pause | A::Restart)
            | (D::Preparation, A::Wait(_) | A::Shop(ShopAction::Lock(_))) => Ok(()),
            (
                D::Battle(_),
                A::Finish {
                    attempt,
                    result,
                    progress,
                    report,
                    drops,
                },
            ) => {
                Self::validate_drops(run, drops)?;
                game.check_report(attempt, result, report)
                    .map_err(E::Finish)?;
                route
                    .check_outcome(run, route.battle_outcome(result, progress), Some(report))
                    .map(|_| ())
                    .map_err(E::Finish)
            }
            (D::ChamberTreasury(_), A::RefreshTreasury) => run
                .can_refresh_chamber()
                .then_some(())
                .ok_or(E::InvalidChoice),
            (D::ChamberTreasury(_), A::ClaimChamber) => Ok(()),
            (D::Preparation, A::RefreshTreasury) => run
                .can_refresh_treasury()
                .then_some(())
                .ok_or(E::InvalidChoice),
            (D::Preparation, A::RevealMimic) => route.check_mimic(run).map_err(E::Finish),
            (D::Preparation, A::TeaOption(option, drops)) => {
                Self::validate_drops(run, drops)?;
                route.check_tea(run, option).map_err(E::Finish)
            }
            (D::Preparation, A::TeaBreak(drops)) => {
                Self::validate_drops(run, drops)?;
                if route.tea_due() {
                    return route
                        .check_tea(run, run.tea_options()[0])
                        .map_err(E::Finish);
                }
                route
                    .check_outcome(run, NodeOutcome::TeaBreakClaimed, None)
                    .map(|_| ())
                    .map_err(E::Finish)
            }
            (D::Spotlights { options, .. }, A::ChooseSpotlight { index, unit }) => {
                let &option = options.get(index).ok_or(E::Spotlight(
                    crate::spotlight::SpotlightError::InvalidChoice,
                ))?;
                run.validate_spotlight_pick(option, unit)
                    .map_err(E::Spotlight)
            }
            (view, A::OpenCrystal(id)) if view.can_open_crystal() => run
                .openable_crystal_index(id)
                .map(|_| ())
                .ok_or(E::CannotOpen),
            (D::Investments { options, .. } | D::InvestmentSlots { options, .. }, A::Choose(i)) => {
                options
                    .get(i)
                    .ok_or(E::InvalidChoice)?
                    .check_grant(run)
                    .map_err(E::Investment)
            }
            (D::Supply(groups) | D::RefreshableSupply(groups), A::Choose(i)) => {
                groups.get(i).map(|_| ()).ok_or(E::InvalidChoice)
            }
            (D::LuckyToken { options, .. }, A::Choose(i)) => {
                options.get(i).map(|_| ()).ok_or(E::InvalidChoice)
            }
            (D::Preparation, A::Gear(GearAction::SellEquipment(id))) => run
                .equipment_sale_price(id)
                .map(|_| ())
                .ok_or(E::CannotSellEquipment),
            (D::Preparation, A::Shop(ShopAction::Refresh)) => run
                .preview_shop_refresh(crate::shop::SHOP_REFRESH_PRICE)
                .map(|_| ())
                .map_err(E::Purchase),
            (D::Preparation, A::Lineup(LineupAction::Sell(unit))) => {
                run.can_sell_unit(unit).then_some(()).ok_or(E::InvalidUnit)
            }
            (D::Preparation, A::Gear(GearAction::UseProjector { kind, target })) => run
                .can_use_projector(kind, target)
                .then_some(())
                .ok_or(E::CannotUseProjector),
            (_, action) => {
                // 合成、换位、装备等复合操作沿用实际事务的所有检查。局部副本不执行
                // step 的后续发牌与招聘。需要占位结果时固定取首项，局面和结果均就地丢弃。
                let mut scratch = Self {
                    session: game.clone(),
                    menu: self.menu.clone(),
                    preparation_view: self.preparation_view,
                    id: self.id,
                };
                scratch.apply(action, &mut |_| 0).map(|_| ())
            }
        }
    }
}
