use super::*;

pub(crate) fn s2_fixture() -> crate::RunState {
    fixture(&CATALOG)
}

fn fixture(catalog: &Arc<CharacterCatalog>) -> crate::RunState {
    use crate::{Health, RunState, shop::CardPool};
    let mut run = RunState::with_card_pool(
        Layout {
            field: 10,
            bench: 9,
            offers: 5,
        },
        CardPool::new(Arc::clone(catalog)),
    )
    .with_equipment_catalog(GEAR.catalog.clone());
    run.set_health(Health {
        current: 100,
        maximum: 100,
    });
    assert!(run.set_shop_progress(10, 0));
    run
}

mod fury;

mod moon;

#[test]
fn fixed_rewards_follow_plane_limits_and_grant_whole_gifts() {
    use crate::{
        board::BenchOccupant,
        items::{DICE, EquipmentBoxKind, ProjectorKind, WEALTH_DIAMOND},
    };
    use CrystalQuality::{Blue, Gold};
    let mut seen = [false; 2];
    for seed in 0..128 {
        let mut rng = super::super::Streams::new(seed).begin(
            super::super::Stream::Opening,
            #[cfg(feature = "diagnostics")]
            false,
        );
        let mut draw = |n| inputs(PortalId(n), PortalId(n), &mut rng);
        assert_eq!(draw(103).crystal_qualities, Some([Blue, Blue, Gold]));
        for id in [115, 116] {
            let [a, b, c] = draw(id).peppy.unwrap().emblems;
            assert!(a != b && b != c && a != c);
        }
        let contract = draw(118).contract.unwrap();
        for (ch, cap) in contract.boss_recruits.into_iter().zip([3, 4, 5]) {
            assert!(CATALOG.get(ch).base_cost <= cap);
            assert!(
                data::star_emblem(contract.emblem)
                    .unwrap()
                    .members
                    .contains(&CATALOG.s2_role(ch).unwrap())
            );
        }
        let id = PortalId(134);
        let game = start(
            super::super::StepKey::next(),
            crate::Difficulty::A5.first_stage(),
            ([id, PortalId(101), PortalId(102)], 0),
            super::super::RunAccount::STANDARD,
            (
                Arc::new(crate::opponents::Plan::draw(false, |_| 0)),
                crate::traits::MoonRoute::Experience,
            ),
            &[1001, 2002],
            &mut rng,
        )
        .unwrap();
        let mut run = game.session().run().clone();
        let before = run.economy.coins();
        assert!(
            run.environment
                .as_mut()
                .and_then(|env| env.advance_countdown(11))
                .is_none()
        );
        let gift = run
            .environment
            .as_mut()
            .and_then(|env| env.advance_countdown(1))
            .unwrap();
        run.grant_bundle(gift);
        assert!(
            run.environment
                .as_mut()
                .and_then(|env| env.advance_countdown(1))
                .is_none()
        );
        let hiring = run
            .board
            .bench()
            .iter()
            .flatten()
            .filter(
                |slot| matches!(slot,BenchOccupant::Box(b) if b.kind==EquipmentBoxKind::Hiring(5)),
            )
            .count();
        assert_eq!(run.items.equipment().len(), 1);
        match run.items.equipment()[0].definition_id {
            WEALTH_DIAMOND => {
                seen[0] = true;
                assert_eq!(
                    (
                        run.economy.coins(),
                        hiring,
                        run.items.projector_uses(ProjectorKind::Perfect)
                    ),
                    (before + 20, 0, 0)
                );
            }
            DICE => {
                seen[1] = true;
                assert_eq!(
                    (
                        run.economy.coins(),
                        hiring,
                        run.items.projector_uses(ProjectorKind::Perfect)
                    ),
                    (before, 2, 1)
                );
            }
            _ => panic!(),
        }
    }
    assert_eq!(seen, [true, true]);
}
#[test]
fn all_openings() {
    assert!(
        PORTALS
            .windows(2)
            .all(|pair| pair[0].number() < pair[1].number())
    );
    assert_eq!(GEAR.advanced.len(), 36);
    assert_eq!(OTHER_AFFIXES.len(), 43);
    for seed in 0..32 {
        let mut rng = super::super::Streams::new(seed).begin(
            super::super::Stream::Opening,
            #[cfg(feature = "diagnostics")]
            false,
        );
        for id in PORTALS {
            let [a, b, _] = offer(&[id], &mut rng);
            let game = start(
                super::super::StepKey::next(),
                crate::Difficulty::A5.first_stage(),
                ([id, a, b], 0),
                super::super::RunAccount::STANDARD,
                (
                    Arc::new(crate::opponents::Plan::draw(false, |_| 0)),
                    crate::traits::MoonRoute::Experience,
                ),
                &[1001, 2002],
                &mut rng,
            )
            .unwrap_or_else(|e| panic!("{seed} {id:?} {e:?}"));
            assert!(game.session().run().traits.moon_lord_progress().is_some());
            if let Some((pack, _)) = data::concept_pack(id.0) {
                assert_eq!(game.session().run().economy.coins(), 3 + pack.pack_coins);
            }
            assert_eq!(
                game.session()
                    .run()
                    .environment()
                    .map(|env| env.selected)
                    .unwrap()
                    .portal_id,
                id.0
            );
        }
    }
}
