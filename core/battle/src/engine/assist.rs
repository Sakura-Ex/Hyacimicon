//! 选招权属于当前队员。助战由登记者支付、攻击和触发战技事件。
use super::*;

/// 分段助战仍归交出选招权的队员。最后一段完成后再结算奖励和额外回合。
#[derive(Clone, Copy)]
pub(super) struct AssistCast<'a> {
    pub(super) user: UnitId,
    pub(super) owner: UnitId,
    pub(super) rule: &'a AssistSkill,
    /// 在搭档表中的位置。写入动作变量时从 1 开始编号。
    pub(super) partner: Option<usize>,
}

impl AssistSkill {
    pub(super) fn uses_charge(&self, user: UnitId, owner: UnitId) -> bool {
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

    /// 选招、请求恢复与实付都用本次交权者解析搭档。
    pub(super) fn assist_cast(
        &self,
        owner: UnitId,
        action: ActionId,
        user: UnitId,
    ) -> Option<AssistCast<'a>> {
        let rule = self.assist_rule(owner, action)?;
        Some(self.bind_assist(owner, user, rule))
    }

    pub(super) fn bind_assist<'r>(
        &self,
        owner: UnitId,
        user: UnitId,
        rule: &'r AssistSkill,
    ) -> AssistCast<'r> {
        let partner = rule
            .partners
            .iter()
            .position(|&id| id == self.rule_id(user));
        AssistCast {
            user,
            owner,
            rule,
            partner,
        }
    }

    /// 一起核对本人标记、搭档序号和剩余次数。额外战技沿用当前次数。
    pub(super) fn assist_payment<'r>(
        &self,
        cast: AssistCast<'r>,
        mode: CastMode,
    ) -> Result<state::PaymentFields<'r>, String> {
        let AssistCast {
            owner,
            user,
            rule,
            partner,
        } = cast;
        let marks = [
            (&rule.self_use, f64::from(user == owner)),
            (&rule.partner_index, partner.map_or(0., |i| (i + 1) as f64)),
        ];
        let charge = if !mode.is_extra_skill() && rule.uses_charge(user, owner) {
            let next = self
                .field_debit(owner, &rule.charges, 1.)?
                .ok_or("insufficient assist charges")?;
            Some((&rule.charges, next))
        } else {
            None
        };
        self.prepare_payment_fields(user, owner, marks.into_iter().chain(charge))
    }

    pub(super) fn assist_operations(
        &self,
        user: UnitId,
        tier: u8,
    ) -> impl Iterator<Item = (UnitId, ActionId)> + '_ {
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
            let action = self.units[owner].spec.actions.choices.assist?;
            self.affordable_for(owner, action, user, CastMode::Normal)
                .then_some((owner, action))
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
            if partner.is_some() {
                self.apply_effects(owner, action, &rule.partner_effects)?;
            }
        }
        if user != owner
            && !repeat
            && rule.extra_turn
            && (partner.is_some() || rule.all_extra)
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
