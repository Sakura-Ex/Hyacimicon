//! 自动比较只读取当前窗口可用的普攻。手动操作按原顺序暴露。
use super::*;

pub(super) fn fixed(value: u8) -> BlastScoring {
    score(SingleAttackScoring::HealthWithBase { fixed: value }, [0; 3])
}

pub(super) fn paired() -> Scenario {
    let mut s = attack_scene();
    s.allies[0].actions.push(Action {
        kind: ActionKind::Skill,
        ..action("skill", vec![damage(80., Target::AbilityTarget)])
    });
    s
}

fn add_blast(s: &mut Scenario) {
    let rule = AutoBlastAttack {
        attack: "strike".into(),
        by_sp: vec![0., 1.],
    };
    s.mechanics
        .auto_blast_attacks
        .insert(UnitId(0), [("skill".into(), rule)].into());
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(0))
        .unwrap()
        .insert("skill".into(), fixed(2));
}

pub(super) fn check_hp(s: &Scenario, expected: [f64; 2]) {
    let result = simulate(s, 42).unwrap();
    for (id, hp) in [UnitId(1), UnitId(2)].into_iter().zip(expected) {
        close(state(&result, id).hp, hp);
    }
}

#[test]
fn skill_point_gate_applies_at_equality_and_leaves_manual_actions_intact() {
    let mut s = paired();
    s.allies[0].actions.reverse();
    automatic(&mut s, "skill").minimum_skill_points = Some(2);
    s.ally_skill_points.initial = 1;
    check_hp(&s, [990., 1000.]);
    let mut battle = BattleSession::new(&s, 42).unwrap();
    let (id, ops) = turn(&mut battle);
    assert_eq!(ops.iter().map(|op| op.action).collect::<Vec<_>>(), [0, 1]);
    battle
        .submit_targeted(id, ops[0].clone(), UnitId(2))
        .unwrap();
    let BattleStep::Finished(result) = battle.advance().unwrap() else {
        panic!("expected skill")
    };
    close(state(result, UnitId(2)).hp, 920.);
    s.ally_skill_points.initial = 2;
    check_hp(&s, [920., 1000.]);
}

#[test]
fn independent_scores_compare_legal_actions_without_binding_the_final_target() {
    let mut s = paired();
    add_blast(&mut s);
    s.mechanics.elite_enemies.insert(UnitId(2));
    automatic(&mut s, "skill").enemy_bonuses = vec![bonus(vec![], [0, 9, 0])];
    for _ in 0..2 {
        let custom = automatic(&mut s, "skill");
        custom.blast_precheck = None;
        s.ally_skill_points.initial = 1;
        // 默认比较时普攻 3 分，战技 2 + 1 分。选敌加分不计入比较。
        check_hp(&s, [990., 1000.]);
        automatic(&mut s, "skill").blast_precheck = Some(BlastPrecheck {
            basic: fixed(7),
            skill: fixed(7),
        });
        check_hp(&s, [1000., 920.]);
        s.ally_skill_points.initial = 0;
        check_hp(&s, [990., 1000.]);
        s.allies[0].actions.reverse();
    }
}

#[test]
fn zero_weight_bonuses_decide_blast_comparisons_in_both_orders() {
    use SingleAttackScoring::*;
    let health = score(Health, [0; 3]);
    let weakness = |minimum| score(HealthWithWeaknessBonus { minimum, bonus: 30 }, [0; 3]);
    // 普通敌人只有一种弱点。最后一组两招的底分都为零。
    for (basic, skill, bonus) in [
        (score(HealthWithStrength, [0; 3]), health, 10.),
        // 只有邻位权重时，底分 90，邻位 1，强度 10。
        (score(HealthWithStrength, [0, 0, 10]), health, 1.),
        (score(MidHealthWithStrength, [0; 3]), health, 20.),
        (weakness(1), health, 30.),
        (weakness(2), health, 0.),
        (fixed(0), fixed(0), 0.),
    ] {
        for (delta, expected) in [(-1., (990., 1)), (0., (990., 1)), (1., (920., 0))] {
            let mut s = paired();
            s.waves[0].truncate(1);
            s.ally_skill_points.initial = 1;
            s.allies[0].actions[1].sp_cost = 1;
            s.mechanics
                .natural_weaknesses
                .insert(UnitId(1), vec![Element::Fire]);
            let rule = AutoBlastAttack {
                attack: "strike".into(),
                by_sp: vec![bonus + delta],
            };
            s.mechanics
                .auto_blast_attacks
                .insert(UnitId(0), [("skill".into(), rule)].into());
            for explicit in [false, true] {
                let default = if explicit { fixed(1) } else { basic };
                s.mechanics.break_blast_targets.insert(
                    UnitId(0),
                    [("strike".into(), default), ("skill".into(), skill)].into(),
                );
                automatic(&mut s, "skill").blast_precheck =
                    explicit.then_some(BlastPrecheck { basic, skill });
                for _ in 0..2 {
                    let mut battle = BattleSession::new(&s, 42).unwrap();
                    let (id, ops) = turn(&mut battle);
                    assert_eq!(ops.len(), 2);
                    for (index, op) in ops.iter().enumerate() {
                        assert_eq!(op.action, index);
                        assert_eq!(battle.legal_primary_targets(id, op).unwrap(), [UnitId(1)]);
                    }
                    let r = simulate(&s, 42).unwrap();
                    assert_eq!(
                        (state(&r, UnitId(1)).hp, r.ally_skill_points),
                        expected,
                        "{basic:?}, delta={delta}, explicit={explicit}, first={}",
                        s.allies[0].actions[0].id
                    );
                    s.allies[0].actions.reverse();
                }
            }
        }
    }
}

