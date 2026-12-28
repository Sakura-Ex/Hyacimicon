//! 同波转阶段保留待执行请求。换波先撤销旧请求，再通知新波次入场。
use crate::common::*;
use battle_core::{
    decision::DecisionPoint,
    engine::{BattleSession, BattleStep},
    model::*,
};

fn request(kind: RequestKind, id: &str) -> Effect {
    Effect::Request {
        kind,
        action: Some(id.into()),
        target: Target::SelfUnit,
    }
}

fn once(id: usize, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    Trigger {
        owner: UnitId(id).into(),
        event,
        subject: None,
        action: None,
        uses: 1,
        effects,
        expires_on: None,
        duration: 0,
    }
}

fn scene(kind: RequestKind, phase: bool) -> Scenario {
    let mut ally = unit(UnitId(0), 100.);
    ally.initial_energy = 100.;
    let mut pending = action("old", vec![damage(70., Target::AllEnemies)]);
    pending.kind = match kind {
        RequestKind::Ultimate | RequestKind::FreeUltimate => {
            pending.energy_cost = 100.;
            ActionKind::Ultimate
        }
        RequestKind::FollowUp => ActionKind::FollowUp,
        RequestKind::ExtraTurn => ActionKind::Basic,
        RequestKind::InsertEffects => ActionKind::InsertEffects,
        RequestKind::ExtraSkill => ActionKind::Skill,
    };
    ally.actions.push(pending);
    let mut s = scenario(vec![ally], vec![vec![unit(UnitId(1), 1.)]]);
    s.max_av = 50.;
    let old = if kind == RequestKind::ExtraSkill {
        Effect::RequestAreaSkill {
            action: "old".into(),
        }
    } else {
        request(kind, "old")
    };
    s.mechanics.triggers.push(once(
        0,
        BattleEvent::BattleStart,
        vec![old, damage(1200., Target::AllEnemies)],
    ));
    if phase {
        s.mechanics.enemy_phases.insert(
            UnitId(1),
            vec![EnemyPhase {
                max_hp: 1000.,
                ..Default::default()
            }],
        );
    } else {
        let mut enemy = unit(UnitId(2), 1.);
        enemy.actions.push(Action {
            kind: ActionKind::FollowUp,
            ..action("entry", vec![damage(13., Target::AllEnemies)])
        });
        s.waves.push(vec![enemy]);
        s.mechanics.triggers.push(once(
            2,
            BattleEvent::WaveStart,
            vec![request(RequestKind::FollowUp, "entry")],
        ));
    }
    s
}

#[test]
fn old_requests_expire_before_new_wave_entries_in_both_sessions() {
    for kind in [
        RequestKind::Ultimate,
        RequestKind::FreeUltimate,
        RequestKind::FollowUp,
        RequestKind::ExtraTurn,
        RequestKind::ExtraSkill,
        RequestKind::InsertEffects,
    ] {
        for phase in [true, false] {
            let s = scene(kind, phase);
            for mut session in [
                BattleSession::new(&s, 42).unwrap(),
                #[cfg(feature = "diagnostics")]
                BattleSession::new_player(&s, 42).unwrap(),
            ] {
                while let BattleStep::Decision(d) = session.advance().unwrap() {
                    assert_eq!(d.point, DecisionPoint::Insert, "{kind:?} phase={phase}");
                    let id = d.id;
                    session.submit(id, None).unwrap();
                }
                let r = session.into_result().unwrap();
                let enemy = state(&r, UnitId(if phase { 1 } else { 2 }));
                assert_eq!(
                    enemy.hp,
                    if phase { 930. } else { 1000. },
                    "{kind:?} phase={phase}"
                );
                let ally = state(&r, UnitId(0));
                close(ally.hp, if phase { 1000. } else { 987. });
                close(
                    ally.energy,
                    if phase && kind == RequestKind::Ultimate {
                        0.
                    } else {
                        100.
                    },
                );
            }
        }
    }
}
