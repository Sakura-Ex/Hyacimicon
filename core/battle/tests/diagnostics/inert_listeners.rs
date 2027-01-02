//! 空监听可以启用事件采集。相同输入下，决定操作的可见信息和最终战果应保持一致。

use battle_core::{
    diagnostics::ScenarioFile,
    engine::{simulate, BattleSession, BattleStep},
    model::{BattleEvent, Scenario, Trigger},
};
use serde_json::Value;

struct Observations {
    automatic: Value,
    windows: Vec<Value>,
    manual: Value,
}

fn observe(scene: &Scenario, seed: u64) -> Result<Observations, String> {
    let automatic = serde_json::to_value(simulate(scene, seed)?).unwrap();
    let mut session = BattleSession::new(scene, seed)?;
    let mut windows = Vec::new();
    while let BattleStep::Decision(decision) = session.advance()? {
        let decision = decision.clone();
        let id = decision.id;
        let targets = decision
            .legal
            .iter()
            .map(|op| session.optional_primary_targets(id, op))
            .collect::<Result<Vec<_>, _>>()?;
        windows.push(serde_json::to_value((&decision, &targets)).unwrap());

        // 轮换菜单项，穿插默认选人、首项和末项，覆盖同一场战斗的不同提交路径。
        if decision.legal.is_empty() {
            session.submit(id, None)?;
            continue;
        }
        let index = windows.len() % decision.legal.len();
        let op = decision.legal[index].clone();
        let primary = match windows.len() % 3 {
            0 => targets[index].first(),
            1 => targets[index].last(),
            _ => None,
        };
        if let Some(&target) = primary {
            session.submit_targeted(id, op, target)?;
        } else {
            session.submit(id, Some(op))?;
        }
    }
    Ok(Observations {
        automatic,
        windows,
        manual: serde_json::to_value(session.into_result()?).unwrap(),
    })
}

#[test]
fn empty_listeners_preserve_decision_windows_targets_and_results() {
    use BattleEvent::*;
    let hooks = [
        BeforeDamage,
        DamageResolved,
        BeforeGroupHit,
        BeforeFirstHit,
        BeforeBeingAttacked,
        BeforeAttackHit,
        ActionTargetResolved,
        Hit,
        AttackSegmentEnd,
        AttackCompleted,
        AfterBeingAttacked,
        UnitAttacked,
        HpLost,
        HpChanged,
        UnitHpLost,
        HpGuardCheck,
        Heal,
        EnergyChanged,
        EnergyGained,
        EnergySpent,
        SkillPointsGained,
        SkillPointsSpent,
        DynamicValueChanged,
        TimerExpired,
        ShieldGained,
        ShieldBroken,
        ShieldExpired,
        ModifierAdded,
        ModifierRemoved,
        MemospriteExit,
        TurnStart,
        TurnEnd,
        ActionStart,
        ActionEnd,
        Death,
        Revive,
    ];
    for (name, data) in super::EXAMPLES {
        let scene = ScenarioFile::from_slice(data).unwrap().battle;
        let owner = scene.allies[0].id;
        let seed = 42;
        let baseline = observe(&scene, seed).unwrap();
        for events in hooks.chunks(1).chain(std::iter::once(hooks.as_slice())) {
            let mut watched = scene.clone();
            for &event in events {
                watched
                    .mechanics
                    .register_trigger(Trigger::new(owner, event, vec![]));
            }
            let other =
                observe(&watched, seed).unwrap_or_else(|error| panic!("{name} {events:?} {error}"));
            assert_eq!(
                baseline.windows.len(),
                other.windows.len(),
                "{name} {events:?}"
            );
            for (i, (left, right)) in baseline.windows.iter().zip(&other.windows).enumerate() {
                assert_eq!(left, right, "{name} {events:?} 决策窗口 {i}");
            }
            assert_eq!(
                baseline.automatic, other.automatic,
                "{name} {events:?} 自动"
            );
            assert_eq!(baseline.manual, other.manual, "{name} {events:?} 手动");
        }
    }
}
