//! 副阵列共用时间线，但占位和对敌目标按阵列筛选。
mod scoring;

use crate::common::*;
use battle_core::{
    decision::{DecisionPoint, Operation},
    engine::{simulate, BattleSession, BattleStep},
    model::*,
};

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

fn normal_turn(battle: &mut BattleSession<'_>) -> (u64, Vec<Operation>) {
    loop {
        let BattleStep::Decision(d) = battle.advance().unwrap() else {
            panic!("missing action")
        };
        let seq = d.id;
        if d.point == DecisionPoint::NormalTurn {
            return (seq, d.legal.clone());
        }
        battle.submit(seq, None).unwrap();
    }
}

fn check_choice(s: &Scenario, target: UnitId) {
    let auto = simulate(s, 1).unwrap();
    close(state(&auto, target).hp, 920.);
    let mut battle = BattleSession::new(s, 1).unwrap();
    let (seq, ops) = normal_turn(&mut battle);
    let op = ops.into_iter().next().unwrap();
    assert_eq!(battle.legal_primary_targets(seq, &op).unwrap(), [target]);
    battle.submit_targeted(seq, op, target).unwrap();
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
    taunt_party(&mut s, UnitId(2));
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

fn health_score(weights: [u8; 3]) -> BlastScoring {
    BlastScoring {
        element: battle_core::elements::Element::Ice,
        single: SingleAttackScoring::Health,
        weights,
        prefer_lowest_hp: false,
    }
}

fn scored_turn(redirect: ActionKind, basic_weight: u8, effect: Effect) -> Scenario {
    let mut s = redirected_turn(redirect);
    s.waves[0][1].initial_hp = 200.;
    let mut skill = action("skill", vec![effect]);
    skill.kind = ActionKind::Skill;
    s.allies[1].actions = vec![
        skill,
        action("normal", vec![damage(10., Target::AbilityTarget)]),
    ];
    s.mechanics.break_blast_targets.insert(
        UnitId(1),
        [("normal".into(), health_score([basic_weight, 0, 0]))].into(),
    );
    s
}

fn blast_turn(redirect: ActionKind, basic: u8, skill: [u8; 3], bonus: f64) -> Scenario {
    let mut s = scored_turn(redirect, basic, damage(80., Target::AbilityTarget));
    s.mechanics
        .break_blast_targets
        .get_mut(&UnitId(1))
        .unwrap()
        .insert("skill".into(), health_score(skill));
    let rule = AutoBlastAttack {
        attack: "normal".into(),
        by_sp: vec![bonus],
    };
    s.mechanics
        .auto_blast_attacks
        .insert(UnitId(1), [("skill".into(), rule)].into());
    s
}

#[test]
fn automatic_blast_scores_each_attack_in_its_own_formation() {
    // 副阵列两成生命得 125 分，主阵列满血得 1.25 分。零权重固定得 100 分。
    for (redirect, basic_weight, bonus, main, side) in [
        (ActionKind::Skill, 0, 0., 1000., 120.),
        (ActionKind::Skill, 0, -24., 1000., 120.),
        (ActionKind::Skill, 0, -25., 990., 200.),
        (ActionKind::Skill, 0, -26., 990., 200.),
        (ActionKind::Basic, 100, 0., 1000., 190.),
    ] {
        let s = blast_turn(redirect, basic_weight, [100, 0, 0], bonus);
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(3)).hp, side);
        close(state(&r, UnitId(2)).hp, main);
    }
}

fn append_detached_enemy(s: &mut Scenario, id: UnitId) {
    s.mechanics.queue_capacity = None;
    let reserve = s.mechanics.enemy_reserves.len();
    s.waves[0].push(unit(id, 1.));
    s.mechanics.enemy_reserves.insert(id, UnitId(2));
    s.mechanics
        .detached_formations
        .get_mut(&UnitId(2))
        .unwrap()
        .members
        .insert(id);
    s.mechanics.triggers[0].effects.push(Effect::SummonEnemyAt {
        reserve,
        position: EnemyPlacement::Last,
        inherit_hp: false,
        delay_ratio: 1.,
    });
}

