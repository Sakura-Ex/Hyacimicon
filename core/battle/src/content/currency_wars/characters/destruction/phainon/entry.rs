use crate::content::prelude::{BattleRow, CharacterBuild};

use currency_wars_rules::phainon_flame_value;
pub(crate) use currency_wars_rules::PHAINON_ROLE as ROLE;

/// 前台白厄按其他前台角色的编号与星级获得本场薪火。队员、站位与永久薪火输入保持不变。
/// 缺少定价所需的配置、存在多名前台白厄或层数溢出时返回错误。
pub(crate) fn battle_flame(
    slots: &[Option<&CharacterBuild>],
    mut flame: u32,
    line_row: impl Fn(usize) -> Option<BattleRow>,
) -> Result<u32, String> {
    let mut front_slots = slots.iter().enumerate().filter_map(|(i, slot)| {
        (slot.is_some_and(|b| b.id == ROLE) && line_row(i) == Some(BattleRow::Front)).then_some(i)
    });
    let Some(phainon_slot) = front_slots.next() else {
        return Ok(flame);
    };
    if front_slots.next().is_some() {
        return Err("multiple front Phainon owners".into());
    }
    for (i, &entry) in slots.iter().enumerate() {
        if i == phainon_slot || line_row(i) != Some(BattleRow::Front) {
            continue;
        }
        let build = entry.ok_or("missing front ally build for Phainon conversion")?;
        let value = phainon_flame_value(build.id, build.stars)
            .ok_or_else(|| format!("missing Phainon flame value for {}", build.id))?;
        flame = flame.checked_add(value).ok_or("Phainon flame overflow")?;
    }
    Ok(flame)
}
