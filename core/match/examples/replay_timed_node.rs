//! Replay one ordinary timed node and preview its squad HP settlement.

use std::{env, fs};

use battle_core::diagnostics::{
    ScenarioFile,
    replay::{ReplayReport, ReplayScript, replay},
};
use battle_core::model::Outcome;
use match_core::progress::{DefeatProgress, DefeatProgressPlan, EnemyDefeatWeight};
use match_core::settle_ordinary_timed_node_hp;
use run_core::{
    HpChange, OrdinaryTimedNodeHpRule, SquadHpLosses, TimedNodeHpInput, TimedNodeHpSettlement,
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

/// Caller-resolved context for an ordinary timed node without a threshold penalty.
#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct NodeContext {
    hp_before: u32,
    hp_cap: u32,
    base_loss: u32,
    progress_loss_coefficient: u32,
    progress_percent: Option<f64>,
    post_battle_healing: Option<u32>,
    #[serde(default)]
    insurance_available: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    defeat_progress_weights: Option<Vec<EnemyDefeatWeight>>,
}

impl NodeContext {
    fn from_slice(bytes: &[u8]) -> Result<Self, String> {
        if bytes
            .iter()
            .copied()
            .find(|byte| !byte.is_ascii_whitespace())
            != Some(b'{')
        {
            return Err("expected a JSON object".into());
        }
        serde_json::from_slice(bytes).map_err(|error| error.to_string())
    }

    fn settlement_input(&self) -> TimedNodeHpInput {
        TimedNodeHpInput {
            hp_before: self.hp_before,
            hp_cap: self.hp_cap,
            rule: OrdinaryTimedNodeHpRule {
                base_loss: self.base_loss,
                progress_loss_coefficient: self.progress_loss_coefficient,
            },
            progress_percent: self.progress_percent,
            post_battle_healing: self.post_battle_healing,
            insurance_available: self.insurance_available,
        }
    }
}

fn change_report(change: HpChange) -> Value {
    json!({"requested": change.requested, "applied": change.applied})
}

fn loss_report(losses: SquadHpLosses) -> Value {
    json!({
        "base": change_report(losses.base),
        "progress": change_report(losses.progress),
        "hp_after_losses": losses.hp_after_losses,
    })
}

/// Encode only values established by the preview.
fn settlement_report(settlement: TimedNodeHpSettlement) -> Value {
    match settlement {
        TimedNodeHpSettlement::Incomplete => json!({"status": "incomplete"}),
        TimedNodeHpSettlement::ProgressUnknown => json!({"status": "progress_unknown"}),
        TimedNodeHpSettlement::RecoveryUnknown { losses } => {
            json!({"status": "recovery_unknown", "losses": loss_report(losses)})
        }
        TimedNodeHpSettlement::Settled {
            losses,
            recovery,
            insurance_used,
            hp_after,
        } => json!({
            "status": "settled",
            "losses": loss_report(losses),
            "recovery": change_report(recovery),
            "insurance_used": insurance_used,
            "hp_after": hp_after,
        }),
    }
}

/// Stable decision and terminal progress readings for the explicit defeat-weight plan.
#[derive(Serialize)]
struct ProgressCheckpoint {
    av: f64,
    progress: Option<DefeatProgress>,
}

fn progress_checkpoints(
    plan: &DefeatProgressPlan<'_>,
    replay: &ReplayReport<'_>,
) -> Result<Vec<ProgressCheckpoint>, &'static str> {
    let result = replay.battle_result();
    let states = replay
        .decision_observations()
        .map(|observation| (observation.now, observation.units.as_slice()))
        .chain(std::iter::once((
            result.elapsed_av,
            result.units.as_slice(),
        )));
    let mut checkpoints = Vec::<ProgressCheckpoint>::new();
    for (av, units) in states {
        let progress = plan.measure(units)?;
        if checkpoints
            .last()
            .is_none_or(|last| last.progress != progress)
        {
            checkpoints.push(ProgressCheckpoint { av, progress });
        }
    }
    Ok(checkpoints)
}

fn preview(
    scenario: &ScenarioFile,
    seed: u64,
    operations: &ReplayScript,
    node: NodeContext,
) -> Result<Value, String> {
    if scenario.settlement.is_some() {
        return Err(
            "scenario: remove mechanics.settlement to preview the ordinary timed node".into(),
        );
    }
    if node.progress_percent.is_some() && node.defeat_progress_weights.is_some() {
        return Err(
            "node context: supply an effective progress percent or defeat progress weights".into(),
        );
    }
    let plan = node
        .defeat_progress_weights
        .as_deref()
        .map(|weights| DefeatProgressPlan::new(&scenario.battle, weights))
        .transpose()
        .map_err(|error| format!("node context: {error}"))?;
    let battle = replay(scenario, seed, operations).map_err(|error| format!("replay: {error}"))?;
    let result = battle.battle_result();
    let mut input = node.settlement_input();
    let mut progress = None;
    if let Some(plan) = plan {
        let checkpoints = progress_checkpoints(&plan, &battle)
            .map_err(|error| format!("defeat progress: {error}"))?;
        if result.outcome != Outcome::Incomplete {
            input.progress_percent = checkpoints
                .last()
                .and_then(|checkpoint| checkpoint.progress.as_ref())
                .map(DefeatProgress::exact_percent);
        }
        progress = Some(json!({
            "checkpoints": checkpoints,
            "effective_progress_percent": input.progress_percent,
        }));
    }
    let squad_hp = settle_ordinary_timed_node_hp(result, input)
        .map_err(|error| format!("squad HP: {error}"))?;
    let mut report = json!({
        "battle": battle,
        "node_context": node,
        "ordinary_timed_node_hp": settlement_report(squad_hp),
    });
    if let Some(progress) = progress {
        report["ordinary_defeat_progress"] = progress;
    }
    Ok(report)
}

