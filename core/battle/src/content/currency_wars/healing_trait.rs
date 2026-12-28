//! 治疗羁绊按整队激活档位提供减伤和增伤。

use crate::content::prelude::*;

const HEALING: u32 = 201002;

/// 在安装角色前给已登记的羁绊成员增加治疗量，队伍面板加成每场写入一次。
pub(crate) fn install(scene: &mut Scenario, team: &Team) -> Result<(), String> {
    let threshold = scene
        .mechanics
        .trait_status
        .iter()
        .find(|entry| entry.id == Some(HEALING))
        .map_or(0, |entry| entry.active_threshold);
    let bonus = match threshold {
        0 => return Ok(()),
        2 => 0.2,
        4 => 0.4,
        6 => 0.6,
        _ => return Err(format!("invalid healing threshold {threshold}")),
    };
    for (&owner, traits) in &team.input.member_traits {
        if traits.contains(&HEALING) {
            scene.allies[owner.index()].stats.healing_bonus += bonus;
        }
    }
    for panel in &mut scene.mechanics.currency_wars {
        panel.reductions.push(0.12);
        if threshold == 6 {
            panel.damage_bonus += 0.6;
        }
    }
    Ok(())
}
