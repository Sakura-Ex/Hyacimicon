//! 同一技能槽的选招、查询和结算。队列占位由实际请求持有。
use crate::common::*;
use battle_core::{
    engine::simulate,
    expression::{Expression as E, SkillProperty, SkillSelector},
    model::*,
};

const OWNER: UnitId = UnitId(0);
const SELF: Target = Target::SelfUnit;

fn base() -> Scenario {
    let mut s = scenario(vec![unit(OWNER, 200.)], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 51.;
    s.ally_skill_points.initial = 4;
    s.allies[0].initial_energy = 50.;
    s
}

fn put(key: &str, value: E) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value,
        target: SELF,
    }
}

fn check(key: &str, condition: Condition) -> Effect {
    let flag = |value| put(key, E::Constant { value });
    Effect::Conditional {
        condition,
        then_effects: vec![flag(1.)],
        else_effects: vec![flag(0.)],
    }
}

fn at_start(s: &mut Scenario, effects: Vec<Effect>) {
    s.mechanics
        .register_trigger(Trigger::new(OWNER, BattleEvent::BattleStart, effects));
}

fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target: SELF,
    }
}

fn skill_scene() -> Scenario {
    let mut s = base();
    let skill = |id: &str, amount, sp_cost, energy_cost| Action {
        kind: ActionKind::Skill,
        sp_cost,
        energy_cost,
        ..action(id, vec![damage(amount, Target::AbilityTarget)])
    };
    s.allies[0].actions = vec![skill("base", 10., 3, 17.), skill("alternate", 20., 2, 11.)];
    let rule = |modifier: &str, replacement: Option<&str>, sp_cost, energy_cost| SkillOverride {
        modifier: modifier.into(),
        slot: "base".into(),
        replacement: replacement.map(str::to_owned),
        sp_cost,
        energy_cost,
    };
    s.mechanics.skill_overrides.insert(
        OWNER,
        vec![
            rule("form", Some("alternate"), None, None),
            rule("outer", None, Some(1), Some(9.)),
            rule("inner", None, Some(0), None),
        ],
    );
    for id in ["form", "outer", "inner"] {
        war_buff(&mut s, id, &[]);
    }
    s
}

#[test]
fn selection_quote_and_payment_restore_each_field_independently() {
    for (rollback, slot, damage, points, energy) in [
        (0, 1., 20., 0, 9.),
        (1, 1., 20., 1, 9.),
        (2, 1., 20., 2, 11.),
        (3, 0., 10., 3, 17.),
    ] {
        let mut s = skill_scene();
        let mut effects = vec![
            war_buff(&mut s, "form", &[]),
            war_buff(&mut s, "outer", &[]),
            war_buff(&mut s, "inner", &[]),
        ];
        effects.extend(
            ["inner", "outer", "form"]
                .into_iter()
                .take(rollback)
                .map(remove),
        );
        for (key, property) in [
            ("slot", SkillProperty::SlotIndex),
            ("sp", SkillProperty::SkillPointCost),
            ("energy", SkillProperty::EnergyCost),
        ] {
            effects.push(put(
                key,
                E::TargetSkillProperty {
                    target: SELF,
                    skill: SkillSelector::Named("base".into()),
                    property,
                },
            ));
        }
        at_start(&mut s, effects);
        let r = simulate(&s, 11).unwrap();
        let owner = state(&r, OWNER);
        for (key, expected) in [
            ("slot", slot),
            ("sp", f64::from(points)),
            ("energy", energy),
        ] {
            close(owner.dynamic_values[&key.into()], expected);
        }
        close(state(&r, UnitId(1)).hp, 1000. - damage);
        close(owner.energy, 50. - energy);
        assert_eq!(r.ally_skill_points, 4 - points);
    }
}

#[test]
fn malformed_slots_and_ambiguous_chains_fail_at_setup() {
    for (slot, replacement) in [("unknown", "base"), ("base", "base"), ("alternate", "base")] {
        let mut s = skill_scene();
        let rule = &mut s.mechanics.skill_overrides.get_mut(&OWNER).unwrap()[1];
        rule.slot = slot.into();
        rule.replacement = Some(replacement.into());
        assert!(simulate(&s, 0).unwrap_err().contains("skill override"));
    }
}

fn charge(value: f64) -> Effect {
    Effect::UltimateResource {
        target: SELF,
        amount: E::Constant { value },
    }
}
fn queue() -> Effect {
    Effect::Request {
        target: SELF,
        action: Some("release".into()),
        kind: RequestKind::Ultimate,
    }
}
fn charged() -> Scenario {
    let mut s = base();
    s.max_av = 10.;
    s.allies[0].actions.push(Action {
        kind: ActionKind::Ultimate,
        sp_cost: 1,
        ..action("release", vec![damage(30., Target::AbilityTarget)])
    });
    s.mechanics.trigger_only_ultimates.insert(OWNER);
    s.mechanics.resources.insert(
        OWNER,
        ResourceDefinition {
            threshold: 6.,
            ..ResourceDefinition::paid(5., 8., 4.)
        },
    );
    s
}

