//! 决策会话只保存已展示的内容。追加投资的刷新额度仍由路线持有。
use super::{
    ActionError, Decision, InvestmentChoiceError, InvestmentId, MatchSession, SupplyGroup,
    SupplyOption,
};
use crate::choice::{ChoiceError, ChoiceState, RefreshLimit, RefreshRule, RefreshTarget};
use std::sync::Arc;

type Offers = [InvestmentId; 3];

#[derive(Clone, Debug)]
pub(super) enum Menu {
    Encounters(super::encounter::Round),
    Spotlights(crate::spotlight::Round),
    /// 整组回放，以一次提交为一次刷新。
    Investments(ChoiceState<Offers>),
    /// 按格操作，保留另外两格，刷新按当前品质和伙伴效果计算。
    Slots(ChoiceState<Offers>, Vec<InvestmentId>),
    /// 已排程的追加选择，路线的剩余次数是唯一依据。
    Deferred(Offers, Vec<InvestmentId>),
    Supply(ChoiceState<Arc<[SupplyGroup]>>),
    LuckyToken {
        unit: crate::UnitId,
        options: [u32; 4],
    },
}

impl From<ChoiceError> for ActionError {
    fn from(error: ChoiceError) -> Self {
        match error {
            ChoiceError::Spent => Self::RefreshUnavailable,
            ChoiceError::UnknownSlot(_) => Self::InvalidChoice,
            _ => Self::Choice(error),
        }
    }
}

