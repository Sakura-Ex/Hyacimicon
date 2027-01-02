//! 选敌时按实际可选中心计算独立加分。
mod precheck;
mod stacks;
use super::*;
use battle_core::{
    elements::Element,
    modifiers::Property,
    variables::{VariableId, VariableRegistrar},
};
use AutoTargetCheck::*;

fn score(single: SingleAttackScoring, weights: [u8; 3]) -> BlastScoring {
    BlastScoring {
        element: Element::Fire,
        single,
        weights,
        prefer_lowest_hp: false,
    }
}

fn attack_scene() -> Scenario {
    let mut actor = unit(UnitId(0), 100.);
    actor.actions = vec![action("strike", vec![damage(10., Target::AbilityTarget)])];
    let mut s = scenario(
        vec![actor],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 1.)]],
    );
    s.max_actions = 1;
    let base = score(SingleAttackScoring::HealthWithBase { fixed: 3 }, [0; 3]);
    s.mechanics
        .break_blast_targets
        .insert(UnitId(0), [("strike".into(), base)].into());
    s
}

fn bonus(conditions: Vec<AutoTargetCheck>, by_rank: [u16; 3]) -> AutoTargetBonus {
    AutoTargetBonus {
        conditions,
        by_rank,
    }
}

fn check_victim(s: &Scenario, victim: UnitId) {
    let result = simulate(s, 42).unwrap();
    let hit: Vec<_> = s.waves[0]
        .iter()
        .filter(|enemy| state(&result, enemy.id).hp < enemy.initial_hp)
        .map(|enemy| enemy.id)
        .collect();
    assert_eq!(hit, [victim]);
}

fn lock(s: &mut Scenario, property: Property) {
    let effect = timed_status(
        s,
        "lock",
        StatusKind::Buff,
        2,
        &[property],
        None,
        Target::SelfUnit,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![effect],
    ));
}

#[test]
fn existing_toughness_and_implant_scores_honor_personal_and_team_locks() {
    for (source, weak) in [
        (SingleAttackScoring::Toughness, UnitId(2)),
        (SingleAttackScoring::ImplantBlast, UnitId(1)),
    ] {
        let mut s = attack_scene();
        s.mechanics
            .natural_weaknesses
            .insert(weak, vec![Element::Fire]);
        s.mechanics
            .break_blast_targets
            .get_mut(&UnitId(0))
            .unwrap()
            .insert("strike".into(), score(source, [100, 0, 0]));
        check_victim(&s, UnitId(2));
        for property in [Property::ToughnessLock, Property::TeamToughnessLock] {
            let mut locked = s.clone();
            lock(&mut locked, property);
            check_victim(&locked, UnitId(1));
        }
    }
}

#[test]
fn zero_weights_stack_rank_weakness_and_toughness_bonuses_with_both_locks() {
    let mut s = attack_scene();
    s.mechanics.elite_enemies.insert(UnitId(1));
    s.mechanics
        .natural_weaknesses
        .insert(UnitId(2), vec![Element::Fire]);
    s.waves[0][1].stats.toughness_broken = false;
    s.mechanics.toughness.insert(UnitId(2), 10.);
    automatic(&mut s, "strike").enemy_bonuses = vec![
        bonus(vec![], [0, 7, 9]),
        bonus(vec![Weakness(true), Broken(false)], [4; 3]),
        bonus(vec![PositiveToughnessAtMost(10), Unlocked], [4; 3]),
    ];
    check_victim(&s, UnitId(2));
    for property in [Property::ToughnessLock, Property::TeamToughnessLock] {
        let mut locked = s.clone();
        lock(&mut locked, property);
        check_victim(&locked, UnitId(1));
    }
    s.mechanics.toughness.insert(UnitId(2), 11.);
    check_victim(&s, UnitId(1));
}

