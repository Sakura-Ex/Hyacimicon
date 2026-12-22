//! 4.7 S2。GridFightFrontSkill 12030202/03/04、GridFightBackBESkillConfig
//! 120302021–023、041–043 及 BattleEvent_GridFight_S2_Luocha_00_Ability。
use crate::{
    characters::abundance::luocha::{front, Kit},
    model::*,
};

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let base_strength = [150., 240., 330.][i];
    scene
        .set_panel_base(Some(base_strength), Some(base_strength), 0.5, 0.)
        .map_err(|_| "missing Luocha panel")?;
    let damage = [0.3, 0.6, 1.2][i];
    if scene.row() == BattleRow::Front {
        return front(b, [1., 1.5, 2.][i], [1., 1.25, 1.8][i], Some(damage)).attach(scene, b);
    }
    scene.set_automatic();
    scene.scale_speed([1.6, 2., 2.4][i]);
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    let bonus = 0.03 * f64::from(ranks);
    scene.add_team_multiplier(bonus, bonus);
    scene.add_trigger(Trigger {
        owner: scene.owner().into(),
        event: BattleEvent::HpLost,
        subject: Some(scene.owner().into()),
        action: None,
        uses: 0,
        duration: 0,
        expires_on: None,
        effects: vec![Effect::RestoreEventHp { fraction: 0.001 }],
    });
    let flat = [400., 600., 800.][i];
    Kit {
        permanent: true,
        back: true,
        initial: 1., // GridFightRoleStar.BackInitialEnergyBar，三星级均为一层。
        skill: ([0.64, 0.96, 1.28][i], flat),
        talent: ([0.32, 0.48, 0.64][i], flat),
        others: Some(([0.16, 0.24, 0.32][i], flat * 0.5)),
        damage,
        ultimate: 0.,
    }
    .attach(scene, b)
}
