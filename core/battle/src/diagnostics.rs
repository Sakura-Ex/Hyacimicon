//! 加载诊断场景、跟踪事件并核对回放。
//!
//! 用 [`ScenarioFile::from_slice`] 解析场景。要查看自动战斗的事件，调用 [`simulate`] 并开启跟踪。
//! 要按操作脚本核对每一步，使用 [`replay::replay`]。
use crate::model::{AttackType, BattleResult, EventId, Scenario};
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};

#[derive(Clone, Debug, Serialize)]
/// 诊断构建中按顺序保存的观察记录。
pub struct Event {
    /// 从零开始的事件序号。
    pub index: u32,
    /// 该记录发生时的 AV。
    pub av: f64,
    /// 观察记录种类，例如 damage、heal、death。
    pub kind: String,
    /// 执行者的实例、独立轴或计时条身份。
    pub actor: EventId,
    /// 分段记录中的来源单位，传统召唤物指向所属角色。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_unit: Option<crate::model::UnitId>,
    /// 来源单位在事件发生时的阵营。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub source_ally: Option<bool>,
    /// 分段记录中实际开始施放的动作类型。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub action_kind: Option<crate::model::ActionKind>,
    /// 有明确目标时记录目标的事件身份。
    pub target: Option<EventId>,
    /// 触发事件的动作标识。
    pub action: Option<String>,
    /// 按所属效果解释的数值或变化量。
    pub amount: Option<f64>,
    /// 该伤害是否暴击。
    pub critical: Option<bool>,
    /// 本次命中类别。
    pub attack_type: Option<AttackType>,
    /// 来源规则赋予本次命中的额外攻击类别。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub regarded_attack_type: Option<AttackType>,
}

/// 开发场景的资料来源，独立于正式战斗输入。
#[derive(Clone, Debug, Default, Deserialize, Serialize)]
pub struct Provenance {
    /// 游戏资料版本。
    pub game_version: String,
    /// 数据快照标识。
    pub data_snapshot: String,
    /// 人工场景的用途说明。
    pub description: String,
}

/// 开发工具读取的场景及其附加信息。
#[derive(Clone, Debug)]
pub struct ScenarioFile {
    /// 局面组装完成后供引擎直接运行的配置。
    pub battle: Scenario,
    /// 场景的资料来源。
    pub provenance: Provenance,
    /// 人工近似与假设。
    pub assumptions: Vec<String>,
    /// 解析后的场景 JSON 去除装配展示名后的 SHA-256，包含来源和假设等附加信息。
    pub fingerprint: String,
    /// 开发示例使用的临时整局结算。
    pub settlement: Option<settlement::SettlementPolicy>,
}

pub(crate) fn deserialize_mechanics<'de, D: serde::Deserializer<'de>>(
    deserializer: D,
) -> Result<crate::model::Mechanics, D::Error> {
    use serde::de::Error;
    let scenario_json::UniqueValue(value) = scenario_json::UniqueValue::deserialize(deserializer)?;
    if !value.is_object() {
        return Err(D::Error::custom("expected a mechanics object"));
    }
    serde_json::from_value(value).map_err(D::Error::custom)
}

/// 按字段从场景中取出诊断信息，保留缺省和显式 null 的区别。
fn take_field<T: DeserializeOwned>(
    object: &mut Map<String, Value>,
    name: &str,
) -> Result<Option<T>, String> {
    object
        .remove(name)
        .map(serde_json::from_value)
        .transpose()
        .map_err(|e| e.to_string())
}

