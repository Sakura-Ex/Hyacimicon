/// 4.8 AddNP_Common_BPSkill。超过四点使用末档。
pub(crate) fn point_bonus(points: u8) -> f64 {
    [0., 50., 100., 200., 500.][usize::from(points.min(4))]
}

/// BasePp_Common_SingleAttack。模拟器使用普通、精英、首领三档（1、3、4）。
pub(crate) fn single(hp: f64, level: f64) -> f64 {
    let health = 1. + 99. * (1. - hp.clamp(0.2, 1.)) / 0.8;
    let multiplier = if level == 4. {
        0.7
    } else if level == 3. {
        0.9
    } else if level == 1. {
        1.25
    } else if level <= 1. {
        1. + 0.25 * level.max(0.)
    } else if level <= 2. {
        1.25 - 0.15 * (level - 1.)
    } else {
        1.1 - 0.2 * (level.min(5.) - 2.)
    };
    health * multiplier
}

/// 单体终结技的基础生命项，使用十分之一量纲以兼容现有组合评分。
pub(crate) fn middle(hp: f64) -> f64 {
    let hp = hp.clamp(0., 1.);
    if hp < 0.2 {
        250. * hp
    } else if hp <= 0.7 {
        50. + 100. * (hp - 0.2)
    } else {
        100. - 25. * (hp - 0.7) / 0.3
    }
}
