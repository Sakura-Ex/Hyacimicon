//! 整局共享的 S2 羁绊和招聘池。
use crate::{
    board::CharacterCatalog,
    generated_run_catalog as data,
    traits::{ChimeraKind, TraitKind},
};
pub(super) fn register(catalog: &mut CharacterCatalog, wish: bool) {
    for &(number, steps) in data::TRAIT_LAYERS {
        let kind = match number / 100000 {
            1 => TraitKind::Faction,
            2 => TraitKind::Style,
            4 => TraitKind::Spotlight,
            _ => TraitKind::Unique,
        };
        let steps = if wish && number == 100302 {
            &[3, 5, 7, 9][..]
        } else {
            steps
        };
        catalog
            .define_s2_trait(number, kind, steps)
            .expect("S2 羁绊表编号唯一且档位有序");
    }
    use crate::traits::{DANCE, RANGER, TargetRule};
    for (number, rule) in [
        (DANCE, TargetRule::DancePartners),
        (RANGER, TargetRule::Front),
    ] {
        catalog.set_target_rule(catalog.s2_trait(number).expect("S2 target trait"), rule);
    }
    for &(role, numbers) in data::INNATE_TRAITS {
        // 星神★阿哈的后续形态不占普通商店的角色位。
        let Some(character) = catalog.s2_character(role) else {
            continue;
        };
        let ids: Vec<_> = numbers
            .iter()
            .map(|&n| catalog.s2_trait(n).expect("固有羁绊已在 S2 档位表登记"))
            .collect();
        catalog.set_innate_traits(character, ids);
    }
    let (ids, kinds): (Vec<_>, Vec<_>) = data::CHIMERAS.iter().copied().unzip();
    let (basic, extra) =
        kinds.split_at(kinds.partition_point(|&kind| kind == ChimeraKind::Exclusive));
    let garden = catalog.s2_trait(100202).expect("S2 目录包含奇美拉花园");
    assert!(catalog.set_garden(garden, basic, extra));
    assert!(catalog.bind_s2_chimeras(&ids));
}
