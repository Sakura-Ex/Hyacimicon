//! 对每个公开示例逐项试选，用另一场同种子的完整事件记录检查主会话的独立性。

use battle_core::{
    decision::Decision,
    diagnostics::ScenarioFile,
    engine::{BattleSession, BattleStep},
    model::Scenario,
};

fn try_menu(session: &BattleSession<'_>, decision: &Decision) -> Result<(), String> {
    let id = decision.id;
    for op in &decision.legal {
        let targets = session.optional_primary_targets(id, op)?;
        if !targets.is_empty() {
            assert_eq!(targets, session.legal_primary_targets(id, op)?);
        }
        let mut implicit = session.fork()?;
        implicit.submit(id, Some(op.clone()))?;
        implicit.advance()?;
        for target in targets {
            let mut selected = session.fork()?;
            selected.submit_targeted(id, op.clone(), target)?;
            selected.advance()?;
        }
    }
    Ok(())
}

fn compare_sessions(scene: &Scenario, seed: u64, last: bool) -> Result<(), String> {
    let mut original = BattleSession::with_trace(scene, seed, true)?;
    let mut control = BattleSession::with_trace(scene, seed, true)?;
    while let BattleStep::Decision(d) = original.advance()? {
        let d = d.clone();
        let BattleStep::Decision(expected) = control.advance()? else {
            return Err(format!("对照会话在决策 {} 前已结束", d.id));
        };
        assert_eq!(d.id, expected.id);
        assert_eq!(d.point, expected.point);
        assert_eq!(d.legal, expected.legal);
        try_menu(&original, &d).map_err(|e| format!("决策 {} 试选失败，{e}", d.id))?;
        let choice = if last {
            d.legal.last()
        } else {
            d.legal.first()
        };
        original.submit(d.id, choice.cloned())?;
        control.submit(d.id, choice.cloned())?;
    }
    assert!(matches!(control.advance()?, BattleStep::Finished(_)));
    assert_eq!(
        serde_json::to_value(original.into_result()?).unwrap(),
        serde_json::to_value(control.into_result()?).unwrap()
    );
    Ok(())
}

#[test]
fn listed_operations_and_targets_run_on_forks_without_changing_the_original_trace() {
    let cases: [(&str, &[u8]); 6] = [
        ("duel", include_bytes!("../../examples/duel.json")),
        (
            "team-waves",
            include_bytes!("../../examples/team-waves.json"),
        ),
        (
            "linked-counter",
            include_bytes!("../../examples/linked-counter.json"),
        ),
        (
            "opening-summon",
            include_bytes!("../../examples/opening-summon.json"),
        ),
        (
            "revival-budget",
            include_bytes!("../../examples/revival-budget.json"),
        ),
        (
            "anaxa-s2-full-battle",
            include_bytes!("../../examples/anaxa-s2-full-battle.json"),
        ),
    ];
    for (name, data) in cases {
        let scene = ScenarioFile::from_slice(data).unwrap().battle;
        for seed in [0, 42, 4_294_967_297] {
            for last in [false, true] {
                compare_sessions(&scene, seed, last)
                    .unwrap_or_else(|e| panic!("{name}, seed={seed}, last={last}, {e}"));
            }
        }
    }
}
