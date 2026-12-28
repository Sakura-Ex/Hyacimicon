//! 自动选招、目标评分与手动操作共用同一个合成场景。
mod enemy;
use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Operation},
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

fn line(row: BattleRow, slot: usize) -> BattlePosition {
    BattlePosition::Line { row, slot }
}

fn aid_scene() -> Scenario {
    let mut actor = unit(UnitId(0), 100.);
    actor.actions = vec![
        Action {
            kind: ActionKind::Skill,
            ..action(
                "aid",
                vec![Effect::Energy {
                    target: Target::AbilityTarget,
                    amount: 10.,
                }],
            )
        },
        action("basic", vec![damage(10., Target::AbilityTarget)]),
    ];
    let mut s = scenario(
        vec![actor, unit(UnitId(1), 1.), unit(UnitId(2), 1.)],
        vec![vec![unit(UnitId(3), 1.)]],
    );
    s.max_actions = 1;
    s.mechanics.ally_positions = vec![
        line(BattleRow::Front, 0),
        line(BattleRow::Front, 1),
        line(BattleRow::Back, 0),
    ];
    s.mechanics
        .ally_target_actions
        .insert(UnitId(0), ["aid".into()].into());
    s
}

fn turn(session: &mut BattleSession<'_>) -> (u64, Vec<Operation>) {
    loop {
        let BattleStep::Decision(d) = session.advance().unwrap() else {
            panic!("missing turn");
        };
        let id = d.id;
        if d.point == DecisionPoint::NormalTurn {
            return (id, d.legal.to_vec());
        }
        assert_eq!(d.point, DecisionPoint::Insert);
        session.submit(id, None).unwrap();
    }
}

#[test]
fn row_heal_checks_only_selectable_units_and_preserves_manual_targets() {
    let mut s = aid_scene();
    s.allies[1].initial_hp = 10.;
    s.allies[2].initial_hp = 501.;
    s.mechanics.auto_healing.insert(
        UnitId(0),
        [(
            "aid".into(),
            AutoHeal::AtMostOnRow {
                row: BattleRow::Back,
                limit: 0.5,
            },
        )]
        .into(),
    );
    let enemy_hp = |s: &Scenario| state(&simulate(s, 42).unwrap(), UnitId(3)).hp;
    close(enemy_hp(&s), 990.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut session);
    assert_eq!(ops.len(), 2);
    assert_eq!(
        session.legal_primary_targets(id, &ops[0]).unwrap(),
        [UnitId(0), UnitId(1), UnitId(2)]
    );
    session
        .submit_targeted(id, ops[0].clone(), UnitId(2))
        .unwrap();
    s.allies[2].initial_hp = 500.;
    close(enemy_hp(&s), 1000.);
    let mut hidden = s.clone();
    let hide = restrict_turn(
        &mut hidden,
        "hidden",
        Permission::Target,
        Target::SelfUnit,
        None,
    );
    hidden.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![hide],
    ));
    close(enemy_hp(&hidden), 990.);
    s.mechanics.ally_positions[2] = BattlePosition::Support;
    close(enemy_hp(&s), 990.);
    s.mechanics
        .auto_healing
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("aid".into(), AutoHeal::AtMost(0.5));
    close(enemy_hp(&s), 1000.);
}

#[test]
fn ally_scores_use_live_attributes_and_leave_the_manual_order_unchanged() {
    for (attribute, chosen) in [
        (AllyScoreAttribute::Speed, UnitId(2)),
        (AllyScoreAttribute::FrontPower, UnitId(1)),
    ] {
        let mut s = aid_scene();
        s.mechanics.ally_positions.clear();
        s.allies[2].stats.speed = 4.;
        s.allies[if chosen == UnitId(1) { 2 } else { 1 }]
            .stats
            .attack = 20.;
        s.mechanics.currency_wars = vec![CurrencyWarsPanel::default(); 3];
        let boost = war_buff(
            &mut s,
            "boost",
            &[(
                battle_core::modifiers::CurrencyWarsProperty::FrontStrengthBonus,
                1.,
            )],
        );
        s.mechanics.register_trigger(Trigger::new(
            UnitId(1),
            BattleEvent::BattleStart,
            vec![boost],
        ));
        s.mechanics.ally_target_weights.insert(
            UnitId(0),
            [("aid".into(), [(UnitId(1), 1.), (UnitId(2), 1.)].into())].into(),
        );
        let rule = automatic(&mut s, "aid");
        rule.score_attribute = Some(attribute);
        let result = simulate(&s, 42).unwrap();
        close(state(&result, chosen).energy, 10.);
        let mut session = BattleSession::new(&s, 42).unwrap();
        let (id, ops) = turn(&mut session);
        assert_eq!(
            session.legal_primary_targets(id, &ops[0]).unwrap(),
            [UnitId(0), UnitId(1), UnitId(2)]
        );
        session
            .submit_targeted(id, ops[0].clone(), UnitId(0))
            .unwrap();
        let BattleStep::Finished(result) = session.advance().unwrap() else {
            panic!("missing manual result");
        };
        close(state(result, UnitId(0)).energy, 10.);
    }
}