#[test]
fn score_conditions_see_actor_variables_and_only_the_casters_own_mark() {
    for (level, owner, expected) in [(1., 0, 1), (2., 0, 2), (2., 2, 1)] {
        let mut s = attack_scene();
        let id = s
            .mechanics
            .variables_for(UnitId(0))
            .variable("level", level)
            .unwrap();
        s.waves[0][1].initial_hp = 500.;
        let mut mark = war_buff(&mut s, "token", &[]);
        if let Effect::AddModifier { target, .. } = &mut mark {
            *target = if owner == 0 {
                Target::EnemyLowestHp
            } else {
                Target::SelfUnit
            };
        }
        s.mechanics.register_trigger(Trigger::new(
            UnitId(owner),
            BattleEvent::BattleStart,
            vec![mark],
        ));
        s.mechanics
            .enemy_target_modifiers
            .insert(UnitId(0), [("strike".into(), "token".into())].into());
        automatic(&mut s, "strike").enemy_bonuses = vec![
            bonus(vec![ActorAtLeast(id, 2), OwnMark], [5; 3]),
            bonus(vec![ActorBelow(id, 2)], [6; 3]),
        ];
        check_victim(&s, UnitId(expected));
    }
}

#[test]
fn neighbor_bonus_uses_current_selectable_slots_and_yields_to_taunt() {
    let mut s = attack_scene();
    s.waves[0].push(unit(UnitId(3), 1.));
    automatic(&mut s, "strike").enemy_bonuses = vec![bonus(vec![Neighbors(2)], [1; 3])];
    check_victim(&s, UnitId(2));
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut session);
    assert_eq!(
        session.legal_primary_targets(id, &ops[0]).unwrap(),
        [UnitId(1), UnitId(2), UnitId(3)]
    );
    let hide = restrict_turn(&mut s, "hidden", Permission::Target, Target::SelfUnit, None);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(3),
        BattleEvent::BattleStart,
        vec![hide],
    ));
    check_victim(&s, UnitId(1));
    let taunt = timed_status(
        &mut s,
        "force",
        StatusKind::Debuff,
        2,
        &[Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    s.mechanics.triggers = vec![Trigger::new(
        UnitId(3),
        BattleEvent::BattleStart,
        vec![taunt],
    )];
    check_victim(&s, UnitId(3));
}

#[test]
fn forced_taunt_uses_the_latest_source_eligible_for_each_action() {
    let mut s = precheck::paired();
    s.mechanics.break_blast_targets.clear();
    s.waves[0].push(unit(UnitId(3), 1.));
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(0), [("strike".into(), "aim".into())].into());
    let aim = damage_mark(&mut s, "aim", 0.);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![Effect::WithTargets {
            selection: TargetSelection {
                count: Some(2),
                ..TargetSelection::new(TargetSide::Opposing)
            },
            effects: vec![aim],
        }],
    ));
    let taunt = timed_status(
        &mut s,
        "force",
        StatusKind::Debuff,
        2,
        &[Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    for source in [UnitId(2), UnitId(3)] {
        s.mechanics.register_trigger(Trigger::new(
            source,
            BattleEvent::BattleStart,
            vec![taunt.clone()],
        ));
    }

    // 1、2 号有施放者的标记。3 号的嘲讽只对无需标记的战技生效。
    let mut session = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut session);
    assert_eq!(
        session.legal_primary_targets(id, &ops[0]).unwrap(),
        [UnitId(2)]
    );
    assert_eq!(
        session.legal_primary_targets(id, &ops[1]).unwrap(),
        [UnitId(3)]
    );
    check_victim(&s, UnitId(2));
    s.allies[0].actions.reverse();
    check_victim(&s, UnitId(3));
}

#[test]
fn automatic_bonus_checks_bindings_before_combat() {
    for (check, message) in [
        (OwnMark, "missing automatic target mark"),
        (Neighbors(3), "invalid neighbor count"),
        (ActorBelow(VariableId::new(0), 1), "variable"),
    ] {
        let mut s = attack_scene();
        automatic(&mut s, "strike").enemy_bonuses = vec![bonus(vec![check], [1; 3])];
        let err = simulate(&s, 42).unwrap_err();
        assert!(err.contains(message), "{err}");
    }
}

#[test]
fn scaled_mid_health_uses_enemy_strength_without_a_flat_rank_bonus() {
    let mut s = attack_scene();
    s.mechanics.elite_enemies.insert(UnitId(2));
    s.waves[0][0].initial_hp = 700.;
    let rule = score(SingleAttackScoring::MidHealthScaled, [100, 0, 0]);
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("strike".into(), rule);
    s.waves[0][1].initial_hp = 200.;
    check_victim(&s, UnitId(1));
    s.waves[0][1].initial_hp = 210.;
    check_victim(&s, UnitId(2));
}
