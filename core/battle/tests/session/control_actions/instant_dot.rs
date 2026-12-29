//! 固定控制与互妨按声明通知效果起止，分段命中仍归受控者。
use super::*;
use battle_core::{
    elements::{Element, ElementProfile},
    expression::Expression,
};

fn dot(target: Target) -> Effect {
    Effect::InstantDot {
        element: Element::Fire,
        ratio: 1.,
        target,
    }
}

fn equip_elements(s: &mut Scenario) {
    for unit in s.allies.iter().chain(s.waves.iter().flatten()) {
        s.mechanics.element_profiles.insert(
            unit.id,
            ElementProfile {
                damage_bonus: Element::ALL.map(|e| (e, 0.)).into(),
                resistance: Element::ALL.map(|e| (e, 0.)).into(),
            },
        );
    }
}

fn energy(amount: f64) -> Effect {
    Effect::Energy {
        amount,
        target: Target::SelfUnit,
    }
}

fn observe_dot(s: &mut Scenario, owner: UnitId) {
    for (point, amount) in [
        (EffectKind::InstantDot.on_start(), 1.),
        (EffectKind::InstantDot.on_end(), 10.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(owner.into()),
            ..Trigger::new(owner, point, vec![energy(amount)])
        });
    }
}

#[test]
fn fixed_control_reports_the_same_task_for_bound_and_ordinary_targets() {
    for (target, victim, hp) in [
        (Target::AbilityTarget, OTHER, 960.),
        (Target::EnemyLowestHp, ACTOR, 860.),
    ] {
        let mut s = scene();
        equip_elements(&mut s);
        s.mechanics
            .control_actions
            .get_mut("confused")
            .unwrap()
            .effects = vec![dot(target)];
        observe_dot(&mut s, CASTER);
        let r = simulate(&s, 1).unwrap();
        close(state(&r, victim).hp, hp);
        close(state(&r, CASTER).energy, 11.);
    }
}

#[test]
fn mutual_control_reports_one_task_around_both_hits() {
    let owner = UnitId(0);
    let holder = UnitId(1);
    let mut s = mind_control_scene(vec![dot(Target::AbilityTarget)]);
    equip_elements(&mut s);
    s.mechanics.mind_control_hits.insert(holder, 2);
    observe_dot(&mut s, owner);
    // 开始回复 1 点，受控者的两次命中分别翻倍，结束再回复 10 点。
    s.mechanics.register_trigger(Trigger {
        subject: Some(holder.into()),
        action: Some("charm".into()),
        ..Trigger::new(
            owner,
            BattleEvent::DamageResolved,
            vec![Effect::DynamicEnergy {
                target: Target::SelfUnit,
                amount: Expression::TargetEnergy {
                    target: Target::SelfUnit,
                },
            }],
        )
    });
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(2)).hp, 990.);
    close(state(&r, owner).energy, 14.);
}

#[test]
fn revival_stops_the_remaining_hits_and_skips_the_next_task() {
    let owner = UnitId(0);
    let mut s = mind_control_scene(vec![dot(Target::AbilityTarget); 2]);
    equip_elements(&mut s);
    s.mechanics.mind_control_hits.insert(UnitId(1), 2);
    s.waves[0][1].revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    observe_dot(&mut s, owner);
    let check = |s: &Scenario| {
        let r = simulate(s, 1).unwrap();
        close(state(&r, UnitId(2)).hp, 500.);
        close(state(&r, owner).energy, 11.);
    };

    // 每段 5 点，第一段就触发复活。第二个任务尚未进入，整次动作只有一对起止。
    s.waves[0][1].initial_hp = 4.;
    check(&s);

    // 开始响应也可先于伤害换命，原任务仍有结束通知。
    s.waves[0][1].initial_hp = 1000.;
    s.mechanics.register_trigger(Trigger::new(
        owner,
        EffectKind::InstantDot.on_start(),
        vec![damage(2000., Target::EventTarget)],
    ));
    check(&s);
}

#[test]
fn fixed_control_without_another_ally_skips_the_entire_task() {
    let mut s = lone_controlled_ally();
    equip_elements(&mut s);
    s.mechanics
        .control_actions
        .get_mut("confused")
        .unwrap()
        .effects = vec![dot(Target::AbilityTarget)];
    observe_dot(&mut s, UnitId(1));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, ACTOR).energy, 7.);
    close(state(&r, UnitId(1)).energy, 0.);
}

#[test]
fn a_lone_controlled_enemy_runs_self_harm_once_at_turn_start() {
    let mut s = mind_control_scene(vec![dot(Target::AbilityTarget)]);
    s.waves[0].pop();
    s.mechanics.mind_control_resistant.clear();
    equip_elements(&mut s);
    observe_dot(&mut s, UnitId(0));
    let r = simulate(&s, 1).unwrap();
    close(state(&r, UnitId(1)).hp, 990.);
    close(state(&r, UnitId(0)).energy, 11.);
}

#[cfg(feature = "diagnostics")]
#[test]
fn fixed_control_draws_the_victim_before_the_start_listener_draws() {
    use battle_core::diagnostics::{
        replay::{replay, ReplayScript},
        ScenarioFile,
    };
    use serde_json::json;

    let mut s = scene();
    s.waves[0].push(unit(UnitId(3), 1.));
    equip_elements(&mut s);
    s.mechanics.control_by_holder.insert("confused".into());
    s.mechanics
        .control_actions
        .get_mut("confused")
        .unwrap()
        .effects = vec![dot(Target::AbilityTarget)];
    for (point, target, amount) in [
        (
            EffectKind::InstantDot.on_start(),
            Target::EnemyRandomUniform,
            1.,
        ),
        (EffectKind::InstantDot.on_end(), Target::EventTarget, 10.),
    ] {
        s.mechanics.register_trigger(Trigger {
            subject: Some(ACTOR.into()),
            ..Trigger::new(ACTOR, point, vec![Effect::Energy { target, amount }])
        });
    }
    let file = ScenarioFile::from_slice(&serde_json::to_vec(&s).unwrap()).unwrap();
    let script: ReplayScript = serde_json::from_value(json!({
        "schema_version": 1,
        "steps": [{"point":"insert","choice":{"kind":"skip"}}],
        "random_outcomes": [
            {"step":0,"actor":0,"action":"turn","result":{"kind":"formation","target":3}},
            {"step":0,"actor":0,"action":"turn","result":{"kind":"uniform_enemy","target":2}}
        ]
    }))
    .unwrap();
    let report = replay(&file, 1, &script).unwrap();
    let r = report.battle_result();
    close(state(r, UnitId(2)).energy, 1.);
    close(state(r, UnitId(3)).hp, 990.);
    close(state(r, UnitId(3)).energy, 10.);
}