#[test]
fn precheck_ignores_the_preferred_mark_but_honors_forced_taunt() {
    let mut s = paired();
    add_blast(&mut s);
    let mark = war_buff(&mut s, "focus", &[]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![mark],
    ));
    s.mechanics
        .enemy_target_modifiers
        .insert(UnitId(0), [("skill".into(), "focus".into())].into());
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(0))
        .unwrap()
        .insert(
            "skill".into(),
            score(SingleAttackScoring::Health, [100, 0, 0]),
        );
    s.waves[0][1].initial_hp = 200.;
    automatic(&mut s, "skill").blast_precheck = Some(BlastPrecheck {
        basic: fixed(5),
        skill: score(SingleAttackScoring::Health, [100, 0, 0]),
    });
    // 敌人 2 的分数足以选择战技，施放时仍命中持有优先标记的敌人 1。
    check_hp(&s, [920., 200.]);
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
    check_hp(&s, [990., 200.]);
}

fn marked() -> Scenario {
    let mut s = paired();
    let _ = war_buff(&mut s, "token", &[]);
    s.allies[0].actions[1].effects = vec![damage(80., Target::AllEnemies)];
    s.mechanics.auto_marked_attacks.insert(
        UnitId(0),
        [(
            "skill".into(),
            AutoMarkedAttack {
                attack: "strike".into(),
                modifier: "token".into(),
                by_sp: vec![7.],
                by_count: vec![0.],
            },
        )]
        .into(),
    );
    automatic(&mut s, "skill").marked_coverage = Some(MarkedCoverage {
        basic: 8,
        minimum_points: 2,
        missing_bonus: 2,
    });
    s.ally_skill_points.initial = 2;
    s
}

#[test]
fn marked_coverage_adds_once_and_ignores_hidden_enemies() {
    let mut s = marked();
    check_hp(&s, [920., 920.]);
    automatic(&mut s, "skill")
        .marked_coverage
        .as_mut()
        .unwrap()
        .basic = 9;
    check_hp(&s, [990., 1000.]);
    let mut s = marked();
    s.ally_skill_points.initial = 1;
    check_hp(&s, [990., 1000.]);
    s.ally_skill_points.initial = 2;
    let mark = war_buff(&mut s, "token", &[]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BattleStart,
        vec![mark.clone()],
    ));
    check_hp(&s, [920., 920.]);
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
    check_hp(&hidden, [990., 1000.]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![mark],
    ));
    check_hp(&s, [990., 1000.]);
    // 普攻被自动规则跳过后，群攻无需击败固定分。
    let skip = war_buff(&mut s, "skip", &[]);
    s.mechanics.register_trigger(Trigger::new(
        UnitId(0),
        BattleEvent::BattleStart,
        vec![skip],
    ));
    s.mechanics
        .auto_skip_with_modifier
        .insert(UnitId(0), [("strike".into(), "skip".into())].into());
    check_hp(&s, [920., 920.]);
}

#[test]
fn prechecks_reject_wrong_actions_and_missing_comparisons() {
    let mut s = paired();
    automatic(&mut s, "strike").minimum_skill_points = Some(1);
    assert!(simulate(&s, 42).unwrap_err().contains("automatic skill"));
    let mut s = paired();
    automatic(&mut s, "skill").blast_precheck = Some(BlastPrecheck {
        basic: fixed(3),
        skill: fixed(9),
    });
    assert!(simulate(&s, 42).unwrap_err().contains("blast precheck"));
    let mut s = marked();
    s.mechanics
        .auto_marked_attacks
        .get_mut(&UnitId(0))
        .unwrap()
        .get_mut("skill")
        .unwrap()
        .by_sp
        .clear();
    assert!(simulate(&s, 42).unwrap_err().contains("marked coverage"));
}
