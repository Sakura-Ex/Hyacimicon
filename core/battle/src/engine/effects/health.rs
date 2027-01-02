//! 主动耗血绕过护盾。普通治疗与表达式治疗共用加成和溢出计算。
use super::status::Removal;
use super::*;
use crate::engine::outcome::OutcomeAmounts;
use crate::engine::resources::{ChangeReason, ValueChange};
use crate::mechanics::binding::ValueBinding;
use crate::model::{EffectStatus, OutcomeKind};
use crate::modifiers::{HealingSnapshot, HealingTrigger};

impl<F: DamageFormula> State<'_, F> {
    /// 派发损血或从零恢复后的防护检查。前序回调可能再次扣血，按派发时的存活状态筛选目标。
    pub(super) fn notify_hp_guard(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        notification: LifeEvent,
    ) -> Result<(), String> {
        let event = BattleEvent::HpGuardCheck;
        if !self.listeners.observes(event) || !self.units[recipient].alive() {
            return Ok(());
        }
        let subject = Some(recipient.into());
        let reaction = Some(Reaction::HpGuardCheck);
        self.dispatch_event(event, subject, Some(action), reaction, notification)
    }

    /// 通知本次生命变化。恢复标记取自写入生命的那一刻，嵌套治疗结束后仍指向本次变化。
    pub(super) fn notify_hp_change(
        &mut self,
        recipient: UnitId,
        source: Option<Source>,
        action: EffectOrigin<'_>,
        recovered_from_zero: bool,
    ) -> Result<(), String> {
        let context = EventContext {
            source,
            target: Some(recipient),
            change: EventResult::None,
        };
        let notification = context.in_life(self, self.unit_life(recipient));
        self.notify_hp_change_in_life(recipient, action, recovered_from_zero, notification)
    }

    /// 同一次写入的防护和生命变化共用原生命及来源。前序回调可改变余额或撤销后续响应。
    pub(super) fn notify_hp_change_in_life(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        recovered_from_zero: bool,
        notification: LifeEvent,
    ) -> Result<(), String> {
        let change = if recovered_from_zero {
            EventResult::RecoveredFromZero
        } else {
            EventResult::None
        };
        let notification = notification.changed(change);
        if recovered_from_zero {
            self.notify_hp_guard(recipient, action, notification)?;
        }
        let event = BattleEvent::HpChanged;
        if !self.listeners.observes(event) {
            return Ok(());
        }
        self.dispatch_event(
            event,
            Some(recipient.into()),
            Some(action),
            None,
            notification,
        )
    }

    pub(super) fn set_hp_fraction(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        fraction: f64,
    ) -> Result<(), String> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err("invalid HP fraction".into());
        }
        let targets = if target == Target::SelfUnit {
            self.state_targets(actor, action, target)?
        } else {
            self.impact_targets(actor, action, target)?
        };
        for recipient in targets {
            let recipient = self.hp_recipient(recipient);
            let unit = &self.units[recipient];
            let change = ValueChange::assign(
                unit.hp,
                unit.health.max_hp * fraction,
                Some(unit.health.recoverable_hp_cap),
                ChangeReason::SetHp,
            );
            if change.actual < 0. {
                self.pay_hp(actor, action, recipient, -change.actual, change.after)?;
            } else if change.actual > 0. {
                self.restore_hp(actor, action, recipient, change)?;
            }
        }
        Ok(())
    }

    pub(super) fn consume_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        cost: &HpCost,
        minimum_hp: f64,
    ) -> Result<(), String> {
        nonnegative(minimum_hp, "minimum HP")?;
        let factor = match cost {
            HpCost::Current { ratio } | HpCost::Max { ratio } => *ratio,
            HpCost::Amount { value } => self.effect_value(actor, action, value)?,
        };
        nonnegative(factor, "HP cost")?;
        self.for_each_effect_target(actor, action, target, |state, recipient| {
            let unit = &state.units[recipient];
            let basis = match cost {
                HpCost::Current { .. } => unit.hp,
                HpCost::Max { .. } => unit.health.max_hp,
                HpCost::Amount { .. } => 1.0,
            };
            let requested = finite(basis * factor, "HP cost")?;
            state.pay_hp(actor, action, recipient, requested, minimum_hp)
        })
    }

    pub(in crate::engine) fn convert_support(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        amount: f64,
    ) -> Result<bool, String> {
        let unit = &self.units[recipient];
        let Some(cost) = self.rules().support_costs.get(&unit.spec.rule_id) else {
            return Ok(false);
        };
        let max_hp = unit.health.max_hp;
        let ratio = cost.ratio + cost.extra(max_hp);
        let requested =
            finite(amount * ratio, "converted HP cost")?.min(max_hp * cost.max_hp_fraction);
        self.pay_hp(recipient, action, recipient, requested, 0.0)?;
        Ok(true)
    }

    /// 致命伤害先尝试消耗已有余额。随后损血事件按保留一点生命后的实际损失记账。
    pub(in crate::engine) fn pay_front_guard(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        impact: &mut state::Impact,
    ) -> Result<bool, String> {
        let rules = &self.rules().front_lethal_guards;
        if rules.is_empty()
            || !self.is_participating_character(recipient)
            || !self.units[recipient].on_row(BattleRow::Front)
        {
            return Ok(false);
        }
        for (owner, ally) in self.input.participants() {
            let id = ally.id;
            let Some(rule) = rules.get(&id) else {
                continue;
            };
            let unit = &self.units[owner];
            if !unit.alive() {
                continue;
            }
            let values = &unit.dynamic_values;
            let Some((_, &used)) = values.get(&rule.resource).zip(values.get(&rule.used)) else {
                return Err(format!("missing front lethal guard variables for {id:?}"));
            };
            if used != 0. {
                continue;
            }
            let Some(after) = self.field_debit(id, &rule.resource, rule.cost)? else {
                continue;
            };
            let fields =
                self.prepare_payment_fields(id, id, [(&rule.used, 1.), (&rule.resource, after)])?;
            self.write_values(|write| {
                impact.stage_shields(write);
                fields.stage(write);
                Ok(())
            })?;
            // 付款者沿用当前攻击编号，按自己的效果决定伤害类别、元素与来源。
            self.with_source_scope(SourceScope::Unit(None), |state| {
                state.with_damage_context(Default::default(), |state| {
                    state.run_response(
                        Response::committed(id),
                        state.capture_response_targets(),
                        action,
                        &rule.after_payment,
                    )
                })
            })?;
            return Ok(true);
        }
        Ok(false)
    }

    /// 对护盾结算后的伤害和主动耗血共用代偿判定。只让在场的其他忆灵承担超额部分。
    pub(in crate::engine) fn lethal_guard(
        &self,
        recipient: UnitId,
        requested: f64,
    ) -> Option<(state::UnitLife, f64)> {
        let unit = &self.units[recipient];
        let guards = &self.rules().memosprite_lethal_guards;
        if guards.is_empty()
            || !unit.ally
            || requested < unit.hp
            || !unit.alive()
            || self.protected_allies.contains(&(recipient, None))
        {
            return None;
        }
        self.living_allies()
            .filter(|&i| i != recipient)
            .find_map(|i| {
                let ratio = guards.get(&self.rule_id(i))?;
                // 致死时先算超出整条生命的点数，再加上保留的一点。
                let covered = if unit.hp <= 1. {
                    requested
                } else {
                    requested - unit.hp + 1.
                };
                Some((self.unit_life(i), covered * ratio))
            })
    }

    /// 代偿直接消耗守护者的生命，避免多个守护者互相转移同一笔损失。
    pub(in crate::engine) fn pay_guard_cost(
        &mut self,
        guard: state::UnitLife,
        action: EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        // 主动耗血先派发自身损血通知。期间离场或复活的代偿者不再支付旧费用。
        if !guard.living(self) {
            return Ok(());
        }
        finite(amount, "lethal guard HP cost")?;
        self.apply_hp_cost(guard.id(), action, guard.id(), amount, 0.)
    }

    fn pay_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        requested: f64,
        minimum_hp: f64,
    ) -> Result<(), String> {
        let recipient = self.hp_recipient(recipient);
        let guard = if minimum_hp > 0. {
            None
        } else {
            self.lethal_guard(recipient, requested)
        };
        let floor = guard.map_or(minimum_hp, |_| minimum_hp.max(1.));
        self.apply_hp_cost(actor, action, recipient, requested, floor)?;
        if let Some((guard, amount)) = guard {
            self.pay_guard_cost(guard, action, amount)?;
        }
        Ok(())
    }

    /// 结算已确定保留生命下限的耗血，并派发实付点数。
    fn apply_hp_cost(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        requested: f64,
        mut minimum_hp: f64,
    ) -> Result<(), String> {
        let unit = &self.units[recipient];
        if requested >= unit.hp && self.protected_allies.contains(&(recipient, None)) {
            minimum_hp = minimum_hp.max(1.);
        }
        let change = ValueChange::hp_cost(unit.hp, requested, minimum_hp);
        if change.actual == 0.0 {
            return Ok(());
        }
        trace!(
            self,
            "hp_consumed",
            actor,
            recipient,
            action.label(),
            -change.actual
        );
        let context = EventContext::for_unit(actor, recipient, EventResult::Consumption { change });
        self.settle_hp_loss(recipient, change, context, action)
    }

    /// 保命提高事件目标的生命下限，跳过治疗加成和治疗事件。
    pub(super) fn restore_event_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        floor: impl FnOnce(f64) -> Result<f64, String>,
    ) -> Result<(), String> {
        let Some(Reaction::HpLoss { recipient } | Reaction::Prevention { recipient, .. }) =
            self.reaction
        else {
            return Err("restore_event_hp requires HP loss or prevention event".into());
        };
        let unit = &self.units[recipient];
        let requested = floor(unit.health.max_hp)?;
        if !unit.alive() && !unit.pending_zero {
            return Ok(());
        }
        let change = ValueChange::assign(
            unit.hp,
            requested,
            Some(unit.health.recoverable_hp_cap),
            ChangeReason::Rescue,
        );
        self.restore_hp(actor, action, recipient, change)
    }

    /// 直接恢复记录实际增量。可回复上限为零时保留待判死，由原损血流程继续结算。
    fn restore_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        change: ValueChange,
    ) -> Result<(), String> {
        self.commit_recovery(recipient, change.after)?;
        trace!(
            self,
            "restore_hp",
            actor,
            recipient,
            action.label(),
            change.actual
        );
        if change.actual > 0. {
            self.notify_hp_change(recipient, Some(actor.into()), action, change.before == 0.)?;
        }
        Ok(())
    }

    /// 按角色资源同步存活忆灵的生命。该同步与主动耗血、受到治疗分别结算。
    pub(super) fn set_memosprite_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        points: f64,
    ) -> Result<(), String> {
        if !points.is_finite() || points <= 0. {
            return Err("expected positive memosprite HP".into());
        }
        // 设定与补给都逐个复查存活目标，入选时已有正生命。
        self.for_each_effect_target(actor, action, target, |state, i| {
            if state.declared_memosprite_owner(i).is_none() {
                let id = state.rule_id(i);
                return Err(format!("expected memosprite HP target {id:?}"));
            }
            let unit = &state.units[i];
            let change = ValueChange::assign(
                unit.hp,
                points,
                Some(unit.health.recoverable_hp_cap),
                ChangeReason::SetHp,
            );
            if change.after != change.before {
                state.commit_recovery(i, change.after)?;
                state.notify_hp_change(i, Some(actor.into()), action, false)?;
            }
            Ok(())
        })
    }

    fn supply_only(&self, recipient: UnitId) -> bool {
        let id = self.rule_id(recipient);
        self.rules().supply_only_memosprites.contains(&id)
    }

    /// 补给按实得点数结算，沿用可恢复上限、生命同步与生命变化通知。
    pub(super) fn supply_memosprite_hp(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        target: Target,
        points: f64,
    ) -> Result<(), String> {
        nonnegative(points, "memosprite HP supply")?;
        self.for_each_effect_target(actor, action, target, |state, i| {
            if !state.supply_only(i) {
                let id = state.rule_id(i);
                return Err(format!("unexpected HP supply target {id:?}"));
            }
            let unit = &state.units[i];
            let change = ValueChange::replenish(
                unit.hp,
                points,
                unit.health.recoverable_hp_cap,
                ChangeReason::Supply,
            );
            if change.actual > 0. {
                state.restore_hp(actor, action, i, change)?;
            }
            Ok(())
        })
    }

    /// 按选中顺序记录直接治疗。回执绑定受疗者，生命变化事件仍归入共享生命池。
    pub(super) fn heal_targets(
        &mut self,
        source: Participants,
        action: EffectOrigin<'_>,
        target: Target,
        base: f64,
    ) -> Result<(), String> {
        // 选人前校验一次基础量，逐人读取前一轮回调结束后的治疗属性。
        let healing = ValueBinding::Live(nonnegative(base, "base healing")?);
        self.for_each_effect_occurrence(source.caster, action, target, |state, recipient, frame| {
            let life = state.unit_life(recipient);
            let (status, amounts) = if source.available(state) {
                state.apply_healing(source, action, recipient, &healing)?
            } else {
                (EffectStatus::Interrupted, OutcomeAmounts::default())
            };
            state.record_outcome(OutcomeKind::Heal, Some((life, frame)), status, amounts);
            Ok(())
        })
    }

    /// 直接定位本次归零实例。同段承伤且仍在场的救援者也可施救。
    fn rescue_recipient(&self, actor: UnitId) -> Result<Option<UnitId>, String> {
        let Some(Reaction::Prevention { recipient, .. }) = self.reaction else {
            return Err("rescue requires before_incapacitation".into());
        };
        let available =
            actor == recipient || self.units[actor].alive() || self.pending_responder(actor);
        Ok((self.units[recipient].pending_zero && available).then_some(recipient))
    }

    pub(super) fn avert_death(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        hp: &crate::expression::Expression,
    ) -> Result<(), String> {
        if self.rescue_recipient(actor)?.is_none() {
            return Ok(());
        }
        let amount = self.effect_value(actor, action, hp)?;
        if !amount.is_finite() || amount <= 0. {
            return Err("death exemption needs positive HP".into());
        }
        self.restore_event_hp(actor, action, |_| Ok(amount))
    }

    /// 先读取当前治疗和受疗属性。需要驱散时，等治疗回调结束再清除负面。
    pub(super) fn prevent_death_heal_points(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        amount: &crate::expression::Expression,
        dispel_after: bool,
    ) -> Result<(), String> {
        let Some(recipient) = self.rescue_recipient(actor)? else {
            return Ok(());
        };
        let base = self.effect_value(actor, action, amount)?;
        self.apply_rescue_heal(actor, action, recipient, base, dispel_after)
    }

    /// 按救援者实时面板治疗濒死目标。
    pub(super) fn prevent_death_by_healer(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        ratio: f64,
        flat: f64,
    ) -> Result<(), String> {
        let Some(recipient) = self.rescue_recipient(actor)? else {
            return Ok(());
        };
        self.dispel_on_revival(recipient)?;
        // 驱散回调可能已救起目标，或让本次出手的忆灵退场。
        if self.rescue_recipient(actor)? == Some(recipient) {
            let base = self.scale(actor, Scale::MaxHp)? * ratio + flat;
            self.apply_rescue_heal(actor, action, recipient, base, false)?;
        }
        Ok(())
    }

    pub(super) fn prevent_death_heal(
        &mut self,
        action: EffectOrigin<'_>,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        let Some(Reaction::Prevention { recipient, .. }) = self.reaction else {
            return Err("prevent_death_heal requires before_incapacitation".into());
        };
        if !(fraction > 0. && fraction <= 1.) {
            return Err("invalid prevention heal fraction".into());
        }
        if !self.units[recipient].pending_zero {
            return Ok(());
        }
        self.revive_with_heal(recipient, action, fraction, heal_first)
    }

    pub(super) fn revive_with_heal(
        &mut self,
        recipient: UnitId,
        action: EffectOrigin<'_>,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        // StageAbility_61255101_Camera 先治疗，Avatar_FuXuan_00_Rank02_Insert 先驱散。
        if !heal_first {
            self.dispel_on_revival(recipient)?;
        }
        let base = self.units[recipient].health.max_hp * fraction;
        self.apply_rescue_heal(recipient, action, recipient, base, heal_first)
    }

    fn apply_rescue_heal(
        &mut self,
        healer: UnitId,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        base: f64,
        dispel_after: bool,
    ) -> Result<(), String> {
        let snapshot = self.capture_healing(healer, base)?;
        self.apply_healing(
            self.unit_participants(healer),
            action,
            recipient,
            &ValueBinding::Fixed(snapshot),
        )?;
        if dispel_after {
            self.dispel_on_revival(recipient)?;
        }
        Ok(())
    }

    fn dispel_on_revival(&mut self, recipient: UnitId) -> Result<(), String> {
        // 濒死者不在普通选人名单内，直接对本实例解除负面。
        self.dispel(
            recipient,
            recipient,
            Target::EventTarget,
            super::control::DispelOrder::Oldest {
                kind: StatusKind::Debuff,
                count: None,
            },
        )
        .map(|_| ())
    }

    /// 保存来源生命换算后的基础量及治疗属性。刷新时使用新面板。
    pub(super) fn capture_healing(
        &self,
        actor: UnitId,
        base: f64,
    ) -> Result<HealingSnapshot, String> {
        self.healing_snapshot(actor, nonnegative(base, "base healing")?)
    }

    fn healing_snapshot(&self, actor: UnitId, base: f64) -> Result<HealingSnapshot, String> {
        let modifiers = &self.units[actor].modifiers;
        Ok(HealingSnapshot {
            base,
            outgoing: self.total(actor, Attribute::HealingBonus)?,
            below_half: modifiers.delta(Property::HealingBonusBelowHalf)?,
            below_thirty: modifiers.delta(Property::HealingBonusBelowThirtyPercent)?,
            per_missing: modifiers.delta(Property::HealingBonusPerMissingHpRatio)?,
        })
    }

    /// 在持有者的自然回合结算持续治疗。来源退场后沿用所存面板。
    pub(in crate::engine) fn tick_healing(&mut self, recipient: UnitId) -> Result<(), String> {
        self.resolve_active_healing(recipient, false)
    }

    /// 整次攻击结束后按实例顺序治疗。最后一次治疗及其回调结束后才移除该实例。
    pub(super) fn resolve_hit_healing(&mut self, recipient: UnitId) -> Result<(), String> {
        self.resolve_active_healing(recipient, true)
    }

    fn resolve_active_healing(&mut self, recipient: UnitId, on_hit: bool) -> Result<(), String> {
        let life = self.unit_life(recipient);
        let marks = self.schedule_healing(recipient, on_hit);
        for &reference in &marks {
            if !self.units[recipient].alive() || !life.same_life(self) {
                break;
            }
            let Some((status, snapshot, last_hit)) = reference.take_healing(self) else {
                continue;
            };
            let actor = status.source;
            let key = status.id;
            let action = self.modifier_index[key].name.into();
            self.apply_healing(
                self.unit_participants(actor),
                action,
                recipient,
                &ValueBinding::Fixed(snapshot),
            )?;
            // 回调可以在原序号上补回次数。只移除本次耗尽且回调后仍耗尽的实例。
            if last_hit
                && reference.get(self).is_some_and(|m| {
                    !m.shared()
                        && matches!(
                            m.healing_trigger(),
                            Some(HealingTrigger::LimitedHit { remaining: 0, .. })
                        )
                })
            {
                self.remove_instances(
                    actor,
                    Removal::Consumed(reference),
                    None,
                    Targets::one(recipient),
                )?;
            }
        }
        Ok(())
    }

    /// 按移除时的资格发放固定能量。前序回调可能已让持有者死亡或退场。
    pub(super) fn grant_full_hp_energy(
        &mut self,
        recipient: UnitId,
        id: ModifierId,
        amount: u8,
    ) -> Result<(), String> {
        if self.units[recipient].alive() {
            self.change_energy(
                recipient,
                recipient,
                self.modifier_index[id].name.into(),
                f64::from(amount),
                resources::ResourceOrigin::FixedEffect,
            )?;
        }
        Ok(())
    }

    /// 直接治疗逐目标读取治疗者面板。持续治疗和已捕获的救援使用当时的面板。
    /// 先求来源值，再检查接收限制；受疗属性和缺血比例始终按本次接收者计算。
    /// 返回本次结算的数值，持续治疗和救援可直接丢弃。接收限制在加成计算前生效时，保留基础请求量。
    pub(super) fn apply_healing(
        &mut self,
        source: Participants,
        action: EffectOrigin<'_>,
        recipient: UnitId,
        healing: &ValueBinding<f64, HealingSnapshot>,
    ) -> Result<(EffectStatus, OutcomeAmounts), String> {
        let actor = source.actor();
        let snapshot = healing.read(|base| self.healing_snapshot(source.panel(), base))?;
        let blocked = |requested| {
            (
                EffectStatus::Blocked,
                OutcomeAmounts {
                    requested,
                    ..Default::default()
                },
            )
        };
        if self.supply_only(recipient) {
            return Ok(blocked(snapshot.base));
        }
        let target = self.health_target(recipient);
        if !target.accepts_healing(self) {
            return Ok(blocked(snapshot.base));
        }
        let mut incoming = self.total(target.direct, Attribute::IncomingHealingBonus)?;
        if target.healed_by_other(self, actor) {
            incoming += self.units[target.direct]
                .modifiers
                .delta(Property::IncomingHealingFromOthers)?;
        }
        let recipient = target.pool;
        let unit = &self.units[recipient];
        let missing = 1. - unit.hp / unit.health.max_hp;
        let mut outgoing = snapshot.outgoing + missing * snapshot.per_missing;
        if unit.hp <= unit.health.max_hp * 0.5 {
            outgoing += snapshot.below_half;
        }
        if unit.hp <= unit.health.max_hp * 0.3 {
            outgoing += snapshot.below_thirty;
        }
        let raw = math::heal(snapshot.base, outgoing, incoming)?;
        if self.convert_support(recipient, action, raw)? {
            return Ok(blocked(raw));
        }
        let unit = &self.units[recipient];
        let change = ValueChange::replenish(
            unit.hp,
            raw,
            unit.health.recoverable_hp_cap,
            ChangeReason::Healing,
        );
        if change.actual > 0. {
            self.commit_recovery(recipient, change.after)?;
        }
        trace!(
            self,
            "heal",
            actor,
            recipient,
            action.label(),
            change.actual
        );
        let context = EventContext::for_unit(actor, recipient, EventResult::Healing(change));
        let life = self.unit_life(recipient);
        let notification = context.for_hit(combat::HitSource::unit(source), life);
        self.dispatch_event(
            BattleEvent::Heal,
            context.source,
            Some(action),
            None,
            notification,
        )?;
        if change.actual > 0. {
            self.notify_hp_change_in_life(recipient, action, change.before == 0., notification)?;
        }
        Ok((
            EffectStatus::Applied,
            OutcomeAmounts {
                requested: raw,
                actual: change.actual,
                overflow: change.overflow,
                ..Default::default()
            },
        ))
    }
}
