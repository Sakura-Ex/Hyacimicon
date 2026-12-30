//! 原命中持有出手与面板绑定，分摊借用同一份预留。每一份实扣都要经过这里复查。
use super::*;

/// 数值和记账按出手者，事件按出手时绑定的来源。独立轴没有单位面板。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HitSource {
    dealer: Dealer,
    event: Source,
}

#[derive(Clone, Copy)]
enum Dealer {
    Unit(DamageSource),
    IndependentAxis(usize),
}

impl HitSource {
    /// 命中继承效果绑定的来源，付款和独立监听可在同一帧内切换出手身份。
    pub(in crate::engine) fn effect(roles: DamageSource) -> Self {
        Self {
            dealer: Dealer::Unit(roles),
            event: roles.event_source(),
        }
    }

    pub(in crate::engine) fn unit(roles: DamageSource) -> Self {
        Self {
            dealer: Dealer::Unit(roles),
            event: roles.actor().into(),
        }
    }

    pub(super) fn axis(slot: usize) -> Self {
        Self {
            dealer: Dealer::IndependentAxis(slot),
            event: Source::Axis(slot),
        }
    }

    pub(super) fn actor(self) -> Source {
        match self.dealer {
            Dealer::Unit(roles) => roles.actor().into(),
            Dealer::IndependentAxis(slot) => Source::Axis(slot),
        }
    }

    pub(super) fn event(self) -> Source {
        self.event
    }

    /// 事件与实扣共用出手时取得的单位身份。独立轴没有单位面板。
    pub(in crate::engine) fn participants(self) -> Option<DamageSource> {
        match self.dealer {
            Dealer::Unit(roles) => Some(roles),
            Dealer::IndependentAxis(_) => None,
        }
    }

    pub(super) fn retains_roles<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        match self.dealer {
            Dealer::Unit(roles) => roles.retains_roles(state),
            Dealer::IndependentAxis(_) => true,
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 事件指明来源时按其原身份绑定，独立轴不借用执行者面板。
    pub(in crate::engine) fn event_hit_source(&self, source: Source) -> HitSource {
        match source {
            Source::Unit(id) => HitSource::unit(self.unit_participants(id)),
            Source::Axis(slot) => HitSource::axis(slot),
        }
    }
}

/// 命中前的最后一次回调结束后固定类别。击破类没有普通命中的类别和别名。
#[derive(Clone, Copy)]
pub(super) enum Classification {
    Attack(effects::HitType),
    Break,
    BreakDot(Element),
    SuperBreak,
}

impl Classification {
    pub(super) fn kind(self) -> HitKind {
        match self {
            Self::Attack(ty) => HitKind::Attack(ty.original),
            Self::Break => HitKind::Break,
            Self::BreakDot(_) => HitKind::BreakDot,
            Self::SuperBreak => HitKind::SuperBreak,
        }
    }

    pub(super) fn attack_type(self) -> Option<effects::HitType> {
        match self {
            Self::Attack(hit) => Some(hit),
            _ => None,
        }
    }
}

/// 只有正式登记的原命中携带确认权。附伤的 Hit 通知独立于直接命中计数。
enum Channel {
    Attack(Box<HitCredit>),
    Independent(HitSource),
    Additional {
        source: HitSource,
        counts_as_hit: bool,
    },
}

pub(super) struct DamageOrigin {
    channel: Channel,
    class: Classification,
}

impl DamageOrigin {
    pub(super) fn direct(credit: HitCredit, ty: effects::HitType) -> Self {
        Self {
            channel: Channel::Attack(Box::new(credit)),
            class: Classification::Attack(ty),
        }
    }

    pub(super) fn additional(source: HitSource, ty: effects::HitType, counts_as_hit: bool) -> Self {
        Self {
            channel: Channel::Additional {
                source,
                counts_as_hit,
            },
            class: Classification::Attack(ty),
        }
    }

    pub(super) fn independent<F: DamageFormula>(
        state: &State<'_, F>,
        source: HitSource,
        kind: IndependentDamage,
    ) -> Self {
        let class = match kind {
            IndependentDamage::Plain => Classification::Attack(
                state.classify_hit(source.actor(), state.source_attack_type(source.actor())),
            ),
            IndependentDamage::Break => Classification::Break,
            IndependentDamage::BreakDot(element) => Classification::BreakDot(element),
            IndependentDamage::SuperBreak => Classification::SuperBreak,
        };
        Self {
            channel: Channel::Independent(source),
            class,
        }
    }

    pub(super) fn class(&self) -> Classification {
        self.class
    }

    pub(super) fn source(&self) -> HitSource {
        match &self.channel {
            Channel::Attack(credit) => credit.pending.binding(),
            Channel::Independent(source) | Channel::Additional { source, .. } => *source,
        }
    }

    pub(super) fn pending(&self) -> Option<&PendingHit> {
        match &self.channel {
            Channel::Attack(credit) => Some(&credit.pending),
            _ => None,
        }
    }

    pub(super) fn credit_mut(&mut self) -> Option<&mut HitCredit> {
        match &mut self.channel {
            Channel::Attack(credit) => Some(credit),
            _ => None,
        }
    }

    pub(super) fn is_additional(&self) -> bool {
        matches!(self.channel, Channel::Additional { .. })
    }

