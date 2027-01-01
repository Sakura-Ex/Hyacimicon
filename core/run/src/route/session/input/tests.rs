use super::*;
use crate::route::session::{EntryRules, HitRules, PowerRules};

#[test]
fn aggregation_preserves_luck_mitigation_and_saturation() {
    let source = InvestmentBonuses {
        team_power: 12,
        front_power: 7,
        back_power: 22,
        hp: 16,
        lucky_chance: 40,
        lucky_damage: 20,
        damage_reduction: DamageReduction::from_percent(20),
        damage: 250,
        aha_damage: 30,
        entry: EntryRules {
            full_lucky_damage: 35,
            ..Default::default()
        },
        hit: HitRules {
            delay_av: 40,
            delayed_damage: 12,
            ..Default::default()
        },
        power: PowerRules {
            leader_power: 13,
            ..Default::default()
        },
        ..Default::default()
    };
    let (fixed, rules) = split_bonuses(source);
    let member = fixed.saturating_add(MemberBonuses {
        damage_reduction: DamageReduction::from_percent(10),
        lucky_chance: 50,
        lucky_damage: 15,
        power: 11,
        power_basis_points: 50,
        ..MemberBonuses::ZERO
    });
    assert_eq!(
        (member.front_power, member.back_power, member.hp),
        (7, 22, 16)
    );
    assert_eq!((member.power, member.power_basis_points), (23, 50));
    assert_eq!(rules.power_at(100., true), 13);
    assert_eq!(rules.aha_damage, 30);
    assert_eq!(
        rules
            .effective_reduction(member, DamageReduction::ZERO)
            .percent(),
        28.
    );
    assert_eq!(rules.lucky_damage_on_entry(member, 9.), 35);
    assert_eq!(rules.lucky_damage_on_entry(member, 10.), 70);
    assert_eq!(member.damage + u32::from(rules.damage_at(39.)), 250);
    assert_eq!(member.damage + u32::from(rules.damage_at(40.)), 255);
}

#[test]
fn incomplete_catalog_is_a_typed_input_error_and_preserves_attempt() {
    let mut run = crate::tests::state();
    crate::tests::place_front(&mut run);
    let mut session = MatchSession::new(run, crate::route::RouteProgress::default()).unwrap();
    let id = session.start_battle(|| 123).unwrap().id;
    assert_eq!(
        session.battle_input(id).unwrap_err(),
        BattleInputError::MissingRole { field: 0 }
    );
    assert_eq!(session.require_attempt(id), Ok(()));
}
