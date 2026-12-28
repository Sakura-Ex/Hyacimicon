//! 副阵列共用时间线，但占位和对敌目标按阵列筛选。
use crate::common::*;
use battle_core::{engine::simulate, model::*};

#[test]
fn manual_choice_and_automatic_primary_use_the_same_group() {
    for redirected in [false, true] {
        let mut s = scene();
        s.allies[0].stats.speed = 10.;
        let mut hit = action("hit", vec![damage(80., Target::AbilityTarget)]);
        if redirected {
            hit.kind = ActionKind::Skill;
        }
        s.allies[1].actions = vec![hit];
        s.max_actions = 1;
        let target = if redirected { UnitId(3) } else { UnitId(2) };
        check_choice(&s, target);
    }
}
fn check_choice(s: &Scenario, target: UnitId) {
    use battle_core::{
        decision::DecisionPoint,
        engine::{BattleSession, BattleStep},
    };
    let auto = simulate(s, 1).unwrap();
    close(state(&auto, target).hp, 920.);
    let mut battle = BattleSession::new(s, 1).unwrap();
    loop {
        let BattleStep::Decision(d) = battle.advance().unwrap() else {
            panic!("missing action")
        };
        let seq = d.id;
        if d.point == DecisionPoint::NormalTurn {
            let op = d.legal[0].clone();
            assert_eq!(battle.legal_primary_targets(seq, &op).unwrap(), [target]);
            battle.submit_targeted(seq, op, target).unwrap();
            break;
        }
        battle.submit(seq, None).unwrap();
    }
    let BattleStep::Finished(result) = battle.advance().unwrap() else {
        panic!("action did not finish")
    };
    close(state(result, target).hp, 920.);
}

#[test]
fn a_taunt_on_the_main_line_does_not_hide_a_redirected_skill_target() {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].stats.speed = 10.;
    let mut hit = action("redirect", vec![damage(80., Target::AbilityTarget)]);
    hit.kind = ActionKind::Skill;
    s.allies[1].actions = vec![hit];
    let taunt = timed_status(
        &mut s,
        "taunt",
        StatusKind::Debuff,
        2,
        &[battle_core::modifiers::Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![taunt],
    ));
    check_choice(&s, UnitId(3));
}

#[test]
fn falling_back_to_the_primary_line_after_last_detached_enemy_dies() {
    let mut s = scene();
    s.waves[0][1].initial_hp = 50.;
    s.allies[1].actions[0].kind = ActionKind::Skill;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 800.);
    close(state(&r, UnitId(3)).hp, 0.);
}

fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(UnitId(0), 200.), unit(UnitId(1), 180.)],
        vec![vec![unit(UnitId(2), 15.), unit(UnitId(3), 10.)]],
    );
    s.max_actions = 2;
    s.mechanics.queue_capacity = Some(1);
    s.mechanics.enemy_reserves.insert(UnitId(3), UnitId(2));
    let mark = damage_mark(&mut s, "duel", 0.);
    s.mechanics.detached_formations.insert(
        UnitId(2),
        DetachedFormation {
            members: [UnitId(3)].into(),
            participant_status: "duel".into(),
            redirect: vec![ActionKind::Skill],
        },
    );
    s.mechanics.triggers.push(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![
            Effect::ChoosePartyMember {
                effects: vec![mark],
            },
            Effect::SummonEnemyAt {
                reserve: 0,
                position: EnemyPlacement::Last,
                inherit_hp: false,
                delay_ratio: 1.,
            },
        ],
    ));
    s.allies[0].actions = vec![action("first", vec![damage(100., Target::AllEnemies)])];
    s.allies[1].actions = vec![action("next", vec![damage(200., Target::AllEnemies)])];
    s
}
#[test]
fn full_primary_line_still_admits_an_independent_target_group() {
    let s = scene();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 800.);
    close(state(&r, UnitId(3)).hp, 900.);
    assert_eq!(r.queue.unwrap().active_slots, [Some(UnitId(2))]);
}
#[test]
fn skill_kind_redirects_to_the_other_formation() {
    let mut s = scene();
    s.allies[1].actions[0].kind = ActionKind::Skill;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 1000.);
    close(state(&r, UnitId(3)).hp, 700.);
}

