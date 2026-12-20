//! 4.7 S2 GridFightRoleStar 121402、GridFightFrontSkill 12140203/04/99。
//! 判官天平在 PassiveSkillC01 中按队伍人数分支，与星魂无关。
use crate::{
    characters::destruction::xueyi::{self, Rules},
    model::*,
};

pub(crate) fn install(
    scene: &mut Scenario,
    index: usize,
    input: &CharacterBuild,
) -> Result<(), String> {
    let i = match input.stars {
        1..=3 => usize::from(input.stars - 1),
        _ => return Err("Xueyi requires 1 to 3 stars".into()),
    };
    let panel = scene
        .mechanics
        .currency_wars
        .get_mut(index)
        .ok_or("missing Xueyi panel")?;
    panel.front.base = [200., 320., 2000.][i];
    panel.base_correction = 1.25;
    panel.correction_per_eidolon = 0.;
    let members = |id| {
        scene
            .mechanics
            .trait_status
            .iter()
            .find(|entry| entry.id == Some(id))
            .map_or(0, |entry| entry.members)
    };
    let (damage, efficiency) = if members(200502) > members(100102) {
        (1., 0.5)
    } else {
        (1.5, 0.)
    };
    let rules = Rules {
        bounce_ratio: [0.6, 0.75, 6.][i] * damage,
        finisher_ratio: [0.5, 0.625, 5.][i] * damage,
        follow_up_efficiency: efficiency,
        follow_up_toughness: 10. / 3.,
        bounce_hits: 6,
        break_bonus: [1., 2., 5.][i],
        ignore_weakness: 0.5,
        // 二星终结技采用 10% 成长，其他两档每级增加初始倍率的 1/15。
        ultimate_base: [1.5, 1.5625, 15.][i],
        ultimate_step: [0.1, 0.15625, 1.][i],
        bonus_multiplier: [1., 1.5, 2.][i],
        after_ultimate: Effect::ShackleCoffin { stars: input.stars },
    };
    xueyi::install(scene, index, input, Some(&rules))
}
