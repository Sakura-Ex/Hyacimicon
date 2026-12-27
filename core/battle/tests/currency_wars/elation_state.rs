use super::{
    elation_build, elation_scene, elation_team, next_decision, observed, play, play_steps,
};
use crate::common::*;
use battle_core::{engine::BattleSession, expression::Expression as E, model::*};
use ActionKind::{Basic, Skill};
use BattleRow::Front;

const SCORE: &str = "silver_wolf_999/score";
const HEAT: &str = "aventurine_sp/heat";

const WAVE: UnitId = UnitId(0);
const WOLF: UnitId = UnitId(1);
fn pair() -> Scenario {
    let mut s = elation_scene(
        vec![(unit(WAVE, 150.), Front), (unit(WOLF, 110.), Front)],
        1,
        true,
    );
    s.install_lineup(
        &[elation_build(WOLF, 1506), elation_build(WAVE, 1513)],
        elation_team(1.),
    )
    .unwrap();
    s
}

#[test]
fn slot_zero_is_local_and_forks_keep_their_own_charge_and_heat() {
    let mut s = pair();
    for (id, foreign) in [(WOLF, HEAT), (WAVE, SCORE)] {
        let vars = s.mechanics.dynamic_values.get_mut(&id).unwrap();
        vars.insert(foreign.into(), 77.);
        vars.insert("unrelated".into(), 0.25);
    }
    let mut parent = BattleSession::new(&s, 42).unwrap();
    let before = next_decision(&mut parent);
    let child = parent.fork().unwrap();
    let skill = play_steps(&s, child, &[(0, Skill, None)]);
    let basic = play_steps(&s, parent, &[(0, Basic, Some(UnitId(2)))]);
    close(state(&skill, WAVE).dynamic_values[&HEAT.into()], 4.);
    close(state(&basic, WAVE).dynamic_values[&HEAT.into()], 0.);
    close(observed(&before, WAVE).dynamic_values[&HEAT.into()], 0.);
    close(
        state(&skill, WOLF).dynamic_values[&SCORE.into()]
            - state(&basic, WOLF).dynamic_values[&SCORE.into()],
        4.,
    );
    for r in [&skill, &basic] {
        close(
            state(r, WOLF).ultimate_resource.unwrap(),
            state(r, WOLF).dynamic_values[&SCORE.into()],
        );
        close(state(r, WOLF).dynamic_values[&HEAT.into()], 77.);
        close(state(r, WAVE).dynamic_values[&SCORE.into()], 77.);
        for id in [WOLF, WAVE] {
            close(state(r, id).dynamic_values[&"unrelated".into()], 0.25);
        }
    }
}

#[test]
fn writes_and_both_expression_forms_see_the_same_local_or_foreign_value() {
    let mut s = pair();
    let mut effects = Vec::new();
    for (key, value) in [
        (HEAT, 3.5),
        (SCORE, 410.),
        ("silver_wolf_999/chance", 0.625),
    ] {
        for (suffix, value) in [
            ("", E::Constant { value }),
            ("/direct", E::Variable { key: key.into() }),
            (
                "/target",
                E::TargetVariable {
                    key: key.into(),
                    target: Target::SelfUnit,
                    default: -1.,
                },
            ),
        ] {
            effects.push(Effect::SetDynamicValue {
                key: format!("{key}{suffix}").into(),
                target: Target::AllAllies,
                value,
            });
        }
    }
    s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap()
        .effects = effects;
    let r = play(&s, &[(0, Skill, None)]);
    for (id, score) in [(WAVE, 410.), (WOLF, 300.)] {
        let vars = &state(&r, id).dynamic_values;
        for suffix in ["/direct", "/target"] {
            close(vars[&format!("{HEAT}{suffix}").into()], 3.5);
            close(vars[&format!("{SCORE}{suffix}").into()], score);
            close(
                vars[&format!("silver_wolf_999/chance{suffix}").into()],
                0.625,
            );
        }
    }
    close(state(&r, WAVE).dynamic_values[&HEAT.into()], 7.5);
}

#[test]
fn every_registered_heat_counter_must_be_present_at_binding() {
    let s = pair();
    for field in ["heat", "pending", "casts", "ready", "spent", "old_dream"] {
        let mut broken = s.clone();
        let key = format!("aventurine_sp/{field}");
        assert!(broken
            .mechanics
            .dynamic_values
            .get_mut(&WAVE)
            .unwrap()
            .remove(&key.as_str().into())
            .is_some());
        let Err(reason) = BattleSession::new(&broken, 42) else {
            panic!("accepted missing {key}")
        };
        assert!(
            reason.contains(&battle_core::variables::ValueKey::from(key.as_str()).to_string()),
            "{reason}"
        );
    }
}

