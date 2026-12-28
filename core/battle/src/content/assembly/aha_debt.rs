//! 星神★阿哈各形态共用的生命占据规则。
use crate::content::prelude::{BattleRow, CharacterSetup};

impl CharacterSetup<'_> {
    /// 按整队输入的星魂安装「阿哈正传」，确保占据规则归属唯一的前台星神。
    pub(super) fn install_aha_debt(&mut self, eidolons: u8) -> Result<(), String> {
        let owner = self.owner();
        if self.line_row(self.index()) != Some(BattleRow::Front)
            || self.mechanics.hp_occupation.is_some()
            || self
                .mechanics
                .finale
                .as_ref()
                .is_none_or(|aha| aha.owner != owner)
        {
            return Err(
                "expected a unique front Aha without an existing HP occupation rule".into(),
            );
        }
        self.mechanics.hp_occupation = Some(crate::content::characters::elation::aha::debt::rule(
            owner, eidolons,
        )?);
        Ok(())
    }
}
