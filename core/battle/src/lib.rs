//! 单场战斗引擎。给定参战单位、动作、波次和随机种子，可以自动结算、逐步选招或统计多场胜率。
//!
//! # 按任务选入口
//!
//! | 我想做什么 | 从这里开始 | 得到什么 |
//! | --- | --- | --- |
//! | 自动打完一场 | [engine::simulate] | 内置策略为双方选招，返回 [model::BattleResult] |
//! | 在界面上让玩家操作 | [engine::BattleSession::new_player] | 玩家决策时暂停，敌方自动选招 |
//! | 用模型选招 | [engine::simulate_with_policy] + [decision::Policy] | 策略在开放的决策窗口收到可见战况和合法操作，可保留记忆 |
//! | 等外部进程返回操作 | [engine::BattleSession::new] | 双方需要外部选招时暂停，等待期间保留整场状态 |
//! | 只按候选列表选招 | [engine::BattleSession::run_with_choices] | 回调选操作，引擎按默认规则选敌 |
//! | 从同一局面试两种打法 | [engine::BattleSession::fork] | 复制等待提交的会话，分别推进状态、队列和随机流 |
//! | 同一配置反复开局 | [engine::PreparedBattle::new] | 复用已校验的布阵，每次用新种子启动 |
//! | 统计胜率或找出失败样本 | [batch::run_batch] 或 [batch::run_batch_parallel] | 胜率和完成数。启用 `diagnostics` 后还可查看逐场种子和战果摘要 |
//! | 中途停止计算 | [engine::simulate_cancellable] 或 [engine::BattleSession::advance_cancellable] | 在调度边界检查取消请求 |
//!
//! # 如何读一场战果
//!
//! 调用方把账号配置和当前阵容组装成 [model::Scenario]。引擎借用场景，调用方根据战果处理节点收益和跨场资源。
//!
//! 1. 先看 [model::Outcome] 和 [model::Termination]。例如取消会得到 `Incomplete` 和 `Cancelled`。输入或执行错误通过 `Err` 返回。
//! 2. 比较通关速度时一起看 `waves_cleared`、`elapsed_av`（实际推进的行动值）和 `actions`（动作数）。复活罚时单列在 `penalty_av`，核对剩余预算时看 `remaining_av`。
//! 3. 在 `units` 中按 [model::UnitId] 查找 [model::UnitResult]，核对存活、生命、护盾、能量、韧性和剩余状态。队伍战技点在战果顶层。
//!
//! # 怎样逐步选招
//!
//! 调用 [engine::BattleSession::advance]，按返回的 [engine::BattleStep] 处理。
//!
//! 1. **等待选择**。读取 [decision::Decision] 的 `point`、`observation` 和 `legal`。重复推进会读到同一个待提交决策。
//! 2. **选择操作**。从 `legal` 选一个 [decision::Operation]。只有 [decision::DecisionPoint::Insert] 窗口可以用 `None` 放弃插入。
//! 3. **提交选择**。用 [engine::BattleSession::submit] 沿用动作的选人规则。手动点名时，先用 [engine::BattleSession::legal_primary_targets] 查询可选的 [model::UnitId]，再用 [engine::BattleSession::submit_targeted] 提交。目标校验失败时可以在当前决策重试。
//! 4. **继续或结束**。提交成功后重新推进。到达终局后调用 [engine::BattleSession::into_result] 取走战果。
//!
//! 做分支搜索时，在第 1 步拿到决策后、提交前调用 `fork`。原会话提交 A，副本提交 B。后续各自查询合法操作。外部策略若有记忆，调用方也要为每个分支保存一份。
//!
//! 外部策略只接收当前开放的决策。[model::Mechanics] 的 `automatic_allies` 中列出的队员仍会自动选招和插入终结技。
//!
//! 选择基线时注意，[decision::Automatic] 取合法列表首项。[engine::simulate] 的内置自动战斗还考虑角色偏好、助战条件和强化档位。
//!
//! # 场景里可以配置哪些机制
//!
//! 把 [model::Effect] 按执行顺序放入 [model::Action::effects]，再将动作加入 [model::Unit::actions]。[model::Mechanics] 提供跨动作和跨单位的规则，货币战争专属乘区使用 [model::Mechanics::currency_wars] 中的开战面板。
//!
//! 例如给指定队友和两侧邻位回能，先用 [model::TargetPattern::Blast] 声明范围，再让回能效果逐人读取 [model::Target::ContextTarget]。参见 [手动指定扩散中心的示例](engine::BattleSession::submit_targeted)。
//!
//! | 需求 | 配置入口与作用 |
//! | --- | --- |
//! | 选谁、何时生效 | [model::Target] 引用单位，[model::TargetSelection] 限定选区、顺序和人数，[model::Condition] 判断条件 |
//! | 查询技能范围 | [model::Action::target_pattern] 读取整招范围，[model::SkillAudience] 表示施放对象 |
//! | 计算属性和逐击加成 | [expression::Expression] 组合数值，[modifiers::PropertyChange] 决定取值时机，[expression::HitValue] 读取本击数据 |
//! | 组织攻击 | [model::Effect::AttackSegment] 共用段号，[model::Effect::AttackInstance] 独立统计命中，[model::Effect::JointAttack] 跨出手者累计伤害 |
//! | 造成伤害 | [model::Effect::FormulaDamage] 按公式计算伤害，[model::Effect::TrueDamage] 施加真实伤害 |
//! | 结算持续伤害 | [model::Effect::InstantDot] 按攻击力倍率立即造成一次持续伤害，[model::Effect::Detonate] 按倍率引爆已有持续伤害，[model::Effect::RemoveDots] 清除持续伤害状态 |
//! | 治疗、加盾和充能 | [model::Effect::Heal] 恢复生命，[model::Effect::LayeredShield] 施加分层护盾，[model::Effect::RegenerateEnergy] 恢复能量 |
//! | 削韧和击破 | [weakness::WeaknessState] 表示弱点状态，[model::Effect::ElementalToughness] 按属性削韧，[model::Effect::TriggerBreak] 触发击破 |
//! | 增益、减益、叠层和驱散 | [modifiers::ModifierDefinition] 定义状态，[modifiers::StackMode] 控制叠加，[modifiers::Lifetime] 控制持续时间，[model::Effect::Dispel] 驱散状态 |
//! | 受击响应和追加攻击 | [model::BattleEvent] 选择时机，[model::Trigger] 配置响应，[model::Effect::AtHitEnd] 等待命中结算，[model::Effect::RequestFollowUpOnAllyAttack] 请求追击 |
//! | 调整行动顺序 | [model::Effect::Advance] 提前行动，[model::InsertActionRule] 配置插入动作，[model::SharedPhase] 描述共享阶段 |
//! | 召唤和继承 | [model::TraditionalSummon] 配置召唤物，[model::MemospriteInheritance] 指定忆灵继承属性，[model::Effect::SummonEnemy] 让敌方增援入场 |
//! | 保存自定义数值 | [variables::VariableDefinition] 声明变量，在单位战果的 `dynamic_values` 中按 [variables::ValueKey] 查看数值 |
//! | 单独核对公式 | [math::damage]、[math::heal]、[math::shield] 分别计算伤害、治疗量和盾量 |
//!
//! # 怎样复现批次中的一场失败
//!
//! [batch::BatchRequest] 指定场数和主种子。并行时用 `workers` 指定线程数上限，至少为 1，包含调用线程。查看 [batch::BatchResult] 时先核对 `completed`、`incomplete` 和 `unstarted`。胜率分母是已完成场数。没有完成场次时 `win_rate` 为 `None`。
//!
//! 已知主种子和从零开始的场次编号时，用 [batch::derive_trial_seed] 得到单场种子。在相同版本下，用原场景和该种子调用 [engine::simulate]，可重跑这场自动战斗。
//!
#![cfg_attr(
    feature = "diagnostics",
    doc = r#"
