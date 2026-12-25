//! 4.8 1d1c113d0，151104、151129、PointB3 与 Avatar_Nihilux_10_ComplexSkillAI。
//! 只读取组装参数和当前可见值，余额和状态由调用方持有。
use super::*;

impl AhaStar {
    pub(crate) const EMANATOR_ALIAS: AttackType = AttackType::Insert;

    /// 一魂在星神存活时为全队增笑。四魂只在星神自己的欢愉伤害中
    /// 计入其他队友当前持有的好活当赏，保留原有笑点和自身好活当赏。
    pub(crate) fn elation_bonuses(
        &self,
        attacker: &str,
        present: impl FnOnce() -> bool,
        teammate_points: impl FnOnce() -> f64,
    ) -> (f64, f64) {
        if self.build.eidolons == 0 || !present() {
            return (0., 0.);
        }
        let points = if self.build.eidolons >= 4 && attacker == self.owner {
            teammate_points()
        } else {
            0.
        };
        (0.15, points)
    }

    /// 扩展万相仅覆盖阿哈本人终演的借用比例，其余参演者沿用各自登记值。
    pub(crate) fn moment_borrow(&self, actor: &str) -> Option<f64> {
        (self.extended_manifold && self.owner == actor).then_some(1.)
    }

    /// 读取令使的伤害属性，供行迹追加伤害使用。
    pub(crate) fn emanator_element(&self, actor: &str) -> Option<Element> {
        self.build.ally_elements.get(actor).copied()
    }

    /// 判断万相可提拔的星神和参演者，扩展万相允许后台参演。
    pub(crate) fn promotes(&self, id: &str, row: BattleRow, moment: &AhaMoment) -> bool {
        (self.extended_manifold || row == BattleRow::Front)
            && (id == self.owner || moment.performers.iter().any(|p| p.owner == id))
    }

    /// 星神本人施放战技时，使用装队时记录的权重选择令使。
    pub(crate) fn designation(&self, owner: &str, action: &Action) -> Option<&AhaBuild> {
        (owner == self.owner
            && action.kind == ActionKind::Skill
            && action.id == aha_keys::SKILL.name())
        .then_some(&self.build)
    }

    /// 阿哈重新指定令使时清除全队旧令使状态。
    pub(crate) fn clears_roster(&self, owner: &str, id: &str) -> bool {
        self.owner == owner && id == aha_keys::EMANATOR.name()
    }

    /// 合并星神自身的速度档位加成和令使的玩法加成。
    pub(crate) fn bonus(&self, id: &str, stat: Attribute, speed: f64, emanator: bool) -> f64 {
        let speed_bonus = if id == self.owner && self.build.point_b3 {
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

    /// 笑点增长到四十点且本轮尚未领奖时，获得愿望并提高全队暴击伤害。
    pub(crate) fn threshold_reward(
        &self,
        total: f64,
        gain: f64,
        used: bool,
    ) -> Option<[Effect; 2]> {
        (!used && gain > 0. && total >= 40.)
            .then(|| [wish(), apply(aha_keys::CRIT, Target::AllAllies)])
    }

    /// 受提拔时按本次消耗的整十点数返还笑点。
    pub(crate) fn refund(&self, consumed: f64, promoted: bool) -> Option<f64> {
        // 按本次消耗合计返还整点。4.8 配置给出比例，截断方向待非整十样本确认。
        (promoted && consumed > 0.)
            .then_some((consumed / 10.).floor())
            .filter(|v| *v > 0.)
    }
}

impl AhaBuild {
    /// 自动战斗在没有令使或至少有两点战技点时优先施放战技。
    pub(crate) fn auto_skill(&self, points: u8, has_emanator: bool) -> bool {
        points >= 2 || !has_emanator
    }

    /// Skill02 每次按 HighWP_DamageCarry 重选，使用含装备修正的输出权重。
    /// 4.8 S2 新增的 Base_GridFight_BE_DefaultAttack 选敌规则不参与令使选择。
    /// 同分时保留编队靠前者。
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
