//! 4.8.0 S2 前台 100502。TurnBasedGameData@1d1c113d0。
//! GridFightRoleStar、GridFightFrontSkill 1005020401–03。
//! 技能替换仅覆盖强化天赋；支配由独立的心控安装入口提供。
use crate::{
    content::characters::nihility::kafka::{assembly, Talent},
    content::prelude::{CharacterBuild, CharacterRegistration, CharacterSetup, Team},
};

/// 按星级安装前台强度、群体追击和支配。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    let front = front(input.stars)?;
    let kit = assembly::prepare(scene, input, Some(front.talent))?;
    scene.set_panel_base(Some(front.strength), None, front.correction, 0.1)?;
    assembly::install_kit(scene, kit)?;
    super::kafka_control::register(scene, input.stars)
}

struct Front {
    strength: f64,
    correction: f64,
    talent: Talent,
}

fn front(stars: u8) -> Result<Front, String> {
    let (strength, base) = match stars {
        1 => (200., 1.5),
        2 => (320., 1.875),
        3 => (20000., 15.),
        _ => return Err("Kafka requires 1 to 3 stars".into()),
    };
    Ok(Front {
        strength,
        correction: 4.,
        talent: Talent {
            base,
            growth: base * 0.1,
            // Avatar_GridFight_S2_Kafka_00_Ability。前八段之后先施加触电并引爆，再执行末段。
            before_shock: &[0.03, 0.03, 0.03, 0.07, 0.07, 0.07, 0.1, 0.1],
            after_shock: 0.5,
            group: true,
        },
    })
}