fn automatic<'a>(s: &'a mut Scenario, action: &str) -> &'a mut AutoActionRule {
    s.mechanics
        .automatic_actions
        .entry(UnitId(0))
        .or_default()
        .entry(action.into())
        .or_default()
}

#[test]
fn group_selection_can_scale_scores_by_front_power() {
    let mut s = aid_scene();
    s.mechanics.ally_positions.clear();
    s.mechanics.currency_wars = vec![CurrencyWarsPanel::default(); 3];
    s.mechanics.currency_wars[2].front.base = 200.;
    s.mechanics
        .target_scores
        .insert(UnitId(0), [(UnitId(1), 3.), (UnitId(2), 2.)].into());
    let selection = TargetSelection {
        order: TargetOrder::HighestFrontPowerScore,
        count: Some(1),
        ..TargetSelection::new(TargetSide::Friendly)
    };
    s.allies[0].actions[0].effects = vec![Effect::WithTargets {
        selection,
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 3.,
        }],
    }];
    close(state(&simulate(&s, 1).unwrap(), UnitId(2)).energy, 3.);
}

#[test]
fn ally_ties_can_follow_current_slots_without_changing_legacy_ties() {
    let mut s = aid_scene();
    s.mechanics.ally_positions[2] = line(BattleRow::Front, 2);
    s.allies[1].stats.attack = 900.;
    s.mechanics.ally_target_weights.insert(
        UnitId(0),
        [("aid".into(), [(UnitId(1), 10.), (UnitId(2), 10.)].into())].into(),
    );
    let chosen = |s: &Scenario, i| close(state(&simulate(s, 7).unwrap(), UnitId(i)).energy, 10.);
    chosen(&s, 1);
    automatic(&mut s, "aid").formation_ties = true;
    chosen(&s, 2);
    s.mechanics.ally_positions.swap(1, 2);
    chosen(&s, 1);
    s.mechanics.ally_positions[1] = line(BattleRow::Back, 2);
    chosen(&s, 2);
    s.mechanics.ally_target_weights.clear();
    chosen(&s, 0);
}

#[test]
fn enemy_health_ties_use_the_replacement_slot_only_when_requested() {
    let mut actor = unit(UnitId(0), 100.);
    actor.actions = vec![action("strike", vec![damage(100., Target::AbilityTarget)])];
    let mut s = scenario(
        vec![actor],
        vec![vec![
            unit(UnitId(1), 1.),
            unit(UnitId(2), 1.),
            unit(UnitId(3), 1.),
        ]],
    );
    s.waves[0][0].initial_hp = 100.;
    s.mechanics.queue_capacity = Some(2);
    s.max_actions = 2;
    let legacy = simulate(&s, 42).unwrap();
    close(state(&legacy, UnitId(2)).hp, 900.);
    automatic(&mut s, "strike").formation_ties = true;
    let result = simulate(&s, 42).unwrap();
    close(state(&result, UnitId(2)).hp, 1000.);
    close(state(&result, UnitId(3)).hp, 900.);
}

