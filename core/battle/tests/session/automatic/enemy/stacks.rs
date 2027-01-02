//! 用同一目标池验证层数评分、来源与普攻比较。
use super::precheck::{check_hp, fixed, paired};
use super::*;

fn stacks(strength: [f64; 3]) -> EnemyScore {
    EnemyScore {
        prefer_lowest_hp: false,
        strength,
        neighbors: [0.; 3],
        modifier: "token".into(),
        ranges: vec![],
    }
}

#[test]
fn unmarked_strength_checks_stack_source_and_preserves_other_terms() {
    for (owner, target) in [(UnitId(0), UnitId(2)), (UnitId(2), UnitId(1))] {
        let mut s = attack_scene();
        s.mechanics.break_blast_targets.clear();
        s.mechanics.elite_enemies.insert(UnitId(1));
        s.waves[0][1].initial_hp = 500.;
        let mut mark = war_buff(&mut s, "token", &[]);
        if owner == UnitId(0) {
            let Effect::AddModifier { target, .. } = &mut mark else {
                unreachable!()
            };
            *target = Target::EnemyLowestHp;
        }
        s.mechanics
            .register_trigger(Trigger::new(owner, BattleEvent::BattleStart, vec![mark]));
        let mut scoring = stacks([3., 8., 9.]);
        scoring.neighbors = [0., 7., 0.];
        scoring.ranges = vec![[0., 1., 1., 1.]];
        s.mechanics
            .enemy_scores
            .insert(UnitId(0), [("strike".into(), scoring)].into());
        check_victim(&s, UnitId(1));
        // 无标记时的层数项仍加一分。25% 使两人平分，降低到 20% 后才改选。
        automatic(&mut s, "strike").unmarked_percent = Some(25);
        check_victim(&s, UnitId(1));
        automatic(&mut s, "strike").unmarked_percent = Some(20);
        check_victim(&s, target);
    }
}

fn compared() -> Scenario {
    let mut s = paired();
    let _ = war_buff(&mut s, "token", &[]);
    s.mechanics.elite_enemies.insert(UnitId(1));
    s.mechanics.break_blast_targets.clear();
    s.mechanics.enemy_scores.insert(
        UnitId(0),
        [
            ("strike".into(), stacks([1., 6., 8.])),
            ("skill".into(), stacks([5., 3., 8.])),
        ]
        .into(),
    );
    automatic(&mut s, "skill").compare_enemy_scores = Some(AutoBlastAttack {
        attack: "strike".into(),
        by_sp: vec![1., 2.],
    });
    s
}

#[test]
fn each_attack_compares_its_own_best_legal_score_in_either_order() {
    let mut s = compared();
    for _ in 0..2 {
        s.ally_skill_points.initial = 0;
        check_hp(&s, [990., 1000.]);
        s.ally_skill_points.initial = 2;
        check_hp(&s, [1000., 920.]);
        s.allies[0].actions.reverse();
    }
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
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![taunt],
    ));
    check_hp(&s, [990., 1000.]);
}

#[test]
fn a_stack_skill_can_compare_a_blast_basic_and_skip_unavailable_basics() {
    let mut s = compared();
    s.mechanics
        .enemy_scores
        .get_mut(&UnitId(0))
        .unwrap()
        .remove("strike");
    s.mechanics
        .break_blast_targets
        .insert(UnitId(0), [("strike".into(), fixed(4))].into());
    check_hp(&s, [1000., 920.]);
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("strike".into(), fixed(9));
    check_hp(&s, [990., 1000.]);
    s.allies[0].actions[0].sp_cost = 1;
    check_hp(&s, [1000., 920.]);
}

#[test]
fn a_failed_score_comparison_cannot_silently_select_the_basic() {
    let mut s = compared();
    s.mechanics
        .enemy_scores
        .get_mut(&UnitId(0))
        .unwrap()
        .get_mut("skill")
        .unwrap()
        .strength = [f64::MAX; 3];
    automatic(&mut s, "skill")
        .compare_enemy_scores
        .as_mut()
        .unwrap()
        .by_sp = vec![f64::MAX];
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("nonfinite automatic skill score"), "{error}");

    // 普攻不可选时，战技按自己的目标资格施放，跳过比分。
    s.allies[0].actions[0].sp_cost = 1;
    check_hp(&s, [920., 1000.]);
}

#[test]
fn invalid_score_comparisons_and_nonfinite_scaled_strength_fail_at_setup() {
    let mut s = compared();
    automatic(&mut s, "skill")
        .compare_enemy_scores
        .as_mut()
        .unwrap()
        .by_sp
        .clear();
    assert!(simulate(&s, 0)
        .unwrap_err()
        .contains("enemy score comparison"));
    let mut s = compared();
    s.mechanics
        .enemy_scores
        .get_mut(&UnitId(0))
        .unwrap()
        .get_mut("strike")
        .unwrap()
        .strength[0] = f64::MAX;
    automatic(&mut s, "strike").unmarked_percent = Some(200);
    assert!(simulate(&s, 0)
        .unwrap_err()
        .contains("non-finite enemy score"));
    let mut s = paired();
    automatic(&mut s, "strike").unmarked_percent = Some(0);
    assert!(simulate(&s, 0).unwrap_err().contains("unmarked strength"));
}

#[cfg(feature = "diagnostics")]
#[test]
fn automatic_options_round_trip_and_validate_when_loading_scenes() {
    use battle_core::diagnostics::ScenarioFile;
    let plain = paired();
    let json = serde_json::to_value(&plain).unwrap();
    assert!(json["mechanics"].get("automatic_actions").is_none());
    let mut s = compared();
    s.ally_skill_points.initial = 1;
    let load = |s: &Scenario| ScenarioFile::from_slice(&serde_json::to_vec(s).unwrap());
    check_hp(&load(&s).unwrap().battle, [1000., 920.]);
    automatic(&mut s, "missing").formation_ties = true;
    assert!(matches!(load(&s), Err(e) if e.contains("invalid automatic action")));
}
