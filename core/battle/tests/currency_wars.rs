mod acheron;
mod aglaea;
mod aha;
mod anaxa;
mod ashveil;
mod aventurine;
mod aventurine_sp;
mod bailu;
mod black_swan;
mod blade;
mod blade_lineup;
mod blade_sp;
mod boothill;
mod castorice;
mod cerydra;
mod cipher;
mod clara;
mod combo;
mod control;
mod cyrene;
mod dahlia;
mod damage;
mod elation_state;
mod evanescia;
mod evernight;
mod feixiao;
mod firefly;
mod first_six;
mod formation;
mod front_base;
mod fu_xuan;
mod fugue;
mod guinaifen;
mod hanya;
mod himeko_nova;
mod huohuo;
mod hyacine;
mod hysilens;
mod imbibitor_lunae;
mod installation;
mod jade;
mod jiaoqiu;
mod jing_yuan;
mod jingliu;
mod kafka;
mod lineup;
mod lingsha;
mod luocha;
mod march_7th_hunt;
mod mydei;
mod natasha;
mod pearl;
mod permansor_terrae;
mod phainon;
mod pom_pom;
mod rappa;
#[cfg(feature = "diagnostics")]
mod reporter_photos;
mod robin;
mod robin_sp;
mod serval;
mod silver_wolf_999;
mod sparkle;
mod sparxie;
mod speed;
mod starskiff;
mod sunday;
mod the_herta;
mod topaz;
mod trailblazer;
mod tribbie;
mod welt;
mod xueyi;
mod yao_guang;
mod yunli;

use crate::support::lineup::*;

// 这些角色用例只检查养成输入与面板，显式提供空被动。
fn panel_cones() -> battle_core::content::UnitCatalog<'static> {
    use battle_core::content::*;
    const fn panel(id: LightConeId) -> LightConeRule {
        LightConeRule {
            #[cfg(feature = "diagnostics")]
            name: "面板测试光锥",
            id,
            target: LightConeTarget::Back,
            install: |_, _| Ok(()),
        }
    }
    const CONES: &[LightConeRule] = &[
        panel(LightConeId::A_GROUNDED_ASCENT),
        panel(LightConeId::THUS_BURNS_THE_DAWN),
        panel(LightConeId::FLAME_OF_BLOOD_BLAZE_MY_PATH),
        panel(LightConeId::IF_TIME_WERE_A_FLOWER),
    ];
    UnitCatalog {
        light_cones: CONES,
        relic_sets: &[],
    }
}

fn definition(
    b: battle_core::content::CharacterBuild,
    unit: &battle_core::model::Unit,
) -> battle_core::content::UnitDefinition {
    battle_core::content::UnitDefinition {
        character: b.config,
        stats: unit.stats.clone(),
        initial_hp: unit.initial_hp,
        initial_energy: b.initial_energy,
        light_cone: None,
        relic_sets: [None; 3],
    }
}

/// 在相同阵容、种子和角色养成下对照直接模拟与复用布阵，检查多次启动是否串场。
#[track_caller]
fn verify_replay(s: &battle_core::model::Scenario, seed: u64) {
    use battle_core::engine::{simulate, PreparedBattle};
    let prepared = PreparedBattle::new(s).unwrap();
    let expected = simulate(s, seed).unwrap();
    let first = prepared.simulate(seed).unwrap();
    let second = prepared.simulate(seed).unwrap();
    assert!(first.actions > 0, "场景没有执行任何行动");
    let reference = format!("{expected:?}");
    assert_eq!(format!("{first:?}"), reference);
    assert_eq!(format!("{second:?}"), reference);
    for unit in &first.units {
        assert!(unit.hp.is_finite() && unit.hp >= 0.);
        assert!(unit.energy.is_finite() && unit.energy >= 0.);
    }
}
