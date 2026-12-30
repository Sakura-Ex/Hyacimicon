//! 合成目录验证装配和实际结算。编号、能量和面板仅用于区分规则来源。
use crate::common::{action, close, scenario, state, unit};
use battle_core::{
    elements::Element,
    engine::simulate,
    expression::{Expression, FieldValue},
    loadout::*,
    model::*,
    variables::VariableRegistrar,
};

const A: UnitId = UnitId(0);
const B: UnitId = UnitId(1);
const HERO: CharacterId = CharacterId::new(1).unwrap();
const CONE: LightConeId = LightConeId::new(1).unwrap();
const OUTER: RelicSetId = RelicSetId::new(1).unwrap();
const INNER: RelicSetId = RelicSetId::new(2).unwrap();

fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(A, 100.), unit(B, 90.)],
        vec![vec![unit(UnitId(2), 10.)]],
    );
    s.max_actions = 1;
    s
}

fn gain(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

fn catalog() -> Catalog {
    let mut c = Catalog::default();
    c.character(HERO, Some(BattlePath::Hunt), Element::Fire, |ctx| {
        let owner = ctx.owner();
        for id in ctx.team.keys() {
            assert!(ctx.profiles().any(|(other, _)| other == *id));
        }
        assert_eq!(ctx.roster()[owner.index()].stats.attack, 10.);
        ctx.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::Conditional {
                condition: Condition::PathIs {
                    target: Target::SelfUnit,
                    path: BattlePath::Hunt,
                },
                then_effects: vec![Effect::DynamicEnergy {
                    amount: Expression::Field {
                        field: FieldValue::PathCount(BattlePath::Hunt),
                    },
                    target: Target::SelfUnit,
                }],
                else_effects: vec![],
            }],
        ));
        Ok(())
    })
    .unwrap();
    c.light_cone(CONE, ConeTarget::Front(BattlePath::Hunt), |ctx, cone| {
        let owner = ctx.owner();
        let rank = ctx
            .mechanics
            .variables_for(owner)
            .variable("rank", f64::from(cone.superimposition))?;
        ctx.mechanics.register_trigger(Trigger::new(
            owner,
            BattleEvent::BattleStart,
            vec![Effect::DynamicEnergy {
                amount: Expression::LocalVariable { id: rank },
                target: Target::SelfUnit,
            }],
        ));
        Ok(())
    })
    .unwrap();
    c.relic_set(OUTER, RelicKind::Cavern, |ctx, set| {
        ctx.mechanics.register_trigger(Trigger::new(
            ctx.owner(),
            BattleEvent::BattleStart,
            vec![gain(
                set.active_tiers()
                    .iter()
                    .map(|&tier| f64::from(tier) * 5.)
                    .sum(),
            )],
        ));
        Ok(())
    })
    .unwrap();
    c.relic_set(INNER, RelicKind::Planar, |ctx, _| {
        ctx.mechanics.register_trigger(Trigger::new(
            ctx.owner(),
            BattleEvent::BattleStart,
            vec![gain(40.)],
        ));
        Ok(())
    })
    .unwrap();
    c
}

fn equipped(owner: UnitId, rank: u8, pieces: u8) -> Loadout {
    Loadout {
        owner,
        character: HERO,
        cone: Some(LightCone {
            id: CONE,
            superimposition: rank,
        }),
        relics: vec![
            RelicSet {
                id: INNER,
                pieces: 2,
            },
            RelicSet { id: OUTER, pieces },
        ],
    }
}

#[test]
fn actual_counts_and_ranks_drive_runtime_rules_once_per_wearer() {
    let mut s = scene();
    s.mechanics.base_attack.insert(A, 7.);
    let records = catalog()
        .install(&mut s, [equipped(B, 5, 4), equipped(A, 1, 3)])
        .unwrap();
    assert_eq!(records[&A].build().relics[0].pieces, 3);
    assert_eq!(records[&A].active_sets().count(), 2);
    assert_eq!(records[&A].build().relics[0].active_tiers(), &[2]);
    assert_eq!(records[&B].build().relics[0].active_tiers(), &[2, 4]);
    assert_eq!(s.mechanics.base_attack[&A], 7.);
    assert_eq!(s.allies[0].stats.attack, 10.);
    assert_eq!(s.mechanics.battle_profiles[&A].character, 1);
    for seed in [1, 2] {
        let r = simulate(&s, seed).unwrap();
        close(state(&r, A).energy, 53.);
        close(state(&r, B).energy, 77.);
    }
    assert!(catalog()
        .install(&mut s, [Loadout::new(A, HERO)])
        .unwrap_err()
        .contains("already configured"));
}

