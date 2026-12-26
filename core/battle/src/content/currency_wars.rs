//! 货币战争的技能替换和专属角色形态。
//!
//! 升星和临时薪火按阵容槽位计算。角色用输入的 `UnitId`
//! 登记监听、选人评分和队伍联动。忆灵的召唤、退场和重召规则共用首次预分配的实例 ID。
//! 修饰器和传统召唤轴可按主人分别命名，效果的归属由实例字段确定。
#[cfg(test)]
mod aglaea_tests;
pub(crate) mod break_trait;
pub(crate) mod characters;
pub(crate) mod fire_thief;
pub(crate) mod healing_trait;
pub(crate) mod soulglad;
pub(crate) mod twin_dragons;

use crate::content::prelude::{CharacterBuild, LineupTrait};

// 100902 的 ExtraHeightMark 在羁绊生效时才建立，六人档从四层跳到六层。
pub(crate) fn height(traits: &[LineupTrait], input: &CharacterBuild) -> Result<f64, String> {
    let Some(origin) = traits.iter().find(|t| t.id == Some(100902)) else {
        // 直接组装可省略羁绊目录，此时由调用方提供实际身高层数。
        return Ok(f64::from(input.extra_height));
    };
    let threshold = origin.active_threshold;
    let layers = match threshold {
        0 => return Ok(0.),
        2..=5 => (threshold - 1) as f64,
        6 => 6.,
        _ => return Err(format!("invalid 100902 threshold {threshold}")),
    };
    Ok(layers + f64::from(input.extra_height))
}