fn main() -> Result<(), String> {
    let args = env::args().collect::<Vec<_>>();
    let [_, scenario_path, seed, operations_path, context_path] = args.as_slice() else {
        return Err("usage: replay_timed_node SCENARIO.json SEED OPERATIONS.json NODE.json".into());
    };
    let seed = seed
        .parse()
        .map_err(|_| "seed must be an unsigned integer")?;
    let read = |path: &str| fs::read(path).map_err(|error| format!("{path}: {error}"));
    let scenario = ScenarioFile::from_slice(&read(scenario_path)?)
        .map_err(|error| format!("scenario: {error}"))?;
    let operations = serde_json::from_slice(&read(operations_path)?)
        .map_err(|error| format!("operations: {error}"))?;
    let node = NodeContext::from_slice(&read(context_path)?)
        .map_err(|error| format!("node context: {error}"))?;
    let report = preview(&scenario, seed, &operations, node)?;
    println!(
        "{}",
        serde_json::to_string_pretty(&report).map_err(|error| error.to_string())?
    );
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn previews_itemized_hp_after_the_existing_revival_replay() {
        let scenario =
            ScenarioFile::from_slice(include_bytes!("../../battle/examples/revival-budget.json"))
                .unwrap();
        let script = serde_json::from_slice(include_bytes!(
            "../../battle/examples/revival-budget-operations.json"
        ))
        .unwrap();
        let node = NodeContext::from_slice(
            br#"{"hp_before":92,"hp_cap":100,"base_loss":5,"progress_loss_coefficient":10,
                 "progress_percent":20,"post_battle_healing":2}"#,
        )
        .unwrap();

        let report = preview(&scenario, 42, &script, node).unwrap();
        assert_eq!(report["battle"]["outcome"], json!("defeat"));
        assert_eq!(
            report["battle"]["termination"],
            json!("av_budget_exhausted")
        );
        assert_eq!(report["battle"]["remaining_av"], json!(0.0));
        assert_eq!(report["battle"]["penalty_av"], json!(50.0));
        assert_eq!(
            report["ordinary_timed_node_hp"],
            json!({
                "status": "settled",
                "losses": {
                    "base": {"requested": 5, "applied": 5},
                    "progress": {"requested": 8, "applied": 8},
                    "hp_after_losses": 79,
                },
                "recovery": {"requested": 2, "applied": 2},
                "hp_after": 81,
                "insurance_used": false,
            })
        );
    }

    #[test]
    fn preview_derives_zero_progress_when_only_an_ally_was_defeated_and_revived() {
        let scenario =
            ScenarioFile::from_slice(include_bytes!("../../battle/examples/revival-budget.json"))
                .unwrap();
        let script = serde_json::from_slice(include_bytes!(
            "../../battle/examples/revival-budget-operations.json"
        ))
        .unwrap();
        let node = NodeContext::from_slice(
            br#"{"hp_before":92,"hp_cap":100,"base_loss":5,"progress_loss_coefficient":10,
                 "defeat_progress_weights":[{"enemy_id":"striker","weight":3}],"post_battle_healing":2}"#,
        )
        .unwrap();

        let report = preview(&scenario, 42, &script, node).unwrap();
        assert_eq!(
            report["ordinary_defeat_progress"]["effective_progress_percent"],
            json!(0.0)
        );
        assert_eq!(
            report["ordinary_defeat_progress"]["checkpoints"]
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert_eq!(report["ordinary_timed_node_hp"]["hp_after"], json!(79));
        assert_eq!(report["node_context"]["progress_percent"], Value::Null);
    }

    #[test]
    fn preview_rejects_conflicting_progress_inputs() {
        let scenario =
            ScenarioFile::from_slice(include_bytes!("../../battle/examples/revival-budget.json"))
                .unwrap();
        let script = serde_json::from_slice(include_bytes!(
            "../../battle/examples/revival-budget-operations.json"
        ))
        .unwrap();
        let node = NodeContext::from_slice(
            br#"{"hp_before":92,"hp_cap":100,"base_loss":5,"progress_loss_coefficient":10,
                 "progress_percent":20,"defeat_progress_weights":[{"enemy_id":"striker","weight":3}]}"#,
        )
        .unwrap();
        assert_eq!(
            preview(&scenario, 42, &script, node).unwrap_err(),
            "node context: supply an effective progress percent or defeat progress weights"
        );
    }
}