# 读取 JSON、跟踪事件和回放（diagnostics）

启用 `diagnostics` 后，批次结果的 `ledger` 为每个已启动场次保存一条 [batch::TrialSummary]。要复查败局，查找 `outcome` 为 [model::Outcome::Defeat] 的记录，取出它的 `seed`。

下面用 [diagnostics::ScenarioFile::from_slice] 读取仓库自带的单挑场景，跑两场后复现第一场。

```
use battle_core::{batch::{run_batch, BatchRequest}, diagnostics::ScenarioFile, engine};

let bytes = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"));
let scene = ScenarioFile::from_slice(bytes)?.battle;
let request = BatchRequest { trials: 2, seed: 42 };
let batch = run_batch(&scene, &request, &mut || false)?;
let first = &batch.ledger[0];
let result = engine::simulate(&scene, first.seed)?;
assert_eq!(result.outcome, first.outcome);
assert_eq!(result.termination, first.termination);
assert_eq!(result.actions, first.actions);
# Ok::<(), String>(())
```

- **查整场事件**。调用 [diagnostics::simulate] 并把 `trace` 设为 `true`。读取 `events` 前检查 `trace_truncated`，确认记录是否完整。
- **逐步刷新界面**。用 [engine::BattleSession::with_interval_events] 建场，在决策间通过 [engine::BattleSession::interval_events] 读取本段事件。
- **显示可选目标**。用 [engine::BattleSession::optional_primary_targets] 逐项查询合法操作。当前窗口无需指定主目标的操作返回空列表。
- **复查手动操作**。把场景、种子和 [diagnostics::replay::ReplayScript] 交给 [diagnostics::replay::replay]。脚本需按顺序覆盖双方决策，包括敌方选招和空插入窗口的跳过记录。`new_player` 自动处理这些步骤，保存玩家操作时需另行补齐。用 [diagnostics::replay::ReplayReport::decision_observations] 逐步核对当时可见的战况。
"#
)]
mod empty;
pub use empty::InstalledRules;
pub mod batch;
pub mod decision;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
pub mod engine;
mod entries;
pub mod mechanics;
pub mod model;
pub mod variables;

pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
