//! GridFightRoleStar 150602, GridFightFrontSkill 15060297..99, GridFightEquipment 353xxx.
use crate::{characters::elation::silver_wolf_999::SilverWolf999, model::CharacterSetup};

pub(crate) fn front(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    stars: u8,
    kit: &mut SilverWolf999,
) -> Result<(), String> {
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Silver Wolf LV.999 panel")?;
    let strength = match stars {
        1 => 150.,
        2 => 240.,
        3 => 330.,
        _ => return Err("invalid Silver Wolf LV.999 stars".into()),
    };
    panel.set_base(Some(strength), None, 0., 0.);
    kit.war = true;
    kit.borrow = 0.5 + 0.1 * f64::from(stars);
    kit.tier = 0.1 + 0.05 * f64::from(stars);
    kit.max_tier = 3.;
    Ok(())
}

pub(crate) fn console(
    kit: &mut SilverWolf999,
    ids: &[u32],
    equipment: impl Iterator<Item = u32>,
) -> Result<(), String> {
    let scripts = equipment
        .filter(|&id| matches!(id,352601..=352608|352701..=352706|352801..=352804))
        .count() as f64;
    for &id in ids {
        kit.speed += match id {
            353301..=353304 => 0.1,
            353401..=353408 => 0.2,
            353501..=353508 => 0.4,
            353601 => 0.99,
            _ => return Err(format!("unknown Silver Wolf console {id}")),
        };
        match id {
            353401 => kit.damage += 0.2,
            353501 => kit.damage += 0.4,
            353302 => kit.vulnerable += 0.35,
            353402 | 353502 => {
                kit.vulnerable += 0.5;
                if id == 353502 {
                    kit.weaken = 0.3;
                }
            }
            353304 => kit.max_tier = kit.max_tier.max(4.),
            353404 | 353504 => {
                kit.max_tier = 5.;
                if id == 353504 {
                    kit.lucky_damage += 0.4;
                }
            }
            353406 | 353506 => {
                let bonus = if id == 353406 { 0.2 } else { 0.3 };
                kit.elation += 2. * bonus;
                kit.merrymaking += bonus;
            }
            353408 => kit.front += 0.12 * scripts,
            353508 => kit.front += 0.18 * scripts,
            353601 => {
                kit.front += 0.99;
                kit.damage += 0.99;
                kit.lucky_damage += 0.99;
                kit.takeover = true;
            }
            _ => {}
        }
    }
    Ok(())
}
pub(crate) fn apply(scene: &mut CharacterSetup<'_>, index: usize, kit: SilverWolf999) {
    let panel = &mut scene.mechanics.currency_wars[index];
    panel.front.bonus += kit.front;
    panel.damage_bonus += kit.damage;
    panel.lucky_hit_damage += kit.lucky_damage;
    if kit.takeover {
        panel.lucky_hit_rate += 0.99;
        panel.reductions.push(0.99);
    }
}

pub(crate) fn validate_console(build: &crate::model::CharacterBuild) -> Result<(), String> {
    let ids = &build.silver_wolf_console;
    if ids.is_empty() {
        return Ok(());
    }
    if build.id != 150602
        || ids.len() > usize::from(build.stars)
        || ids.iter().enumerate().any(|(slot, &id)| {
            currency_wars_rules::silver_wolf_console_star(id).map(usize::from) != Some(slot + 1)
        })
    {
        return Err(format!("invalid console for {:?}", build.owner));
    }
    Ok(())
}
