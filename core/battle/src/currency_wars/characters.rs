pub(crate) mod abundance {
    pub(crate) mod huohuo;
    pub(crate) mod luocha;
    pub(crate) mod natasha;

    use crate::model::*;

    /// S2 的 110502 默认在后台。前台没有技能替换，沿用本体。
    pub(crate) fn install_natasha(
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &Team,
    ) -> Result<(), String> {
        if scene.row() == BattleRow::Back {
            return natasha::install(scene, b, reg, team);
        }
        let i = usize::from(b.stars - 1);
        scene.set_panel_base(
            Some([100., 140., 180., 220.][i]),
            Some([125., 175., 225., 275.][i]),
            2.,
            0.,
        )?;
        crate::characters::abundance::natasha::install(scene, b)
    }
}
pub(crate) mod destruction {
    pub(crate) mod blade;
    pub(crate) mod blade_back;
    pub(crate) mod clara_assembly;
    pub(crate) mod clara_back;
    pub(crate) mod clara_front;
    pub(crate) mod imbibitor_lunae;
    pub(crate) mod jingliu;
    pub(crate) mod phainon;
    pub(crate) mod svarog;
    mod svarog_parts;
    pub(crate) mod xueyi;
}
pub(crate) mod elation {
    pub(crate) mod aha;
    pub(crate) mod aventurine_sp;
    pub(crate) mod silver_wolf_999;
    pub(crate) mod trailblazer;
    pub(crate) mod yao_guang;
}
pub(crate) mod erudition {
    pub(crate) mod himeko_departure;
    pub(crate) mod jade_back;
    pub(crate) mod rappa;
    pub(crate) mod serval;
}
pub(crate) mod harmony {
    pub(crate) mod hanya;
    pub(crate) mod tribbie;
}
pub(crate) mod hunt {
    pub(crate) mod ashveil_back;
    pub(crate) mod feixiao;
}
pub(crate) mod nihility {
    pub(crate) mod acheron;
    pub(crate) mod blade_sp;
    pub(crate) mod cipher;
    pub(crate) mod dahlia;
    pub(crate) mod jiaoqiu;
    pub(crate) mod kafka;
    pub(crate) mod kafka_control;
}
pub(crate) mod pam;
pub(crate) mod preservation {
    pub(crate) mod aventurine;
    pub(crate) mod fu_xuan;
    pub(crate) mod permansor_terrae;
}
pub(crate) mod remembrance {
    pub(crate) mod aglaea;
    pub(crate) mod castorice;
    pub(crate) mod cyrene;
    pub(crate) mod hyacine;
}
