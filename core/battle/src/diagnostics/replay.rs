//! 按完整决策脚本复现战斗，核对事件、观测和战果。
//!
//! 将操作文件解析为 [`ReplayScript`]，再调用 [`replay`]。返回的 [`ReplayReport`] 借用脚本。
use super::{
    replay_checks::{provided, provided_object, ResultExpectation, StateExpectation},
    BattleReport, Event, ScenarioFile,
};
use crate::{
    decision::{Decision, DecisionPoint, Observation},
    engine::{BattleSession, BattleStep, RecordedDraw},
    model::{ActionKind, EventId, UnitId},
};
use serde::{Deserialize, Serialize};

/// 按通用会话的决策顺序提交操作的 JSON 脚本。
///
/// `schema_version` 填 `1`。`steps` 按 [`BattleSession::new`] 实际开放的窗口排列，包括敌方选招、
/// 分段选择和空插入窗口。每步的 `point` 对应 [`DecisionPoint`]。在 `choice` 中用 `kind: "action"`、
/// 执行者实例号 `actor` 和动作名 `action` 选招，可用 `target` 点名。插入窗口用 `kind: "skip"` 放弃。
/// 回放在当前窗口的合法操作中按执行者和动作名查找。同名技能可加 `action_kind`，
/// 例如 `{"kind":"action","actor":0,"action":"shared","action_kind":"skill"}`。
/// 写明类别时严格匹配，仍有多个候选时返回错误。用 [`BattleSession::legal_operation_identity`]
/// 记录这三个字段。
///
/// 省略 `random_outcomes` 时按种子抽取。提供数组时启用严格回放，空数组表示全程没有需要记录的随机判定。
/// 开场记录省略 `step`，其后填从零开始的步骤下标，涵盖提交至下一次决策或终局之间的抽取。
/// 每条记录按顺序匹配执行者、动作和判定类型，命中判定还要匹配受击者。唯一候选和确定暴击结果无需记录。
///
/// 可用 `expect_opening` 检查首个决策或开场终局，用每步的 `expect_after` 检查下一次暂停时的状态，
/// 用 `expect_result` 核对战果。每步的 `expect` 按从本次提交开始计数的事件偏移 `offset` 检查事件。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ReplayScript {
    /// 本操作文件的格式版本。
    schema_version: u32,
    /// 每个决策点所需的一个显式选择。
    steps: Vec<ScriptStep>,
    /// 严格回放按顺序消费记录，省略此字段时使用给定种子。
    /// 单位使用公开实例号，开场独立事件的执行者使用场景配置的事件名。
    #[serde(default, deserialize_with = "provided")]
    random_outcomes: Option<Vec<RecordedDraw>>,
    /// 首个决策点的状态，开场结束战斗时核对终局。
    #[serde(default, deserialize_with = "provided_object")]
    expect_opening: Option<StateExpectation>,
    /// 战斗结果及终局状态，也适用于没有决策点的战斗。
    #[serde(default, deserialize_with = "provided_object")]
    expect_result: Option<ResultExpectation>,
}

/// 一个决策点及对应的选择与观察检查。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ScriptStep {
    /// 预期出现的决策窗口类型。
    point: DecisionPoint,
    /// 选择要执行的技能，或放弃插入机会。
    choice: Choice,
    /// 可选的事件身份与数值检查，偏移以本步开始为基准。
    #[serde(default)]
    expect: Vec<ExpectedEvent>,
    /// 提交后推进至下一决策点或终局时的状态。
    #[serde(default, deserialize_with = "provided_object")]
    expect_after: Option<StateExpectation>,
}

/// 用场景中的稳定标识指定技能，索引由当前合法列表确定。
#[derive(Debug, Deserialize, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
enum Choice {
    /// 放弃当前插入机会。空结构体变体使解析器检查多余字段。
    Skip {},
    /// 选择执行者和技能。
    Action {
        /// 本次决策中执行技能的战斗实例，重召后使用新实例。
        actor: UnitId,
        /// 该单位的技能 ID。
        action: String,
        /// 需要区分当前窗口的同名技能时提供。显式指定后只接受同类别的操作。
        #[serde(
            default,
            deserialize_with = "provided",
            skip_serializing_if = "Option::is_none"
        )]
        action_kind: Option<ActionKind>,
        /// 手选敌方或友方主目标的战斗实例。
        #[serde(default, skip_serializing_if = "Option::is_none")]
        target: Option<UnitId>,
    },
}