#[test]
fn inactive_cones_and_single_pieces_remain_visible() {
    let mut c = catalog();
    let other = CharacterId::new(2).unwrap();
    c.character(other, Some(BattlePath::Harmony), Element::Wind, |_| Ok(()))
        .unwrap();
    let mut a = equipped(A, 3, 1);
    a.character = other;
    a.relics[0].pieces = 1;
    let mut s = scene();
    let team = c.install(&mut s, [a, Loadout::new(B, HERO)]).unwrap();
    assert_eq!(team[&A].build().cone.unwrap().superimposition, 3);
    assert_eq!(team[&A].active_cone(), None);
    assert_eq!(team[&A].active_sets().count(), 0);
    assert_eq!(team[&B].build().cone, None);
    let r = simulate(&s, 3).unwrap();
    close(state(&r, A).energy, 0.);
    close(state(&r, B).energy, 1.);
}

#[test]
fn back_cone_uses_position_and_pathless_front_has_no_match() {
    let mut c = catalog();
    let other = CharacterId::new(2).unwrap();
    c.character(other, None, Element::Wind, |_| Ok(())).unwrap();
    let back = LightConeId::new(2).unwrap();
    c.light_cone(back, ConeTarget::Back, |ctx, _| {
        ctx.mechanics.register_trigger(Trigger::new(
            ctx.owner(),
            BattleEvent::BattleStart,
            vec![gain(9.)],
        ));
        Ok(())
    })
    .unwrap();
    let mut s = scene();
    s.mechanics.ally_positions = vec![
        BattlePosition::Line {
            row: BattleRow::Front,
            slot: 0,
        },
        BattlePosition::Line {
            row: BattleRow::Back,
            slot: 0,
        },
    ];
    let mut a = Loadout::new(A, other);
    a.cone = Some(LightCone {
        id: CONE,
        superimposition: 1,
    });
    let mut b = Loadout::new(B, other);
    b.cone = Some(LightCone {
        id: back,
        superimposition: 1,
    });
    let team = c.install(&mut s, [a, b]).unwrap();
    assert_eq!(team[&A].active_cone(), None);
    assert_eq!(team[&B].active_cone().unwrap().id, back);
    close(state(&simulate(&s, 4).unwrap(), B).energy, 9.);
}

#[test]
fn rejects_invalid_entries_before_installing_any_rules() {
    let mut c = catalog();
    assert!(CharacterId::new(0).is_none());
    assert!(LightConeId::new(0).is_none());
    assert!(RelicSetId::new(0).is_none());
    assert!(c
        .light_cone(CONE, ConeTarget::Back, |_, _| Ok(()))
        .unwrap_err()
        .contains("duplicate"));
    assert!(c
        .relic_set(OUTER, RelicKind::Planar, |_, _| Ok(()))
        .unwrap_err()
        .contains("duplicate"));
    let extra = RelicSetId::new(3).unwrap();
    c.relic_set(extra, RelicKind::Cavern, |_, _| Ok(()))
        .unwrap();
    let mut invalid = equipped(B, 1, 2);
    invalid.relics.push(RelicSet {
        id: extra,
        pieces: 3,
    });
    let mut duplicate = equipped(B, 1, 2);
    duplicate.relics.push(RelicSet {
        id: OUTER,
        pieces: 1,
    });
    let mut planar = equipped(B, 1, 1);
    planar.relics[0].pieces = 3;
    let mut unknown = equipped(B, 1, 1);
    unknown.relics[1].id = RelicSetId::new(4).unwrap();
    let mut cone = equipped(B, 1, 1);
    cone.cone.as_mut().unwrap().id = LightConeId::new(4).unwrap();
    let mut s = scene();
    for (build, error) in [
        (invalid, "too many"),
        (duplicate, "duplicate or empty"),
        (planar, "too many"),
        (unknown, "unknown RelicSetId"),
        (cone, "unknown LightConeId"),
        (
            Loadout::new(B, CharacterId::new(3).unwrap()),
            "unknown CharacterId",
        ),
        (equipped(B, 1, 0), "duplicate or empty"),
        (equipped(B, 0, 1), "invalid superimposition"),
        (equipped(B, 6, 1), "invalid superimposition"),
        (equipped(A, 1, 2), "duplicate loadout"),
        (equipped(UnitId(2), 1, 1), "unavailable"),
        (equipped(UnitId(99), 1, 1), "unavailable"),
    ] {
        let err = c.install(&mut s, [equipped(A, 1, 2), build]).unwrap_err();
        assert!(err.contains(error), "{err}");
        assert!(s.mechanics.battle_profiles.is_empty());
        assert!(s.mechanics.triggers.is_empty());
    }
    s.mechanics.roster_only.insert(1);
    assert!(c
        .install(&mut s, [equipped(B, 1, 2)])
        .unwrap_err()
        .contains("unavailable"));
}

