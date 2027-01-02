//! 决策会话只保存已展示的内容。追加投资的刷新额度仍由路线持有。
use super::{
    ActionError, Decision, DecisionSession, EncounterPool, InvestmentChoiceError, InvestmentId,
    MatchSession, SpotlightMode, SpotlightOption, SupplyGroup, SupplyOption, encounter,
};
use crate::{
    choice::{ChoiceError, ChoiceState, RefreshLimit, RefreshRule, RefreshTarget},
    effect::Draw,
};
use std::sync::Arc;

/// 调用方已知的整批候选。打开后保留已展示的顺序和刷新次数。
#[derive(Debug)]
pub enum Offer<'a> {
    /// 备战完成后，在当前遭遇节点提交两档难度和已确认的账号权限。
    Encounters {
        /// 按升序排列的两档难度，低档在左。
        options: [u8; 2],
        /// 本局允许的难度组合。
        pool: EncounterPool,
        /// 本轮是否允许再整组刷新一次。
        refreshable: bool,
    },
    /// 打开已知的光环二选一。重选机会在成功打开时消耗。
    Spotlights {
        /// 当前是新选还是对已有光环发起重选。
        mode: SpotlightMode,
        /// 初次展示的两项光环候选。
        options: [SpotlightOption; 2],
    },
    /// 整组刷新回放。追加选择和银·金·彩使用逐格入口。
    Investments {
        /// 本轮三个候选的投资编号。
        options: [InvestmentId; 3],
        /// 本轮整组三选一可重抽的次数。
        refreshes: u8,
    },
    /// 逐格展示投资。基础次数为零时禁止刷新，解锁后常规投资加上环境次数，每格最多 255 次。
    /// 追加投资用路线指定次数。
    InvestmentSlots {
        /// 显示顺序与逐格刷新额度相对应的三项投资。
        options: [InvestmentId; 3],
        /// 常规投资每格的基础刷新额度。为零时关闭刷新，追加投资以路线记录为准。
        base_refreshes_per_slot: u8,
    },
    /// 整组补给。装备切片按本次展示顺序排列，refreshable 表示本轮可整组刷新。
    Supply {
        /// 当前全部补给组及各组装备，提交成功后由会话保存。
        options: &'a [SupplyOption<'a>],
        /// 本轮是否还允许整批替换一次。
        refreshable: bool,
    },
}

/// 替换已展示的候选。每次只提交本轮实际发生的变化。
#[derive(Debug)]
pub enum Reroll<'a> {
    /// 一次替换两个难度。提交顺序为低难度在左。
    Encounters([u8; 2]),
    /// 只替换一格光环，成功后付费。
    Spotlight {
        /// 待刷新的光环位置，从零起算。
        index: usize,
        /// 该位置新抽出的候选。
        replacement: SpotlightOption,
    },
    /// 整组回放一次提交三格。
    Investments([InvestmentId; 3]),
    /// 按零基下标替换一格，保留原品质和其他候选。
    InvestmentSlot {
        /// 本次要替换的零基投资位置。
        index: usize,
        /// 符合该格本轮品质要求的新投资。
        replacement: InvestmentId,
    },
    /// 提交与当前补给组数相同的整批替换结果。
    Supply(&'a [SupplyOption<'a>]),
    /// 消耗本轮招聘刷新机会，重新抽取花园候选。
    Chimeras,
}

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

impl DecisionSession {
    pub(super) fn offer(&mut self, offer: Offer<'_>) -> Result<(), ActionError> {
        use Decision as D;
        self.menu = Some(match (self.next_decision(), offer) {
            (
                D::Preparation,
                Offer::Encounters {
                    options,
                    pool,
                    refreshable,
                },
            ) => Menu::Encounters(encounter::Round::open(
                &self.session,
                options,
                pool,
                refreshable,
            )?),
            (
                D::Preparation | D::NeedSpotlightReselection(_),
                Offer::Spotlights { mode, options },
            ) => Menu::Spotlights(
                crate::spotlight::Round::open(&mut self.session, mode, options)
                    .map_err(ActionError::Spotlight)?,
            ),
            (D::NeedInvestments { .. }, Offer::Investments { options, refreshes }) => {
                Menu::investments(&mut self.session, options, refreshes, false)?
            }
            (
                D::NeedInvestments { .. },
                Offer::InvestmentSlots {
                    options,
                    base_refreshes_per_slot,
                },
            ) => Menu::investments(&mut self.session, options, base_refreshes_per_slot, true)?,
            (
                D::NeedSupply { .. },
                Offer::Supply {
                    options,
                    refreshable,
                },
            ) => Menu::supply(&self.session, options, refreshable)?,
            _ => return Err(ActionError::UnexpectedAction),
        });
        Ok(())
    }