/// 待核对事件的身份及可选的 `amount` 数值。
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ExpectedEvent {
    /// 事件在本步中的零基偏移。
    offset: usize,
    /// 预期事件类型。
    kind: String,
    /// 事件执行者，可以是单位、独立轴或计时条。
    actor: EventId,
    /// 事件目标，与执行者使用同一套身份。
    target: Option<EventId>,
    /// 事件记录的技能 ID。
    action: Option<String>,
    /// 精确核对原始事件数值，单位与该事件的 `amount` 相同。
    /// 字段缺省时跳过数值核对，提供字段时必须是数值。
    #[serde(default, deserialize_with = "provided")]
    amount: Option<f64>,
}

impl ExpectedEvent {
    /// 对照已执行的事件，报告具体缺失或不一致的偏移。
    fn verify(&self, events: &[Event]) -> Result<(), String> {
        let actual = events
            .get(self.offset)
            .ok_or_else(|| format!("missing event at offset {}", self.offset))?;
        if actual.kind != self.kind
            || actual.actor != self.actor
            || actual.target != self.target
            || actual.action != self.action
        {
            return Err(format!(
                "event {} mismatch: expected {} actor {:?} action {:?} target {:?}, got {} actor {:?} action {:?} target {:?}",
                actual.index,
                self.kind,
                self.actor,
                self.action,
                self.target,
                actual.kind,
                actual.actor,
                actual.action,
                actual.target,
            ));
        }
        let Some(expected) = self.amount else {
            return Ok(());
        };
        if actual.amount != Some(expected) {
            let actual_amount = actual
                .amount
                .map_or_else(|| "missing".into(), |amount| amount.to_string());
            return Err(format!(
                "event {} ({}) amount mismatch: expected {expected}, got {actual_amount}",
                actual.index, actual.kind
            ));
        }
        Ok(())
    }
}

/// 回放按战斗实例和技能标识保存合法操作。
#[derive(Debug, Serialize)]
struct NamedOperation {
    /// 执行者 ID。
    actor: UnitId,
    /// 技能 ID。
    action: String,
    /// 本步按类别提交时一并列出各候选的类别。
    #[serde(skip_serializing_if = "Option::is_none")]
    action_kind: Option<ActionKind>,
    /// 分段选人时，记录本次提交前可手选的目标 ID。
    #[serde(skip_serializing_if = "Option::is_none")]
    primary_targets: Option<Vec<UnitId>>,
}

/// 单次决策的输入、提交前的观测与对应回放范围。
#[derive(Debug, Serialize)]
struct ReplayStep<'a> {
    /// 本会话内的决策编号。
    decision_id: u64,
    /// 实际出现的决策类型。
    point: DecisionPoint,
    /// 当前波次，首波为 1。
    wave: usize,
    /// 提交前的行动轴、预算和单位状态。
    observation: Observation,
    /// 当时可选的单位和技能。
    legal: Vec<NamedOperation>,
    /// 已提交的选择。
    choice: &'a Choice,
    /// 提交前的事件位置，包含于本步范围中。
    event_start: usize,
    /// 提交返回后的事件位置。此前是提交阶段，此后是推进阶段。
    event_after_submit: usize,
    /// 到下一决策或终局时的事件位置，不包含于本步范围中。
    event_end: usize,
}

