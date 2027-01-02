use super::*;
use crate::{Layout, Position, Unit, board::CharacterSpec};

fn check(run: &RunState, ids: &[TraitId]) {
    for &id in ids {
        let members = run
            .board
            .fielded_units()
            .filter(|&unit| {
                run.catalog()
                    .get(run.unit(unit).character)
                    .innate_traits
                    .contains(&id)
                    || run
                        .traits
                        .extra_traits(run.unit(unit).character)
                        .contains(&id)
            })
            .count();
        let active_threshold = run
            .catalog()
            .trait_definition(id)
            .thresholds
            .iter()
            .copied()
            .filter(|&min| members >= min)
            .max()
            .unwrap_or(0);
        assert_eq!(
            run.traits.status(id),
            TraitStatus {
                members,
                active_threshold
            }
        );
    }
}

#[test]
fn girl_band_requires_exact_members_even_when_other_traits_stay_active() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 4],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let band = catalog
        .define_s2_trait(101102, TraitKind::Faction, [1, 4])
        .unwrap();
    let ordinary = catalog.define_trait(TraitKind::Style, [1, 4]);
    let chars = [0, 1, 2, 3].map(|i| catalog.character_id(1, i));
    for ch in chars {
        catalog.set_innate_traits(ch, [band, ordinary]);
    }
    let mut run = RunState::empty(
        Layout {
            offers: 0,
            field: 4,
            bench: 1,
        },
        catalog.into(),
    );
    run.set_shop_progress(4, 0);
    for (i, character) in chars.into_iter().enumerate() {
        crate::tests::place_unit(&mut run, Position::Field(i), character, 1);
        assert_eq!(
            run.traits.status(band),
            TraitStatus {
                members: i + 1,
                active_threshold: [1, 0, 0, 4][i]
            }
        );
        assert_eq!(
            run.traits.status(ordinary).active_threshold,
            [1, 1, 1, 4][i]
        );
        assert_eq!(run.active_traits(false), [2, 1, 1, 2][i]);
    }
    run.drain_trait_changes().for_each(drop);
    run.swap_positions(Position::Field(3), Position::Bench(0))
        .unwrap();
    assert!(run.drain_trait_changes().any(|c| c
        == TraitThresholdChange {
            id: band,
            previous: 4,
            current: 0
        }));
    run.swap_positions(Position::Bench(0), Position::Field(3))
        .unwrap();
    assert_eq!(run.traits.status(band).active_threshold, 4);
}

#[test]
fn notifications_report_only_net_threshold_changes() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 2],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let shared = catalog.define_trait(TraitKind::Style, [1, 2]);
    let extra = catalog.define_trait(TraitKind::Faction, [1]);
    let chars = [0, 1].map(|n| catalog.character_id(1, n));
    for ch in chars {
        catalog.set_innate_traits(ch, [shared]);
    }
    let mut run = RunState::empty(
        Layout {
            offers: 0,
            field: 2,
            bench: 1,
        },
        catalog.into(),
    );
    run.set_shop_progress(3, 0);
    let [a, b] = chars.map(|character| {
        run.insert_unit(Unit {
            character,
            stars: 1,
        })
    });
    let change = |id, previous, current| TraitThresholdChange {
        id,
        previous,
        current,
    };
    run.set_position(Position::Field(0), Some(a)).unwrap();
    run.set_position(Position::Bench(0), Some(b)).unwrap();
    assert!(run.drain_trait_changes().eq([change(shared, 0, 1)]));
    run.swap_positions(Position::Field(0), Position::Bench(0))
        .unwrap();
    assert_eq!(run.drain_trait_changes().count(), 0);
    run.add_extra_trait(chars[1], extra);
    run.remove_extra_trait(chars[1], extra);
    assert_eq!(run.drain_trait_changes().count(), 0);
    run.swap_positions(Position::Bench(0), Position::Field(1))
        .unwrap();
    assert!(run.drain_trait_changes().eq([change(shared, 1, 2)]));
    run.sell_unit(a);
    run.sell_unit(b);
    assert!(run.drain_trait_changes().eq([change(shared, 2, 0)]));
    assert_eq!(run.drain_trait_changes().count(), 0);
}

