//! 常规选择、主动重选与额外重选共用同一套提交校验。
use super::*;
impl RunState {
    pub(crate) fn spotlight_price(&self) -> RefreshPrice {
        if self.spotlight_environment() == Some(Environment::Purchase) {
            RefreshPrice::Tiered {
                count: 6,
                initial: 0,
                later: 1,
            }
        } else {
            RefreshPrice::Tiered {
                count: if self
                    .spotlights
                    .as_ref()
                    .is_some_and(|book| book.rules.extended_discount)
                {
                    8
                } else {
                    6
                },
                initial: 1,
                later: 2,
            }
        }
    }
}

impl MatchSession {
    /// 核对路线时点和重选资格。使用决策会话时，通过
    /// [crate::session::DecisionSession::can_offer_spotlights] 同时检查待选和奖励。
    pub fn can_offer_spotlights(&self, mode: SpotlightMode) -> bool {
        if self.route().stage() != RouteStage::NodeEntered {
            return false;
        }
        let node = self.route().current();
        let run = self.run();
        if !run.has_spotlight_target() {
            return false;
        }
        if let Some(h) = run.pending_spotlight_reselection() {
            return mode == run.triggered_spotlight_mode(h);
        }
        if mode.is_voluntary()
            && !run
                .spotlights
                .as_ref()
                .is_some_and(|book| book.standard_reselection(node.plane()) || book.changes > 0)
        {
            return false;
        }
        match mode {
            SpotlightMode::Promotion(_) | SpotlightMode::Defeat(_) => false,
            SpotlightMode::Boss => run.needs_spotlight(node),
            SpotlightMode::Moon => run.has_calling() && run.moon_spotlight().is_none(),
            SpotlightMode::Recast => run.spotlight_vacancies() != 0,
            SpotlightMode::Reselect(handle) => run.owned_spotlights().any(|r| {
                r.handle == handle
                    && matches!(
                        run.effect_status(handle),
                        Some(crate::EffectStatus::Active | crate::EffectStatus::Expired)
                    )
            }),
        }
    }
}

/// 已揭晓的光环选择。每次打开都从首次刷新的价格开始。
#[derive(Clone, Debug)]
pub(crate) struct Round {
    mode: SpotlightMode,
    menu: ChoiceState<[SpotlightOption; 2]>,
    seen: Vec<u32>,
}

impl Round {
    pub(crate) fn open(
        game: &mut MatchSession,
        mode: SpotlightMode,
        options: [SpotlightOption; 2],
    ) -> Result<Self, SpotlightError> {
        if !game.can_offer_spotlights(mode) {
            return Err(SpotlightError::Unavailable);
        }
        if options[0].id == options[1].id {
            return Err(SpotlightError::Duplicate(options[0].id));
        }
        let plane = game.route().plane();
        let run = game
            .preparation()
            .map_err(|_| SpotlightError::Unavailable)?;
        let price = run.spotlight_price();
        let menu = ChoiceState::new(
            options,
            RefreshRule::single(RefreshLimit::Unlimited).priced(price),
        )
        .map_err(SpotlightError::Refresh)?
        .with_free_refreshes(run.free_spotlight_refreshes());
        let book = run.spotlights.get_or_insert_default();
        if mode.is_voluntary() {
            if book.standard_reselection(plane) {
                book.spent = true;
            } else {
                book.changes = book.changes.saturating_sub(1);
            }
        }
        let seen = if book.rules.great_victory {
            options.map(|opt| opt.id).to_vec()
        } else {
            Vec::new()
        };
        Ok(Self { mode, menu, seen })
    }

    pub(crate) fn decision(&self) -> crate::session::Decision<'_> {
        crate::session::Decision::Spotlights {
            mode: self.mode,
            options: *self.menu.options(),
            used: self.menu.used(),
            price: self.menu.price(),
        }
    }

    pub(crate) fn price_after_refresh(&self) -> u32 {
        self.menu.price_after_refresh()
    }

    pub(crate) fn check_refresh(&self, run: &RunState, index: usize) -> Result<(), SpotlightError> {
        if index >= self.menu.options().len() {
            return Err(SpotlightError::InvalidChoice);
        }
        self.menu
            .preview(RefreshTarget::Slot(index))
            .and_then(|quote| quote.check_balance(run.coins()))
            .map_err(SpotlightError::Refresh)
    }

    pub(crate) fn accepts(&self, index: usize, id: u32) -> bool {
        self.menu
            .options()
            .iter()
            .enumerate()
            .all(|(i, other)| i == index || other.id != id)
            && !self.seen.contains(&id)
    }

    pub(crate) fn refresh(
        &mut self,
        run: &mut RunState,
        index: usize,
        replacement: SpotlightOption,
    ) -> Result<(), SpotlightError> {
        self.check_refresh(run, index)?;
        let mut next = *self.menu.options();
        if !self.accepts(index, replacement.id) {
            return Err(SpotlightError::Duplicate(replacement.id));
        }
        next[index] = replacement;
        let uses_credit = self.menu.uses_credit();
        self.menu
            .refresh(RefreshTarget::Slot(index), next, Some(run))
            .map_err(SpotlightError::Refresh)?;
        if uses_credit && let Some(book) = run.spotlights.as_mut() {
            book.free_refreshes = book.free_refreshes.saturating_sub(1);
        }
        let rolls = run.effects.shop().spotlight_rolls;
        if rolls > 0 {
            run.grant_free_refreshes(rolls);
        }
        if !self.seen.is_empty() {
            if self.seen.len() == 12 {
                self.seen.remove(0);
            }
            self.seen.push(replacement.id);
        }
        Ok(())
    }

    pub(crate) fn choose(
        &self,
        run: &mut RunState,
        plane: u8,
        index: usize,
        unit: UnitId,
        below: crate::effect::Draw<'_>,
    ) -> Result<(), SpotlightError> {
        let selected = *self
            .menu
            .options()
            .get(index)
            .ok_or(SpotlightError::InvalidChoice)?;
        run.validate_spotlight_pick_in(self.mode, selected, unit)?;
        let upgrade = if selected.rule() == catalog::Rule::Legacy {
            let slot = run
                .field()
                .iter()
                .position(|u| *u == Some(unit))
                .ok_or(SpotlightError::InvalidTarget)?;
            let ch = crate::sampling::pick(
                run.field_upgrade_targets(unit, slot, Some(self.mode)),
                below,
            )
            .ok_or(SpotlightError::InvalidTarget)?;
            Some((slot, ch))
        } else {
            None
        };
        let target =
            MemberTarget::Character(upgrade.map_or(run.unit(unit).character, |(_, ch)| ch));
        run.install_spotlight(self.mode, selected, target, plane)?;
        if let Some((slot, ch)) = upgrade {
            run.upgrade_field_unit(unit, slot, ch);
        }
        run.apply_spotlight_pick(selected, unit, below);
        Ok(())
    }
}
