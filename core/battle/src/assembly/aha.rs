use crate::model::*;
impl Scenario {
    /// 4.7 前台星神★阿哈。调用方提供常规面板与动作，安装时写入图鉴基础前台强度。
    pub fn add_aha(
        &mut self,
        owner: &str,
        variant: u32,
        stars: u8,
        moment: AhaMoment,
    ) -> Result<(), String> {
        self.assemble_individual(owner, |scene| {
            scene.install_aha_front(variant, stars, moment)
        })
    }
}

impl CharacterSetup<'_> {
    pub(in crate::assembly) fn install_aha_front(
        &mut self,
        variant: u32,
        stars: u8,
        moment: AhaMoment,
    ) -> Result<(), String> {
        let kit = crate::currency_wars::characters::elation::aha::front(variant, stars)?;
        if self.mechanics.currency_wars.len() != self.allies.len() {
            return Err("missing currency wars panels".into());
        }
        let config = AhaStar {
            full: None,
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

impl Scenario {
    /// 将试用角色的普通动作、专属资源、行迹及玩法替换技能一起安装。
    /// 队友、面板和站位先就绪。一次性在副本上校验，失败保留原场景。
    pub fn add_aha_full(
        &mut self,
        owner: &str,
        variant: u32,
        stars: u8,
        moment: AhaMoment,
        build: AhaBuild,
    ) -> Result<(), String> {
        self.assemble_individual(owner, |scene| {
            scene.install_aha_with_moment(moment, build, Some((variant, stars)), None)
        })
    }
}
