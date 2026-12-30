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

/// 按原顺序消费各批额度。降低到指定余额时，逆序保留额度，避免用巨大差值反算小余额。
pub(super) fn reduce<'a>(balances: impl DoubleEndedIterator<Item = &'a mut f64>, request: Request) {
    match request {
        Request::Delta(n) => {
            let mut cost = -n;
            for balance in balances {
                let paid = cost.min(*balance);
                *balance -= paid;
                cost -= paid;
            }
        }
        Request::Set(target) => {
            let mut keep = target.max(0.);
            for balance in balances.rev() {
                *balance = keep.min(*balance);
                keep -= *balance;
            }
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn current_credit(&mut self) -> Option<&mut TurnCredit> {
        self.turns.current_credit()?.as_mut()
    }

    pub(in crate::engine) fn start_elation_turn(
        &mut self,
        source: UnitId,
        actor: UnitId,
        bonus: ElationTurnBonus,
    ) -> Result<(), String> {
        let promoted = self.elation_promoted(source);
        let retention = |ratio| if promoted { ratio } else { 0. };
        let credit = self.turns.current_credit().ok_or("missing elation turn")?;
        *credit = Some(TurnCredit {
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
        for (owner, bonus) in self.turns.credits_mut() {
            if owner == actor && source.is_none_or(|id| bonus.is_some_and(|c| c.source == id)) {
                *bonus = None;
            }
        }
    }

    pub(in crate::engine) fn punchlines(&self) -> f64 {
        self.turns
            .credits()
            .fold(self.independents.punchlines, |sum, (_, credit)| {
                sum + credit.punchlines.remaining
            })
    }

    pub(super) fn reduce_punchlines(&mut self, request: Request) {
        let credits = self
            .turns
            .credits_mut()
            .rev()
            .filter_map(|(_, bonus)| Some(&mut bonus.as_mut()?.punchlines.remaining));
        reduce(
            credits.chain(std::iter::once(&mut self.independents.punchlines)),
            request,
        );
    }

    pub(super) fn take_punchlines(&mut self) -> f64 {
        let mut total = std::mem::take(&mut self.independents.punchlines);
        for (_, bonus) in self.turns.credits_mut() {
            if let Some(credit) = bonus {
                total += std::mem::take(&mut credit.punchlines.remaining);
            }
        }
        total
    }
}