#[test]
fn independent_charge_and_cancellation_preserve_the_normal_energy_stream() {
    let mut s = charged();
    let ready = || Condition::UltimateChargeReady { target: SELF };
    let queued = || Condition::UltimateQueued { target: SELF };
    for (event, key) in [
        (BattleEvent::EnergyChanged, "energy"),
        (BattleEvent::InsertActionAbort, "aborts"),
    ] {
        s.mechanics
            .dynamic_values
            .entry(OWNER)
            .or_default()
            .insert(key.into(), 0.);
        s.mechanics.register_trigger(Trigger {
            subject: Some(OWNER.into()),
            ..Trigger::new(
                OWNER,
                event,
                vec![put(
                    key,
                    E::Add {
                        left: E::Variable { key: key.into() }.into(),
                        right: E::Constant { value: 1. }.into(),
                    },
                )],
            )
        });
    }
    at_start(
        &mut s,
        vec![
            queue(),
            check("short", ready()),
            check("rejected", queued()),
            charge(1.),
            check("enough", ready()),
            queue(),
            queue(),
            check("locked", queued()),
            Effect::CancelUltimate { target: SELF },
            Effect::CancelUltimate { target: SELF },
            check("released", queued()),
            Effect::Energy {
                target: SELF,
                amount: 7.,
            },
            queue(),
        ],
    );
    let r = simulate(&s, 2).unwrap();
    let owner = state(&r, OWNER);
    for key in ["short", "rejected", "released"] {
        close(owner.dynamic_values[&key.into()], 0.);
    }
    for key in ["aborts", "energy", "enough", "locked"] {
        close(owner.dynamic_values[&key.into()], 1.);
    }
    assert_eq!(owner.ultimate_resource, Some(2.));
    close(owner.energy, 57.);
    close(state(&r, UnitId(1)).hp, 970.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn interrupted_request_releases_before_its_abort_listener_runs() {
    let mut s = charged();
    at_start(&mut s, vec![charge(1.), queue(), charge(-1.)]);
    s.mechanics.register_trigger(Trigger {
        subject: Some(OWNER.into()),
        uses: 1,
        ..Trigger::new(
            OWNER,
            BattleEvent::InsertActionAbort,
            vec![
                check("occupied", Condition::UltimateQueued { target: SELF }),
                charge(1.),
                queue(),
            ],
        )
    });
    let r = simulate(&s, 7).unwrap();
    let owner = state(&r, OWNER);
    close(owner.dynamic_values[&"occupied".into()], 0.);
    assert_eq!(owner.ultimate_resource, Some(2.));
    close(state(&r, UnitId(1)).hp, 970.);
    assert_eq!(r.ally_skill_points, 3);
}

#[test]
fn a_named_request_binds_the_form_at_registration_and_rechecks_it_at_delivery() {
    for reverted in [false, true] {
        let mut s = charged();
        s.allies[0].actions.push(Action {
            kind: ActionKind::Ultimate,
            sp_cost: 2,
            ..action("empowered", vec![damage(40., Target::AbilityTarget)])
        });
        s.mechanics.skill_overrides.insert(
            OWNER,
            vec![SkillOverride {
                modifier: "form".into(),
                slot: "release".into(),
                replacement: Some("empowered".into()),
                sp_cost: Some(1),
                energy_cost: None,
            }],
        );
        let mut effects = vec![war_buff(&mut s, "form", &[]), charge(1.), queue()];
        if reverted {
            effects.push(remove("form"));
        }
        at_start(&mut s, effects);
        let r = simulate(&s, 5).unwrap();
        assert_eq!(
            state(&r, OWNER).ultimate_resource,
            Some(if reverted { 6. } else { 2. })
        );
        close(state(&r, UnitId(1)).hp, if reverted { 1000. } else { 960. });
        assert_eq!(r.ally_skill_points, if reverted { 4 } else { 3 });
    }
}

#[test]
fn ultimate_cost_and_dynamic_payment_are_exclusive_at_setup() {
    use battle_core::engine::BattleSession;
    let mut s = charged();
    s.mechanics
        .dynamic_values
        .entry(OWNER)
        .or_default()
        .insert("balance".into(), 6.);
    let mut rule = ResourceDefinition {
        initial: 0.,
        dynamic_key: Some("balance".into()),
        ..s.mechanics.resources[&OWNER].clone()
    };
    s.mechanics.resources.insert(OWNER, rule.clone());
    assert!(
        matches!(BattleSession::new(&s,1),Err(e) if e.contains("cost")&&e.contains("dynamic_key"))
    );
    rule.cost = None;
    for invalid in [
        ResourceDefinition {
            initial: 1.,
            ..rule.clone()
        },
        ResourceDefinition {
            dynamic_key: Some("absent".into()),
            ..rule.clone()
        },
    ] {
        s.mechanics.resources.insert(OWNER, invalid);
        assert!(BattleSession::new(&s, 1).is_err());
    }
    s.mechanics.resources.insert(OWNER, rule);
    s.allies[0]
        .actions
        .last_mut()
        .unwrap()
        .effects
        .insert(0, charge(-4.));
    at_start(&mut s, vec![queue()]);
    let r = simulate(&s, 1).unwrap();
    let u = state(&r, OWNER);
    assert_eq!(u.ultimate_resource, Some(2.));
    close(u.dynamic_values[&"balance".into()], 2.);
    close(state(&r, UnitId(1)).hp, 970.);
}