#[test]
fn redirected_skill_falls_back_when_the_last_detached_enemy_leaves() {
    let mut s = scene();
    s.mechanics.triggers.push(Trigger::new(
        UnitId(3),
        BattleEvent::BattleStart,
        vec![Effect::SetEnemyFormation { present: false }],
    ));
    s.allies[0].stats.speed = 10.;
    s.allies[1].actions[0].kind = ActionKind::Skill;
    s.max_actions = 1;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 800.);
    close(state(&r, UnitId(3)).hp, 1000.);
}

#[test]
fn redirected_skill_checks_marks_in_the_destination_formation() {
    let mut s = scene();
    s.allies[0].stats.speed = 10.;
    let mut mark = war_buff(&mut s, "aim", &[]);
    if let Effect::AddModifier { target, .. } = &mut mark {
        *target = Target::AllEnemies;
    }
    let mut hit = action("shot", vec![damage(80., Target::AbilityTarget)]);
    hit.kind = ActionKind::Skill;
    let mut prepare = action("prepare", vec![mark]);
    prepare.kind = ActionKind::Skill;
    s.allies[1].actions = vec![hit, prepare];
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(1), [("shot".into(), "aim".into())].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 920.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

fn redirected_turn(kind: ActionKind) -> Scenario {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].stats.speed = 10.;
    s.mechanics
        .detached_formations
        .get_mut(&UnitId(2))
        .unwrap()
        .redirect = vec![kind];
    s
}

#[test]
fn controlled_holder_and_own_basic_hit_the_redirected_formation() {
    for own_basic in [true, false] {
        let mut s = redirected_turn(ActionKind::Basic);
        s.allies[1].initial_hp = 900.;
        let control = timed_status(
            &mut s,
            "confused",
            StatusKind::Control,
            2,
            &[],
            None,
            Target::EnemyLowestHp,
        )
        .unwrap();
        s.mechanics.register_trigger(Trigger::new(
            UnitId(2),
            BattleEvent::BattleStart,
            vec![control],
        ));
        let key = "cw/status/confused";
        let hit = action("forced", vec![damage(50., Target::AbilityTarget)]);
        if own_basic {
            s.mechanics.control_basics.insert(key.into());
            s.allies[1].actions = vec![hit];
        } else {
            s.mechanics.control_actions.insert(key.into(), hit);
            s.mechanics.control_by_holder.insert(key.into());
        }
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(3)).hp, 950.);
        close(state(&r, UnitId(2)).hp, 1000.);
    }
}

#[test]
fn automatic_blast_scores_each_attack_in_its_own_formation() {
    let score = |weight| BlastScoring {
        element: battle_core::elements::Element::Ice,
        single: SingleAttackScoring::Health,
        weights: [weight, 0, 0],
        prefer_lowest_hp: false,
    };
    // 副阵列两成生命得 125 分，主阵列满血得 1.25 分。零权重固定得 100 分。
    for (redirect, basic_weight, bonus, main, side) in [
        (ActionKind::Skill, 0, 0., 1000., 120.),
        (ActionKind::Skill, 0, -25., 1000., 120.),
        (ActionKind::Skill, 0, -26., 990., 200.),
        (ActionKind::Basic, 100, 0., 1000., 190.),
    ] {
        let mut s = redirected_turn(redirect);
        s.waves[0][1].initial_hp = 200.;
        let mut skill = action("blast", vec![damage(80., Target::AbilityTarget)]);
        skill.kind = ActionKind::Skill;
        s.allies[1].actions = vec![
            skill,
            action("normal", vec![damage(10., Target::AbilityTarget)]),
        ];
        s.mechanics.break_blast_targets.insert(
            UnitId(1),
            [
                ("blast".into(), score(100)),
                ("normal".into(), score(basic_weight)),
            ]
            .into(),
        );
        let rule = AutoBlastAttack {
            attack: "normal".into(),
            by_sp: vec![bonus],
        };
        s.mechanics
            .auto_blast_attacks
            .insert(UnitId(1), [("blast".into(), rule)].into());
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(3)).hp, side);
        close(state(&r, UnitId(2)).hp, main);
    }
}