#[test]
fn keep_on_edge_uses_the_detached_lineup_for_subsequent_slot_attacks() {
    let mut s = scene();
    append_detached_enemy(&mut s, UnitId(4));
    append_detached_enemy(&mut s, UnitId(5));
    for effect in &mut s.mechanics.triggers[0].effects {
        if let Effect::SummonEnemyAt { position, .. } = effect {
            *position = EnemyPlacement::KeepOnEdge;
        }
    }
    // 独立阵列依次排成 [3]、[3, 4]、[5, 3, 4]。主阵列的 2 仍在自己的首格。
    s.allies[1].actions[0].kind = ActionKind::Skill;
    s.allies[1].actions[0].effects = vec![Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Slot {
                row: BattleRow::Front,
                slot: 0,
            },
            ..TargetSelection::new(TargetSide::Opposing)
        },
        effects: vec![damage(200., Target::ContextTarget)],
    }];
    let r = simulate(&s, 1).unwrap();
    for (id, hp) in [(2, 1000.), (3, 900.), (4, 900.), (5, 700.)] {
        close(state(&r, UnitId(id)).hp, hp);
    }
}

fn add_detached_taunt(s: &mut Scenario) {
    append_detached_enemy(s, UnitId(4));
    taunt_party(s, UnitId(4));
}

fn taunt_party(s: &mut Scenario, source: UnitId) {
    let taunt = timed_status(
        s,
        "taunt",
        StatusKind::Debuff,
        2,
        &[battle_core::modifiers::Property::ForcedTaunt],
        None,
        Target::EnemyAuraRecipients,
    )
    .unwrap();
    s.mechanics
        .register_trigger(Trigger::new(source, BattleEvent::BattleStart, vec![taunt]));
}

fn check_taunted_blast(mut s: Scenario, skill: UnitId, basic: UnitId, main_hp: f64) {
    add_detached_taunt(&mut s);
    for basic_first in [false, true] {
        let targets = if basic_first {
            s.allies[1].actions.swap(0, 1);
            [basic, skill]
        } else {
            [skill, basic]
        };
        let mut battle = BattleSession::new(&s, 1).unwrap();
        let (id, ops) = normal_turn(&mut battle);
        assert_eq!(ops.len(), 2);
        for (index, op) in ops.iter().enumerate() {
            assert_eq!(op.action, index);
            assert_eq!(
                battle.legal_primary_targets(id, op).unwrap(),
                [targets[index]]
            );
        }
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, main_hp);
        close(state(&r, UnitId(3)).hp, 200.);
        close(state(&r, UnitId(4)).hp, 1000.);
    }
}

#[test]
fn blast_compares_only_the_taunted_basic_target() {
    let s = blast_turn(ActionKind::Basic, 100, [0; 3], 0.);
    check_taunted_blast(s, UnitId(2), UnitId(4), 920.);
}

#[test]
fn blast_scores_only_the_taunted_skill_target() {
    let s = blast_turn(ActionKind::Skill, 0, [100, 0, 0], 0.);
    check_taunted_blast(s, UnitId(4), UnitId(2), 990.);
}

#[test]
fn taunted_blast_still_scores_both_neighbors() {
    // 中间的嘲讽者有两个邻位，得 100 分。若漏算邻位则只有 10 分。
    let mut s = blast_turn(ActionKind::Skill, 0, [0, 0, 100], 1.);
    add_detached_taunt(&mut s);
    append_detached_enemy(&mut s, UnitId(5));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(4)).hp, 920.);
    close(state(&r, UnitId(2)).hp, 1000.);
}

