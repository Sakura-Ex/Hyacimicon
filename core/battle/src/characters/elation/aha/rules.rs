//! 4.7.0 151104、151129、PointB3 与 Avatar_Nihilux_10_ComplexSkillAI。
//! 只读取组装参数和当前可见值，余额和状态由调用方持有。
use super::*;

impl AhaStar {
    pub(crate) fn promotes(&self, id: &str, row: BattleRow, moment: &AhaMoment) -> bool {
        (self.extended_manifold || row == BattleRow::Front)
            && (id == self.owner || moment.performers.iter().any(|p| p.owner == id))
    }

    pub(crate) fn designation(&self, owner: &str, action: &Action) -> Option<&AhaBuild> {
        if owner == self.owner && action.kind == ActionKind::Skill && action.id == AHA_SKILL {
            self.full.as_ref()
        } else {
            None
        }
    }

    pub(crate) fn clears_roster(&self, owner: &str, id: &str) -> bool {
        self.full.is_some() && self.owner == owner && id == AHA_EMANATOR
    }

    pub(crate) fn bonus(&self, id: &str, stat: Attribute, speed: f64, emanator: bool) -> f64 {
        let speed_bonus = if id == self.owner && self.full.as_ref().is_some_and(|b| b.point_b3) {
            if speed >= 150. {
                1.5
            } else if speed >= 125. {
                1.2
            } else {
                0.
            }
        } else {
            0.
        };
        match stat {
            Attribute::Elation => speed_bonus + if emanator { self.emanator_elation } else { 0. },
            Attribute::CritDamage if emanator => self.emanator_crit_damage,
            _ => 0.,
        }
    }

    pub(crate) fn threshold_reward(
        &self,
        total: f64,
        gain: f64,
        used: bool,
    ) -> Option<[Effect; 2]> {
        (self.full.is_some() && !used && gain > 0. && total >= 40.)
            .then(|| [wish(), apply(AHA_CRIT, Target::AllAllies)])
    }

    pub(crate) fn refund(&self, consumed: f64, promoted: bool) -> Option<f64> {
        // 按本次消耗合计返还整点。4.7 配置给出比例，截断方向待非整十样本确认。
        (self.full.is_some() && promoted && consumed > 0.)
            .then_some((consumed / 10.).floor())
            .filter(|v| *v > 0.)
    }
}

impl AhaBuild {
    pub(crate) fn auto_skill(&self, points: u8, has_emanator: bool) -> bool {
        points >= 2 || !has_emanator
    }

    /// HighWP_DamageCarry，同分时保留编队靠前者。
    pub(crate) fn choose_ally<'a>(
        &self,
        candidates: impl Iterator<Item = (usize, &'a str)>,
    ) -> Option<usize> {
        let weight = |id: &str| self.carry_weights.get(id).copied().unwrap_or_default();
        candidates
            .max_by(|(a, left), (b, right)| weight(left).total_cmp(&weight(right)).then(b.cmp(a)))
            .map(|(i, _)| i)
    }
}