#[test]
fn controlled_basic_can_hit_a_marked_enemy_in_the_redirected_formation() {
    let mut s = scene();
    s.allies[0].stats.speed = 10.;
    s.mechanics
        .detached_formations
        .get_mut(&UnitId(2))
        .unwrap()
        .redirect
        .push(ActionKind::Basic);
    let mut mark = war_buff(&mut s, "aim", &[]);
    if let Effect::AddModifier { target, .. } = &mut mark {
        *target = Target::AllEnemies;
    }
    let mut control = war_buff(&mut s, "confused", &[]);
    if let Effect::AddModifier { target, .. } = &mut control {
        *target = Target::EnemyLowestHp;
    }
    s.allies[1].initial_hp = 900.;
    s.mechanics.triggers.push(Trigger {
        subject: Some(UnitId(1).into()),
        ..Trigger::new(UnitId(2), BattleEvent::TurnEnd, vec![control])
    });
    s.mechanics.status_rules.insert(
        "confused".into(),
        StatusRule {
            kind: StatusKind::Control,
            dispellable: true,
            chance: None,
        },
    );
    s.mechanics.control_basics.insert("confused".into());
    let mut prepare = action("prepare", vec![mark]);
    prepare.kind = ActionKind::Skill;
    s.allies[1].actions = vec![
        prepare,
        action("shot", vec![damage(80., Target::AbilityTarget)]),
    ];
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(1), [("shot".into(), "aim".into())].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 920.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

#[test]
fn queued_skill_reselects_in_its_own_formation_after_a_basic_attack() {
    let mut s = scene();
    s.allies[0].stats.speed = 10.;
    let mut basic = action(
        "basic",
        vec![
            damage(10., Target::AbilityTarget),
            Effect::Request {
                kind: RequestKind::ExtraSkill,
                action: Some("extra".into()),
                target: Target::SelfUnit,
            },
        ],
    );
    basic.sp_gain = 1;
    let mut extra = action("extra", vec![damage(80., Target::AbilityTarget)]);
    extra.kind = ActionKind::Skill;
    extra.sp_cost = 1;
    s.allies[1].actions = vec![extra, basic];
    s.max_av = 80.;
    let r = simulate(&s, 1).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(2)).hp, 990.);
    close(state(&r, UnitId(3)).hp, 920.);
}

#[test]
fn an_eligible_taunt_still_restricts_manual_and_automatic_choices() {
    let mut s = scenario(
        vec![unit(UnitId(0), 100.)],
        vec![vec![unit(UnitId(1), 1.), unit(UnitId(2), 2.)]],
    );
    s.max_actions = 1;
    s.waves[0][0].initial_hp = 100.;
    s.allies[0].actions = vec![action("hit", vec![damage(80., Target::AbilityTarget)])];
    let taunt = timed_status(
        &mut s,
        "taunt",
        StatusKind::Debuff,
        2,
        &[battle_core::modifiers::Property::ForcedTaunt],
        None,
        Target::AllEnemies,
    )
    .unwrap();
    s.mechanics.register_trigger(Trigger::new(
        UnitId(2),
        BattleEvent::BattleStart,
        vec![taunt],
    ));
    check_choice(&s, UnitId(2));
}

#[test]
fn a_later_effect_rechecks_the_formation_after_the_last_detached_target_dies() {
    let mut s = scene();
    s.allies[0].stats.speed = 10.;
    s.max_actions = 1;
    s.waves[0][1].initial_hp = 50.;
    let hit = &mut s.allies[1].actions[0];
    hit.kind = ActionKind::Skill;
    hit.effects.push(damage(80., Target::AllEnemies));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 0.);
    close(state(&r, UnitId(2)).hp, 920.);
}
