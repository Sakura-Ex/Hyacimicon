//! 笑点与好活只有一种持久余额。每轮借入量单独保存，消耗时先用最近一轮。
//! 正常收支随整笔数值提交。自然到期随状态时钟提交，抵挡扣费随本次命中提交。
mod guard;
use super::*;
use crate::engine::{
    listeners::TurnExpiry,
    performers::BangerExpired,
    resources::{Range, Request},
};

#[derive(Clone, Default)]
pub(super) struct ElationBalances {
    punchlines: f64,
    bangers: Vec<(UnitId, f64, Option<u8>)>,
}

#[derive(Clone, Copy, Default)]
struct TurnAmount {
    remaining: f64,
    reclaim: f64,
}

impl TurnAmount {
    fn grant(&mut self, amount: f64, retention: f64) {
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
    punchlines: TurnAmount,
    banger: TurnAmount,
}

impl TurnCredit {
    pub(in crate::engine) fn new(source: UnitId) -> Self {
        Self {
            source,
            punchlines: TurnAmount::default(),
            banger: TurnAmount::default(),
        }
    }
}

/// 按原顺序消费各批额度。降低到指定余额时，逆序保留额度，避免用巨大差值反算小余额。
fn reduce<'a>(balances: impl DoubleEndedIterator<Item = &'a mut f64>, request: Request) {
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
    pub(in crate::engine) fn commit_punchlines(
        &mut self,
        request: Request,
        retention: Option<f64>,
    ) -> Result<(ValueChange, f64), String> {
        self.write_values(|write| write.punchlines(request, retention))
    }

    pub(in crate::engine) fn punchlines(&self) -> f64 {
        self.turns
            .credits()
            .fold(self.elation.punchlines, |sum, (_, credit)| {
                sum + credit.punchlines.remaining
            })
    }

    fn reduce_punchlines(&mut self, request: Request) {
        let credits = self
            .turns
            .credits_mut()
            .rev()
            .filter_map(|(_, bonus)| Some(&mut bonus.as_mut()?.punchlines.remaining));
        reduce(
            credits.chain(std::iter::once(&mut self.elation.punchlines)),
            request,
        );
    }

    pub(in crate::engine) fn banger_balances(&self) -> impl Iterator<Item = (UnitId, f64)> + '_ {
        let ordinary = self
            .elation
            .bangers
            .iter()
            .map(|&(id, points, _)| (id, points));
        let temporary = self
            .turns
            .credits()
            .map(|(owner, credit)| (owner, credit.banger.remaining));
        ordinary.chain(temporary)
    }

    pub(in crate::engine) fn banger(&self, actor: UnitId) -> f64 {
        self.banger_balances()
            .filter(|(id, _)| *id == actor)
            .map(|(_, points)| points)
            .sum()
    }

    pub(super) fn sync_banger_caps(&mut self) {
        for &owner in self.rules().banger_guards.keys() {
            let cap = self.banger_range(owner).maximum;
            if self.banger(owner) > cap {
                self.reduce_banger(owner, Request::Set(cap));
            }
        }
    }

    fn reduce_banger(&mut self, owner: UnitId, request: Request) {
        let credits = self
            .turns
            .credits_mut()
            .rev()
            .filter(|(actor, _)| *actor == owner)
            .filter_map(|(_, bonus)| Some(&mut bonus.as_mut()?.banger.remaining));
        let personal = self
            .elation
            .bangers
            .iter_mut()
            .filter_map(|(id, balance, _)| (*id == owner).then_some(balance));
        reduce(credits.chain(personal), request);
    }

    /// 好活按原有寿命分批。设值直接写目标余额扣除其他批次后的余数，保留各批到期时点。
    fn store_banger(&mut self, actor: UnitId, amount: f64, total: Option<f64>) {
        let turns = (!self.rules().banger_guards.contains_key(&actor))
            .then(|| self.elation_rules(actor).banger_turns());
        let bucket = self
            .elation
            .bangers
            .iter()
            .position(|&(id, _, left)| id == actor && left == turns);
        let value = if let Some(after) = total {
            let others = self
                .elation
                .bangers
                .iter()
                .filter_map(|&(id, value, left)| (id == actor && left != turns).then_some(value))
                .sum::<f64>()
                + self
                    .turns
                    .credits()
                    .filter_map(|(id, credit)| (id == actor).then_some(credit.banger.remaining))
                    .sum::<f64>();
            (after - others).max(0.)
        } else {
            amount + bucket.map_or(0., |i| self.elation.bangers[i].1)
        };
        if let Some(i) = bucket {
            self.elation.bangers[i].1 = value;
        } else {
            self.elation.bangers.push((actor, value, turns));
        }
    }

    /// 时钟由事件批次统一推进。外部只登记回调，不能单独扣好活寿命。
    pub(in crate::engine) fn register_banger_clock(&mut self, id: IndependentId) {
        self.listeners.register(listeners::Subscription::TurnClock(
            id,
            |state, id, actor| state.tick_bangers(id, actor),
        ));
    }

    /// 同刻的好活和状态消失后统一提交，在那之前只交还自然到期量。
    fn tick_bangers(&mut self, _: IndependentId, actor: UnitId) -> Option<TurnExpiry> {
        let mut expired = 0.;
        self.elation.bangers.retain_mut(|(id, amount, left)| {
            let Some(left) = left.as_mut().filter(|_| *id == actor) else {
                return true;
            };
            *left -= 1;
            if *left == 0 {
                expired += *amount;
            }
            *left > 0
        });
        (expired > 0.).then_some(TurnExpiry::Banger(actor, BangerExpired(expired)))
    }

    /// 同源申请替换旧额度。死亡撤销全部额度，并按余下的压轴标记重新限幅。
    pub(in crate::engine) fn revoke_elation_bonus(
        &mut self,
        actor: UnitId,
        source: Option<UnitId>,
    ) -> Result<(), String> {
        self.pending.revoke_elation_bonus(actor, source);
        self.write_values(|write| {
            for (owner, bonus) in write.state.turns.credits_mut() {
                if owner == actor && source.is_none_or(|id| bonus.is_some_and(|c| c.source == id)) {
                    *bonus = None;
                }
            }
            if source.is_none() {
                write.changed_modifiers();
            }
            Ok(())
        })
    }

    /// 结束监听已经完成，临时额度已从回合栈移除。保留的两种余额同时生效。
    pub(in crate::engine) fn finish_elation_turn(
        &mut self,
        actor: UnitId,
        credit: TurnCredit,
    ) -> Result<(), String> {
        self.write_values(|write| {
            write.state.elation.punchlines += credit.punchlines.retained();
            let retained = credit.banger.retained();
            if retained > 0. {
                write.state.store_banger(actor, retained, None);
            }
            Ok(())
        })
    }
}

