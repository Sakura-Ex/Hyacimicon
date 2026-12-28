//! 主动耗血绕过护盾。普通治疗与表达式治疗共用加成和溢出计算。
use crate::engine::*;
use crate::modifiers::{HealingSnapshot, HealingTrigger};

fn nonnegative(value: f64, name: &str) -> Result<f64, String> {
    if finite(value, name)? < 0.0 {
        return Err(format!("negative {name}"));
    }
    Ok(value)
}

impl<F: DamageFormula> State<'_, F> {
    /// 派发损血或从零恢复后的防护检查。前序回调可能再次扣血，按派发时的存活状态筛选目标。
    pub(super) fn notify_hp_guard(
        &mut self,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        context: EventContext,
    ) -> Result<(), String> {
        let event = BattleEvent::HpGuardCheck;
        if self.listeners.observes(event) && self.units[recipient.index()].alive() {
            self.dispatch_event(
                event,
                Some(recipient.into()),
                Some(action),
                Some(Reaction::HpGuardCheck),
                context,
            )?;
        }
        Ok(())
    }

    /// 通知本次生命变化。恢复标记取自写入生命的那一刻，嵌套治疗结束后仍指向本次变化。
    pub(super) fn notify_hp_change(
        &mut self,
        recipient: UnitId,
        source: Option<Source>,
        action: crate::engine::EffectOrigin<'_>,
        recovered_from_zero: bool,
    ) -> Result<(), String> {
        let context = EventContext {
            source,
            target: Some(recipient),
            change: if recovered_from_zero {
                EventResult::RecoveredFromZero
            } else {
                EventResult::None
            },
        };
        if recovered_from_zero {
            self.notify_hp_guard(recipient, action, context)?;
        }
        if !self.listeners.observes(BattleEvent::HpChanged) {
            return Ok(());
        }
        self.dispatch_event(
            BattleEvent::HpChanged,
            Some(recipient.into()),
            Some(action),
            None,
            context,
        )
    }

    /// 恢复生命可能重新激活队伍加速，也会改变按当前生命实时转化的速度。
    /// 与扣血时一样，更新行动速度并保留已经前进的距离。
    pub(super) fn sync_restored_hp(&mut self, recipient: UnitId) -> Result<(), String> {
        // 部位独自复活也从仍绑定的主体读取生命，回调与行动轴都使用同步后的值。
        self.sync_shared_hp(self.hp_recipient(recipient));
        self.sync_sprite_hp(recipient);
        self.refresh_ordered()?;
        self.sync_speeds()
    }

    pub(super) fn set_hp_fraction(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        fraction: f64,
    ) -> Result<(), String> {
        if !(0.0..=1.0).contains(&fraction) {
            return Err("invalid HP fraction".into());
        }
        for recipient in self.state_targets(actor, action, target)? {
            let recipient = self.hp_recipient(recipient);
            let unit = &mut self.units[recipient.index()];
            let hp = (unit.health.max_hp * fraction).min(unit.health.recoverable_hp_cap);
            if hp < unit.hp {
                let loss = unit.hp - hp;
                self.pay_hp(actor, action, recipient, loss, hp)?;
            } else if hp > unit.hp {
                let was_zero = unit.hp == 0.;
                let _restored = hp - unit.hp;
                unit.hp = hp;
                unit.pending_zero = false;
                self.sync_restored_hp(recipient)?;
                trace!(
                    self,
                    "restore_hp",
                    actor,
                    Some(recipient),
                    Some(action.label()),
                    Some(_restored),
                    None
                );
                self.notify_hp_change(recipient, Some(actor.into()), action, was_zero)?;
            }
        }
        Ok(())
    }

    pub(super) fn consume_hp(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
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
            let unit = &state.units[recipient.index()];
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
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
    ) -> Result<bool, String> {
        let spec = &self.units[recipient.index()].spec;
        let Some(cost) = self.input.mechanics.support_costs.get(&spec.rule_id) else {
            return Ok(false);
        };
        let ratio = cost.ratio + cost.extra(self.units[recipient.index()].health.max_hp);
        let requested = finite(amount * ratio, "converted HP cost")?
            .min(self.units[recipient.index()].health.max_hp * cost.max_hp_fraction);
        self.pay_hp(recipient, action, recipient, requested, 0.0)?;
        Ok(true)
    }

    /// 致命伤害先尝试消耗已有余额。随后损血事件按保留一点生命后的实际损失记账。
    pub(in crate::engine) fn pay_front_guard(
        &mut self,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
    ) -> Result<bool, String> {
        let rules = &self.input.mechanics.front_lethal_guards;
        if rules.is_empty()
            || !self.is_participating_character(recipient)
            || !self.units[recipient.index()].on_row(BattleRow::Front)
        {
            return Ok(false);
        }
        for (owner, ally) in self.input.participants() {
            let Some(rule) = rules.get(&ally.id) else {
                continue;
            };
            let unit = &self.units[owner];
            if !unit.alive() {
                continue;
            }
            let values = &unit.dynamic_values;
            let Some((&balance, &used)) = values.get(&rule.resource).zip(values.get(&rule.used))
            else {
                return Err(format!(
                    "missing front lethal guard variables for {:?}",
                    ally.id
                ));
            };
            if used != 0. || balance < rule.cost {
                continue;
            }
            self.write_dynamic_value(ally.id, ally.id, &rule.used, 1.)?;
            self.write_dynamic_value(ally.id, ally.id, &rule.resource, balance - rule.cost)?;
            self.apply_effects(ally.id, action, &rule.after_payment)?;
            return Ok(true);
        }
        Ok(false)
    }

    /// 对护盾结算后的伤害和主动耗血共用代偿判定。只让在场的其他忆灵承担超额部分。
    pub(in crate::engine) fn lethal_guard(
        &self,
        recipient: UnitId,
        requested: f64,
    ) -> Option<(UnitId, f64)> {
        let unit = &self.units[recipient.index()];
        let guards = &self.input.mechanics.memosprite_lethal_guards;
        if guards.is_empty()
            || !unit.ally
            || requested < unit.hp
            || !unit.alive()
            || self.protected_allies.contains(&(recipient, None))
        {
            return None;
        }
        self.field.side(true).iter().copied().find_map(|i| {
            let guard = &self.units[i.index()];
            if i == recipient || !guard.alive() {
                return None;
            }
            let ratio = guards.get(&guard.spec.rule_id)?;
            Some((i, (requested - (unit.hp - 1.).max(0.)) * ratio))
        })
    }

    /// 代偿直接消耗守护者的生命，避免多个守护者互相转移同一笔损失。
    pub(in crate::engine) fn pay_guard_cost(
        &mut self,
        guard: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        finite(amount, "lethal guard HP cost")?;
        self.apply_hp_cost(guard, action, guard, amount, 0.)
    }

    fn pay_hp(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        requested: f64,
        minimum_hp: f64,
    ) -> Result<(), String> {
        let recipient = self.hp_recipient(recipient);
        let guard = self.lethal_guard(recipient, requested);
        let floor = if guard.is_some() {
            minimum_hp.max(1.)
        } else {
            minimum_hp
        };
        self.apply_hp_cost(actor, action, recipient, requested, floor)?;
        if let Some((i, amount)) = guard.filter(|(i, _)| self.units[i.index()].alive()) {
            self.pay_guard_cost(i, action, amount)?;
        }
        Ok(())
    }

    /// 结算已确定保留生命下限的耗血，并派发实付点数。
    fn apply_hp_cost(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        requested: f64,
        minimum_hp: f64,
    ) -> Result<(), String> {
        let unit = &mut self.units[recipient.index()];
        let minimum_hp =
            if requested >= unit.hp && self.protected_allies.contains(&(recipient, None)) {
                minimum_hp.max(1.)
            } else {
                minimum_hp
            };
        let remaining = (unit.hp - requested).max(minimum_hp).min(unit.hp);
        let actual = unit.hp - remaining;
        if actual == 0.0 {
            return Ok(());
        }
        unit.hp = remaining;
        trace!(
            self,
            "hp_consumed",
            actor,
            Some(recipient),
            Some(action.label()),
            Some(actual),
            None
        );
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(recipient),
            change: EventResult::Consumption { requested, actual },
        };
        self.settle_hp_loss(recipient, context, action, &[])
    }

    /// 保命提高事件目标的生命下限，跳过治疗加成和治疗事件。
    pub(super) fn restore_event_hp(
        &mut self,
        _actor: UnitId,
        _action: crate::engine::EffectOrigin<'_>,
        floor: impl FnOnce(f64) -> Result<f64, String>,
    ) -> Result<(), String> {
        let Some(Reaction::HpLoss { recipient } | Reaction::Prevention { recipient, .. }) =
            self.reaction
        else {
            return Err("restore_event_hp requires HP loss or prevention event".into());
        };
        let unit = &mut self.units[recipient.index()];
        let requested = floor(unit.health.max_hp)?;
        if !unit.alive() && !unit.pending_zero {
            return Ok(());
        }
        let hp = requested.min(unit.health.recoverable_hp_cap).max(unit.hp);
        let was_zero = unit.hp == 0.;
        let _restored = hp - unit.hp;
        unit.hp = hp;
        unit.pending_zero = false;
        self.sync_restored_hp(recipient)?;
        trace!(
            self,
            "restore_hp",
            _actor,
            Some(recipient),
            Some(_action.label()),
            Some(_restored),
            None
        );
        if _restored > 0. {
            self.notify_hp_change(recipient, Some(_actor.into()), _action, was_zero)?;
        }
        Ok(())
    }

    /// 按角色资源同步存活忆灵的生命。该同步与主动耗血、受到治疗分别结算。
    pub(super) fn set_memosprite_hp(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        points: f64,
    ) -> Result<(), String> {
        if !points.is_finite() || points <= 0. {
            return Err("expected positive memosprite HP".into());
        }
        self.for_each_effect_target(actor, action, target, |state, i| {
            let unit = &mut state.units[i.index()];
            if !state
                .input
                .mechanics
                .memosprites
                .iter()
                .any(|s| s.unit.id == unit.spec.rule_id)
            {
                return Err(format!(
                    "expected memosprite HP target {:?}",
                    unit.spec.rule_id
                ));
            }
            let hp = points.min(unit.health.recoverable_hp_cap);
            if hp != unit.hp {
                let recovered_from_zero = unit.hp == 0. && hp > 0.;
                unit.hp = hp;
                state.sync_restored_hp(i)?;
                state.notify_hp_change(i, Some(actor.into()), action, recovered_from_zero)?;
            }
            Ok(())
        })
    }

    /// 补给按实得点数结算，沿用可恢复上限、生命同步与生命变化通知。
    pub(super) fn supply_memosprite_hp(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        points: f64,
    ) -> Result<(), String> {
        nonnegative(points, "memosprite HP supply")?;
        self.for_each_effect_target(actor, action, target, |state, i| {
            let unit = &mut state.units[i.index()];
            if !state
                .input
                .mechanics
                .supply_only_memosprites
                .contains(&unit.spec.rule_id)
            {
                return Err(format!(
                    "unexpected HP supply target {:?}",
                    unit.spec.rule_id
                ));
            }
            let actual = points.min((unit.health.recoverable_hp_cap - unit.hp).max(0.));
            if actual > 0. {
                let was_zero = unit.hp == 0.;
                unit.hp += actual;
                state.sync_restored_hp(i)?;
                trace!(
                    state,
                    "restore_hp",
                    actor,
                    Some(i),
                    Some(action.label()),
                    Some(actual),
                    None
                );
                state.notify_hp_change(i, Some(actor.into()), action, was_zero)?;
            }
            Ok(())
        })
    }

    pub(super) fn heal_targets(
        &mut self,
        actor: UnitId,
        healer: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        target: Target,
        base: f64,
    ) -> Result<(), String> {
        nonnegative(base, "base healing")?;
        self.for_each_effect_target(actor, action, target, |state, recipient| {
            state.heal_one(healer, action, recipient, base)
        })
    }

    /// 按救援者实时面板治疗濒死目标。直接定位归零实例，使其能在恢复可选前接受治疗。
    pub(super) fn prevent_death_by_healer(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        ratio: f64,
        flat: f64,
    ) -> Result<(), String> {
        let Some(Reaction::Prevention { recipient, .. }) = self.reaction else {
            return Err("rescue requires before_incapacitation".into());
        };
        let can_rescue = |state: &Self| {
            state.units[recipient.index()].pending_zero
                // 同一段分摊中暂时归零的防护者仍能施救。离场或已结算死亡会失去资格。
                && (actor == recipient
                    || state.units[actor.index()].alive()
                    || state.pending_responder(actor))
        };
        if !can_rescue(self) {
            return Ok(());
        }
        self.dispel_on_revival(recipient)?;
        // 驱散回调可能已救起目标，或让本次出手的忆灵退场。
        if can_rescue(self) {
            let base = self.scale(actor, Scale::MaxHp)? * ratio + flat;
            self.heal_one(actor, action, recipient, base)?;
        }
        Ok(())
    }

    pub(super) fn prevent_death_heal(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        let Some(Reaction::Prevention { recipient, .. }) = self.reaction else {
            return Err("prevent_death_heal requires before_incapacitation".into());
        };
        if !(fraction > 0. && fraction <= 1.) {
            return Err("invalid prevention heal fraction".into());
        }
        if !self.units[recipient.index()].pending_zero {
            return Ok(());
        }
        self.revive_with_heal(recipient, action, fraction, heal_first)
    }

    pub(super) fn revive_with_heal(
        &mut self,
        recipient: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        fraction: f64,
        heal_first: bool,
    ) -> Result<(), String> {
        // StageAbility_61255101_Camera 先治疗，Avatar_FuXuan_00_Rank02_Insert 先驱散。
        if !heal_first {
            self.dispel_on_revival(recipient)?;
        }
        let base = self.units[recipient.index()].health.max_hp * fraction;
        self.heal_one(recipient, action, recipient, base)?;
        if heal_first {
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
            StatusKind::Debuff,
            super::control::DispelOrder::Oldest(None),
        )
    }

    fn heal_one(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        base: f64,
    ) -> Result<(), String> {
        let snapshot = self.capture_healing(actor, base)?;
        self.apply_healing(actor, action, recipient, snapshot)
    }

    /// 保存来源生命换算后的基础量及治疗属性。刷新时使用新面板。
    pub(super) fn capture_healing(
        &self,
        actor: UnitId,
        base: f64,
    ) -> Result<HealingSnapshot, String> {
        let modifiers = &self.units[actor.index()].modifiers;
        Ok(HealingSnapshot {
            base: nonnegative(base, "base healing")?,
            outgoing: self.total(actor, Attribute::HealingBonus)?,
            below_half: modifiers.delta(Property::HealingBonusBelowHalf)?,
            below_thirty: modifiers.delta(Property::HealingBonusBelowThirtyPercent)?,
            per_missing: modifiers.delta(Property::HealingBonusPerMissingHpRatio)?,
        })
    }

    /// 在持有者的自然回合结算持续治疗。来源退场后沿用所存面板。
    pub(in crate::engine) fn tick_healing(&mut self, recipient: UnitId) -> Result<(), String> {
        let ticks: Vec<_> = self.units[recipient.index()]
            .modifiers
            .instances
            .iter_mut()
            .filter_map(|m| {
                let HealingTrigger::Turn { ticked } = &mut m.healing.as_mut()?.trigger else {
                    return None;
                };
                *ticked = true;
                Some((m.state.source, m.state.id))
            })
            .collect();
        for (actor, id) in ticks {
            if !self.units[recipient.index()].alive() {
                break;
            }
            // 前一跳的治疗事件可能已经移除或刷新同一目标的下一项持续治疗。
            let Some(snapshot) = self.units[recipient.index()]
                .modifiers
                .instances
                .iter()
                .find_map(|m| {
                    let tick = m.healing.as_ref()?;
                    if !matches!(tick.trigger, HealingTrigger::Turn { ticked: true })
                        || m.state.source != actor
                        || m.state.id != id
                    {
                        return None;
                    }
                    let mut snapshot = tick.snapshot;
                    snapshot.base *= f64::from(m.state.stacks);
                    Some(snapshot)
                })
            else {
                continue;
            };
            self.apply_healing(
                actor,
                self.modifier_index[id].name.into(),
                recipient,
                snapshot,
            )?;
        }
        Ok(())
    }

    /// 整次攻击结束后按来源依次治疗。最后一次治疗及其回调结束后才移除状态。
    pub(super) fn resolve_hit_healing(&mut self, recipient: UnitId) -> Result<(), String> {
        let marks: Vec<_> = self.units[recipient.index()]
            .modifiers
            .instances
            .iter()
            .filter_map(|m| {
                matches!(m.healing.as_ref()?.trigger, HealingTrigger::Hit { .. })
                    .then_some((m.state.source, m.state.id))
            })
            .collect();
        for (actor, id) in marks {
            if !self.units[recipient.index()].alive() {
                break;
            }
            let find = |m: &crate::modifiers::ModifierInstance<'_>| {
                m.state.source == actor && m.state.id == id
            };
            let Some(heal) = self.units[recipient.index()]
                .modifiers
                .instances
                .iter_mut()
                .find(|m| find(m))
                .and_then(|m| m.healing.as_mut())
            else {
                continue;
            };
            if let HealingTrigger::Hit {
                remaining: Some(left),
                ..
            } = &mut heal.trigger
            {
                if *left == 0 {
                    continue;
                }
                *left -= 1;
            }
            let snapshot = heal.snapshot;
            self.apply_healing(
                actor,
                self.modifier_index[id].name.into(),
                recipient,
                snapshot,
            )?;
            if self.units[recipient.index()]
                .modifiers
                .instances
                .iter()
                .any(|m| {
                    find(m)
                        && matches!(
                            m.healing.as_ref().map(|h| h.trigger),
                            Some(HealingTrigger::Hit {
                                remaining: Some(0),
                                ..
                            })
                        )
                })
            {
                self.remove_modifier_from_targets(
                    actor,
                    id,
                    Some(actor),
                    None,
                    super::Targets::One(Some(recipient)),
                )?;
            }
        }
        Ok(())
    }

    /// 同批状态移除并更新上限后，在首个回调前判定持有者的满血资格。
    pub(super) fn full_hp_at_removal(&self, recipient: UnitId) -> bool {
        let unit = &self.units[recipient.index()];
        unit.alive() && unit.hp >= unit.health.max_hp
    }

    /// 按移除时的资格发放固定能量。前序回调可能已让持有者死亡或退场。
    pub(super) fn grant_full_hp_energy(
        &mut self,
        recipient: UnitId,
        id: ModifierId,
        amount: u8,
    ) -> Result<(), String> {
        if self.units[recipient.index()].alive() {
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

    /// 直接治疗和持续治疗共用锁血、溢出、有效治疗与事件通知。
    fn apply_healing(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        recipient: UnitId,
        snapshot: HealingSnapshot,
    ) -> Result<(), String> {
        if self
            .input
            .mechanics
            .supply_only_memosprites
            .contains(&self.units[recipient.index()].spec.rule_id)
        {
            return Ok(());
        }
        let hp_owner = self.hp_recipient(recipient);
        let blocked = |id: UnitId| {
            self.units[id.index()]
                .modifiers
                .restricted(crate::model::Permission::ReceiveHealing)
        };
        if blocked(recipient) || (hp_owner != recipient && blocked(hp_owner)) {
            return Ok(());
        }
        let mut incoming = self.total(recipient, Attribute::IncomingHealingBonus)?;
        // 按本次直接受疗者判断。实际治疗来源继续用于快照与事件，共享生命只改写血条归属。
        let source = &self.units[actor.index()];
        if actor != recipient
            && source.form_owner != Some(recipient)
            && self.declared_memosprite_owner(actor) != Some(recipient)
        {
            incoming += self.units[recipient.index()]
                .modifiers
                .delta(Property::IncomingHealingFromOthers)?;
        }
        let recipient = hp_owner;
        let unit = &self.units[recipient.index()];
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
            return Ok(());
        }
        let unit = &mut self.units[recipient.index()];
        let actual = raw.min((unit.health.recoverable_hp_cap - unit.hp).max(0.0));
        let was_zero = unit.hp == 0.;
        unit.hp += actual;
        if actual > 0. {
            unit.pending_zero = false;
            self.sync_restored_hp(recipient)?;
        }
        trace!(
            self,
            "heal",
            actor,
            Some(recipient),
            Some(action.label()),
            Some(actual),
            None
        );
        let context = EventContext {
            source: Some(actor.into()),
            target: Some(recipient),
            change: EventResult::Healing { raw, actual },
        };
        self.dispatch_event(
            BattleEvent::Heal,
            context.source,
            Some(action),
            None,
            context,
        )?;
        if actual > 0. {
            self.notify_hp_change(recipient, context.source, action, was_zero)?;
        }
        Ok(())
    }
}