impl ScenarioFile {
    /// 解析开发 JSON，拆出附加信息并构造战斗配置。
    ///
    /// 解析时检查实例编号、选敌配置和结算权重引用，并计算 [`Self::fingerprint`]。
    /// 效果、条件、表达式、元素选择和资源定位按标签检查字段。无参数选项只接受标签，
    /// 多余字段即使填 `null` 也会返回错误。省略可选字段时沿用各自的默认值。
    /// 要在开战前校验场景并绑定动作、状态和监听器，用 [`crate::engine::PreparedBattle::new`]。
    pub fn from_slice(bytes: &[u8]) -> Result<Self, String> {
        let scenario_json::UniqueValue(mut value) =
            serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
        // 展示名随场景恢复，指纹仅排除这一张表，保留实际配置和资料来源。
        let names = value
            .pointer_mut("/mechanics/characters")
            .and_then(Value::as_object_mut)
            .and_then(|characters| characters.remove("names"));
        let fingerprint = format!(
            "{:x}",
            Sha256::digest(serde_json::to_vec(&value).map_err(|e| e.to_string())?)
        );
        if let Some(names) = names {
            value["mechanics"]["characters"]["names"] = names;
        }
        let object = value
            .as_object_mut()
            .ok_or("scenario file must be an object")?;
        let provenance = take_field(object, "provenance")?.unwrap_or_default();
        for key in ["schema_version", "ruleset", "unsupported_mechanics"] {
            object.remove(key);
        }
        let mut assumptions = Vec::new();
        let mut settlement: Option<settlement::SettlementPolicy> = None;
        if let Some(mechanics) = object.get_mut("mechanics").and_then(Value::as_object_mut) {
            assumptions = take_field(mechanics, "assumptions")?.unwrap_or_default();
            settlement = take_field(mechanics, "settlement")?;
        }
        let battle: Scenario = serde_json::from_value(value).map_err(|e| e.to_string())?;
        battle.validate_lineup_ids()?;
        battle.mechanics.validate_enemy_selection(&battle.allies)?;
        if let Some(policy) = &settlement {
            policy.validate_enemies(&battle)?;
        }
        Ok(Self {
            battle,
            provenance,
            assumptions,
            fingerprint,
            settlement,
        })
    }

    /// 将战斗结果与来源合并为报告，并在工具侧应用可选临时结算。
    pub fn report(&self, result: BattleResult, seed: u64) -> BattleReport {
        let settlement = self.settlement.as_ref().map(|policy| {
            let defeated = result
                .units
                .iter()
                .filter(|u| !u.ally && !u.alive)
                .map(|u| u.id)
                .collect();
            settlement::settle(policy, defeated, result.outcome)
        });
        BattleReport {
            result,
            seed,
            provenance: self.provenance.clone(),
            scenario_sha256: self.fingerprint.clone(),
            assumptions: self.assumptions.clone(),
            settlement,
        }
    }
}

/// 开发报告，正式构建排除整个类型。
#[derive(Clone, Debug, Serialize)]
pub struct BattleReport {
    /// 引擎返回的本场结果。
    #[serde(flatten)]
    pub result: BattleResult,
    /// 模拟器种子，JSON 保留完整 64 位。
    #[serde(serialize_with = "seed_decimal::serialize")]
    pub seed: u64,
    /// 场景来源。
    pub provenance: Provenance,
    /// 场景指纹，忽略角色、光锥和套装展示名。
    pub scenario_sha256: String,
    /// 人工场景采用的近似假设。
    pub assumptions: Vec<String>,
    /// 工具侧执行的临时结算。
    pub settlement: Option<settlement::SettlementResult>,
}

pub mod replay;
mod replay_checks;
mod scenario_json;
pub(crate) use scenario_json::no_parameters;
pub mod settlement;

/// 运行内置自动战斗。`trace` 为真时记录整场事件，读取前请检查 [`BattleResult::trace_truncated`]。
pub fn simulate(input: &Scenario, seed: u64, trace: bool) -> Result<BattleResult, String> {
    simulate_cancellable(input, seed, trace, &mut || false)
}

/// 运行可取消的开发场景，保持正式执行的调度与取消时点。
pub fn simulate_cancellable(
    input: &Scenario,
    seed: u64,
    trace: bool,
    cancel: &mut impl FnMut() -> bool,
) -> Result<BattleResult, String> {
    crate::engine::BattleSession::with_trace(input, seed, trace)?.run_automatic(cancel)
}

/// 使用外部策略运行开发场景，并按 trace 选项收集回放。
pub fn simulate_with_policy(
    input: &Scenario,
    seed: u64,
    trace: bool,
    cancel: &mut impl FnMut() -> bool,
    policy: &mut impl crate::decision::Policy,
) -> Result<BattleResult, String> {
    crate::engine::BattleSession::with_trace(input, seed, trace)?.run_with_policy(cancel, policy)
}
/// JSON transports full-width seeds as strings so TypeScript cannot round them.
pub mod seed_decimal {
    use serde::{Deserialize, Deserializer, Serializer};
    /// 将完整 u64 随机种子输出为十进制字符串。
    pub fn serialize<S: Serializer>(value: &u64, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.serialize_str(&value.to_string())
    }
    /// 从纯十进制字符串读取完整 u64，格式或范围错误时返回解析错误。
    pub fn deserialize<'de, D: Deserializer<'de>>(deserializer: D) -> Result<u64, D::Error> {
        let text = String::deserialize(deserializer)?;
        if text.is_empty() || !text.bytes().all(|c| c.is_ascii_digit()) {
            return Err(serde::de::Error::custom(
                "seed must be a decimal u64 string",
            ));
        }
        text.parse().map_err(serde::de::Error::custom)
    }
}