#[test]
fn ally_gate_checks_only_eligible_scores_and_keeps_manual_choices() {
    let mut s = aid_scene();
    s.mechanics.ally_action_rules.insert(
        UnitId(0),
        [(
            "aid".into(),
            AllyActionRule {
                front_only: true,
                other_character: true,
                needs_energy: true,
                ..Default::default()
            },
        )]
        .into(),
    );
    s.mechanics.ally_target_weights.insert(
        UnitId(0),
        [(
            "aid".into(),
            [(UnitId(0), 100.), (UnitId(1), 5.), (UnitId(2), 100.)].into(),
        )]
        .into(),
    );
    automatic(&mut s, "aid").minimum_score = Some(6);
    close(state(&simulate(&s, 42).unwrap(), UnitId(3)).hp, 990.);
    automatic(&mut s, "aid").minimum_score = Some(5);
    close(state(&simulate(&s, 42).unwrap(), UnitId(1)).energy, 10.);
    s.allies[1].initial_energy = 100.;
    close(state(&simulate(&s, 42).unwrap(), UnitId(3)).hp, 990.);
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut session);
    assert_eq!(
        session.legal_primary_targets(id, &ops[0]).unwrap(),
        [UnitId(1)]
    );
    for invalid in [UnitId(0), UnitId(2)] {
        let msg = session
            .submit_targeted(id, ops[0].clone(), invalid)
            .unwrap_err();
        assert!(msg.contains("ally"), "{msg}");
    }
    session
        .submit_targeted(id, ops[0].clone(), UnitId(1))
        .unwrap();
}

#[test]
fn ally_gate_counts_only_modifiers_from_the_caster_and_does_not_draw() {
    let mut s = aid_scene();
    s.mechanics.ally_preferences.insert(
        UnitId(0),
        [(
            "aid".into(),
            AllyPreference {
                weights: [(UnitId(1), 2.), (UnitId(2), 2.)].into(),
                promoted: None,
                random_bonus: Some(100.),
            },
        )]
        .into(),
    );
    s.mechanics.ally_action_rules.insert(
        UnitId(0),
        [(
            "aid".into(),
            AllyActionRule {
                other_character: true,
                score_modifiers: vec![("token".into(), 1., 2.)],
                ..Default::default()
            },
        )]
        .into(),
    );
    automatic(&mut s, "aid").minimum_score = Some(6);
    let mut token = war_buff(&mut s, "token", &[]);
    if let Effect::AddModifier { target, .. } = &mut token {
        *target = Target::AllAllies;
    }
    for (caster, hp) in [(UnitId(1), 990.), (UnitId(0), 1000.)] {
        s.mechanics.triggers = vec![Trigger::new(
            caster,
            BattleEvent::BattleStart,
            vec![token.clone()],
        )];
        close(state(&simulate(&s, 5).unwrap(), UnitId(3)).hp, hp);
    }
    // 提高门槛，随机加分即使足够也不能通过预检。
    automatic(&mut s, "aid").minimum_score = Some(7);
    s.waves[0].push(unit(UnitId(4), 1.));
    s.allies[0].actions[1].effects = vec![damage(10., Target::EnemyRandomUniform)];
    let mut control = s.clone();
    control
        .mechanics
        .ally_preferences
        .get_mut(&UnitId(0))
        .unwrap()
        .get_mut("aid")
        .unwrap()
        .random_bonus = None;
    for seed in 0..16 {
        let result = simulate(&s, seed).unwrap();
        let reference = simulate(&control, seed).unwrap();
        for id in [UnitId(3), UnitId(4)] {
            close(state(&result, id).hp, state(&reference, id).hp);
        }
    }
}

#[test]
fn ally_attributes_need_a_weighted_friendly_action_and_front_power_requires_panels() {
    let mut s = aid_scene();
    automatic(&mut s, "aid").score_attribute = Some(AllyScoreAttribute::FrontPower);
    let err = simulate(&s, 42).unwrap_err();
    assert!(err.contains("requires ally weights"), "{err}");
    s.mechanics
        .ally_target_weights
        .insert(UnitId(0), [("aid".into(), [(UnitId(1), 1.)].into())].into());
    let err = simulate(&s, 42).unwrap_err();
    assert!(err.contains("missing front power panels"), "{err}");
}

#[test]
fn row_heal_rejects_invalid_thresholds_at_setup() {
    for limit in [-0.1, 1.1, f64::NAN] {
        let mut s = aid_scene();
        s.mechanics.auto_healing.insert(
            UnitId(0),
            [(
                "aid".into(),
                AutoHeal::AtMostOnRow {
                    row: BattleRow::Front,
                    limit,
                },
            )]
            .into(),
        );
        let error = simulate(&s, 42).unwrap_err();
        assert!(
            error.contains("invalid automatic heal threshold"),
            "{error}"
        );
    }
}
