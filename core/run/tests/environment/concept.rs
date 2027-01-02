use super::*;
use run_core::{
    board::S2RoleError,
    environment::ConceptBalance,
    items::{EquipmentKind, EquipmentLocation},
    traits::TraitKind,
};

// 4.7 的 42001–42014。最后一列是本夹具 14 名一费各 30 张，四人入场后的剩余一费数。
const PACKS: [(u32, [u32; 2], u32, u32, usize); 14] = [
    (2201, [122102, 122202], 350202, 5, 417),
    (2202, [140502, 140402], 350201, 5, 417),
    (2203, [150502, 150302], 350202, 5, 417),
    (2204, [100402, 131302], 350208, 5, 417),
    (2205, [111202, 150302], 350201, 6, 416),
    (2206, [122002, 111202], 350201, 4, 417),
    (2207, [121002, 130702], 350203, 6, 416),
    (2208, [140102, 122202], 350204, 5, 417),
    (2209, [140502, 131302], 350202, 5, 417),
    (2210, [131002, 122502], 350207, 5, 417),
    (2211, [120402, 141302], 350202, 6, 416),
    (2212, [130602, 150102], 350208, 5, 417),
    (2213, [122102, 120802], 350206, 3, 418),
    (2214, [150502, 151202], 350208, 4, 418),
];

fn lineup([first, second]: [u32; 2], reverse: bool) -> StandardOpening {
    let mut tiers = [
        vec![
            100402, 111202, 120402, 121002, 122202, 122402, 122502, 130702, 131502, 140502, 141202,
            141302, 150102, 150302,
        ],
        vec![
            122102, 130602, 131002, 131302, 140102, 140402, 150502, 151202,
        ],
        vec![120802, 122002],
        vec![],
        vec![],
    ];
    if reverse {
        for tier in &mut tiers {
            tier.reverse();
        }
    }
    let mut catalog = CharacterCatalog::new(
        tiers
            .each_ref()
            .map(|ids| vec![CharacterSpec { max_stars: 3 }; ids.len()]),
    );
    catalog.bind_s2_roles(&tiers.concat()).unwrap();
    let faction = catalog.define_trait(TraitKind::Faction, [2]);
    let style = catalog.define_trait(TraitKind::Style, [2]);
    for role in [122502, 131502] {
        catalog.set_innate_traits(catalog.s2_character(role).unwrap(), [faction, style]);
    }
    let [a, b, c, d] =
        [first, second, 122402, 141202].map(|role| catalog.s2_character(role).unwrap());
    StandardOpening {
        lineup: [
            (a, Position::Field(0)),
            (b, Position::Field(1)),
            (c, Position::Bench(0)),
            (d, Position::Bench(1)),
        ],
        catalog: catalog.into(),
        ..opening()
    }
}

fn pack_input(basic: Vec<u32>, advanced: Vec<u32>) -> EnvironmentInputs {
    EnvironmentInputs {
        concept_balance: Some(ConceptBalance::FromPack),
        equipment: EquipmentCatalog::new(
            [],
            ReforgePool::new(basic, advanced, vec![], vec![], [350601, 350602]),
            Default::default(),
        )
        .into(),
        ..inputs(UnusedRefreshes::Carry)
    }
}

#[test]
fn bound_subsets_require_one_distinct_s2_role_per_catalog_row() {
    use S2RoleError::*;
    let mut catalog =
        CharacterCatalog::new([2, 1, 0, 0, 0].map(|n| vec![CharacterSpec { max_stars: 3 }; n]));
    let first = catalog.character_id(1, 0);
    assert_eq!(
        catalog.bind_s2_roles(&[122502, 131502]),
        Err(WrongCount {
            expected: 3,
            actual: 2
        })
    );
    assert_eq!(
        catalog.bind_s2_roles(&[122502, 122502, 131002]),
        Err(DuplicateRole(122502))
    );
    assert_eq!(
        catalog.bind_s2_roles(&[122502, 131502, 1310]),
        Err(OutsidePool(1310))
    );
    assert_eq!(
        catalog.bind_s2_roles(&[131002, 131502, 122502]),
        Err(WrongCost {
            role: 131002,
            character: first
        })
    );
    assert_eq!(catalog.s2_role(first), None);
    catalog.bind_s2_roles(&[122502, 131502, 131002]).unwrap();
    assert_eq!(
        catalog.bind_s2_roles(&[131502, 122502, 131002]),
        Err(AlreadyBound)
    );
    assert_eq!(catalog.s2_role(first), Some(122502));
    assert_eq!(catalog.s2_character(122502), Some(first));
    assert_eq!(catalog.s2_character(100402), None);
}

