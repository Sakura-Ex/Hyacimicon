//! 独立验证复制窗口、目标重选、动作额度和费用。
use crate::common::{action, close, damage, scenario, state, unit};
use battle_core::{
    engine::{simulate, BattleSession},
    model::*,
};
const ACTOR: UnitId = UnitId(0);
const FIRST: UnitId = UnitId(1);
const SECOND: UnitId = UnitId(2);
fn scene() -> Scenario {
    let mut s = scenario(
        vec![unit(ACTOR, 100.)],
        vec![vec![unit(FIRST, 1.), unit(SECOND, 1.)]],
    );
    s.ally_skill_points.initial = 1;
    s.max_actions = 2;
    s.max_av = 110.;
    let mut skill = action(
        "strike",
        vec![Effect::Conditional {
            condition: Condition::CopiedAction,
            then_effects: vec![damage(7., Target::AbilityTarget)],
            else_effects: vec![damage(50., Target::AbilityTarget)],
        }],
    );
    skill.kind = ActionKind::Skill;
    skill.sp_cost = 1;
    skill.energy_gain = 10.;
    s.allies[0].actions = vec![skill];
    s.mechanics.register_trigger(Trigger::new(
        ACTOR,
        BattleEvent::BeforeActionCopy,
        vec![Effect::CopyAction, Effect::CopyAction],
    ));
    s
}
#[test]
fn requests_coalesce_and_only_original_pays() {
    let r = simulate(&scene(), 42).unwrap();
    assert_eq!(r.actions, 2);
    close(state(&r, ACTOR).energy, 20.);
    assert_eq!(r.ally_skill_points, 0);
    close(state(&r, FIRST).hp + state(&r, SECOND).hp, 1943.);
}
#[test]
fn lethal_copy_precedes_original_and_rebinds_the_survivor() {
    let mut s = scene();
    s.waves[0][0].initial_hp = 5.;
    let r = simulate(&s, 42).unwrap();
    close(state(&r, FIRST).hp, 0.);
    close(state(&r, SECOND).hp, 950.);
}
#[test]
fn self_target_actions_do_not_open_the_copy_window() {
    let mut s = scene();
    s.mechanics
        .self_target_actions
        .insert(ACTOR, ["strike".into()].into());
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.actions, 1);
    close(state(&r, ACTOR).energy, 10.);
    s.mechanics
        .self_target_actions
        .insert(ACTOR, ["missing".into()].into());
    assert!(BattleSession::new(&s, 42).is_err());
}
#[test]
fn copy_effect_outside_the_window_is_rejected() {
    let mut s = scene();
    s.allies[0].actions[0].effects = vec![Effect::CopyAction];
    assert!(simulate(&s, 42).is_err());
}