    pub(super) fn reroll(
        &mut self,
        reroll: Reroll<'_>,
        below: Draw<'_>,
    ) -> Result<(), ActionError> {
        use ActionError as E;
        use Decision as D;
        match (self.next_decision(), reroll) {
            (D::Chimeras(_), Reroll::Chimeras) => {
                self.session
                    .run
                    .traits
                    .refresh_recruitment(below)
                    .ok_or(E::RefreshUnavailable)?;
            }
            (D::Encounters { .. }, Reroll::Encounters(options)) => {
                let Some(Menu::Encounters(round)) = &mut self.menu else {
                    unreachable!()
                };
                round.refresh(options)?;
            }
            (D::Spotlights { .. }, Reroll::Spotlight { index, replacement }) => {
                let Some(Menu::Spotlights(round)) = &mut self.menu else {
                    unreachable!()
                };
                round
                    .refresh(&mut self.session.run, index, replacement)
                    .map_err(E::Spotlight)?;
            }
            (D::Investments { refreshes: 0, .. }, Reroll::Investments(_))
            | (D::Supply(_), Reroll::Supply(_)) => return Err(E::RefreshUnavailable),
            (D::Investments { .. }, Reroll::Investments(options)) => self
                .menu
                .as_mut()
                .ok_or(E::UnexpectedAction)?
                .refresh_group(&mut self.session, options)?,
            (D::InvestmentSlots { .. }, Reroll::InvestmentSlot { index, replacement }) => self
                .menu
                .as_mut()
                .ok_or(E::UnexpectedAction)?
                .refresh_slot(&mut self.session, index, replacement)?,
            (D::RefreshableSupply(_), Reroll::Supply(options)) => self
                .menu
                .as_mut()
                .ok_or(E::UnexpectedAction)?
                .refresh_supply(&self.session, options)?,
            _ => return Err(E::UnexpectedAction),
        }
        Ok(())
    }

    pub(super) fn choose(&mut self, index: usize, below: Draw<'_>) -> Result<(), ActionError> {
        use ActionError as E;
        use Decision as D;
        let check = |accepted: bool| accepted.then_some(()).ok_or(E::InvalidChoice);
        match self.next_decision() {
            D::SilverWolf { .. } => check(self.session.run.pick_console(index))?,
            D::Svarog(_) => check(self.session.run.pick_svarog(index))?,
            D::AhaTemplates(_) => check(self.session.run.pick_aha_template(index))?,
            D::InvestmentSlots { options, .. } | D::Investments { options, .. } => {
                let id = *options.get(index).ok_or(E::InvalidChoice)?;
                self.session
                    .route
                    .grant_investment(&mut self.session.run, id, below)
                    .map_err(E::Investment)?;
                self.menu = None;
            }
            D::Chimeras(offer) => {
                let choice = *offer.choices.get(index).ok_or(E::InvalidChoice)?;
                check(self.session.run.choose_recruitment(choice))?;
            }
            D::LuckyToken { options, .. } => {
                let item = *options.get(index).ok_or(E::InvalidChoice)?;
                self.session.run.claim_lucky_token(item);
                self.menu = None;
            }
            D::Endorsement { options } => {
                check(index < options.len())?;
                self.session
                    .take_endorsement(index, below)
                    .map_err(E::Investment)?;
            }
            D::Supply(_) | D::RefreshableSupply(_) => {
                let Some(Menu::Supply(groups)) = &self.menu else {
                    unreachable!()
                };
                let groups = groups.options();
                check(index < groups.len())?;
                self.session.route.grant_supply(
                    &mut self.session.run,
                    index,
                    groups.len(),
                    |i| groups[i].option(),
                    below,
                );
                self.menu = None;
            }
            _ => return Err(E::UnexpectedAction),
        }
        Ok(())
    }
}
