//! GridFightRoleStar 150602, GridFightFrontSkill 15060297..99, GridFightEquipment 353xxx.
use crate::{
    characters::elation::silver_wolf_999::{self as base, assembly, SilverWolf999},
    model::{CharacterBuild, CharacterRegistration, CharacterSetup, Team},
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let mut kit = assembly::prepare(scene, input)?;
    front(scene, input.stars, &mut kit)?;
    console(
        &mut kit,
        &input.silver_wolf_console,
        team.equipment_ids.iter().copied(),
    )?;
    assembly::register_rules(scene, kit, 1.)?;
    scene.add_front_strength(kit.front);
    scene.add_console_bonuses(
        kit.damage,
        kit.lucky_damage,
        kit.takeover.then_some((0.99, 0.99)),
    )?;
    base::install(scene, input, kit, Some(60.))
}

fn front(scene: &mut CharacterSetup<'_>, stars: u8, kit: &mut SilverWolf999) -> Result<(), String> {
    let strength = match stars {
        1 => 150.,
        2 => 240.,
        3 => 330.,
        _ => return Err("invalid Silver Wolf LV.999 stars".into()),
    };
    scene
        .set_panel_base(Some(strength), None, 0., 0.)
        .map_err(|_| "missing Silver Wolf LV.999 panel")?;
    kit.preserve_extra_turns = true;
    kit.borrow = 0.5 + 0.1 * f64::from(stars);
    kit.tier = 0.1 + 0.05 * f64::from(stars);
    kit.max_tier = 3.;
    Ok(())
}

fn console(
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

pub(crate) fn validate_console(build: &CharacterBuild) -> Result<(), String> {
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
