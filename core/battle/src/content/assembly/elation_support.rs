use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_performer(&mut self, action: &str) -> Result<(), String> {
        let index = self.index();
        let owner = self.owner();
        // 星神接管时刻后，后续参演者继续在同一条轴上登记。
        let moment = self
            .moment
            .as_mut()
            .or(self.mechanics.aha_moment.as_mut())
            .ok_or("Elation requires team moment settings")?;
        if let Some(p) = moment.performers.iter().find(|p| p.owner == owner) {
            if p.action != action || p.promoted_action.is_some() {
                return Err("conflicting Elation performance".into());
            }
        } else {
            let mut number = u32::try_from(index + 1).map_err(|_| "performer order overflow")?;
            while moment.performers.iter().any(|p| p.number == number) {
                number = number.checked_add(1).ok_or("performer order overflow")?;
            }
            moment.performers.push(AhaPerformer {
                owner,
                number,
                action: action.into(),
                promoted_action: None,
            });
            moment.performers.sort_by_key(|p| p.number);
        }
        Ok(())
    }
}

impl CharacterRules {
    /// 按砂金·戏浪、爻光、银狼的顺序读取配置，生成各实例的规则声明。
    pub(crate) fn performer_listeners(
        &self,
    ) -> impl Iterator<
        Item = (
            UnitId,
            crate::model::performers::registration::Registration<'_>,
        ),
    > {
        self.aventurine_sp
            .iter()
            .map(|(id, kit)| (*id, kit.register()))
            .chain(self.yao_guang.iter().map(|kit| (kit.owner, kit.register())))
            .chain(
                self.silver_wolf_999
                    .iter()
                    .map(|(id, kit)| (*id, kit.register())),
            )
    }
}
