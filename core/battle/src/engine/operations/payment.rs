//! 选招与施放按同一份费用规则核对余额。结清费用后，消耗通知使用这次实付的快照。
use super::*;
use crate::engine::performers::Spent;
use resources::{EnergyChange, ValueChange};

/// 完整校验后的本次写入。选招时丢弃，正式施放在最后一个可重入窗口结束后重新计算。
struct Payment<'k> {
    price: overrides::Price,
    points: ValueChange<u8>,
    substitute: Option<state::Substitute>,
    markers: Option<state::PaymentFields<'k>>,
}

/// 同一份付款记录只能报告一次。开始监听可改动余额，事件仍使用实扣值。
#[must_use]
pub(super) struct Receipt<'k> {
    actor: UnitId,
    action: &'k Action,
    quoted: u8,
    pub(super) points: u8,
    energy: Option<EnergyChange>,
}

impl<'a> Receipt<'a> {
    pub(super) fn notify<F: DamageFormula>(
        self,
        state: &mut State<'a, F>,
        acting: bool,
        count_free_sp: bool,
    ) -> Result<(), String> {
        let Self {
            actor,
            action,
            quoted,
            points,
            energy,
        } = self;
        // 准备输入可以按标价触发耗点事件，回合累计始终使用实扣。
        let reported = if count_free_sp { quoted } else { points };
        let origin = (&action.id).into();
        state.record_spent(actor, u32::from(points));
        state.notify_points(
            BattleEvent::SkillPointsSpent,
            actor,
            origin,
            f64::from(reported),
            state.side(actor),
        )?;
        if reported > 0 && acting && state.units[actor].ally {
            state.unit_event(Some(origin), Spent(reported), Some(actor))?;
        }
        if let Some(change) = energy {
            state.notify_energy(actor, actor, origin, change)?;
        }
        Ok(())
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 先检查战技免耗，再计算强化普攻抵扣。返回实付点数和本次选中的状态实例。
    pub(super) fn sp_payment(
        &self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
        price: u8,
    ) -> (u8, Option<state::Substitute>) {
        let cost = mode.sp_cost(price);
        if cost == 0 {
            return (0, None);
        }
        let unit = &self.units[actor];
        let choices = &unit.spec.actions.choices;
        if action.kind == ActionKind::Skill
            && choices
                .free_skill
                .is_some_and(|key| unit.modifiers.contains(key))
        {
            return (0, None);
        }
        if action.kind == ActionKind::Basic {
            self.skill_point_substitute(actor, cost)
        } else {
            (cost, None)
        }
    }

    /// 免费施放沿用动作事件，跳过余额写入。额外战技仍支付能量和助战标记。
    fn action_payment<'k>(
        &self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
        assist: Option<assist::AssistCast<'k>>,
    ) -> Result<Option<Payment<'k>>, String> {
        if matches!(
            mode,
            CastMode::FreeUltimate
                | CastMode::Copy
                | CastMode::Controlled(_)
                | CastMode::DeathRattle
        ) {
            return Ok(None);
        }
        let price = self.units[actor].price(action);
        if price.energy > self.units[actor].energy {
            return Err("insufficient energy".into());
        }
        let (spent, substitute) = self.sp_payment(actor, action, mode, price.points);
        let side = self.side(actor);
        let points = ValueChange::point_payment(self.skill_points()[side], spent)?;
        let markers = assist
            .map(|cast| self.assist_payment(cast, mode))
            .transpose()?;
        Ok(Some(Payment {
            price,
            points,
            substitute,
            markers,
        }))
    }

    /// 队员交权和本人选招共用动作限制。次数、标记与关联上限由实付路径一起试算。
    pub(super) fn affordable_for(
        &self,
        actor: UnitId,
        id: ActionId,
        user: UnitId,
        mode: CastMode,
    ) -> Result<bool, String> {
        Ok(!self.mutual_controlled(actor) && self.available_for(actor, id, user, mode)?)
    }

    pub(in crate::engine) fn affordable(
        &self,
        actor: UnitId,
        id: ActionId,
        mode: CastMode,
    ) -> Result<bool, String> {
        self.affordable_for(actor, id, actor, mode)
    }

    /// 强制执行本人招式时仍检查形态、资源和行动权限。
    pub(super) fn action_available(
        &self,
        actor: UnitId,
        id: ActionId,
        mode: CastMode,
    ) -> Result<bool, String> {
        self.available_for(actor, id, actor, mode)
    }

    fn available_for(
        &self,
        actor: UnitId,
        id: ActionId,
        user: UnitId,
        mode: CastMode,
    ) -> Result<bool, String> {
        let unit = &self.units[actor];
        let action = unit.spec.actions.get(id);
        if let Some(input) = self.selection(actor, id).preparation {
            let uses = self.turns.preparations();
            if uses.iter().any(|&(skill, used)| {
                std::ptr::eq(skill, action) && used >= input.max_uses_per_turn
            }) {
                return Ok(false);
            }
        }
        let permitted = match action.kind {
            ActionKind::Basic => true,
            ActionKind::Skill => !unit.modifiers.restricted(Permission::Skill),
            ActionKind::Ultimate => !unit.modifiers.restricted(Permission::Ultimate),
            ActionKind::FollowUp => !unit.modifiers.restricted(Permission::FollowUp),
            ActionKind::Elation | ActionKind::InsertEffects => false,
        };
        // 试付被拒表示当前余额、助战标记或关联上限无法满足这笔付款，窗口可继续选招。
        Ok(permitted
            && unit
                .ultimate_resource
                .is_none_or(|balance| balance.allows_cast(unit, id, mode))
            && self
                .action_payment(actor, action, mode, self.assist_cast(actor, id, user))
                .is_ok()
            && self.character_allows(actor, id)?)
    }

    /// 绑定主目标后扣清全部字段。移除标记和交权回能可以触发各自的嵌套操作。
    pub(super) fn settle_payment<'k>(
        &mut self,
        actor: UnitId,
        action: &'k Action,
        mode: CastMode,
        assist: Option<assist::AssistCast<'_>>,
    ) -> Result<Receipt<'k>, String> {
        let Some(Payment {
            price,
            points,
            substitute,
            markers,
        }) = self.action_payment(actor, action, mode, assist)?
        else {
            return Ok(Receipt {
                actor,
                action,
                quoted: 0,
                points: 0,
                energy: None,
            });
        };
        let spent = points.before - points.after;
        let side = self.side(actor);
        let (debit, exhausted) = self.write_values(|write| {
            let exhausted = write.spend_substitute(substitute)?;
            write.points(side, points);
            let debit = write.spend_energy(actor, action, price.energy);
            if let Some(fields) = markers {
                fields.stage(write);
            }
            Ok((debit, exhausted))
        })?;
        #[cfg(feature = "diagnostics")]
        {
            if let Some(cast) = assist.filter(|_| !mode.is_extra_skill()) {
                trace!(self, "assist", cast.user(), actor, action.id.as_str());
            }
            if let Some((event, change)) = debit {
                trace!(
                    self,
                    event,
                    actor,
                    actor,
                    action.id.as_str(),
                    -change.actual
                );
            }
        }
        // 费用已结清。移除回调可以回能或重施标记，按新状态继续行动。
        if let Some(key) = exhausted {
            trace!(
                self,
                "modifier_removed",
                actor,
                actor,
                self.modifier_index[key].name
            );
            self.notify_modifier_removed(actor, key, actor)?;
        }
        if let Some(cast) = assist {
            cast.credit_user(self)?;
        }
        // 专属终结技消耗独立余额。建场已排除它与普通能量的双重费用。
        let energy = debit
            .filter(|_| price.energy > 0.)
            .map(|(_, change)| EnergyChange::from_change(change));
        Ok(Receipt {
            actor,
            action,
            quoted: price.points,
            points: spent,
            energy,
        })
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(in crate::engine) fn pay(
        &mut self,
        actor: UnitId,
        action: &Action,
        mode: CastMode,
    ) -> Result<u8, String> {
        Ok(self.settle_payment(actor, action, mode, None)?.points)
    }

    #[cfg(all(test, feature = "diagnostics"))]
    pub(in crate::engine) fn pay_assist(
        &mut self,
        owner: UnitId,
        user: UnitId,
        action: &Action,
        rule: &AssistSkill,
        mode: CastMode,
    ) -> Result<(bool, u8), String> {
        let cast = self.bind_assist(owner, user, rule);
        let receipt = self.settle_payment(owner, action, mode, Some(cast))?;
        Ok((cast.partner.is_some(), receipt.points))
    }
}
