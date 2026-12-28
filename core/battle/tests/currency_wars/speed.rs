use crate::common::*;
use battle_core::{
    engine::simulate, expression::Expression as E, mechanics::attributes::Attribute, model::*,
    modifiers::*,
};

const HERO: UnitId = UnitId(0);

fn setup(extra: Option<Unit>) -> Scenario {
    let mut hero = unit(HERO, 135.0);
    hero.actions = vec![action("strike", vec![damage(100.0, Target::AllEnemies)])];
    let allies: Vec<_> = std::iter::once(hero).chain(extra).collect();
    let enemy = unit(UnitId(allies.len()), 1.0);
    let mut s = scenario(allies, vec![vec![enemy]]);
    s.max_actions = 1;
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.base_speed.insert(HERO, 100.0);
    s
}

fn change(s: &mut Scenario, property: Property, value: f64) -> Effect {
    let effect = war_buff(s, "change", &[]);
    s.mechanics
        .modifier_definitions
        .get_mut("change")
        .unwrap()
        .properties
        .push(PropertyChange {
            property,
            value: E::Constant { value },
        });
    effect
}

#[test]
fn boots_stack_from_base_speed_before_hit_and_propeller_uses_current_row() {
    for (row, expected) in [
        (BattleRow::Front, 128.0 + 130.0),
        (BattleRow::Back, 114.0 + 115.0),
    ] {
        let mut s = setup(None);
        s.mechanics.currency_wars[0].row = row;
        s.max_actions = 2;
        s.add_anti_gravity_boots(HERO).unwrap();
        s.add_light_speed_propeller(HERO).unwrap();
        let result = simulate(&s, 1).unwrap();
        close(state(&result, HERO).speed, 159.0);
        close(result.elapsed_av, 10000.0 / 135.0 + 10000.0 / 147.0);
        close(state(&result, UnitId(1)).hp, 1000.0 - expected);
    }
}

#[test]
fn same_action_crosses_and_loses_steps_including_extra_speed() {
    let mut s = setup(None);
    s.add_light_speed_propeller(HERO).unwrap();
    let gain = change(&mut s, Property::snapshot(Attribute::Speed), 14.99);
    let hit = damage(100.0, Target::AllEnemies);
    s.allies[0].actions[0].effects = vec![
        hit.clone(),
        gain.clone(),
        hit.clone(),
        gain,
        hit.clone(),
        Effect::Speed {
            value: 100.0,
            target: Target::SelfUnit,
        },
        hit.clone(),
        Effect::RemoveModifier {
            id: "change".into(),
            target: Target::SelfUnit,
            from_any_source: false,
        },
        hit,
    ];
    let result = simulate(&s, 1).unwrap();
    close(state(&result, HERO).speed, 100.0);
    close(
        state(&result, UnitId(1)).hp,
        1000.0 - 126.0 - 128.0 - 132.0 - 124.0 - 120.0,
    );
}

#[test]
fn mid_wait_buff_preserves_distance_and_expiry_restores_speed() {
    let mut s = setup(None);
    s.max_av = 200.0;
    s.mechanics.cycles = vec![40.0, 160.0];
    s.add_light_speed_propeller(HERO).unwrap();
    let gain = change(&mut s, Property::Bonus(Attribute::Speed), 65.0);
    s.mechanics
        .modifier_definitions
        .get_mut("change")
        .unwrap()
        .lifetime = Some(Lifetime {
        event: BattleEvent::TurnStart,
        unit: TickUnit::Owner,
        ticks: 1,
    });
    s.mechanics.triggers.push(Trigger {
        owner: HERO.into(),
        event: BattleEvent::CycleEnd,
        subject: None,
        action: None,
        uses: 1,
        effects: vec![gain],
        expires_on: None,
        duration: 0,
    });
    let r = simulate(&s, 1).unwrap();
    close(r.elapsed_av, 40.0 + 4600.0 / 200.0);
    close(state(&r, HERO).speed, 135.0);
    close(state(&r, UnitId(1)).hp, 874.0);
}

#[test]
fn inserted_actions_do_not_stack_boots() {
    let mut s = setup(None);
    s.max_actions = 4;
    s.add_anti_gravity_boots(HERO).unwrap();
    s.add_light_speed_propeller(HERO).unwrap();
    for (id, kind) in [
        ("ult", ActionKind::Ultimate),
        ("follow", ActionKind::FollowUp),
    ] {
        s.allies[0].actions.push(Action {
            kind,
            energy_cost: if kind == ActionKind::Ultimate {
                20.0
            } else {
                0.0
            },
            ..action(id, vec![damage(100.0, Target::AllEnemies)])
        });
    }
    let mut effects = vec![Effect::Energy {
        amount: 20.0,
        target: Target::SelfUnit,
    }];
    for (kind, id) in [
        (RequestKind::Ultimate, "ult"),
        (RequestKind::ExtraTurn, "strike"),
        (RequestKind::FollowUp, "follow"),
    ] {
        effects.push(Effect::Request {
            kind,
            action: Some(id.into()),
            target: Target::SelfUnit,
        });
    }
    s.mechanics.triggers.push(Trigger {
        owner: HERO.into(),
        subject: Some(HERO.into()),
        event: BattleEvent::TurnStart,
        uses: 1,
        action: None,
        effects,
        expires_on: None,
        duration: 0,
    });
    let r = simulate(&s, 7).unwrap();
    close(r.elapsed_av, 10000.0 / 135.0);
    close(state(&r, HERO).speed, 147.0);
    close(state(&r, UnitId(1)).hp, 1000.0 - 4.0 * 128.0);
}

