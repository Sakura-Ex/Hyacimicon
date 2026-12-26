use crate::content::prelude::{BattleRow, CharacterBuild};

use currency_wars_rules::phainon_flame_value;
pub(crate) use currency_wars_rules::PHAINON_ROLE as ROLE;

/// 按原阵容顺序返回转化槽位和本场薪火。装配端移除这些槽位后统一重绑留场实例。
pub(crate) fn enter(
    slots: &[Option<&CharacterBuild>],
    mut flame: u32,
    lengths_match: bool,
    line_row: impl Fn(usize) -> Option<BattleRow>,
    configured: impl Fn(usize) -> bool,
) -> Result<(Vec<usize>, u32), String> {
    let mut front_slots = slots.iter().enumerate().filter_map(|(i, slot)| {
        (slot.is_some_and(|b| b.id == ROLE) && line_row(i) == Some(BattleRow::Front)).then_some(i)
    });
    let Some(phainon_slot) = front_slots.next() else {
        return Ok((Vec::new(), flame));
    };
    if front_slots.next().is_some() {
        return Err("multiple front Phainon owners".into());
    }
    if !lengths_match {
        return Err("expected one entry per ally before Phainon conversion".into());
    }
    let mut converted = Vec::new();
    for (i, &entry) in slots.iter().enumerate() {
        if i == phainon_slot || line_row(i) != Some(BattleRow::Front) {
            continue;
        }
        let build = entry.ok_or("missing front ally build for Phainon conversion")?;
        if configured(i) {
            return Err(format!(
                "expected unconfigured front ally {:?}",
                build.owner
            ));
        }
        let value = phainon_flame_value(build.id, build.stars)
            .ok_or_else(|| format!("missing Phainon conversion value for {}", build.id))?;
        flame = flame.checked_add(value).ok_or("Phainon flame overflow")?;
        converted.push(i);
    }
    Ok((converted, flame))
}
