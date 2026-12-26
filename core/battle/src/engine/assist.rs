//! 选招权属于当前队员。助战由登记者支付、攻击和触发战技事件。
use super::*;

/// 分段助战仍归交出选招权的队员。最后一段完成后再结算奖励和额外回合。
#[derive(Clone, Copy)]
pub(super) struct AssistCast<'a> {
    pub(super) user: UnitId,
    owner: UnitId,
    rule: &'a AssistSkill,
    partner: bool,
    repeat: bool,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn assist_rule(&self, owner: UnitId, id: ActionId) -> Option<&'a AssistSkill> {
        self.input
            .mechanics
            .assist_skills
            .get(&self.units[owner.index()].spec.rule_id)
            .filter(|_| self.units[owner.index()].spec.actions.choices.assist == Some(id))
    }

    pub(super) fn assist_operations(
        &self,
        user: UnitId,
        tier: u8,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        self.input
            .mechanics
            .assist_skills
            .iter()
            .filter_map(move |(id, rule)| {
                let unit = &self.units[user.index()];
                if tier != 0
                    || !unit.ally
                    || !self.is_participating_character(user)
                    || !self.can_act(user)
                    || unit.modifiers.automatic_turn()
                    || unit.modifiers.restricted(Permission::Skill)
                    || !(unit.on_row(BattleRow::Front)
                        || unit.on_row(BattleRow::Back)
                            && rule.partners.contains(&unit.spec.rule_id))
                {
                    return None;
                }
                let owner = *id;
                if !self.is_participating_character(owner) {
                    return None;
                }
                let caster = &self.units[owner.index()];
                if !self.can_act(owner)
                    || (owner != user || !rule.self_free)
                        && caster
                            .dynamic_values
                            .get(&rule.charges)
                            .copied()
                            .unwrap_or(0.)
                            < 1.
                {
                    return None;
                }
                let action = caster.spec.actions.choices.assist?;
                if !self.affordable(owner, action, CastMode::Normal) {
                    return None;
                }
                Some(BoundOperation {
                    actor: owner,
                    action,
                })
            })
    }

    pub(super) fn mark_assist(
        &mut self,
        owner: UnitId,
        user: UnitId,
        rule: &AssistSkill,
    ) -> Result<bool, String> {
        let index = rule
            .partners
            .iter()
            .position(|&id| id == self.units[user.index()].spec.rule_id);
        self.write_dynamic_value(
            user,
            owner,
            &rule.self_use,
            if user == owner { 1. } else { 0. },
        )?;
        self.write_dynamic_value(
            user,
            owner,
            &rule.partner_index,
            index.map_or(0., |i| (i + 1) as f64),
        )?;
        Ok(index.is_some())
    }

    pub(super) fn cast_assist(
        &mut self,
        user: UnitId,
        op: &BoundOperation,
        rule: &'a AssistSkill,
        primary: Option<UnitId>,
        point: DecisionPoint,
        repeat: bool,
    ) -> Result<AssistCast<'a>, String> {
        let owner = op.actor;
        let action = self.units[owner.index()].spec.actions.get(op.action);
        // 指定和自动选择的队友都在交权时确定。付款监听可以使其退场，不能改选另一名队友。
        let primary = if self.targets_allies(owner, action) {
            self.bind_primary(owner, action, primary, false)?
        } else {
            primary
        };
        let partner = self.mark_assist(owner, user, rule)?;
        if user != owner || !rule.self_free {
            let charges = *self.units[owner.index()]
                .dynamic_values
                .get(&rule.charges)
                .ok_or("missing assist charges")?;
            self.write_dynamic_value(user, owner, &rule.charges, charges - 1.)?;
        }
        trace!(
            self,
            "assist",
            user,
            Some(owner),
            Some(&rule.action),
            None,
            None
        );
        // 交权者回能可触发扣费或消耗替代资源的监听。沿用确认助战时的费用和付款记录。
        let paid = self.pay(owner, action, CastMode::Normal);
        if user != owner && rule.user_energy != 0. {
            self.change_energy(
                owner,
                user,
                (&rule.action).into(),
                rule.user_energy,
                resources::ResourceOrigin::RegularEffect,
            )?;
        }
        let mode = if point == DecisionPoint::ExtraTurn {
            CastMode::ExtraTurn(Some(paid))
        } else {
            CastMode::Prepaid(paid)
        };
        self.act_turn(owner, op.action, mode, primary)?;
        Ok(AssistCast {
            user,
            owner,
            rule,
            partner,
            repeat,
        })
    }

    pub(super) fn finish_assist(&mut self, cast: AssistCast<'a>) -> Result<(), String> {
        let AssistCast {
            user,
            owner,
            rule,
            partner,
            repeat,
        } = cast;
        if self.units[owner.index()].alive() {
            let effects = if user == owner {
                &rule.self_effects
            } else {
                &rule.other_effects
            };
            self.apply_effects(owner, (&rule.action).into(), effects)?;
            if partner {
                self.apply_effects(owner, (&rule.action).into(), &rule.partner_effects)?;
            }
        }
        if user != owner
            && !repeat
            && rule.extra_turn
            && (partner || rule.all_extra)
            && self.units[user.index()].alive()
        {
            self.enqueue(Pending {
                actor: user,
                summon: None,
                kind: RequestKind::ExtraTurn,
                action: None,
                primary_target: None,
                target_policy: state::TargetPolicy::AssistTurn,
            })?;
        }
        Ok(())
    }
}
