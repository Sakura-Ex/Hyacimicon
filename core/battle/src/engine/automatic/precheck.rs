//! 4.8 Global_FactorGroups 的战技预检与开场终结技等待。
//! 只在内置选招时读取。角色自己的强制预检先于通用留点判断。
use super::*;
use crate::model::AutoTag;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn auto_tag(&self, i: UnitId, tag: AutoTag) -> bool {
        let unit = &self.units[i.index()];
        let Some(profile) = unit.spec.actions.choices.auto_profile else {
            return false;
        };
        if tag == AutoTag::AlwaysNeedsPoint {
            if let Some(turns) = profile.reserve_expiry {
                if matches!(unit.dynamic_values.get_local(turns), Ok(Some(n)) if n > 1.) {
                    return false;
                }
            }
        }
        profile.tags.contains(&tag)
    }

    /// DefaultUltra 只在我方首回合的增益施放者行动期间让出插入窗口。
    pub(super) fn wait_for_buff(&self, actor: UnitId) -> bool {
        self.light_turns_started <= 1
            && !self.auto_tag(actor, AutoTag::DamageBuffSkill)
            && self.turn_owner().is_some_and(|i| {
                self.units[i.index()].ally && self.auto_tag(i, AutoTag::DamageBuffSkill)
            })
    }

    /// 逐档强化的 Skill02 与当前档普攻比预检分。按钮只预览，确认普攻时才扣资源。
    pub(super) fn prefer_enhancement(&self, actor: UnitId, next: ActionId) -> bool {
        use crate::model::SingleAttackScoring;
        let unit = &self.units[actor.index()];
        let actions = &unit.spec.actions;
        let next = actions.get(next);
        if !self.allows_spending(actor, next) {
            return false;
        }
        let tier = next.sp_cost - 1;
        let Some(mut score) = actions.entries().find_map(|(id, a)| {
            (a.kind == ActionKind::Basic && a.sp_cost == tier)
                .then(|| self.selection(actor, id).scoring)
                .flatten()
        }) else {
            return true;
        };
        // 预检移除强敌优先项，二档起另用邻位和生命权重。
        match tier {
            0 => {}
            1 => score.single = SingleAttackScoring::Health,
            _ => {
                score.single = SingleAttackScoring::MidHealthScaled;
                score.weights = [10, 10, 50];
            }
        }
        let points = self.sp[self.side(actor)];
        let scales = self
            .sp_payment(actor, next, CastMode::Normal)
            .1
            .map_or(0, |i| unit.modifiers.instances[i].state.stacks);
        let carry = self.auto_tag(actor, AutoTag::BoostPointCarry);
        let enhance = 40.
            + [0., 24., 80., 160., 400.][usize::from(points.min(4))]
            + 80. * f64::from(scales.min(3))
            + if carry { 2000. } else { 0. };
        self.best_blast(actor, score, None)
            .is_ok_and(|target| target.is_some_and(|(_, basic)| enhance >= basic))
    }

    /// DefaultBPSkill_PreCheck 的三段失败条件。在本次施放确实会扣点时检查留点。
    pub(super) fn allows_spending(&self, actor: UnitId, action: &Action) -> bool {
        use AutoTag::*;
        let points = self.sp[self.side(actor)];
        if points >= 7 || self.sp_payment(actor, action, CastMode::Normal).0 == 0 {
            return true;
        }
        let healer = self.auto_tag(actor, HealingSkill);
        let advanced = !healer
            && !self.auto_tag(actor, AdvancedReserve)
            && !self.auto_tag(actor, ExemptAdvancedReserve);
        let last = points <= 1 && !self.auto_tag(actor, IgnoreReserve);
        if !advanced && !last {
            return true;
        }
        let mut healing_skill = false;
        let mut injured = false;
        let reserve_last = last && !self.auto_tag(actor, AlwaysNeedsPoint);
        for i in self.living_participants() {
            if (advanced && self.auto_tag(i, AdvancedReserve))
                || (reserve_last && self.auto_tag(i, AlwaysNeedsPoint))
            {
                return false;
            }
            if last && !healer {
                let unit = &self.units[i.index()];
                healing_skill |= self.auto_tag(i, HealingSkill);
                injured |= unit.hp < unit.health.max_hp * 0.5;
            }
        }
        !(healing_skill && injured)
    }
}
