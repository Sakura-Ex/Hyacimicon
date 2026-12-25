//! 4.8 1d1c113d0 将 151131 标为星神权能（Aeon），保留 dfdfe3337 的 SkillAeon 入口。
//! 本体与 S2 共用 AvatarSkillConfig 151131 的三个参数，
//! 依次为损血转化率、阶段保留率、阶段保留上限。GridFight/4.7 的 Nihilux_10
//! SkillAeon 在 Rank06 用 AvatarRankConfig 151106 参数 1 同时设置下限和阶段上限。
//! AvatarSkillTreeConfig 1511601 默认解锁。数值来自配置，待实机核对。
use crate::content::prelude::HpOccupation;

/// 按星魂设置生命占据下限和转阶段保留上限，六魂时两者均为两成。
pub(crate) fn rule(owner: &str, eidolons: u8) -> Result<HpOccupation, String> {
    let minimum = match eidolons {
        0..=5 => 0.,
        6 => 0.20,
        _ => return Err("invalid Aha eidolon count".into()),
    };
    Ok(HpOccupation {
        owner: owner.into(),
        loss_ratio: 0.25,
        minimum,
        phase_retention: 1.,
        phase_limit: if eidolons == 6 { minimum } else { 0.10 },
        excluded: Default::default(),
    })
}
