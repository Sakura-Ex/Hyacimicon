//! GridFightRoleStar 150202、GridFightBackBESkillConfig 150202xx 与 GridFightBackRoleRank。
use crate::model::*;

impl YaoGuang {
    pub(crate) fn moment_energy(&self) -> Option<f64> {
        self.war.then_some(20.)
    }
}

pub(crate) fn back(
    scene: &mut CharacterSetup<'_>,
    index: usize,
    stars: u8,
    kit: &mut YaoGuang,
) -> Result<(), String> {
    if !(1..=3).contains(&stars) {
        return Err("invalid Yao Guang stars".into());
    }
    let i = usize::from(stars - 1);
    let m = &mut *scene.mechanics;
    let panel = m
        .currency_wars
        .get_mut(index)
        .ok_or("missing Yao Guang back panel")?;
    let front_base = [100., 160., 220.][i];
    let back_base = [150., 240., 330.][i];
    panel.set_base(Some(front_base), Some(back_base), 0., 0.);
    let ranks = u8::from(kit.rank >= 3) + u8::from(kit.rank >= 5);
    for panel in &mut m.currency_wars {
        panel.independent_multiplier += 0.03 * f64::from(ranks);
    }
    m.automatic_allies.insert(kit.owner.clone());
    kit.war = true;
    kit.basic = [1., 1.25, 1.8][i];
    kit.splash = [0.4, 0.5, 0.72][i];
    kit.field_share = [0.20, 0.24, 0.28][i];
    kit.field_points = [3., 4., 6.][i];
    kit.ultimate_points = [5., 7., 10.][i];
    kit.fixed_points = [20., 30., 40.][i] + if kit.rank >= 1 { 20. } else { 0. };
    kit.penetration = [0.20, 0.24, 0.28][i];
    kit.talent = [0.2, 0.3, 0.4][i];
    kit.crit_damage = [0.6, 0.8, 1.][i];
    kit.own_elation = [1., 1.2, 1.5][i];
    kit.axis_speed = [10., 20., 30.][i];
    kit.group = [1.2, 1.5, 2.16][i];
    kit.bounce = [0.3, 0.375, 0.54][i];
    kit.vulnerability = [0.16, 0.20, 0.24][i];
    Ok(())
}
