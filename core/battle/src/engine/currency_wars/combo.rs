//! 4.7 S2，TurnBasedGameData dfdfe3337。GridFight_00_Basic 4982–5046
//! 以 ExtraComboRate 初始化层数。GridFight_Origin_200402_StageAbility
//! 846–1177 的通用监听在普攻或战技施放后判定，成功时将层数还原至基础值。
use crate::engine::{
    state::TargetPolicy, Action, ActionKind, DamageFormula, Pending, RequestKind, State,
};

impl<F: DamageFormula> State<'_, F> {
    /// 角色本人施放完成后、ActionEnd 前调用。仅有基础连击率时，成功与失败
    /// 均保留该概率。额外回合选出的普攻和战技同样可以触发下一次连击。
    pub(in crate::engine) fn try_currency_wars_combo(
        &mut self,
        actor: usize,
        action: &Action,
    ) -> Result<(), String> {
        if !matches!(action.kind, ActionKind::Basic | ActionKind::Skill)
            || !self.units[actor].alive()
        {
            return Ok(());
        }
        // 施放者的剑舞基础值与耗点等来源的动态加成合并判定一次。
        let dance_rate = self
            .weaving
            .iter()
            .find(|w| w.base.owner == actor)
            .and_then(|w| w.dance.as_ref())
            .map_or(0., |dance| dance.combo_rate());
        let base_rate = self.units[actor]
            .dynamic_values
            .get(crate::model::CURRENCY_WARS_BASE_COMBO_RATE)
            .copied()
            .unwrap_or_default();
        let key = crate::model::CURRENCY_WARS_COMBO_RATE;
        let bonus = self.units[actor]
            .dynamic_values
            .get(key)
            .copied()
            .unwrap_or_default();
        let rate = (dance_rate + base_rate + bonus).min(1.);
        if rate > 0. && self.roll_effect(actor, &action.id, actor, rate)? {
            if let Some(extra) = self.units[actor].dynamic_values.get_mut(key) {
                *extra = 0.;
            }
            // 插入时重新选招，按实际选择支付战技点。
            self.enqueue(Pending {
                actor,
                kind: RequestKind::ExtraTurn,
                summon: None,
                action: None,
                primary_target: None,
                segment_targets: Default::default(),
                target_policy: TargetPolicy::Normal,
            })?;
        }
        Ok(())
    }
}
