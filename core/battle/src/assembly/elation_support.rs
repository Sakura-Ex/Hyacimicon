use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn register_performer(&mut self, action: &str) -> Result<(), String> {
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
            let mut number = index as u32 + 1;
            while moment.performers.iter().any(|p| p.number == number) {
                number = number.checked_add(1).ok_or("performer order overflow")?;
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
    /// 按砂金·戏浪、爻光、银狼的顺序读取配置，生成各实例的规则声明。
    /// 货币战争的时刻后回能在此追加，基础角色保持独立。
    pub(crate) fn performer_listeners(
        &self,
    ) -> impl Iterator<
        Item = (
            RuleOwner<'_>,
            crate::characters::elation::runtime::registration::Registration<'_>,
        ),
    > {
        self.aventurine_sp
            .iter()
            .map(|(id, kit)| (RuleOwner::Id(id), kit.register()))
            .chain(self.yao_guang.iter().map(|kit| {
                use crate::characters::elation::runtime::registration::Rule;
                use crate::currency_wars::characters::elation::yao_guang::AFTER_MOMENT_ENERGY;
                let mut registration = kit.register();
                if kit.war {
                    registration
                        .rules
                        .push(Rule::AfterMoment(AFTER_MOMENT_ENERGY));
                }
                (RuleOwner::Id(&kit.owner), registration)
            }))
            .chain(
                self.silver_wolf_999
                    .iter()
                    .map(|(i, kit)| (RuleOwner::Index(*i), kit.register())),
            )
    }
}