#[test]
fn rollback_covers_actions_variables_profiles_and_final_binding() {
    let mut s = scene();
    let mut c = catalog();
    let extra = RelicSetId::new(3).unwrap();
    c.relic_set(extra, RelicKind::Cavern, |ctx, _| {
        ctx.add_action(action("added", vec![gain(1.)]))?;
        ctx.add_action(action("wait", vec![gain(2.)]))
    })
    .unwrap();
    let mut b = equipped(B, 1, 2);
    b.relics[1].id = extra;
    assert!(c
        .install(&mut s, [equipped(A, 1, 2), b])
        .unwrap_err()
        .contains("duplicate action wait"));
    assert_eq!(s.allies[1].actions.len(), 1);
    assert!(s.mechanics.dynamic_values.is_empty());
    assert!(s.mechanics.battle_profiles.is_empty());
    assert!(s.mechanics.triggers.is_empty());
    let bad = CharacterId::new(3).unwrap();
    c.character(bad, None, Element::Wind, |ctx| {
        ctx.mechanics.base_attack.insert(UnitId(99), 1.);
        Ok(())
    })
    .unwrap();
    let err = c.install(&mut s, [Loadout::new(A, bad)]).unwrap_err();
    assert!(err.contains("base_attack"), "{err}");
    assert!(s.mechanics.base_attack.is_empty());
    c.install(&mut s, [equipped(A, 1, 2)]).unwrap();
    close(state(&simulate(&s, 1).unwrap(), A).energy, 52.);
}

#[test]
fn identity_queries_require_the_declared_participant() {
    let mut s = scene();
    for id in [A, B, UnitId(2)] {
        s.mechanics
            .battle_profiles
            .insert(id, BattleProfile::new(7, None, Element::Fire));
    }
    s.mechanics.roster_only.insert(1);
    assert_eq!(s.participant_profile(A).unwrap().character, 7);
    for id in [B, UnitId(2), UnitId(usize::MAX)] {
        assert_eq!(s.participant_profile(id), None);
    }
    s.allies[0].id = B;
    assert_eq!(s.participant_profile(A), None);
    assert!(catalog()
        .install(&mut s, [Loadout::new(A, HERO)])
        .unwrap_err()
        .contains("scenario order"));
}

#[test]
fn callbacks_cannot_reassign_the_owner_or_overwrite_bound_variables() {
    let mut c = catalog();
    let other = CharacterId::new(2).unwrap();
    c.character(other, None, Element::Fire, |ctx| {
        let owner = ctx.owner();
        ctx.mechanics.battle_profiles.remove(&owner);
        Ok(())
    })
    .unwrap();
    let mut s = scene();
    assert!(c
        .install(&mut s, [Loadout::new(A, other)])
        .unwrap_err()
        .contains("changed loadout identity"));
    s.mechanics.variables_for(A).variable("rank", 9.).unwrap();
    let err = c.install(&mut s, [equipped(A, 1, 2)]).unwrap_err();
    assert!(err.contains("LightConeId") && err.contains("rank"), "{err}");
    assert!(s.mechanics.battle_profiles.is_empty());
    assert_eq!(s.mechanics.dynamic_values[&A][&"rank".into()], 9.);
}