    fn counts_as_hit(&self) -> bool {
        match self.channel {
            Channel::Additional { counts_as_hit, .. } => counts_as_hit,
            _ => matches!(self.class, Classification::Attack(t) if t.original != AttackType::Dot),
        }
    }

    pub(super) fn life<F: DamageFormula>(
        &self,
        state: &State<'_, F>,
        victim: UnitId,
    ) -> DamageLife {
        self.pending()
            .map_or_else(|| state.damage_life(victim), PendingHit::life)
    }

    /// 付款可能切组。恢复首次响应又可触发回调，所以在恢复前后均核对绑定。
    fn recheck<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        original: DamageLife,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        if !self.source().retains_roles(state) {
            return Ok(false);
        }
        if let Some(credit) = self.credit_mut() {
            return state.resume_hit_group(&mut credit.pending, action);
        }
        Ok(original.in_segment(state))
    }
}

/// 原命中消耗确认权。各份额仅借用原命中，回调可使后续份额失效。
enum Portion<'a> {
    Original(DamageOrigin),
    Share {
        origin: &'a mut DamageOrigin,
        original: DamageLife,
        eligibility: Option<AttackShareRecipient>,
    },
}

pub(in crate::engine) struct Charge<'a> {
    pub(super) life: DamageLife,
    pub(super) hit: DamageResult,
    portion: Portion<'a>,
}

/// 实扣已经确认。先留下伤害和生命变动记录，再消费本份金额，累计失败也保留实扣诊断。
#[must_use]
pub(super) struct ConfirmedCharge {
    actor: Option<Source>,
    life: DamageLife,
    kind: HitKind,
}

impl ConfirmedCharge {
    pub(super) fn record<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        amount: f64,
    ) -> Result<(f64, bool), String> {
        state.record_damage_totals(self.actor, self.life, self.kind, amount)
    }
}

impl<'a> Charge<'a> {
    pub(super) fn original(origin: DamageOrigin, life: DamageLife, hit: DamageResult) -> Self {
        Self {
            life,
            hit,
            portion: Portion::Original(origin),
        }
    }

    pub(super) fn share(
        origin: &'a mut DamageOrigin,
        original: DamageLife,
        life: DamageLife,
        hit: DamageResult,
        eligibility: Option<AttackShareRecipient>,
    ) -> Self {
        Self {
            life,
            hit,
            portion: Portion::Share {
                origin,
                original,
                eligibility,
            },
        }
    }

    pub(super) fn origin(&self) -> &DamageOrigin {
        match &self.portion {
            Portion::Original(origin) => origin,
            Portion::Share { origin, .. } => origin,
        }
    }

    pub(super) fn shared(&self) -> bool {
        matches!(self.portion, Portion::Share { .. })
    }

    pub(super) fn counts_as_hit(&self) -> bool {
        !self.shared() && self.origin().counts_as_hit()
    }

    pub(in crate::engine) fn victim(&self) -> UnitId {
        self.life.victim
    }

    pub(in crate::engine) fn nonlethal(&self) -> bool {
        self.hit.nonlethal
    }

    pub(in crate::engine) fn actor(&self) -> Source {
        self.origin().source().actor()
    }

    pub(in crate::engine) fn recheck<F: DamageFormula>(
        &mut self,
        state: &mut State<'_, F>,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        match &mut self.portion {
            Portion::Original(origin) => origin.recheck(state, self.life, action),
            Portion::Share {
                origin,
                original,
                eligibility,
            } => {
                if !origin.recheck(state, *original, action)? || !self.life.in_segment(state) {
                    return Ok(false);
                }
                let guard = &state.units[self.life.victim];
                // 普通己方分摊同段可继续承伤。限定分摊和普通对敌分摊按各自资格复查。
                let hostile = !guard.ally
                    && origin
                        .source()
                        .actor()
                        .unit()
                        .is_some_and(|i| state.units[i].ally);
                Ok((!hostile && eligibility.is_none()) || guard.can_receive_share(*eligibility))
            }
        }
    }

    /// 每份实扣在此确认归属。分摊只写入金额和格挡，只有原命中能消费预留。
    /// 独立来源引起的附伤仍有自己的回执，不能借用栈上另一帧的累计或追击标记。
    pub(super) fn confirm<F: DamageFormula>(
        self,
        state: &mut State<'_, F>,
        settlement: &mut DamageSettlement,
        blocked: bool,
    ) -> ConfirmedCharge {
        let origin = self.origin();
        let kind = origin.class.kind();
        let actor = (!origin.is_additional() || state.shares_attack(state.event))
            .then(|| origin.source().actor());
        if let Some(source) = actor.filter(|_| blocked) {
            state.record_block(source, self.life);
        }
        if let Portion::Original(origin) = self.portion {
            if let Some(ty) = origin.class.attack_type() {
                if let Some(source) = actor.filter(|_| {
                    origin.counts_as_hit() && !matches!(origin.channel, Channel::Independent(_))
                }) {
                    state.record_follow_up(source, ty);
                }
                if let Some(element) = state.damage_context.element {
                    state.reveal_weakness(self.life.victim, element);
                }
            }
            if let Channel::Attack(credit) = origin.channel {
                settlement.confirm(state, *credit, self.hit.amount);
            }
        }
        ConfirmedCharge {
            actor,
            life: self.life,
            kind,
        }
    }
}