#[test]
fn roster_changes_and_extra_traits_match_field_recount() {
    let mut catalog = CharacterCatalog::new([
        vec![CharacterSpec { max_stars: 3 }; 3],
        vec![],
        vec![],
        vec![],
        vec![],
    ]);
    let style = catalog.define_trait(TraitKind::Style, [3, 5]);
    let faction = catalog.define_trait(TraitKind::Faction, [1, 2]);
    let ids = [style, faction];
    let chars = [0, 1, 2].map(|n| catalog.character_id(1, n));
    for character in chars {
        catalog.set_innate_traits(character, [style]);
    }
    catalog.set_innate_traits(chars[0], [style, faction]);
    assert_eq!(catalog.trait_definition(style).kind, TraitKind::Style);
    assert_eq!(catalog.trait_definition(faction).kind, TraitKind::Faction);
    let mut run = RunState::empty(
        Layout {
            offers: 1,
            field: 3,
            bench: 3,
        },
        catalog.into(),
    );
    run.set_shop_progress(3, 0);
    let field = Position::Field;
    let bench = Position::Bench;
    let units = chars.map(|character| {
        run.insert_unit(Unit {
            character,
            stars: 1,
        })
    });
    for (i, &unit) in units.iter().enumerate() {
        assert!(run.traits.extra_traits(run.unit(unit).character).is_empty());
        run.set_position(field(i), Some(unit)).unwrap();
        check(&run, &ids);
    }
    assert_eq!(run.traits.status(style).active_threshold, 3);
    run.add_extra_trait(chars[0], faction);
    run.add_extra_trait(chars[0], faction);
    assert_eq!(run.traits.extra_traits(chars[0]), &[faction]);
    assert_eq!(run.traits.status(faction).members, 1);
    run.remove_extra_trait(chars[0], faction);
    check(&run, &ids);

    let replacement = crate::tests::place_unit(&mut run, bench(0), chars[1], 2);
    run.add_extra_trait(chars[1], faction);
    check(&run, &ids);
    assert_eq!(run.traits.status(faction).members, 2);
    run.swap_positions(field(1), bench(0)).unwrap();
    check(&run, &ids);
    assert_eq!(run.traits.status(faction).active_threshold, 2);
    run.remove_extra_trait(chars[1], faction);
    check(&run, &ids);
    run.add_extra_trait(chars[1], faction);
    run.swap_positions(field(0), field(1)).unwrap();
    assert!(run.swap_positions(bench(0), field(2)).is_err());
    check(&run, &ids);

    // 备战席二星与新合出的二星作为材料，升星后仍使用该角色的额外羁绊。
    crate::tests::place_unit(&mut run, bench(1), chars[1], 2);
    crate::tests::place_unit(&mut run, bench(2), chars[1], 1);
    run.set_offer(0, Some(chars[1]));
    run.set_coins(1);
    assert_eq!(run.buy_shop_offer(0).unwrap(), replacement);
    assert_eq!(run.unit(replacement).stars, 3);
    assert_eq!(run.traits.extra_traits(chars[1]), &[faction]);
    check(&run, &ids);
    let mut copy = run.clone();
    copy.sell_unit(replacement);
    assert_eq!(copy.traits.extra_traits(chars[1]), &[faction]);
    assert_eq!(copy.traits.status(faction).members, 1);
    let reacquired = crate::tests::place_unit(&mut copy, field(0), chars[1], 1);
    assert_eq!(copy.traits.status(faction).members, 2);
    copy.remove_extra_trait(chars[1], faction);
    assert_eq!(copy.traits.status(faction).members, 1);
    assert_eq!(run.traits.extra_traits(chars[1]), &[faction]);
    copy.sell_unit(reacquired);
    check(&copy, &ids);
    assert_eq!(
        copy.traits.status(style),
        TraitStatus {
            members: 2,
            active_threshold: 0
        }
    );
    check(&run, &ids);
    run.swap_positions(field(0), bench(0)).unwrap();
    check(&run, &ids);
}
