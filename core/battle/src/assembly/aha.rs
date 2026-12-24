//! 货币战争星神★阿哈的压轴和前台面板。
use crate::model::*;

impl CharacterSetup<'_> {
    /// 按费阶和星级替换压轴，写入基础前台强度与令使加成。
    pub(super) fn install_aha_front(
        &mut self,
        variant: u32,
        stars: u8,
        moment: AhaMoment,
        build: AhaBuild,
    ) -> Result<(), String> {
        let kit = crate::currency_wars::characters::elation::aha::front(variant, stars)?;
        if self.mechanics.currency_wars.len() != self.allies.len() {
            return Err("missing currency wars panels".into());
        }
        let config = AhaStar {
            build,
            extended_manifold: true,
            owner: self.owner().into(),
            finale: kit.action.id.clone(),
            emanator_elation: kit.elation,
            emanator_crit_damage: kit.crit_damage,
        };
        self.install_finale(moment, config, kit.action)?;
        let i = self.index();
        let panel = &mut self.mechanics.currency_wars[i];
        panel.row = BattleRow::Front;
        panel.set_base(Some(kit.strength), None, 0., 0.);

        Ok(())
    }
}
