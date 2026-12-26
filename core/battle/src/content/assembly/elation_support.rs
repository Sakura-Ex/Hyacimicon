use super::*;

impl CharacterSetup<'_> {
    /// 按欢愉技参演编号加入时刻，已显式指定的同一动作保留场景编号。
    /// 缺少时刻、同一持有者动作冲突或新增编号重复时返回错误。
    pub(crate) fn register_performer(&mut self, action: &str, number: u32) -> Result<(), String> {
        let index = self.index();
        let owner = self.allies[index].id.as_str();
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
            if moment.performers.iter().any(|p| p.number == number) {
                return Err(format!("duplicate performance number {number}"));
            }
            moment.performers.push(AhaPerformer {
                owner: owner.to_owned(),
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
    /// 按砂金·戏浪、爻光、银狼、绯英的顺序读取配置，生成各实例的规则声明。
    pub(crate) fn performer_listeners(
        &self,
    ) -> impl Iterator<
        Item = (
            &str,
            crate::model::performers::registration::Registration<'_>,
        ),
    > {
        self.aventurine_sp
            .iter()
            .map(|(id, kit)| (id.as_str(), kit.register()))
            .chain(
                self.yao_guang
                    .iter()
                    .map(|kit| (kit.owner.as_str(), kit.register())),
            )
            .chain(
                self.silver_wolf_999
                    .iter()
                    .map(|(id, kit)| (id.as_str(), kit.register())),
            )
            .chain(
                self.evanescia
                    .iter()
                    .map(|(id, kit)| (id.as_str(), kit.register())),
            )
    }
}
