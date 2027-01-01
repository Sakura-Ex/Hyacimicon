use super::{OperationKind, State};
use crate::{MatchSession, Unit, items::Consumable, route::RouteProgress, simulation::s2_fixture};
use serde_json::{Value, json};

#[test]
fn grouped_commands_round_trip_the_version_33_wire_format_and_reject_missing_ids() {
    let mut run = s2_fixture();
    let [a, removed, b] = [0, 1, 2].map(|ordinal| {
        run.insert_unit(Unit {
            character: run.catalog().character_id(1, ordinal),
            stars: 1,
        })
    });
    run.remove_unit(removed);
    run.grant_consumable(Consumable::AhaFurnace);
    run.grant_consumable(Consumable::PrivilegeCard);
    let [furnace, card] = [0, 1].map(|i| run.items().consumables()[i].id.number());
    let piece = run.add_aha_equipment(350201).unwrap().number();
    let game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let state = State::Playing(Box::new(game));
    let [a, b] = [a, b].map(|id| id.number());

    // 固定旧版 JSON 形状，覆盖每种指令和冶金炉的两种目标。
    let commands = json!([
        {"Buy": 2}, "BuyXp", "RefreshShop", {"LockShop": true}, "BuyAha",
        "OpenTrailblaze", {"BuyTrailblaze": 1}, "CloseTrailblaze", {"BuyJade": 1}, "RefreshJade",
        {"Swap":[{"Field":2},{"Overflow":3}]}, {"Sell":b},
        {"SacrificeToPhainon":{"owner":a,"source":b}},
        {"ChooseDancePartners":{"first":b,"second":a}},
        {"ChooseRanger":{"target":a}}, {"ChooseImbibitorTrait":0},
        {"ChooseMentor":{"student":a,"mentor":b}},
        {"SellEquipment":3}, {"CombineInBag":[4,7]}, {"Equip":{"instance":4,"unit":b}},
        {"UseProjector":{"kind":"Perfect","target":a}}, {"UseWrench":b},
        {"UseFurnace":{"BagEquipment":1}}, {"UseFurnace":{"Character":b}},
        {"UseLuckyToken":a}, {"UsePrivilege":{"card":card,"instance":6}},
        {"ViewBox":{"Bench":3}}, {"ChooseBox":[{"Bench":3},2]},
        {"EquipAha":piece}, {"EquipAhaOnCharacter":{"instance":piece,"unit":b}},
        {"UseAhaWrench":card}, {"UseAhaPrivilege":{"card":card,"target":piece}},
        {"ViewAhaFurnace":{"furnace":furnace,"target":piece}},
        {"UseAhaFurnace":{"furnace":furnace,"target":piece,"choice":2}}
    ]);
    let decode = |value: &Value| serde_json::from_value::<OperationKind>(value.clone()).unwrap();
    for value in commands.as_array().unwrap() {
        let kind = decode(value);
        let op = kind
            .bind(&state)
            .unwrap_or_else(|| panic!("cannot bind {kind:?}"));
        let recorded = OperationKind::capture(&op, &state).unwrap();
        assert_eq!(serde_json::to_value(recorded).unwrap(), *value);
    }

    for invalid in [
        json!({"ChooseMentor":{"student":a,"mentor":removed.number()}}),
        json!({"UseFurnace":{"Character":usize::MAX}}),
        json!({"ChooseImbibitorTrait":usize::MAX}),
        json!({"EquipAhaOnCharacter":{"instance":u32::MAX,"unit":b}}),
        json!({"UseAhaPrivilege":{"card":u32::MAX,"target":piece}}),
    ] {
        assert_eq!(decode(&invalid).bind(&state), None, "{invalid}");
    }
}

#[test]
fn replay_binds_every_character_in_nested_battle_drops() {
    use crate::{
        Position,
        items::{CrystalDrop, CrystalQuality, CrystalReward as R},
        route::{
            NodeResult,
            session::{Action, ActionResult, BattleReport},
        },
        simulation::Operation,
    };
    let mut run = s2_fixture();
    let character = run.catalog().character_id(1, 0);
    let role = run.catalog().s2_role(character).unwrap();
    let unit = run.insert_unit(Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(unit)).unwrap();
    let mut game = MatchSession::new(run, RouteProgress::default())
        .unwrap()
        .into_decisions(|_| 0);
    let ActionResult::Battle(start) = game
        .step(game.decision().0, Action::Start { seed: 24 }, |_| 0)
        .unwrap()
    else {
        panic!()
    };
    let state = State::Playing(Box::new(game));
    let op = Operation::Finish {
        attempt: start.id,
        result: NodeResult::Win,
        progress: 100.0,
        report: BattleReport::default(),
        drops: vec![CrystalDrop {
            quality: CrystalQuality::Gold,
            contents: Box::new([
                R::Coins(3),
                R::Crystal(CrystalDrop {
                    quality: CrystalQuality::Blue,
                    contents: Box::new([
                        R::Character(character),
                        R::SpotlightCredits {
                            changes: 2,
                            refreshes: 3,
                        },
                    ]),
                }),
            ]),
        }],
    };
    let record = OperationKind::capture(&op, &state).unwrap();
    let mut json = serde_json::to_value(&record).unwrap();
    assert_eq!(
        serde_json::from_value::<OperationKind>(json.clone())
            .unwrap()
            .bind(&state),
        Some(op)
    );
    let inner =
        &mut json["Finish"]["drops"][0]["contents"][1]["Crystal"]["contents"][0]["Character"];
    assert_eq!(*inner, role);
    *inner = json!(u32::MAX);
    assert_eq!(
        serde_json::from_value::<OperationKind>(json)
            .unwrap()
            .bind(&state),
        None
    );
}
