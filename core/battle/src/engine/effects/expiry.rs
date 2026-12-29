//! 事件进入时先结清寿命，再开放能派发嵌套事件的回调。
use super::{removal::Removals, *};
use crate::{engine::listeners::TurnExpiry, entries::Entries, modifiers::ModifierInstance};

/// 本人动作按配置补扣持有者的两种回合寿命。补扣没有施加者，也不产生自然回合事件。
const OWNER_TICKS: [BattleEvent; 2] = [BattleEvent::TurnStart, BattleEvent::TurnEnd];

#[derive(Default)]
struct Expirations {
    removals: Vec<Removals>,
    #[cfg(feature = "diagnostics")]
    expired: Vec<(Source, ModifierId)>,
}

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn extend_buffs(&mut self, holder: UnitId) {
        self.extend_buff_clocks(holder, None);
    }

    /// 原生奖励延长全部适用增益。变身只补偿本回合将扣除的那一次，均不发布施加事件。
    pub(in crate::engine) fn extend_buff_clocks(
        &mut self,
        holder: UnitId,
        tick: Option<BattleEvent>,
    ) {
        for m in &mut self.units[holder].modifiers.instances {
            if self.modifier_index.inheritable_buff(m)
                && tick.is_none_or(|event| m.ticks_on(event, Some(holder), true))
            {
                m.extend_lifetime();
            }
        }
        self.sync_changed_lifetimes(holder, None);
    }

    pub(super) fn settle_event_clocks(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        _action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        let entry = self.listeners.by_event[event as usize];
        let unit = subject.and_then(Source::unit);
        let turn = unit.filter(|&i| {
            entry.ticks_turn
                && (event == BattleEvent::TurnEnd
                    || self.acting_unit() == Some(i)
                        && self.rules().turn_ticks_on_actor.contains(&self.rule_id(i)))
        });
        // 好活先自然到期，再按撤销压轴后的上限截断。到期量在全部时钟结清后通知。
        let notices = turn.map_or(Entries::Empty, |actor| self.advance_turn_clocks(actor));
        self.advance_listener_clocks(event, subject);
        let extra = turn.is_some() && event == Action::END;
        let mut batch = Expirations::default();
        if entry.ticks_modifiers || extra {
            self.advance_modifier_clocks(event, subject, extra, &mut batch)?;
            self.freeze_refunds(&mut batch.removals);
        }

        // 从这里开始允许重入。自然到期先发整批回能，再按旧实例顺序发移除。
        for &notice in &notices {
            match notice {
                TurnExpiry::Banger(actor, change) => self.unit_event(None, change, Some(actor))?,
            }
        }
        for group in &batch.removals {
            self.refund_removals(group)?;
        }
        #[cfg(feature = "diagnostics")]
        if self.trace {
            for &(owner, id) in &batch.expired {
                self.trace_expired(owner, id);
            }
            self.record_expired_weaknesses(&batch.expired, _action);
        }
        for group in &batch.removals {
            self.publish_removals(group, false)?;
        }
        Ok(())
    }

    fn advance_modifier_clocks(
        &mut self,
        event: BattleEvent,
        subject: Option<Source>,
        extra: bool,
        batch: &mut Expirations,
    ) -> Result<(), String> {
        let report = self.listeners.observes(ModifierMoment::Removed.event());
        let actor = subject.and_then(Source::unit);
        let mut deferred_hp = Vec::new();
        let mut any_expired = false;
        let linked = self.has_status_links();
        let extra_ticks = if extra { OWNER_TICKS.as_slice() } else { &[] };
        for index in 0..self.public_order.len() {
            let owner = self.public_order[index];
            let unit = &mut self.units[owner];
            let own = actor == Some(owner);
            if unit.absent && !(event == BattleEvent::TurnEnd && own) {
                continue;
            }
            let mut group = Removals::new(owner);
            let mut record = |m: &ModifierInstance<'_>| {
                group.record(m, report);
                #[cfg(feature = "diagnostics")]
                if self.trace {
                    batch.expired.push((Source::Unit(owner), m.state.id));
                }
            };
            let (mut count, _) = unit.modifiers.tick(event, actor, own, &mut record);
            if own {
                for &tick in extra_ticks {
                    count += unit.modifiers.tick(tick, None, true, &mut record).0;
                }
            }
            if count > 0 {
                any_expired = true;
                if !group.is_empty() {
                    batch.removals.push(group);
                }
                if linked {
                    deferred_hp.push(owner);
                } else {
                    self.refresh_expired_hp(owner)?;
                }
            }
        }
        if linked {
            for tick in std::iter::once(event).chain(extra_ticks.iter().copied()) {
                self.sync_status_clocks(tick, &mut deferred_hp);
            }
            for owner in deferred_hp {
                self.refresh_expired_hp(owner)?;
            }
        }
        if any_expired {
            self.sync_banger_caps();
            self.sync_inherited_hp()?;
        }
        self.sync_speeds()?;
        self.sync_attribute_peaks()?;
        // 传统召唤轴持有独立状态，使用真实轴主体，不借用主人的补扣或单位移除通知。
        for summon in &mut self.summons {
            let axis = summon.axis;
            if self.axes[axis].active(&self.units) {
                summon
                    .modifiers
                    .tick(event, actor, subject == Some(Source::Axis(axis)), |_m| {
                        #[cfg(feature = "diagnostics")]
                        if self.trace {
                            batch.expired.push((TraceAxis(axis), _m.state.id));
                        }
                    });
            }
        }
        Ok(())
    }
}