#[test]
fn revealed_packs_use_bound_roles_and_reserve_four_cards_before_the_only_deal() {
    // 当前目录内所有一费固有成员，独立于实际阵容和目录顺序。
    let members: [&[u32]; 14] = [
        &[121002, 122202],
        &[140502, 141302],
        &[150102, 150302],
        &[100402, 122402],
        &[111202, 150302],
        &[111202, 122402],
        &[121002, 130702],
        &[100402, 122202],
        &[140502, 141202],
        &[122502, 131502],
        &[120402, 141302],
        &[150102],
        &[],
        &[],
    ];
    for ((portal, roles, equipment, pack_coins, remaining), favored) in
        PACKS.into_iter().zip(members)
    {
        let pack = id(portal).concept_pack().unwrap();
        assert_eq!(
            (pack.roles, pack.equipment, pack.pack_coins),
            (roles, equipment, pack_coins)
        );
        for reverse in [false, true] {
            let op = lineup(roles, reverse);
            for (balance, coins) in [
                (ConceptBalance::FromPack, pack_coins),
                (ConceptBalance::Standard, 3),
                (ConceptBalance::AddToStandard, 3 + pack_coins),
            ] {
                let mut selection = EnvironmentSelection::new(91, 2, [portal, 101, 102]).unwrap();
                let mut input = pack_input(vec![equipment], vec![]);
                input.concept_balance = Some(balance);
                let mut calls = vec![];
                let (run, route) = selection
                    .choose(action(0, 0), &op, &input, |limit| {
                        calls.push(limit);
                        0
                    })
                    .unwrap();
                let bonus: usize = favored
                    .iter()
                    .map(|&role| {
                        30 - usize::from(roles.contains(&role) || [122402, 141202].contains(&role))
                    })
                    .sum();
                let step =
                    1 + usize::from(favored.contains(&if reverse { 150302 } else { 100402 }));
                assert_eq!(
                    calls,
                    (0..5)
                        .flat_map(|n| [100, remaining + bonus - n * step])
                        .collect::<Vec<_>>()
                );
                assert_eq!(run.environment().map(|env| env.id), Some(id(portal)));
                assert_eq!(run.economy().coins(), coins);
                assert_eq!(run.units().count(), 4);
                assert!(run.units().all(|(_, u)| u.stars == 1));
                assert_eq!(run.items().equipment().len(), 1);
                assert_eq!(run.items().equipment()[0].definition_id, equipment);
                assert_eq!(run.items().equipment()[0].location, EquipmentLocation::Bag);
                assert!(boxes(&run).is_empty());
                let pool = run.card_pool().unwrap();
                for (character, _) in op.lineup {
                    let offers = run
                        .shop()
                        .offers()
                        .iter()
                        .filter(|&&c| c == Some(character))
                        .count() as u32;
                    assert_eq!(
                        pool.remaining(character) + 1 + offers,
                        pool.capacity(character)
                    );
                }
                let mut game = MatchSession::new(run, route).unwrap();
                while game.route().current().id != "3-1" {
                    advance(&mut game);
                }
                assert_eq!(game.run().items().equipment().len(), 1);
            }
        }
    }
}

