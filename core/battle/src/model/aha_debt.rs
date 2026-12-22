use crate::model::{BattleRow, CharacterSetup, Scenario};

impl Scenario {
    /// 安装前台星神★阿哈的「阿哈正传」。三个形态共用，星魂取自持有者面板。
    pub fn add_aha_debt(&mut self, owner: &str) -> Result<(), String> {
        self.assemble_individual(|scene| scene.install_aha_debt(owner, None))
    }
}

impl CharacterSetup<'_> {
    pub(super) fn install_aha_debt(
        &mut self,
        owner: &str,
        eidolons: Option<u8>,
    ) -> Result<(), String> {
        let mut matches = self
            .allies
            .iter()
            .enumerate()
            .filter(|(_, u)| u.id == owner);
        let Some((index, _)) = matches.next() else {
            return Err(format!("unknown Aha owner {owner:?}"));
        };
        let m = &mut *self.mechanics;
        if owner.trim().is_empty()
            || matches.next().is_some()
            || m.line_row(index) != Some(BattleRow::Front)
            || m.hp_occupation.is_some()
            || m.aha.as_ref().is_some_and(|aha| aha.owner != owner)
        {
            return Err(
                "expected a unique front Aha without an existing HP occupation rule".into(),
            );
        }
        let eidolons =
            eidolons.unwrap_or_else(|| m.currency_wars.get(index).map_or(0, |p| p.eidolons));
        m.hp_occupation = Some(crate::characters::elation::aha::debt::rule(
            owner, eidolons,
        )?);
        Ok(())
    }
}