#[test]
fn summon_keeps_its_axis_and_hits_with_owners_strength() {
    let mut s = setup(None);
    s.max_actions = 2;
    s.add_anti_gravity_boots(HERO).unwrap();
    s.add_light_speed_propeller(HERO).unwrap();
    s.mechanics.traditional_summons.push(TraditionalSummon {
        id: "summon".into(),
        owner: HERO,
        speed: 100.0,
        action: Action {
            kind: ActionKind::FollowUp,
            ..action("summon_hit", vec![damage(100.0, Target::AllEnemies)])
        },
    });
    let r = simulate(&s, 7).unwrap();
    close(r.elapsed_av, 100.0);
    close(state(&r, HERO).speed, 147.0);
    close(r.summon_axes[0].speed, 100.0);
    close(state(&r, UnitId(1)).hp, 1000.0 - 2.0 * 128.0);
}

#[test]
fn live_speed_tracks_another_units_basic_speed_while_a_snapshot_stays_fixed() {
    let mut s = setup(Some(unit(UnitId(1), 100.0)));
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    let mut share = change(&mut s, Property::conversion(Attribute::Speed), 0.0);
    let definition = s.mechanics.modifier_definitions.get_mut("change").unwrap();
    let value = E::Multiply {
        left: Box::new(E::attribute(Attribute::Speed)),
        right: Box::new(E::Constant { value: 0.16 }),
    };
    definition.properties[0].value = value.clone();
    definition.properties.push(PropertyChange {
        property: Property::snapshot(Attribute::Speed),
        value,
    });
    if let Effect::AddModifier { target, .. } = &mut share {
        *target = Target::AllAllies;
    }
    s.allies[0].actions[0].effects = vec![
        share,
        Effect::Speed {
            value: 150.0,
            target: Target::SelfUnit,
        },
    ];
    let r = simulate(&s, 7).unwrap();
    close(
        state(&r, UnitId(1)).speed,
        100.0 + 135.0 * 0.16 + 150.0 * 0.16,
    );
    close(state(&r, HERO).speed, 150.0 + 135.0 * 0.16 + 150.0 * 0.16);
}

#[test]
fn removing_one_source_preserves_other_speed_and_strength() {
    let mut s = setup(Some(unit(UnitId(1), 160.0)));
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.add_light_speed_propeller(HERO).unwrap();
    let mut buff = change(&mut s, Property::Bonus(Attribute::Speed), 10.0);
    if let Effect::AddModifier { target, .. } = &mut buff {
        *target = Target::AllAllies;
    }
    s.allies[1].actions = vec![action("give", vec![buff.clone()])];
    let hit = damage(100.0, Target::AllEnemies);
    s.allies[0].actions[0].effects = vec![
        buff,
        hit.clone(),
        Effect::RemoveModifier {
            id: "change".into(),
            target: Target::SelfUnit,
            from_any_source: false,
        },
        hit,
    ];
    s.max_actions = 2;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, HERO).speed, 145.0);
    close(state(&r, UnitId(2)).hp, 1000.0 - 130.0 - 128.0);
}

#[test]
fn rejects_missing_base_and_nonpositive_modified_speed() {
    let mut s = setup(None);
    s.mechanics.base_speed.clear();
    assert!(s.add_anti_gravity_boots(HERO).is_err());
    assert!(s.mechanics.triggers.is_empty());
    let gain = change(&mut s, Property::SpeedAddedRatio, 0.12);
    s.allies[0].actions[0].effects = vec![gain];
    assert!(simulate(&s, 1).unwrap_err().contains("base_speed"));
    let slow = change(&mut s, Property::Bonus(Attribute::Speed), -135.0);
    s.allies[0].actions[0].effects = vec![slow];
    assert!(simulate(&s, 1).unwrap_err().contains("modified speed"));
}

#[test]
fn speed_equipment_counts_copies_separately_for_each_wearer() {
    let partner = UnitId(1);
    let mut s = setup(Some(unit(partner, 120.)));
    s.allies[1].actions = s.allies[0].actions.clone();
    s.mechanics.currency_wars.push(CurrencyWarsPanel::default());
    s.mechanics.base_speed.insert(partner, 100.);
    s.max_actions = 2;
    for owner in [HERO, partner, HERO] {
        s.add_anti_gravity_boots(owner).unwrap();
        s.add_light_speed_propeller(owner).unwrap();
    }
    let r = simulate(&s, 42).unwrap();
    for (id, copies, speed) in [(HERO, 2, 159.), (partner, 1, 132.)] {
        let u = state(&r, id);
        close(u.speed, speed);
        for item in ["cw/items-009", "cw/items-015"] {
            let m = u.modifiers.iter().find(|m| m.id == item).unwrap();
            assert_eq!(m.source, EventId::Unit(id));
            assert_eq!(m.stacks, copies);
        }
    }
    // 两件螺旋桨各按 15 档计，另一人一件按 13 档计。
    close(state(&r, UnitId(2)).hp, 1000. - 160. - 126.);
}