fn marked_turn(redirect: ActionKind, base: f64, marked: UnitId) -> Scenario {
    let mut s = scored_turn(redirect, 100, damage(80., Target::AllEnemies));
    let mark = war_buff(&mut s, "tag", &[]);
    s.mechanics
        .register_trigger(Trigger::new(marked, BattleEvent::BattleStart, vec![mark]));
    let rule = AutoMarkedAttack {
        attack: "normal".into(),
        modifier: "tag".into(),
        by_sp: vec![base],
        by_count: vec![0., 200.],
    };
    s.mechanics
        .auto_marked_attacks
        .insert(UnitId(1), [("skill".into(), rule)].into());
    s
}

#[test]
fn marked_attack_compares_the_redirected_basic_and_its_taunt() {
    let mut s = marked_turn(ActionKind::Basic, 100., UnitId(3));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 190.);
    close(state(&r, UnitId(2)).hp, 1000.);
    add_detached_taunt(&mut s);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 920.);
    close(state(&r, UnitId(4)).hp, 1000.);
}

#[test]
fn marked_attack_counts_the_whole_destination_formation_only() {
    for (marked, main, side, taunt) in [
        (UnitId(2), 990., 200., 1000.),
        (UnitId(3), 1000., 120., 920.),
    ] {
        let mut s = marked_turn(ActionKind::Skill, 0., marked);
        add_detached_taunt(&mut s);
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, main);
        close(state(&r, UnitId(3)).hp, side);
        close(state(&r, UnitId(4)).hp, taunt);
    }
}

fn healing_turn([empty, full]: [f64; 2]) -> Scenario {
    let heal = Effect::Heal {
        scale: Scale::Attack,
        ratio: 0.,
        flat: 50.,
        target: Target::AbilityTarget,
    };
    let mut s = scored_turn(ActionKind::Basic, 100, heal);
    s.allies[1].initial_hp = 700.;
    s.mechanics
        .ally_target_actions
        .insert(UnitId(1), ["skill".into()].into());
    let rule = AutoHeal::CompareAttack {
        attack: "normal".into(),
        curve: vec![(0., empty), (1., full)],
    };
    s.mechanics
        .auto_healing
        .insert(UnitId(1), [("skill".into(), rule)].into());
    s
}

#[test]
fn healing_compares_the_redirected_basic_and_its_taunt() {
    let mut s = healing_turn([100.; 2]);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 190.);
    close(state(&r, UnitId(1)).hp, 700.);
    add_detached_taunt(&mut s);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 750.);
    close(state(&r, UnitId(4)).hp, 1000.);
}

#[test]
fn marked_area_counts_hits_outside_the_required_primary_mark() {
    // 首次普攻给 3 号挂上主目标要求的 aim，4 号的 tag 仍为全体伤害加分。
    let mut s = marked_turn(ActionKind::Skill, 0., UnitId(4));
    append_detached_enemy(&mut s, UnitId(4));
    s.mechanics
        .detached_formations
        .get_mut(&UnitId(2))
        .unwrap()
        .redirect
        .push(ActionKind::Basic);
    s.max_actions = 2;
    let mut aim = war_buff(&mut s, "aim", &[]);
    if let Effect::AddModifier { target, .. } = &mut aim {
        *target = Target::AbilityTarget;
    }
    s.allies[1].actions[1].effects.push(aim);
    s.allies[1].actions[0]
        .effects
        .push(damage(1., Target::AbilityTarget));
    s.mechanics
        .required_enemy_marks
        .insert(UnitId(1), [("skill".into(), "aim".into())].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 109.);
    close(state(&r, UnitId(4)).hp, 920.);
}

#[test]
fn targeted_healing_scores_only_eligible_allies() {
    // 本人七成生命可得 150 分，唯一能选的队友满血得零分，普攻 125 分。
    let mut s = healing_turn([500., 0.]);
    let rule = AllyActionRule {
        other_character: true,
        ..Default::default()
    };
    s.mechanics
        .ally_action_rules
        .insert(UnitId(1), [("skill".into(), rule)].into());
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 190.);
}

