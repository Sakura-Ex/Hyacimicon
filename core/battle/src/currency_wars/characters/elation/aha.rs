//! 4.7.0 S2，TurnBasedGameData dfdfe3337，ExcelOutput/GridFightRoleStar.json
//! 的 FrontPowerBase（151132 三星为 4000），GridFightFrontSkill.json 的 ParamList
//! （99/98 系列等级 1，20 系列等级 10）。技能文本见数据仓库 8f992be
//! data/encyclopedia/character_details.json characters-001。群攻后取本时刻总量，含本击、
//! 护盾和溢出，按群攻后仍存活的可选敌人均分。等待转阶段的零血敌人不计入人数，也不承受真伤。
//! 取值时点与溢出规则待录像核对。
use crate::model::{Action, CharacterBuild, CharacterRegistration, CharacterSetup, Team};

/// 使用整队养成配置，按玩法编号和星级替换前台压轴及令使加成。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let build = crate::characters::elation::aha::assembly::prepare(input, team);
    scene.install_aha_build(build, Some((reg.id, input.stars)), input.eidolons)
}

pub(crate) struct Kit {
    pub action: Action,
    pub strength: f64,
    pub elation: f64,
    pub crit_damage: f64,
}

pub(crate) fn front(variant: u32, stars: u8) -> Result<Kit, String> {
    if !(1..=3).contains(&stars) {
        return Err("Aha requires one to three stars".into());
    }
    let index = usize::from(stars - 1);
    // 压轴分摊比例和令使欢愉度分别来自两项技能。
    let (strength, ratio, share, elation, crit_damage) = match variant {
        151112 => ([175., 280., 385.][index], 0.80, 0.30, 0.30, 0.45),
        151122 => ([200., 320., 440.][index], 1.00, 0.40, 0.40, 0.60),
        151132 => [
            (250., 1.20, 0.50, 0.50, 0.75),
            (400., 1.50, 0.60, 0.60, 0.90),
            (4000., 10., 1., 1., 1.50),
        ][index],
        _ => return Err(format!("unknown Aha variant {variant}")),
    };
    Ok(Kit {
        strength,
        elation,
        crit_damage,
        action: crate::characters::elation::aha::finale(
            format!("{variant}20{stars:02}"),
            ratio,
            share,
        ),
    })
}