/// 一次好活发放及其递归分流共用同一笔兑换。回调中另发的好活独立结算。
#[derive(Default)]
pub(in crate::engine) struct BangerBatch {
    exchange: bool,
}

impl BangerBatch {
    pub(in crate::engine) fn moment(regular: bool) -> Self {
        Self { exchange: regular }
    }

    /// 首笔实际发放和常规时刻的笑点支出同时提交。后续发放保留回调中新获得的笑点。
    pub(in crate::engine) fn post<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        actor: UnitId,
        request: Request,
        retention: Option<f64>,
    ) -> Result<(ValueChange, f64), String> {
        state.write_values(|write| {
            let (change, gain) = write.banger(actor, request, retention)?;
            if gain > 0. && std::mem::take(&mut self.exchange) {
                write.punchlines(Request::Set(0.), None)?;
            }
            Ok((change, gain))
        })
    }

    /// 无人获得好活时，常规时刻仍结清笑点。
    pub(in crate::engine) fn finish<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
    ) -> Result<(), String> {
        if self.exchange {
            state.commit_punchlines(Request::Set(0.), None)?;
        }
        Ok(())
    }
}

impl<F: DamageFormula> Writes<'_, '_, F> {
    /// 笑点消耗和实付字段同批生效。通知读取两者的最终值。
    pub(in crate::engine) fn spend_punchlines(
        &mut self,
        actor: UnitId,
        amount: f64,
        result: &crate::variables::ValueKey,
    ) -> Result<(), String> {
        let paid = self.state.punchlines().floor().min(amount);
        self.punchlines(Request::Delta(-paid), None)?;
        self.dynamic_value(actor, actor, result, paid)
    }

    /// 交还实际余额和本次应通知的正向申请量。负向变更与取消的临时发放静默结算。
    fn punchlines(
        &mut self,
        request: Request,
        retention: Option<f64>,
    ) -> Result<(ValueChange, f64), String> {
        let state = &mut *self.state;
        let before = state.punchlines();
        let change = Range::capped(f64::INFINITY).settle(before, request, ChangeReason::Assign)?;
        let amount = request.signed(before);
        if amount <= 0. {
            state.reduce_punchlines(request);
        } else if let Some(ratio) = retention {
            let Some(credit) = state.turns.current_credit().and_then(Option::as_mut) else {
                return Ok((change.capture(before)?, 0.));
            };
            credit.punchlines.grant(amount, ratio);
        } else if matches!(request, Request::Set(_)) {
            let borrowed: f64 = state
                .turns
                .credits()
                .map(|(_, c)| c.punchlines.remaining)
                .sum();
            state.elation.punchlines = (change.after - borrowed).max(0.);
        } else {
            state.elation.punchlines += amount;
        }
        Ok((change.capture(state.punchlines())?, amount.max(0.)))
    }

    /// 分流及其回调结束后才确定本人上限和入账前余额。
    fn banger(
        &mut self,
        actor: UnitId,
        request: Request,
        retention: Option<f64>,
    ) -> Result<(ValueChange, f64), String> {
        let state = &mut *self.state;
        let before = state.banger(actor);
        let change = state
            .banger_range(actor)
            .settle(before, request, ChangeReason::Assign)?;
        let mut amount = request.signed(before);
        if amount <= 0. {
            state.reduce_banger(actor, request);
            return Ok((change.capture(state.banger(actor))?, 0.));
        }
        if change.overflow > 0. {
            amount = change.actual.max(0.);
        }
        if amount == 0. {
            return Ok((change.capture(before)?, 0.));
        }
        if let Some(ratio) = retention {
            let Some(credit) = state.turns.current_credit().and_then(Option::as_mut) else {
                return Ok((change.capture(before)?, 0.));
            };
            credit.banger.grant(amount, ratio);
        } else {
            let exact = matches!(request, Request::Set(_)) || change.overflow > 0.;
            state.store_banger(actor, amount, exact.then_some(change.after));
        }
        Ok((change.capture(state.banger(actor))?, amount))
    }
}