#[test]
fn a_hidden_detached_enemy_cannot_supply_a_basic_or_area_score() {
    for (redirect, main_hp) in [(ActionKind::Basic, 920.), (ActionKind::Skill, 990.)] {
        let mut s = marked_turn(redirect, 100., UnitId(3));
        let hide = restrict_turn(&mut s, "hide", Permission::Target, Target::SelfUnit, None);
        s.mechanics.register_trigger(Trigger::new(
            UnitId(3),
            BattleEvent::BattleStart,
            vec![hide],
        ));
        let r = simulate(&s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, main_hp);
        close(state(&r, UnitId(3)).hp, 200.);
    }
}

#[test]
fn skill_prechecks_require_a_strict_win_against_a_legal_basic() {
    // 副阵列普攻为 125 分。只差一个浮点步长时仍按实际大小比较。
    let basic = 125_f64;
    for (score, available, use_skill) in [
        (f64::from_bits(basic.to_bits() - 1), true, false),
        (basic, true, false),
        (f64::from_bits(basic.to_bits() + 1), true, true),
        (basic, false, true),
    ] {
        for mut s in [
            blast_turn(ActionKind::Basic, 100, [0; 3], score - 100.),
            marked_turn(ActionKind::Basic, score, UnitId(3)),
            healing_turn([score; 2]),
        ] {
            if !available {
                s.allies[1].actions[1].energy_cost = 1.;
            }
            s.allies[1].actions[0].energy_gain = 1.;
            for basic_first in [false, true] {
                if basic_first {
                    s.allies[1].actions.swap(0, 1);
                }
                let r = simulate(&s, 1).unwrap();
                close(state(&r, UnitId(3)).hp, if use_skill { 200. } else { 190. });
                close(state(&r, UnitId(1)).energy, if use_skill { 1. } else { 0. });
            }
        }
    }
}

#[test]
fn an_unregistered_or_unavailable_skill_keeps_the_first_basic() {
    let mut s = blast_turn(ActionKind::Basic, 100, [0; 3], 50.);
    s.allies[1].actions.swap(0, 1);
    s.allies[1].actions[1].energy_cost = 1.;
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 190.);
    s.allies[1].actions[1].energy_cost = 0.;
    s.mechanics.auto_blast_attacks.clear();
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(3)).hp, 190.);
    s.allies[1].actions.swap(0, 1);
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 920.);
}

#[test]
fn a_dispelled_taunt_stops_restricting_the_next_precheck() {
    let mut s = blast_turn(ActionKind::Basic, 100, [0; 3], 0.);
    add_detached_taunt(&mut s);
    s.max_actions = 2;
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::TurnEnd,
        vec![Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: Target::SelfUnit,
        }],
    ));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 920.);
    close(state(&r, UnitId(3)).hp, 190.);
    close(state(&r, UnitId(4)).hp, 1000.);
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

fn queued_skill_scene() -> Scenario {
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
    s
}

#[test]
fn queued_skill_reselects_in_its_own_formation_after_a_basic_attack() {
    let s = queued_skill_scene();
    let r = simulate(&s, 1).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, UnitId(2)).hp, 990.);
    close(state(&r, UnitId(3)).hp, 920.);
}