impl Menu {
    pub(super) fn preparation(&self) -> Decision<'_> {
        let (can_move, can_open_crystal) = match self {
            Self::Spotlights(_) => (true, false),
            _ => (false, true),
        };
        Decision::ChoicePreparation {
            can_move,
            can_open_crystal,
        }
    }

    pub(super) fn decision(&self, game: &MatchSession) -> Decision<'_> {
        match self {
            Self::Encounters(round) => round.decision(),
            Self::Spotlights(round) => round.decision(),
            Self::Investments(menu) => Decision::Investments {
                options: *menu.options(),
                refreshes: remaining(menu, 0),
            },
            Self::Slots(menu, _) => Decision::InvestmentSlots {
                options: *menu.options(),
                refreshes: std::array::from_fn(|i| remaining(menu, i)),
            },
            Self::Deferred(options, _) => Decision::InvestmentSlots {
                options: *options,
                refreshes: game
                    .route()
                    .fixed_investment_refreshes()
                    .expect("追加待选由路线创建"),
            },
            Self::LuckyToken { unit, options } => Decision::LuckyToken {
                unit: *unit,
                options: *options,
            },
            Self::Supply(menu) if menu.preview(RefreshTarget::All).is_ok() => {
                Decision::RefreshableSupply(menu.options())
            }
            Self::Supply(menu) => Decision::Supply(menu.options()),
        }
    }

    pub(super) fn investments(
        game: &mut MatchSession,
        options: Offers,
        refreshes: u8,
        per_slot: bool,
    ) -> Result<Self, ActionError> {
        let fixed = game.route().fixed_investment_refreshes();
        if fixed.is_some() && !per_slot {
            return Err(ActionError::RefreshUnavailable);
        }
        game.route()
            .check_investment_menu(game.run(), options, None)
            .map_err(ActionError::Investment)?;
        if fixed.is_some() {
            game.route.apply_investment_refresh_unlock(refreshes > 0);
            return Ok(Self::Deferred(options, Vec::new()));
        }
        // 追加投资已在上面按路线额度处理。常规投资的环境加成逐格发放。
        let extra = game
            .route()
            .investment_requirements()
            .map_or(0, |r| r.extra_refreshes);
        if !per_slot && extra != 0 {
            return Err(ActionError::RefreshUnavailable);
        }
        let n = if refreshes == 0 {
            0
        } else {
            u32::from(refreshes.saturating_add(extra))
        };
        if per_slot {
            Ok(Self::Slots(
                ChoiceState::new(options, RefreshRule::single(RefreshLimit::PerSlot(n)))?,
                Vec::new(),
            ))
        } else {
            Ok(Self::Investments(ChoiceState::new(
                options,
                RefreshRule::group(n),
            )?))
        }
    }

    pub(super) fn refresh_group(
        &mut self,
        game: &mut MatchSession,
        options: Offers,
    ) -> Result<(), ActionError> {
        let Self::Investments(menu) = self else {
            return Err(ActionError::RefreshUnavailable);
        };
        let expected = menu.options().map(|id| {
            game.run()
                .companion
                .investment_refresh_quality(id.quality())
        });
        game.route()
            .check_investment_menu(game.run(), options, Some(expected))
            .map_err(ActionError::Investment)?;
        menu.refresh(RefreshTarget::All, options, None)?;
        game.run.companion.spend_refresh_upgrade();
        Ok(())
    }

    pub(super) fn refresh_slot(
        &mut self,
        game: &mut MatchSession,
        index: usize,
        replacement: InvestmentId,
    ) -> Result<(), ActionError> {
        let target = RefreshTarget::Slot(index);
        let (mut options, removed) = match self {
            Self::Slots(menu, removed) => {
                menu.preview(target)?;
                (*menu.options(), removed)
            }
            Self::Deferred(options, removed) => {
                let remaining = game
                    .route()
                    .fixed_investment_refreshes()
                    .ok_or(ActionError::UnexpectedAction)?;
                if *remaining.get(index).ok_or(ActionError::InvalidChoice)? == 0 {
                    return Err(ActionError::RefreshUnavailable);
                }
                (*options, removed)
            }
            _ => return Err(ActionError::UnexpectedAction),
        };
        let mut qualities = options.map(InvestmentId::quality);
        let expected = game
            .run()
            .companion
            .investment_refresh_quality(qualities[index]);
        qualities[index] = expected;
        let actual = replacement.quality();
        if actual != expected {
            return Err(ActionError::Investment(
                InvestmentChoiceError::WrongQuality {
                    index,
                    expected,
                    actual,
                },
            ));
        }
        if options.contains(&replacement) || removed.contains(&replacement) {
            return Err(ActionError::Investment(InvestmentChoiceError::Duplicate(
                replacement,
            )));
        }
        let old = options[index];
        options[index] = replacement;
        game.route()
            .check_investment_menu(game.run(), options, Some(qualities))
            .map_err(ActionError::Investment)?;
        match self {
            Self::Slots(menu, removed) => {
                menu.refresh(target, options, None)?;
                removed.push(old);
            }
            Self::Deferred(current, removed) if game.spend_investment_refresh(index) => {
                *current = options;
                removed.push(old);
            }
            _ => return Err(ActionError::RefreshUnavailable),
        }
        game.run.companion.spend_refresh_upgrade();
        Ok(())
    }

    pub(super) fn supply(
        game: &MatchSession,
        options: &[SupplyOption<'_>],
        refresh: bool,
    ) -> Result<Self, ActionError> {
        let groups = check_supply(game, options)?;
        Ok(Self::Supply(ChoiceState::new(
            groups,
            RefreshRule::group(u32::from(refresh)),
        )?))
    }

    pub(super) fn refresh_supply(
        &mut self,
        game: &MatchSession,
        options: &[SupplyOption<'_>],
    ) -> Result<(), ActionError> {
        let Self::Supply(menu) = self else {
            return Err(ActionError::UnexpectedAction);
        };
        let groups = check_supply(game, options)?;
        menu.refresh(RefreshTarget::All, groups, None)?;
        Ok(())
    }
}

fn check_supply(
    game: &MatchSession,
    options: &[SupplyOption<'_>],
) -> Result<Arc<[SupplyGroup]>, ActionError> {
    game.route()
        .check_supply_options(game.run(), options, None)
        .map_err(ActionError::Supply)?;
    Ok(options
        .iter()
        .map(|o| SupplyGroup {
            primary: o.primary(game.run()),
            character: o.character,
            equipment: o.equipment.into(),
        })
        .collect())
}

// 两种菜单都以 u8 指定有限次数，查询下标来自固定的三格。
fn remaining(menu: &ChoiceState<Offers>, slot: usize) -> u8 {
    menu.remaining_at(slot).expect("投资待选使用有限额度") as u8
}
