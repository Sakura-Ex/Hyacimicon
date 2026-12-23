use crate::model::{BattleRow, CharacterSetup, Scenario};

impl Scenario {
    /// 安装前台星神★阿哈的「阿哈正传」。三个形态共用，星魂取自持有者面板。
    pub fn add_aha_debt(&mut self, owner: &str) -> Result<(), String> {
        self.assemble_individual(owner, |scene| scene.install_aha_debt(None))
    }
}

impl CharacterSetup<'_> {
    pub(super) fn install_aha_debt(&mut self, eidolons: Option<u8>) -> Result<(), String> {
        let owner = self.owner();
        if self.line_row(self.index()) != Some(BattleRow::Front)
            || self.mechanics.hp_occupation.is_some()
            || self
                .mechanics
                .aha
                .as_ref()
                .is_some_and(|aha| aha.owner != owner)
        {
            return Err(
                "expected a unique front Aha without an existing HP occupation rule".into(),
            );
        }
        let eidolons = eidolons.unwrap_or_else(|| self.panel().map_or(0, |p| p.eidolons));
        self.mechanics.hp_occupation = Some(crate::characters::elation::aha::debt::rule(
            owner, eidolons,
        )?);
        Ok(())
    }
}
