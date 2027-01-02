//! 已出队动作的清理回调与纯效果、成功施放和主动取消分开结算。
use crate::common::*;
use battle_core::{engine::simulate, model::*};

const OWNER: UnitId = UnitId(0);
const ENEMY: UnitId = UnitId(1);

fn scene() -> Scenario {
    let mut s = scenario(vec![unit(OWNER, 100.)], vec![vec![unit(ENEMY, 1.)]]);
    s.max_av = 1.;
    s
}

fn request(kind: RequestKind, action: Option<&str>) -> Effect {
    Effect::Request {
        kind,
        action: action.map(str::to_owned),
        target: Target::SelfUnit,
    }
}

fn grant(amount: f64, target: Target) -> Effect {
    Effect::Energy { amount, target }
}

fn cleanup(action: Option<&str>, effect: Effect) -> Trigger {
    Trigger {
        action: action.map(str::to_owned),
        subject: Some(OWNER.into()),
        ..Trigger::new(OWNER, BattleEvent::InsertActionAbort, vec![effect])
    }
}

#[test]
fn only_failed_follow_ups_run_their_cleanup_once() {
    for blocked in [false, true] {
        let mut s = scene();
        s.allies[0].actions.push(Action {
            kind: ActionKind::FollowUp,
            energy_cost: 20.,
            ..action("strike", vec![damage(7., Target::AllEnemies)])
        });
        s.allies[0].initial_energy = 20.;
        let mut effects = vec![request(RequestKind::FollowUp, Some("strike"))];
        if blocked {
            effects.push(restrict_turn(
                &mut s,
                "lock",
                Permission::FollowUp,
                Target::SelfUnit,
                None,
            ));
        }
        s.mechanics.triggers.extend([
            Trigger::new(OWNER, BattleEvent::BattleStart, effects),
            cleanup(Some("strike"), grant(9., Target::EventSource)),
            cleanup(Some("unrelated"), grant(30., Target::SelfUnit)),
            Trigger::new(
                OWNER,
                BattleEvent::InsertEffectsAbort,
                vec![grant(50., Target::SelfUnit)],
            ),
        ]);
        let r = simulate(&s, 9).unwrap();
        close(state(&r, OWNER).energy, if blocked { 29. } else { 0. });
        close(state(&r, ENEMY).hp, if blocked { 1000. } else { 993. });
        assert_eq!(r.actions, u32::from(!blocked));
    }
}

#[test]
fn a_missing_payment_can_be_restored_by_the_abort_before_a_new_request() {
    let mut s = scene();
    s.allies[0].actions.push(Action {
        kind: ActionKind::FollowUp,
        energy_cost: 10.,
        ..action("paid", vec![damage(4., Target::AllEnemies)])
    });
    let strike = request(RequestKind::FollowUp, Some("paid"));
    s.mechanics.triggers.extend([
        Trigger::new(
            OWNER,
            BattleEvent::BattleStart,
            vec![strike.clone(), strike],
        ),
        cleanup(Some("paid"), grant(12., Target::SelfUnit)),
    ]);
    let r = simulate(&s, 1).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, OWNER).energy, 2.);
    close(state(&r, ENEMY).hp, 996.);
}

#[test]
fn extra_turn_checks_control_at_dequeue_and_again_after_turn_start() {
    for lock_at_start in [false, true] {
        for selected in [None, Some("wait")] {
            let mut s = scene();
            let lock = restrict_turn(&mut s, "lock", Permission::Action, Target::SelfUnit, None);
            let blocked = if lock_at_start {
                BattleEvent::ExtraTurnStart
            } else {
                BattleEvent::BattleStart
            };
            s.mechanics.triggers.extend([
                Trigger::new(
                    OWNER,
                    BattleEvent::BattleStart,
                    vec![request(RequestKind::ExtraTurn, selected)],
                ),
                Trigger::new(OWNER, blocked, vec![lock]),
                cleanup(None, grant(1., Target::SelfUnit)),
                cleanup(Some("wait"), grant(2., Target::SelfUnit)),
                Trigger::new(
                    OWNER,
                    BattleEvent::ExtraTurnEnd,
                    vec![grant(4., Target::SelfUnit)],
                ),
            ]);
            let r = simulate(&s, 2).unwrap();
            let expected = 1. + if selected.is_some() { 2. } else { 0. };
            close(
                state(&r, OWNER).energy,
                expected + if lock_at_start { 4. } else { 0. },
            );
            assert_eq!(r.actions, 0);
        }
    }
}