/// 按决策顺序保留观测和整场跟踪记录的回放结果。
///
/// 用 [`Self::decision_observations`] 读取提交前的战况，最后用 [`Self::battle_result`] 核对战果。
/// 序列化后，每步的事件范围为 `event_start..event_end`，`event_after_submit` 分隔提交和推进产生的事件。
/// 严格回放成功时，报告还包含已用完的 `random_outcomes`。
#[derive(Debug, Serialize)]
pub struct ReplayReport<'a> {
    /// 战斗结果与完整事件数组。
    #[serde(flatten)]
    battle: BattleReport,
    /// 按会话决策顺序排列的记录。
    steps: Vec<ReplayStep<'a>>,
    /// 严格回放成功时，返回按顺序全部消费的随机记录。
    #[serde(skip_serializing_if = "Option::is_none")]
    random_outcomes: Option<&'a [RecordedDraw]>,
}

impl ReplayReport<'_> {
    /// 读取生成本次回放的会话战果。
    pub fn battle_result(&self) -> &crate::model::BattleResult {
        &self.battle.result
    }

    /// 按脚本顺序读取每次提交前的观测。
    pub fn decision_observations(&self) -> impl Iterator<Item = &Observation> {
        self.steps.iter().map(|step| &step.observation)
    }
}

/// 在新会话中执行完整脚本，返回提交前的观测和终局战果。
///
/// # 示例
///
/// 单挑场景的第一步放弃插入，第二步施放普攻。严格回放用第 1 号步骤的记录指定本击暴击。
///
/// ```
/// use battle_core::{
///     diagnostics::{replay::{replay, ReplayScript}, ScenarioFile},
///     model::Outcome,
/// };
///
/// let file = ScenarioFile::from_slice(include_bytes!(concat!(
///     env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"
/// )))?;
/// let script: ReplayScript = serde_json::from_str(r#"{
///     "schema_version": 1,
///     "steps": [
///         {"point":"insert", "choice":{"kind":"skip"}},
///         {"point":"normal_turn", "choice":{"kind":"action", "actor":0, "action":"basic"}}
///     ],
///     "random_outcomes": [
///         {"step":1, "actor":0, "action":"basic",
///          "result":{"kind":"critical", "target":1, "critical":true}}
///     ]
/// }"#).map_err(|e| e.to_string())?;
/// let report = replay(&file, 42, &script)?;
/// assert_eq!(report.decision_observations().count(), 2);
/// assert_eq!(report.battle_result().outcome, Outcome::Victory);
/// # Ok::<(), String>(())
/// ```
///
/// # 错误
///
/// 步骤缺失、多余或非法，随机记录不匹配，事件或状态与预期不符，跟踪截断或模拟失败时返回错误。
/// 可修正脚本后用原场景重新回放。
pub fn replay<'a>(
    file: &ScenarioFile,
    seed: u64,
    script: &'a ReplayScript,
) -> Result<ReplayReport<'a>, String> {
    if script.schema_version != 1 {
        return Err(format!(
            "unsupported replay schema version {}",
            script.schema_version
        ));
    }
    let opening_error = |error| match &script.random_outcomes {
        Some(_) => format!("opening: {error}"),
        None => error,
    };
    let mut session =
        BattleSession::with_recorded_random(&file.battle, seed, script.random_outcomes.clone())
            .map_err(opening_error)?;
    let mut next = advance(&mut session).map_err(opening_error)?;
    verify_boundary(&session, next.as_ref(), script.expect_opening.as_ref())
        .map_err(|error| format!("opening state: {error}"))?;
    let mut steps = Vec::new();
    for (index, entry) in script.steps.iter().enumerate() {
        let decision = next.ok_or_else(|| format!("battle finished before script step {index}"))?;
        let context = format!("script step {index}, decision {}", decision.id);
        if entry.point != decision.point {
            return Err(format!(
                "{context}: expected {:?}, got {:?}",
                entry.point, decision.point
            ));
        }
        let step_error = |error| format!("{context}: {error}");
        let event_start = session.replay_trace()?.len();
        let wave = session.replay_wave();
        let legal = entry
            .choice
            .submit(&mut session, index, &decision)
            .map_err(step_error)?;
        let event_after_submit = session.replay_trace()?.len();
        next = advance(&mut session).map_err(step_error)?;
        let trace = session.replay_trace()?;
        for check in &entry.expect {
            check.verify(&trace[event_start..]).map_err(step_error)?;
        }
        verify_boundary(&session, next.as_ref(), entry.expect_after.as_ref())
            .map_err(|error| format!("{context}, state after: {error}"))?;
        steps.push(ReplayStep {
            decision_id: decision.id,
            point: decision.point,
            wave,
            observation: decision.observation,
            legal,
            choice: &entry.choice,
            event_start,
            event_after_submit,
            event_end: trace.len(),
        });
    }
    if let Some(decision) = next {
        return Err(format!(
            "script ended before decision {} ({:?})",
            decision.id, decision.point
        ));
    }
    session.replay_trace()?;
    if let Some(expected) = &script.expect_result {
        let result = session
            .replay_result()
            .ok_or("battle has no terminal snapshot")?;
        expected
            .verify(session.replay_wave(), result)
            .map_err(|error| format!("result: {error}"))?;
    }
    Ok(ReplayReport {
        battle: file.report(session.into_result()?, seed),
        steps,
        random_outcomes: script.random_outcomes.as_deref(),
    })
}

