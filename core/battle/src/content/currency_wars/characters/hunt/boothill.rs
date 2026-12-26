//! 货币战争第二赛季波提欧。优势口袋提高全队击破特攻，强化普攻的基础削韧固定。

use crate::content::{
    characters::hunt::boothill::{self as base, Talent},
    prelude::*,
};

/// 按星级选择前台强度、额外击破倍率和可计入的韧性上限。
pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    b: &CharacterBuild,
    _: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let i = match b.stars {
        1..=4 => usize::from(b.stars - 1),
        _ => return Err("Boothill requires 1 to 4 stars".into()),
    };
    scene.set_panel_base(Some([100., 160., 220., 280.][i]), None, 0.75, 0.05)?;
    base::install(
        scene,
        b,
        team.input.boothill_pocket,
        Some(Talent {
            ratios: [[0.85, 1.0625, 1.53, 2.38][i]; 3],
            cap: [160., 200., 240., 280.][i],
            team: [0.05, 0.07, 0.09, 0.11][i],
            max: 99,
            fixed_tier: Some(3),
        }),
    )
}
