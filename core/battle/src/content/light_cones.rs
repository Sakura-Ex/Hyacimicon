//! 光锥运行时注册表与装配入口。
//!
//! 静态白值与 `EquipmentSkillConfig.AbilityProperty` 常驻面板加成由 `core/account` 处理，
//! 本模块位于 `content` 层（受 `roster` 特性控制，不反向依赖 `engine`），
//! 仅装配 `TurnBasedGameData@dfdfe3337`（4.7.0）`Config/ConfigAbility/Equip/*.json` 中的动态战斗被动。

use super::assembly::{
    CharacterBuild, CharacterPath, CharacterRegistration, CharacterSetup, LightConeId, Team,
};
use crate::model::BattleRow;

pub(crate) type LightConeInstaller = fn(
    &mut CharacterSetup<'_>,
    &CharacterRegistration,
    &Team,
    LightConeId,
    u8,
) -> Result<(), String>;

/// 单个已实现光锥的命途与动态被动装配入口。
#[derive(Clone, Copy, Debug)]
pub struct LightConeRegistration {
    pub id: LightConeId,
    pub path: CharacterPath,
    pub(crate) install: LightConeInstaller,
}

/// 全部已实现的光锥注册表（后续提交按命途子模块填入）。
pub(crate) const REGISTRY: &[&[LightConeRegistration]] = &[];

/// 按光锥编号查找已注册的动态被动实现。
pub fn light_cone_registration(id: LightConeId) -> Option<&'static LightConeRegistration> {
    REGISTRY
        .iter()
        .flat_map(|entries| entries.iter())
        .find(|entry| entry.id == id)
}

/// 为单个参战角色挂载光锥动态战斗被动。
///
/// 规则边界：
/// - 未装备光锥、未实现光锥、命途不匹配或缺少命途（如玩法专属单位）时静默跳过；
/// - 货币战争后台角色使用独立面板乘区（`GridFightBackEquipment`），不挂载前台动态光锥被动；
/// - 非法叠影等级（不在 `1..=5` 内）显式报错。
pub(crate) fn install_for_character(
    setup: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let Some(cone) = build.light_cone else {
        return Ok(());
    };
    if !(1..=5).contains(&cone.superimposition) {
        return Err(format!(
            "invalid light cone superimposition {} for {:?}",
            cone.superimposition, build.owner
        ));
    }
    if setup.row() != BattleRow::Front {
        return Ok(());
    }
    let Some(entry) = light_cone_registration(cone.id) else {
        return Ok(());
    };
    if reg.path != Some(entry.path) {
        return Ok(());
    }
    (entry.install)(setup, reg, team, cone.id, cone.superimposition)
}