fn preselected_hit(mut s: Scenario, window: Vec<Effect>) -> BattleResult {
    s.mechanics.triggers.extend([
        Trigger::new(
            OWNER,
            BattleEvent::BattleStart,
            vec![request(RequestKind::ExtraTurn, Some("hit"))],
        ),
        Trigger::new(OWNER, BattleEvent::BeforeActionCopy, window),
        cleanup(None, grant(2., Target::EventSource)),
        cleanup(Some("hit"), grant(8., Target::EventTarget)),
        Trigger::new(
            OWNER,
            BattleEvent::ExtraTurnEnd,
            vec![grant(4., Target::SelfUnit)],
        ),
    ]);
    simulate(&s, 9).unwrap()
}

#[test]
fn preselected_turn_aborts_on_lost_permission_in_the_copy_window() {
    for request_copy in [false, true] {
        let mut s = scene();
        s.allies[0].actions = vec![action("hit", vec![damage(11., Target::AbilityTarget)])];
        let lock = restrict_turn(&mut s, "stop", Permission::Action, Target::SelfUnit, None);
        let mut window = vec![grant(1., Target::SelfUnit)];
        if request_copy {
            window.push(Effect::CopyAction);
        }
        window.push(lock);
        let r = preselected_hit(s, window);
        assert_eq!(r.actions, 0);
        close(state(&r, ENEMY).hp, 1000.);
        close(state(&r, OWNER).energy, 7.);
        close(state(&r, ENEMY).energy, 8.);
    }
}

#[test]
fn a_cast_copy_or_an_expired_window_closes_the_turn_without_aborting() {
    for expired in [false, true] {
        let mut s = scene();
        let lock = restrict_turn(&mut s, "stop", Permission::Action, Target::SelfUnit, None);
        s.allies[0].actions = vec![action(
            "hit",
            vec![damage(11., Target::AbilityTarget), lock],
        )];
        let window = if expired {
            s.waves[0][0].revival = Some(Revival {
                charges: 1,
                hp_fraction: 1.,
                av_penalty: s.max_av,
            });
            s.mechanics.currency_wars_revival = Some(Revival::INDIVIDUAL_ONLY);
            vec![damage(1000., Target::AllEnemies)]
        } else {
            vec![Effect::CopyAction]
        };
        let r = preselected_hit(s, window);
        assert_eq!(r.actions, u32::from(!expired));
        close(state(&r, ENEMY).hp, if expired { 1000. } else { 989. });
        close(state(&r, ENEMY).energy, 0.);
        close(state(&r, OWNER).energy, 4.);
    }
}

#[test]
fn blocked_extra_skill_preserves_the_primary_for_abort_listeners() {
    let mut s = scene();
    s.max_av = 110.;
    let lock = restrict_turn(&mut s, "lock", Permission::Skill, Target::SelfUnit, None);
    s.allies[0].actions = vec![
        action(
            "attack",
            vec![
                damage(3., Target::AbilityTarget),
                request(RequestKind::ExtraSkill, Some("echo")),
                lock,
            ],
        ),
        Action {
            kind: ActionKind::Skill,
            sp_cost: 1,
            ..action("echo", vec![damage(13., Target::AbilityTarget)])
        },
    ];
    s.mechanics
        .register_trigger(cleanup(Some("echo"), grant(7., Target::EventTarget)));
    let r = simulate(&s, 4).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, ENEMY).hp, 997.);
    close(state(&r, ENEMY).energy, 7.);
}
