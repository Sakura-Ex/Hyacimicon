//! 4.7 S2。GridFightFrontSkill 12030202/03/04、GridFightBackBESkillConfig
//! 120302021–023、041–043 及 BattleEvent_GridFight_S2_Luocha_00_Ability。
use crate::{
    characters::abundance::luocha::{front, Kit},
    model::*,
};

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    b: &CharacterBuild,
    _team: &TeamBuild,
) -> Result<(), String> {
    let i = usize::from(b.stars - 1);
    let m = &mut scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Luocha panel")?;
    panel.front.base = [150., 240., 330.][i];
    panel.back.base = panel.front.base;
    panel.base_correction = 0.5;
    panel.correction_per_eidolon = 0.;
    let damage = [0.3, 0.6, 1.2][i];
    if m.ally_row(index) == BattleRow::Front {
        return front(b, [1., 1.5, 2.][i], [1., 1.25, 1.8][i], Some(damage))
            .attach(scene, index, b);
    }
    m.automatic_allies.insert(b.owner.clone());
    let stage = [1.6, 2., 2.4][i];
    let unit = &mut scene.allies[index];
    *m.base_speed
        .entry(b.owner.clone())
        .or_insert(unit.stats.speed) *= stage;
    unit.stats.speed *= stage;
    let ranks = u8::from(b.eidolons >= 3) + u8::from(b.eidolons >= 5);
    for p in &mut m.currency_wars {
        p.independent_multiplier += 0.03 * f64::from(ranks);
    }
    m.triggers.push(Trigger {
        owner: b.owner.clone(),
        event: BattleEvent::HpLost,
        subject: Some(b.owner.clone()),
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
    .attach(scene, index, b)
}
