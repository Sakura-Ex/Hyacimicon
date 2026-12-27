//! 额外回合中的笑点和好活先消耗本轮借入量，退还时保留回合内另行获得的资源。
use super::*;

#[derive(Clone, Copy, Default)]
pub(super) struct TurnAmount {
    pub(super) remaining: f64,
    reclaim: f64,
}

impl TurnAmount {
    pub(super) fn grant(&mut self, amount: f64, retention: f64) {
        self.remaining = amount;
        self.reclaim = amount * (1. - retention);
    }

    fn retained(self) -> f64 {
        (self.remaining - self.reclaim).max(0.)
    }
}

#[derive(Clone, Copy)]
pub(in crate::engine) struct TurnCredit {
    source: UnitId,
    pub(super) punchlines: TurnAmount,
    pub(super) banger: TurnAmount,
}

pub(super) fn debit(balance: &mut f64, cost: &mut f64) {
    let paid = (*cost).min(*balance);
    *balance -= paid;
    *cost -= paid;
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn current_credit(&mut self) -> Option<&mut TurnCredit> {
        self.extra_turns.last_mut()?.elation.as_mut()
    }

    pub(in crate::engine) fn start_elation_turn(
        &mut self,
        source: UnitId,
        actor: UnitId,
        bonus: ElationTurnBonus,
    ) -> Result<(), String> {
        let promoted = self.elation_promoted(source);
        let retention = |ratio| if promoted { ratio } else { 0. };
        let turn = self.extra_turns.last_mut().ok_or("missing elation turn")?;
        turn.elation = Some(TurnCredit {
            source,
            punchlines: TurnAmount::default(),
            banger: TurnAmount::default(),
        });
        self.credit_punchlines(
            Some(source),
            MOMENT_AXIS.into(),
            bonus.punchlines,
            Some(retention(bonus.promoted_punchline_retention)),
        )?;
        if self.current_credit().is_some() {
            self.credit_banger(
                actor,
                bonus.banger,
                Some(retention(bonus.promoted_banger_retention)),
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn finish_elation_turn(&mut self, actor: UnitId, credit: TurnCredit) {
        self.independents.punchlines += credit.punchlines.retained();
        let retained = credit.banger.retained();
        if retained > 0. {
            self.store_banger(actor, retained);
        }
    }

    pub(in crate::engine) fn revoke_elation_bonus(
        &mut self,
        actor: UnitId,
        source: Option<UnitId>,
    ) {
        self.pending.revoke_elation_bonus(actor, source);
        for turn in &mut self.extra_turns {
            if turn.owner == actor
                && source.is_none_or(|id| turn.elation.is_some_and(|c| c.source == id))
            {
                turn.elation = None;
            }
        }
    }

    pub(in crate::engine) fn punchlines(&self) -> f64 {
        self.extra_turns
            .iter()
            .filter_map(|turn| turn.elation.as_ref())
            .fold(self.independents.punchlines, |sum, credit| {
                sum + credit.punchlines.remaining
            })
    }

    pub(in crate::engine) fn spend_punchlines(&mut self, mut amount: f64) {
        for turn in self.extra_turns.iter_mut().rev() {
            if let Some(credit) = &mut turn.elation {
                debit(&mut credit.punchlines.remaining, &mut amount);
            }
        }
        debit(&mut self.independents.punchlines, &mut amount);
    }

    pub(super) fn take_punchlines(&mut self) -> f64 {
        let mut total = std::mem::take(&mut self.independents.punchlines);
        for turn in &mut self.extra_turns {
            if let Some(credit) = &mut turn.elation {
                total += std::mem::take(&mut credit.punchlines.remaining);
            }
        }
        total
    }
}