/// 复用回放循环已取得的决策或终局快照。
fn verify_boundary(
    session: &BattleSession<'_>,
    next: Option<&Decision>,
    expected: Option<&StateExpectation>,
) -> Result<(), String> {
    let Some(expected) = expected else {
        return Ok(());
    };
    let step = match next {
        Some(decision) => BattleStep::Decision(decision),
        None => BattleStep::Finished(
            session
                .replay_result()
                .ok_or("battle has no terminal snapshot")?,
        ),
    };
    expected.verify(session.replay_wave(), step)
}

/// 推进到下一决策并取出快照，便于继续提交和读取事件。
fn advance(session: &mut BattleSession<'_>) -> Result<Option<Decision>, String> {
    let next = match session.advance()? {
        BattleStep::Decision(decision) => Some(decision.clone()),
        BattleStep::Finished(_) => None,
    };
    session.check_random_interval(next.is_none())?;
    Ok(next)
}

impl Choice {
    /// 将公开操作位置转为战斗实例，保留合法列表顺序。
    /// 用实例和技能标识匹配合法操作，提交时沿用原操作的公开位置。
    fn submit(
        &self,
        session: &mut BattleSession<'_>,
        index: usize,
        decision: &Decision,
    ) -> Result<Vec<NamedOperation>, String> {
        let typed = matches!(
            self,
            Self::Action {
                action_kind: Some(_),
                ..
            }
        );
        let mut legal = Vec::with_capacity(decision.legal.len());
        for op in &decision.legal {
            let (actor, action, kind) = session.legal_operation_identity(decision.id, op)?;
            legal.push(NamedOperation {
                actor,
                action: action.into(),
                action_kind: typed.then_some(kind),
                primary_targets: if decision.point == DecisionPoint::SegmentTarget {
                    Some(session.legal_primary_targets(decision.id, op)?)
                } else {
                    None
                },
            });
        }

        let Self::Action {
            actor,
            action,
            action_kind,
            target,
        } = self
        else {
            session.set_random_step(index);
            session.submit(decision.id, None)?;
            return Ok(legal);
        };
        let mut matching = decision.legal.iter().zip(&legal).filter(|(_, name)| {
            &name.actor == actor
                && &name.action == action
                && (action_kind.is_none() || &name.action_kind == action_kind)
        });
        let label = || match action_kind {
            Some(kind) => format!("{actor}/{action:?} ({kind:?})"),
            None => format!("{actor}/{action:?}"),
        };
        let (selected, _) = matching
            .next()
            .ok_or_else(|| format!("illegal operation {}", label()))?;
        if matching.next().is_some() {
            return Err(format!("ambiguous operation {}", label()));
        }
        let operation = selected.clone();
        session.set_random_step(index);
        match target {
            Some(id) => session.submit_targeted(decision.id, operation, *id)?,
            None => session.submit(decision.id, Some(operation))?,
        }
        Ok(legal)
    }
}
