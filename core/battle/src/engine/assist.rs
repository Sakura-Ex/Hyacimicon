//! 选招权属于当前队员。助战由登记者支付、攻击和触发战技事件。
use super::*;

/// 分段助战仍归交出选招权的队员。最后一段完成后再结算奖励和额外回合。
#[derive(Clone, Copy)]
pub(super) struct AssistCast<'a> {
    pub(super) user: usize,
    owner: usize,
    rule: &'a AssistSkill,
    partner: bool,
    repeat: bool,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn assist_rule(&self, owner: usize, id: &str) -> Option<&'a AssistSkill> {
        self.input
            .mechanics
            .assist_skills
            .get(self.units[owner].spec.id)
            .filter(|rule| rule.action == id)
    }

    pub(super) fn assist_operations(
        &self,
        user: usize,
        tier: u8,
    ) -> impl Iterator<Item = BoundOperation> + '_ {
        self.input
            .mechanics
            .assist_skills
            .iter()
            .filter_map(move |(id, rule)| {
                let unit = &self.units[user];
                if tier != 0
                    || !unit.ally
                    || !self.input.is_participant(user)
                    || !self.can_act(user)
                    || unit.modifiers.restricted(Permission::Skill)
                    || !(unit.on_row(BattleRow::Front)
                        || unit.on_row(BattleRow::Back)
                            && rule.partners.iter().any(|p| p == unit.spec.id))
                {
                    return None;
                }
                let owner = self
                    .living_participants()
                    .find(|&i| self.units[i].spec.id == id.as_str())?;
                let caster = &self.units[owner];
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
                let action = caster.spec.actions.find(&rule.action, |a| {
                    a.kind == ActionKind::Skill && self.affordable(owner, a, CastMode::Normal)
                })?;
                Some(BoundOperation {
                    actor: self.observed_actor_index(owner),
                    action,
                })
            })
    }

    /// 登记者优先续上增益。有资格取得额外回合的队员优先交权。
    pub(super) fn auto_assist(&self, user: Option<usize>, owner: usize, action: &Action) -> bool {
        let Some(rule) = self.assist_rule(owner, &action.id) else {
            return true;
        };
        let caster = &self.units[owner];
        if user != Some(owner) {
            return rule.all_extra
                || user.is_some_and(|i| rule.partners.iter().any(|p| p == self.units[i].spec.id));
        }
        caster
            .dynamic_values
            .get(&rule.flag_turns)
            .copied()
            .unwrap_or(0.)
            > 0.
            || !caster
                .spec
                .actions
                .named(&rule.refresh_action)
                .any(|(_, a)| self.affordable(owner, a, CastMode::Normal))
    }

    pub(super) fn mark_assist(&mut self, owner: usize, user: usize, rule: &AssistSkill) -> bool {
        let index = rule
            .partners
            .iter()
            .position(|id| id == self.units[user].spec.id);
        let values = &mut self.units[owner].dynamic_values;
        values.insert(rule.self_use.clone(), if user == owner { 1. } else { 0. });
        values.insert(
            rule.partner_index.clone(),
            index.map_or(0., |i| (i + 1) as f64),
        );
        index.is_some()
    }

    pub(super) fn cast_assist(
        &mut self,
        user: usize,
        op: &BoundOperation,
        rule: &'a AssistSkill,
        primary: Option<usize>,
        repeat: bool,
    ) -> Result<AssistCast<'a>, String> {
        let owner = op.actor;
        let partner = self.mark_assist(owner, user, rule);
        if user != owner || !rule.self_free {
            self.units[owner]
                .dynamic_values
                .update(&rule.charges, |charges| charges - 1.)
                .ok_or("missing assist charges")?;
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
        let action = self.units[owner].spec.actions.get(op.action);
        let paid = self.pay(owner, action, CastMode::Normal);
        if user != owner && rule.user_energy != 0. {
            self.change_energy(
                owner,
                user,
                &rule.action,
                rule.user_energy,
                resources::ResourceOrigin::RegularEffect,
            )?;
        }
        self.act_turn(owner, op.action, CastMode::Prepaid(paid), primary)?;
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
        if self.units[owner].alive() {
            let effects = if user == owner {
                &rule.self_effects
            } else {
                &rule.other_effects
            };
            self.apply_effects(owner, &rule.action, effects)?;
            if partner {
                self.apply_effects(owner, &rule.action, &rule.partner_effects)?;
            }
        }
        if user != owner
            && !repeat
            && rule.extra_turn
            && (partner || rule.all_extra)
            && self.units[user].alive()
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