#[test]
fn reused_observations_track_both_the_bound_and_named_values() {
    let mut s = pair();
    s.max_actions = 3;
    let skill = s.allies[0]
        .actions
        .iter_mut()
        .find(|a| a.kind == Skill)
        .unwrap();
    skill.effects.push(Effect::SetDynamicValue {
        key: "marker".into(),
        target: Target::AllAllies,
        value: E::Constant { value: 1.25 },
    });
    let mut session = BattleSession::new(&s, 42).unwrap();
    let before = next_decision(&mut session);
    let skill = before
        .legal
        .iter()
        .find(|op| s.allies[0].actions[op.action].kind == Skill)
        .unwrap()
        .clone();
    session.submit(before.id, Some(skill)).unwrap();
    let after = next_decision(&mut session);
    for owner in [WOLF, WAVE] {
        assert!(!observed(&before, owner)
            .dynamic_values
            .contains_key(&"marker".into()));
        close(
            observed(&after, owner).dynamic_values[&"marker".into()],
            1.25,
        );
    }
    close(observed(&after, WAVE).dynamic_values[&HEAT.into()], 4.);
    let wolf = observed(&after, WOLF);
    close(
        wolf.dynamic_values[&SCORE.into()],
        wolf.ultimate_resource.unwrap(),
    );
    let fork = session.fork().unwrap();
    let result = play_steps(
        &s,
        fork,
        &[(1, Basic, Some(UnitId(2))), (0, Basic, Some(UnitId(2)))],
    );
    close(state(&result, WAVE).dynamic_values[&HEAT.into()], 5.);
    close(state(&result, WAVE).dynamic_values[&"marker".into()], 1.25);
    close(
        observed(&next_decision(&mut session), WAVE).dynamic_values[&HEAT.into()],
        4.,
    );
}

#[test]
fn a_teammates_identically_named_skill_routes_each_event_at_its_own_scope() {
    const USED: &str = "aventurine_sp/old_dream";
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 150.), Front),
            (unit(UnitId(1), 120.), Front),
            (unit(UnitId(2), 110.), Front),
            (unit(UnitId(3), 100.), Front),
        ],
        1,
        true,
    );
    s.install_lineup(
        &[
            elation_build(UnitId(2), 1502),
            elation_build(UnitId(3), 1513),
            elation_build(UnitId(0), 1107),
            elation_build(UnitId(1), 1506),
        ],
        elation_team(1.),
    )
    .unwrap();
    s.mechanics
        .dynamic_values
        .get_mut(&UnitId(3))
        .unwrap()
        .insert(USED.into(), 3.);
    let id = s.allies[3]
        .actions
        .iter()
        .find(|a| a.kind == Skill)
        .unwrap()
        .id
        .clone();
    // 下方用同名测试动作替换克拉拉战技，同时撤下原战技的自动预检。
    s.mechanics
        .auto_profiles
        .get_mut(&UnitId(0))
        .unwrap()
        .checked_skills
        .clear();
    for groups in [1, 2] {
        let mut skill = action(&id, Vec::new());
        skill.kind = Skill;
        skill.sp_cost = 1;
        for _ in 0..groups {
            skill.effects.extend([
                damage(1., Target::AllEnemies),
                damage(1., Target::AllEnemies),
                Effect::AttackFinish,
            ]);
        }
        *s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap() = skill;
        let before = next_decision(&mut BattleSession::new(&s, 42).unwrap());
        let r = play(&s, &[(0, Skill, None)]);
        // 同名战技不能重置砂金的计数。每组各产生一点热度和笑点，银狼随笑点得分。
        let wave = &state(&r, UnitId(3)).dynamic_values;
        close(wave[&USED.into()], 3.);
        close(wave[&HEAT.into()], f64::from(groups));
        close(
            state(&r, UnitId(1)).dynamic_values[&SCORE.into()]
                - observed(&before, UnitId(1)).dynamic_values[&SCORE.into()],
            f64::from(groups),
        );
        // 爻光按整次攻击附伤，耗点使附伤重复一次。
        close(
            super::enemy_loss(&r, 0),
            2. * f64::from(groups) + 40. * (1. + 100. / 260.),
        );
    }
}

#[test]
fn another_counter_owner_cannot_dispatch_the_wolfs_attack_handlers() {
    for effect in [
        Effect::PerformerArea { technique: false },
        Effect::PerformerSequence,
    ] {
        let mut s = pair();
        s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap()
            .effects = vec![effect];
        let mut session = BattleSession::new(&s, 42).unwrap();
        let d = next_decision(&mut session);
        let op = d
            .legal
            .into_iter()
            .find(|op| op.actor == 0 && s.allies[0].actions[op.action].kind == Skill)
            .unwrap();
        let error = session
            .submit(d.id, Some(op))
            .and_then(|()| session.advance().map(|_| ()))
            .unwrap_err();
        assert!(error.contains("missing performer attack owner"), "{error}");
    }
}

