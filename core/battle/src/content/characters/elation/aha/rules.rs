//! 4.8 1d1c113d0，151104、151129、PointB3 与 Avatar_Nihilux_10_ComplexSkillAI。
//! 在组装时解析星魂、行迹和玩法形态，运行期间再按实际存活名单、速度和笑点求值。
use super::*;

/// 星神追击中的令使伤害与本人的欢愉伤害都视作追加攻击。
pub(super) const EMANATOR_ALIAS: AttackType = AttackType::Insert;

impl AhaBuild {
    /// 组装压轴和指定令使的规则。玩法前台传入令使额外获得的欢愉度和暴击伤害。
    /// 扩展万相覆盖后台参演者，压轴借用全部玩法面板增量。
    pub(crate) fn resolve_finale(
        self,
        owner: UnitId,
        action: ActionKey,
        front: Option<(f64, f64)>,
    ) -> FinaleRules {
        let enhanced = front.is_some();
        let (elation, crit_damage) = front.unwrap_or_default();
        FinaleRules {
            owner,
            action: action.into(),
            enhanced,
            borrow: enhanced.then_some(1.),
            // 一魂为全队增笑，四魂仅在本人命中时计入其他队友的好活当赏。
            team_merrymaking: if self.eidolons >= 1 { 0.15 } else { 0. },
            ally_banger_ratio: if self.eidolons >= 4 { 1. } else { 0. },
            speed_tiers: if self.point_b3 {
                vec![[125., 1.2], [150., 1.5]]
            } else {
                vec![]
            },
            promotion: Some(PromotionRules {
                status: aha_keys::MANIFOLD.into(),
                include_back: enhanced,
                // 每满十点返还一点，非整十时向下取整。
                refund_step: Some(10.),
            }),
            designation: Some(DesignationRules {
                action: generated_ai::DESIGNATE.into(),
                status: generated_ai::EMANATOR.into(),
                refresh_sp: generated_ai::REFRESH_SP,
                weights: self.carry_weights,
                elements: self.ally_elements,
                attack_alias: EMANATOR_ALIAS,
                elation,
                crit_damage,
            }),
            reward: Some(PunchlineReward {
                threshold: 40.,
                used_key: aha_keys::THRESHOLD.into(),
                effects: vec![wish(), apply(aha_keys::CRIT, Target::AllAllies)],
            }),
        }
    }
}
