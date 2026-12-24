use super::*;

impl CharacterSetup<'_> {
    /// 将已经登记的状态绑定到植入属性，状态移除时由引擎重算剩余弱点。
    pub(crate) fn register_weaknesses(
        &mut self,
        id: ModifierKey,
        elements: Vec<crate::elements::Element>,
    ) {
        self.mechanics
            .modifier_weaknesses
            .insert(id.into(), elements);
    }

    /// 将互妨、自妨的状态键与支配动作绑定到同一位施加者。
    pub(crate) fn register_mind_control(
        &mut self,
        mutual: ModifierKey,
        self_harm: ModifierKey,
        action: Action,
    ) -> Result<(), String> {
        if self.mechanics.mind_control.is_some() {
            return Err("conflicting mind control rules".into());
        }
        self.mechanics.mind_control = Some(MindControl {
            owner: self.allies[self.index].id.clone(),
            mutual: mutual.into(),
            self_harm: self_harm.into(),
            action,
        });
        Ok(())
    }
}