#[test]
fn transformation_changes_apply_to_the_next_hit_within_one_action() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 150.), Front),
            (unit(UnitId(1), 100.), Front),
        ],
        1,
        true,
    );
    let mut wolf = elation_build(UnitId(1), 1506);
    wolf.eidolons = 1;
    s.install_lineup_with_fixed_allies(&[wolf], elation_team(1.))
        .unwrap();
    let mut effects = Vec::new();
    // 依次进入、刷新、退出、重新进入。不同伤害让提前或延后一段生效都能被发现。
    for (turns, amount) in [(1., 10.), (3., 20.), (0., 40.), (1., 80.)] {
        effects.push(Effect::SetDynamicValue {
            key: "silver_wolf_999/remain".into(),
            target: Target::AllAllies,
            value: E::Constant { value: turns },
        });
        effects.push(damage(amount, Target::AllEnemies));
    }
    s.allies[0].actions = vec![action("sequence", effects)];
    let r = play(&s, &[(0, Basic, None)]);
    close(super::enemy_loss(&r, 0), (10. + 20. + 80.) * 1.2 + 40.);
}

#[test]
fn refreshing_a_field_extends_only_the_fork_that_recast_it() {
    let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 1, true);
    let mut yao = elation_build(UnitId(0), 1502);
    yao.eidolons = 2;
    s.install_lineup(&[yao], elation_team(1.)).unwrap();
    s.max_actions = 4;
    let mut session = BattleSession::new(&s, 42).unwrap();
    let first = next_decision(&mut session);
    let skill = first
        .legal
        .into_iter()
        .find(|op| s.allies[0].actions[op.action].kind == Skill)
        .unwrap();
    session.submit(first.id, Some(skill)).unwrap();
    let before = next_decision(&mut session);
    close(observed(&before, UnitId(0)).speed, 112.);
    let basic = (0, Basic, Some(UnitId(1)));
    let refreshed = play_steps(
        &s,
        session.fork().unwrap(),
        &[(0, Skill, None), basic, basic],
    );
    let expired = play_steps(&s, session, &[basic; 3]);
    close(state(&refreshed, UnitId(0)).speed, 112.);
    close(state(&expired, UnitId(0)).speed, 100.);
}

#[test]
fn score_keeps_growing_after_exit_but_only_an_active_form_awards_turns() {
    let mut s = elation_scene(vec![(unit(UnitId(0), 100.), Front)], 1, true);
    let mut wolf = elation_build(UnitId(0), 1506);
    wolf.eidolons = 2;
    s.install_lineup(&[wolf], elation_team(1.)).unwrap();
    let remaining = "silver_wolf_999/remain";
    let write = |key: &str, value| Effect::SetDynamicValue {
        key: key.into(),
        target: Target::SelfUnit,
        value: E::Constant { value },
    };
    for (turns, expected) in [(0., 0.), (1., 2.)] {
        s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap()
            .effects = vec![
            write(remaining, 1.),
            write(SCORE, 119.),
            Effect::GainPunchlines { amount: 1. },
            write(remaining, 0.),
            write(SCORE, 239.),
            write(remaining, turns),
            Effect::GainPunchlines { amount: 1. },
        ];
        let r = play(&s, &[(0, Skill, None)]);
        let vars = &state(&r, UnitId(0)).dynamic_values;
        close(vars[&SCORE.into()], 240.);
        close(vars[&remaining.into()], expected);
    }
}

#[test]
fn only_a_new_transformation_extends_the_wolfs_existing_buffs() {
    let mut s = elation_scene(
        vec![
            (unit(UnitId(0), 150.), Front),
            (unit(UnitId(1), 100.), Front),
        ],
        1,
        true,
    );
    let mut wolf = elation_build(UnitId(0), 1506);
    wolf.eidolons = 2;
    let mut yao = elation_build(UnitId(1), 1502);
    yao.technique = true;
    s.max_actions = 2;
    s.install_lineup(&[wolf, yao], elation_team(1.)).unwrap();
    // 爻光开场结界剩三次来源回合。刷新变身不延长，退出后再次进入才延长。
    for (changes, expected) in [(&[1., 3.][..], 4), (&[1., 0., 3.][..], 5)] {
        s.allies[0]
            .actions
            .iter_mut()
            .find(|a| a.kind == Skill)
            .unwrap()
            .effects = changes
            .iter()
            .map(|&value| Effect::SetDynamicValue {
                key: "silver_wolf_999/remain".into(),
                target: Target::SelfUnit,
                value: E::Constant { value },
            })
            .collect();
        let r = play(&s, &[(0, Skill, None)]);
        for (id, ticks) in [(UnitId(0), expected), (UnitId(1), 3)] {
            let field = state(&r, id)
                .modifiers
                .iter()
                .find(|m| m.id == "yao_guang/field")
                .unwrap();
            assert_eq!(field.remaining_ticks, Some(ticks));
        }
    }
}
