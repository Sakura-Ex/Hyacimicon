//! 选招权属于当前队员。助战由登记者支付、攻击和触发战技事件。
use super::*;

/// 分段助战仍归交出选招权的队员。最后一段完成后再结算奖励和额外回合。
#[derive(Clone, Copy)]
pub(super) struct AssistCast<'a> {
    pub(super) user: UnitId,
    owner: UnitId,
    rule: &'a AssistSkill,
    partner: bool,
}

impl AssistSkill {
    fn uses_charge(&self, user: UnitId, owner: UnitId) -> bool {
        user != owner || !self.self_free
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn assist_rule(&self, owner: UnitId, id: ActionId) -> Option<&'a AssistSkill> {
        let spec = &self.units[owner].spec;
        if spec.actions.choices.assist != Some(id) {
            return None;
        }
        self.rules().assist_skills.get(&spec.rule_id)
    }

    pub(super) fn assist_operations(
        &self,
        user: UnitId,
        tier: u8,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        let rules = &self.rules().assist_skills;
        let unit = &self.units[user];
        let eligible = !rules.is_empty()
            && tier == 0
            && unit.ally
            && self.is_participating_character(user)
            && self.can_act(user)
            && !unit.modifiers.automatic_turn()
            && !unit.modifiers.restricted(Permission::Skill);
        rules.iter().filter_map(move |(&owner, rule)| {
            if !eligible
                || !(unit.on_row(BattleRow::Front)
                    || unit.on_row(BattleRow::Back) && rule.partners.contains(&unit.spec.rule_id))
                || !self.is_participating_character(owner)
                || !self.can_act(owner)
            {
                return None;
            }
            let caster = &self.units[owner];
            if rule.uses_charge(user, owner)
                && caster
                    .dynamic_values
                    .get(&rule.charges)
                    .is_none_or(|&v| v < 1.)
            {
                return None;
            }
            let action = caster.spec.actions.choices.assist?;
            self.affordable(owner, action, CastMode::Normal)
                .then_some(BoundOperation {
                    actor: owner,
                    action,
                })
        })
    }

    /// 普通交权和额外战技共用标记。额外施放沿用战技的能量费，保留助战次数。
    pub(super) fn pay_assist(
        &mut self,
        owner: UnitId,
        user: UnitId,
        action: &Action,
        rule: &AssistSkill,
        mode: CastMode,
    ) -> Result<(bool, u8), String> {
        let index = rule
            .partners
            .iter()
            .position(|&id| id == self.rule_id(user));
        let marks = [
            (&rule.self_use, f64::from(user == owner)),
            (&rule.partner_index, index.map_or(0., |i| (i + 1) as f64)),
        ];
        let charge = if !mode.is_extra_skill() && rule.uses_charge(user, owner) {
            let charges = self.units[owner]
                .dynamic_values
                .get(&rule.charges)
                .ok_or("missing assist charges")?;
            if *charges < 1. {
                return Err("insufficient assist charges".into());
            }
            Some((&rule.charges, charges - 1.))
        } else {
            None
        };
        let fields = self.prepare_payment_fields(user, owner, marks.into_iter().chain(charge))?;
        let paid = self.pay_with_markers(owner, action, mode, |state| {
            fields.commit(state)?;
            if !mode.is_extra_skill() {
                trace!(state, "assist", user, owner, rule.action.as_str());
            }
            Ok(())
        })?;
        Ok((index.is_some(), paid))
    }

    pub(super) fn cast_assist(
        &mut self,
        user: UnitId,
        op: &BoundOperation,
        rule: &'a AssistSkill,
        primary: Option<UnitId>,
        point: DecisionPoint,
    ) -> Result<AssistCast<'a>, String> {
        let owner = op.actor;
        let action = self.action_table(owner).get(op.action);
        // 指定和自动选择的队友都在交权时确定。付款监听可以使其退场，不能改选另一名队友。
        let primary = if self.targets_allies(owner, op.action) {
            self.bind_primary(owner, op.action, primary)?
        } else {
            primary
        };
        // 标记回调和交权者回能都可以再次改变余额，施放沿用已结清的费用。
        let (partner, paid) = self.pay_assist(owner, user, action, rule, CastMode::Normal)?;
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
        })
    }

    pub(super) fn finish_assist(
        &mut self,
        cast: AssistCast<'a>,
        repeat: bool,
    ) -> Result<(), String> {
        let AssistCast {
            user,
            owner,
            rule,
            partner,
        } = cast;
        if self.units[owner].alive() {
            let effects = if user == owner {
                &rule.self_effects
            } else {
                &rule.other_effects
            };
            let action = (&rule.action).into();
            self.apply_effects(owner, action, effects)?;
            if partner {
                self.apply_effects(owner, action, &rule.partner_effects)?;
            }
        }
        if user != owner
            && !repeat
            && rule.extra_turn
            && (partner || rule.all_extra)
            && self.units[user].alive()
        {
            self.request_extra_turn(
                user,
                InsertActionPriority::Normal,
                state::TargetPolicy::AssistTurn,
            )?;
        }
        Ok(())
    }
}
