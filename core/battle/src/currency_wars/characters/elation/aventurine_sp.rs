//! GridFightFrontSkill 15130298xx and 15130229xx, GridFightRoleStar 151302.
use crate::model::*;

pub(crate) fn front(
    scene: &mut Scenario,
    index: usize,
    stars: u8,
    count: usize,
    kit: &mut AventurineSp,
) -> Result<(), String> {
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Aventurine SP front panel")?;
    let (strength, team, own, banger, punchlines) = match stars {
        1 => (175., 0.2, 0.8, 2., 1.),
        2 => (280., 0.3, 1.6, 3., 1.),
        3 => (500., 0.4, 2.4, 4., 2.),
        _ => return Err("invalid Aventurine SP stars".into()),
    };
    panel.front.base = strength;
    panel.base_correction = 0.25;
    panel.correction_per_eidolon = 0.;
    kit.war = true;
    kit.team_elation = team;
    kit.own_elation = own;
    kit.banger = banger;
    kit.punchlines = punchlines;
    kit.axis_speed = match count {
        1 => 100.,
        2 => 50.,
        3 => 25.,
        _ => 0.,
    };
    Ok(())
}
