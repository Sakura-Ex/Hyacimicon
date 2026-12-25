//! 4.8 S2，TurnBasedGameData 1d1c113d0，ExcelOutput/GridFightRoleStar.json
//! 的 FrontPowerBase（151132 三星为 4000），GridFightFrontSkill.json 的 ParamList
//! （99/98 系列等级 1，20 系列以十级为基准，按实际欢愉技等级换算）。技能文本见数据仓库 8f992be
//! data/encyclopedia/character_details.json characters-001。群攻后取本时刻总量，含本击、
//! 护盾和溢出，按群攻后仍存活的可选敌人均分。等待转阶段的零血敌人不计入人数，也不承受真伤。
//! 取值时点与溢出规则待录像核对。
use crate::content::characters::elation::aha::Finale;
use crate::content::prelude::{
    ActionKey, CharacterBuild, CharacterRegistration, CharacterSetup, Team,
};

/// 选择 S2 后台升格被动的参数档。4.8.0 的 GridFightSpecialModify 将
/// 151112、151122、151132 归为同一组，AvatarRank 151102 对应阿哈二魂。
///
/// 三种费阶在整队登记后都以本体 1511 标识。实际生效还须通过战斗中的
/// ElationPromoted 判定，只有玩法阿哈的万相能覆盖后台。普通欢愉技沿用星级倍率。
pub(super) fn enhanced_back_passive(scene: &CharacterSetup<'_>, team: &Team) -> bool {
    scene.participants().any(|(index, unit)| {
        team.base_ids().get(&unit.id) == Some(&1511)
            && scene
                .elation_ally_eidolons(index)
                .is_some_and(|rank| rank >= 2)
    })
}

/// 使用整队养成配置，按玩法编号和星级替换前台压轴及令使加成。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let build = crate::content::characters::elation::aha::assembly::prepare(input, team);
    scene.install_aha_build(build, Some((reg.id, input.stars)))
}

/// 按玩法编号和星级选出的压轴、前台强度及令使加成。
pub(crate) struct Kit {
    pub finale: Finale,
    pub strength: f64,
    pub elation: f64,
    pub crit_damage: f64,
}

/// 以玩法编号、技能序号 20 和两位星级保留原压轴诊断编号。
/// 每行依次对应一星、二星和三星。
const FINALES: [[ActionKey; 3]; 3] = [
    [
        ActionKey::new("1511122001"),
        ActionKey::new("1511122002"),
        ActionKey::new("1511122003"),
    ],
    [
        ActionKey::new("1511222001"),
        ActionKey::new("1511222002"),
        ActionKey::new("1511222003"),
    ],
    [
        ActionKey::new("1511322001"),
        ActionKey::new("1511322002"),
        ActionKey::new("1511322003"),
    ],
];

/// 同一费阶的三个星级按相同下标读取动作编号和面板。
pub(crate) fn front(variant: u32, stars: u8) -> Result<Kit, String> {
    if !(1..=3).contains(&stars) {
        return Err("Aha requires one to three stars".into());
    }
    let index = usize::from(stars - 1);
    // 压轴分摊比例和令使欢愉度分别来自两项技能。
    let (ids, (strength, ratio, share, elation, crit_damage)) = match variant {
        151112 => (
            FINALES[0],
            ([175., 280., 385.][index], 0.80, 0.30, 0.30, 0.45),
        ),
        151122 => (
            FINALES[1],
            ([200., 320., 440.][index], 1.00, 0.40, 0.40, 0.60),
        ),
        151132 => (
            FINALES[2],
            [
                (250., 1.20, 0.50, 0.50, 0.75),
                (400., 1.50, 0.60, 0.60, 0.90),
                (4000., 10., 1., 1., 1.50),
            ][index],
        ),
        _ => return Err(format!("unknown Aha variant {variant}")),
    };
    Ok(Kit {
        strength,
        elation,
        crit_damage,
        finale: Finale {
            id: ids[index],
            ratio,
            share,
        },
    })
}
