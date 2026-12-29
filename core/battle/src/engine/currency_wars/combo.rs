//! 4.7 S2，TurnBasedGameData dfdfe3337。GridFight_00_Basic 4982–5046
//! 以 ExtraComboRate 初始化层数。GridFight_Origin_200402_StageAbility
//! 846–1177 的通用监听在普攻或战技施放后判定，成功时将层数还原至基础值。
use crate::engine::{
    state::TargetPolicy, Action, ActionKind, DamageFormula, InsertActionPriority, State,
};
use crate::model::UnitId;

impl<F: DamageFormula> State<'_, F> {
    /// 角色本人施放完成后、ActionEnd 前调用。仅有基础连击率时，成功与失败
    /// 均保留该概率。额外回合选出的普攻和战技同样可以触发下一次连击。
    pub(in crate::engine) fn try_currency_wars_combo(
        &mut self,
        actor: UnitId,
        action: &Action,
    ) -> Result<(), String> {
        if !matches!(action.kind, ActionKind::Basic | ActionKind::Skill)
            || !self.units[actor].alive()
        {
            return Ok(());
        }
        // 施放者的连携加成与耗点等来源的动态加成合并判定一次。
        let companion_rate = self.companions.combo_rate(actor);
        let values = &self.units[actor].dynamic_values;
        let base_rate = values
            .get(&self.builtin_keys.base_combo)
            .copied()
            .unwrap_or_default();
        let key = &self.builtin_keys.combo;
        let bonus = values.get(key).copied();
        let rate = (companion_rate + base_rate + bonus.unwrap_or_default()).min(1.);
        if rate > 0. && self.roll_effect(actor, (&action.id).into(), actor, rate)? {
            if bonus.is_some() {
                let key = key.clone();
                self.write_dynamic_value(actor, actor, &key, 0.)?;
            }
            // 插入时重新选招，按实际选择支付战技点。
            self.request_extra_turn(actor, InsertActionPriority::Normal, TargetPolicy::Normal)?;
        }
        Ok(())
    }
}