#[test]
fn queued_skill_taunt_preserves_the_next_draw_after_dispel() {
    let mut s = queued_skill_scene();
    append_detached_enemy(&mut s, UnitId(4));
    taunt_party(&mut s, UnitId(3));
    s.allies[1].actions[0].effects.extend([
        Effect::Dispel {
            kind: StatusKind::Debuff,
            count: None,
            target: Target::SelfUnit,
        },
        damage(10., Target::EnemyRandomUniform),
    ]);
    let r = simulate(&s, 3).unwrap();
    close(state(&r, UnitId(2)).hp, 990.);
    close(state(&r, UnitId(3)).hp, 920.);
    close(state(&r, UnitId(4)).hp, 990.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn redirected_skill_replays_a_draw_only_for_a_taunt_outside_its_formation() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let skip = json!({"point":"insert","choice":{"kind":"skip"}});
    let turn = json!({"point":"normal_turn","choice":{"kind":"action","actor":1,"action":"basic"}});
    let draw =
        json!({"step":2,"actor":1,"action":"extra","result":{"kind":"uniform_enemy","target":4}});
    for (source, draws, hp) in [
        (UnitId(3), vec![], [920., 1000.]),
        (UnitId(2), vec![draw], [1000., 920.]),
    ] {
        let mut s = queued_skill_scene();
        append_detached_enemy(&mut s, UnitId(4));
        taunt_party(&mut s, source);
        let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
        let script: ReplayScript = serde_json::from_value(json!({
            "schema_version":1, "steps":[skip, turn, skip], "random_outcomes":draws
        }))
        .unwrap();
        let report = replay(&file, 0, &script).unwrap();
        let result = report.battle_result();
        close(state(result, UnitId(2)).hp, 990.);
        close(state(result, UnitId(3)).hp, hp[0]);
        close(state(result, UnitId(4)).hp, hp[1]);
    }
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

#[test]
fn preparation_and_copies_recheck_the_skill_formation_on_each_cast() {
    let mut s = scene();
    s.allies[0].stats.speed = 10.;
    s.waves[0][1].initial_hp = 10.;
    s.ally_skill_points.initial = 1;
    s.allies[1].actions = vec![
        Action {
            kind: ActionKind::Skill,
            ..action(
                "setup",
                vec![
                    Effect::PrepareSkill {
                        max_uses_per_turn: 1,
                        count_free_sp: false,
                    },
                    damage(3., Target::AbilityTarget),
                ],
            )
        },
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("strike", vec![damage(7., Target::AbilityTarget)])
        },
    ];
    s.mechanics.register_trigger(Trigger::new(
        UnitId(1),
        BattleEvent::BeforeActionCopy,
        vec![Effect::CopyAction],
    ));
    let mut battle = BattleSession::new(&s, 1).unwrap();
    for slot in [0, 1] {
        let (seq, ops) = normal_turn(&mut battle);
        let op = ops.into_iter().find(|op| op.action == slot).unwrap();
        assert_eq!(battle.legal_primary_targets(seq, &op).unwrap(), [UnitId(3)]);
        battle.submit_targeted(seq, op, UnitId(3)).unwrap();
    }
    let BattleStep::Finished(manual) = battle.advance().unwrap() else {
        panic!("copy and original did not finish")
    };
    for r in [manual, &simulate(&s, 1).unwrap()] {
        assert_eq!((r.actions, r.ally_skill_points), (2, 0));
        close(state(r, UnitId(3)).hp, 0.);
        close(state(r, UnitId(2)).hp, 993.);
    }
}

#[test]
fn team_position_counts_main_and_detached_lines_separately() {
    let mut s = scene();
    s.max_actions = 1;
    s.allies[0].actions[0].effects = vec![Effect::WithFilteredTargets {
        selection: TargetSelection {
            area: TargetArea::AllIncludingUnselectable,
            ..TargetSelection::new(TargetSide::Opposing)
        },
        condition: Condition::AtTeamPosition {
            target: Target::ContextTarget,
            ally: false,
            row: BattleRow::Front,
            position: TeamPosition::Middle {
                even: EvenMiddle::Neither,
            },
        },
        effects: vec![Effect::Energy {
            target: Target::ContextTarget,
            amount: 9.,
        }],
        empty_effects: vec![],
    }];
    let r = simulate(&s, 1).unwrap();
    for id in [UnitId(2), UnitId(3)] {
        close(state(&r, id).energy, 9.);
    }
}
