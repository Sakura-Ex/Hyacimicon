//! GridFightFrontSkill 15130298xx and 15130229xx, GridFightRoleStar 151302.
use crate::{
    content::characters::elation::aventurine_sp::{assembly, Activation, Reactions},
    content::prelude::*,
};

const REACTIONS: Reactions = Reactions {
    as_follow_up: Activation::Always,
    ally_reward: Activation::Never,
    promotion_bonus: true,
    include_back: true,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let (mut kit, count) = assembly::prepare(scene, input, team)?;
    let (strength, team_elation, own, banger, punchlines) = match input.stars {
        1 => (175., 0.2, 0.8, 2., 1.),
        2 => (280., 0.3, 1.6, 3., 1.),
        3 => (500., 0.4, 2.4, 4., 2.),
        _ => return Err("invalid Aventurine SP stars".into()),
    };
    scene
        .set_panel_base(Some(strength), None, 0.25, 0.)
        .map_err(|_| "missing Aventurine SP front panel")?;
    kit.reactions = REACTIONS;
    kit.team_elation = team_elation;
    kit.own_elation = own;
    kit.banger = banger;
    kit.punchlines = punchlines;
    kit.axis_speed = match count {
        1 => 100.,
        2 => 50.,
        3 => 25.,
        _ => 0.,
    };
    assembly::install_with(scene, input, kit, 1.)
}