#[test]
fn wrong_identity_even_with_identical_cost_and_traits_is_retryable() {
    use EnvironmentError::*;
    for reverse in [false, true] {
        let mut selection = EnvironmentSelection::new(91, 2, [2210, 113, 150]).unwrap();
        let options = *selection.options().unwrap();
        let op = lineup([131002, 122502], reverse);
        let input = pack_input(vec![350207], vec![]);
        let mut reject = |slot, op: &StandardOpening, data: &EnvironmentInputs, expected| {
            assert_eq!(
                selection
                    .choose(action(0, slot), op, data, |_| panic!(
                        "rejected opening drew cards"
                    ))
                    .unwrap_err(),
                expected
            );
            assert_eq!(selection.options(), Some(&options));
            assert_eq!(selection.revision(), 0);
        };
        reject(1, &op, &input, Missing(RequiredInput::BlueOceanResult));
        reject(
            2,
            &op,
            &input,
            Opening(OpeningError::InvalidCosts([1, 1, 1, 2])),
        );
        reject(0, &opening(), &input, Missing(RequiredInput::S2Roles));
        reject(
            0,
            &op,
            &pack_input(vec![], vec![350207]),
            Missing(RequiredInput::Equipment {
                definition: 350207,
                expected: EquipmentKind::Basic,
            }),
        );
        let mut wrong = op.clone();
        wrong.lineup[1].0 = op.catalog.s2_character(131502).unwrap();
        reject(
            0,
            &wrong,
            &input,
            Replay(ReplayError::WrongConceptRole {
                expected: 122502,
                actual: 131502,
            }),
        );
        let two = op.catalog.s2_character(122102).unwrap();
        for i in [2, 3] {
            let mut bad = op.clone();
            bad.lineup[i].0 = two;
            reject(0, &bad, &input, Replay(ReplayError::ConceptDraw(two)));
        }
        let (run, _) = selection.choose(action(0, 0), &op, &input, |_| 0).unwrap();
        let held = run.unit(run.board().field()[1].unwrap()).character;
        assert_eq!(run.catalog().s2_role(held), Some(122502));
        assert_eq!(run.items().equipment().len(), 1);
        assert!(selection.options().is_none());
    }
}

#[test]
fn blue_ocean_keeps_the_concept_weight_on_manual_refresh() {
    let op = lineup([140102, 122202], false);
    let mut selection = EnvironmentSelection::new(91, 2, [113, 101, 102]).unwrap();
    let mut input = pack_input(vec![350204], vec![]);
    input.blue_ocean_result = Some(2208);
    let (mut run, _) = selection.choose(action(0, 0), &op, &input, |_| 0).unwrap();
    // 一费首项 100402 有 30 张，权重区间 0..60。下一项 111202 从 60 起。
    let first = op.catalog.s2_character(100402).unwrap();
    let next = op.catalog.s2_character(111202).unwrap();
    let mut rolls = [0, 59, 0, 58, 0, 0, 0, 0, 0, 0].into_iter();
    run.buy_shop_refresh_at(0, |_| rolls.next().unwrap())
        .unwrap();
    assert_eq!(run.shop().offers()[..2], [Some(first), Some(next)]);
    assert_eq!(run.card_pool().unwrap().remaining(first), 26);
    assert_eq!(run.card_pool().unwrap().remaining(next), 29);
}

#[test]
fn blue_ocean_adds_coins_after_the_pack_balance_is_set() {
    let op = lineup([122102, 122202], false);
    for (balance, expected) in [
        (ConceptBalance::FromPack, 11),
        (ConceptBalance::Standard, 9),
        (ConceptBalance::AddToStandard, 14),
    ] {
        let mut selection = EnvironmentSelection::new(91, 2, [113, 101, 102]).unwrap();
        let mut input = pack_input(vec![350202], vec![]);
        input.blue_ocean_result = Some(2201);
        input.concept_balance = Some(balance);
        let (run, _) = selection.choose(action(0, 0), &op, &input, |_| 0).unwrap();
        assert_eq!(run.environment().map(|env| env.selected), Some(id(113)));
        assert_eq!(run.environment().map(|env| env.id), Some(id(2201)));
        assert_eq!(run.economy().coins(), expected);
        assert_eq!(run.items().equipment().len(), 1);
    }
}
