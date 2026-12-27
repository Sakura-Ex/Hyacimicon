pub(crate) mod abundance {
    pub(crate) mod bailu;
    pub(crate) mod huohuo;
    pub(crate) mod lingsha;
    pub(crate) mod luocha;
    pub(crate) mod natasha;

    use crate::content::prelude::*;

    /// 白露 121102 前台沿用本体技能和按星级换算的玩法面板，后台使用战斗事件 62511。
    pub(crate) fn install_bailu(
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        reg: &CharacterRegistration,
        team: &Team,
    ) -> Result<(), String> {
        if scene.row() == BattleRow::Back {
            return bailu::install(scene, b, reg, team);
        }
        install_front_panel(scene, b, 1.)?;
        scene.set_value(
            CURRENCY_WARS_BASE_COMBO_RATE.into(),
            [0.15, 0.2, 0.3, 0.4][usize::from(b.stars - 1)],
        );
        crate::content::characters::abundance::bailu::install(scene, b)
    }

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
        install_front_panel(scene, b, 2.)?;
        crate::content::characters::abundance::natasha::install(scene, b)
    }

    /// 按 S2 共用星级表设置两排基础倍率，并传入各自的伤害修正。
    fn install_front_panel(
        scene: &mut CharacterSetup<'_>,
        b: &CharacterBuild,
        correction: f64,
    ) -> Result<(), String> {
        let i = usize::from(b.stars - 1);
        scene.set_panel_base(
            Some([100., 140., 180., 220.][i]),
            Some([125., 175., 225., 275.][i]),
            correction,
            0.,
        )
    }
}
pub(crate) mod destruction {
    pub(crate) mod blade;
    pub(crate) mod blade_back;
    pub(crate) mod clara_assembly;
    pub(crate) mod clara_back;
    pub(crate) mod clara_front;
    pub(crate) mod firefly;
    pub(crate) mod imbibitor_lunae;
    pub(crate) mod jingliu;
    pub(crate) mod mydei;
    pub(crate) mod phainon;
    pub(crate) mod svarog;
    mod svarog_parts;
    pub(crate) mod xueyi;
    pub(crate) mod yunli;
    pub(crate) mod yunli_front;
}
pub(crate) mod elation {
    pub(crate) mod aha;
    pub(crate) mod aventurine_sp;
    pub(crate) mod evanescia;
    pub(crate) mod pearl;
    pub(crate) mod silver_wolf_999;
    pub(crate) mod sparxie;
    pub(crate) mod trailblazer;
    pub(crate) mod yao_guang;
}
pub(crate) mod erudition {
    pub(crate) mod anaxa;
    pub(crate) mod himeko_departure;
    pub(crate) mod jade_back;
    pub(crate) mod jing_yuan;
    pub(crate) mod rappa;
    pub(crate) mod serval;
    pub(crate) mod the_herta;
}
pub(crate) mod harmony {
    pub(crate) mod cerydra;
    pub(crate) mod hanya;
    pub(crate) mod robin;
    pub(crate) mod sparkle;
    pub(crate) mod sunday;
    pub(crate) mod tribbie;
}
pub(crate) mod hunt {
    pub(crate) mod ashveil_back;
    pub(crate) mod boothill;
    pub(crate) mod feixiao;
    pub(crate) mod march_7th_hunt;
    pub(crate) mod topaz;
}
pub(crate) mod nihility {
    pub(crate) mod acheron;
    pub(crate) mod black_swan;
    pub(crate) mod blade_sp;
    pub(crate) mod cipher;
    pub(crate) mod dahlia;
    pub(crate) mod fugue;
    pub(crate) mod guinaifen;
    pub(crate) mod hysilens;
    pub(crate) mod jiaoqiu;
    pub(crate) mod kafka;
    pub(crate) mod kafka_control;
    pub(crate) mod welt;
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
    pub(crate) mod evernight;
    pub(crate) mod hyacine;
    pub(crate) mod robin_sp;
}
