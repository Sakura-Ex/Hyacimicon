use super::*;

// 4.8.0 dde48a738 GridFightSeasonPortal, SeasonID=2。
// 1015 有赛季关联但没有 IfInBook。其余 72 项均有图鉴标志。
const S2: [u32; 73] = [
    101, 102, 103, 104, 105, 106, 107, 108, 109, 110, 111, 112, 113, 114, 115, 116, 117, 118, 119,
    120, 121, 122, 123, 124, 131, 132, 133, 134, 135, 136, 137, 138, 144, 145, 146, 147, 149, 150,
    151, 152, 1015, 2101, 2102, 2103, 2104, 2105, 2107, 2108, 2109, 2110, 2111, 2112, 2113, 2114,
    2115, 2116, 2117, 2118, 2119, 2201, 2202, 2203, 2204, 2205, 2206, 2207, 2208, 2209, 2210, 2211,
    2212, 2213, 2214,
];

fn probe(selected: u32, target: Option<u32>) -> Result<RunState, EnvironmentError> {
    let mut others = S2.into_iter().filter(|&n| n != selected);
    let mut choice = EnvironmentSelection::new(
        91,
        2,
        [selected, others.next().unwrap(), others.next().unwrap()],
    )?;
    let before = *choice.options().unwrap();
    let input = EnvironmentInputs {
        blue_ocean_result: target,
        ..box_inputs()
    };
    let mut calls = 0;
    match choice.choose(action(0, 0), &opening(), &input, |_| {
        calls += 1;
        0
    }) {
        Ok((run, route)) => {
            assert_eq!(run.selected_environment(), Some(id(selected)));
            assert_eq!(run.environment(), Some(id(target.unwrap_or(selected))));
            assert_eq!(route.entered_nodes(), 1);
            assert!(choice.options().is_none());
            Ok(run)
        }
        Err(error) => {
            assert_eq!(calls, 0, "{selected} -> {target:?}");
            assert_eq!(choice.options(), Some(&before));
            assert_eq!(choice.revision(), 0);
            Err(error)
        }
    }
}

#[test]
fn all_season_portals_preserve_their_entry_contract_through_blue_ocean() {
    use EnvironmentError::*;
    assert!(S2.windows(2).all(|p| p[0] < p[1]));
    for portal in S2 {
        let direct = probe(portal, None);
        match (portal, &direct) {
            (113, Err(MissingBlueOceanResult)) => {
                assert_eq!(probe(113, Some(113)).unwrap_err(), RecursiveBlueOcean);
                continue;
            }
            (1015, Err(Unsupported(old))) => assert_eq!(*old, id(1015)),
            (103, Err(MissingCrystalQualities))
            | (109, Err(MissingRecruit))
            | (114, Err(MissingRotationCosts))
            | (115 | 116, Err(MissingPeppyReplay))
            | (118, Err(MissingContractDraws))
            | (121, Err(MissingTwoStarTrials))
            | (131 | 132 | 2101..=2119, Err(MissingEquipment { .. }))
            | (133, Err(MissingHero))
            | (134, Err(MissingGift))
            | (136 | 137, Err(MissingGrowthReplay))
            | (
                144,
                Err(Opening(OpeningError::WrongLineupSize {
                    expected: 3,
                    actual: 4,
                })),
            )
            | (146, Err(MissingDisabledAffix))
            | (2201..=2214, Err(MissingConceptBalance)) => {}
            (
                101
                | 102
                | 104..=108
                | 110..=112
                | 117
                | 119
                | 120
                | 122..=124
                | 135
                | 138
                | 145
                | 147
                | 149..=152,
                Ok(_),
            ) => {}
            _ => panic!("unexpected entry result for {portal}: {:?}", direct.err()),
        }
        let via = probe(113, Some(portal));
        match (direct, via) {
            (Ok(a), Ok(b)) => {
                assert_eq!(b.coins(), a.coins() + 6, "{portal}");
                assert_eq!(b.offers(), a.offers(), "{portal}");
                assert_eq!(b.free_shop_refreshes(), a.free_shop_refreshes(), "{portal}");
            }
            (Err(a), Err(b)) => assert_eq!(a, b, "{portal}"),
            _ => panic!("different opening results for {portal}"),
        }
    }
}
