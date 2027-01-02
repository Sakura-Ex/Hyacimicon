//! 单场战斗引擎。按给定场景和种子自动结算、逐步选招或统计多场胜率。
//!
//! 从 [最小双人场景](engine::BattleSession) 开始。调用方把阵容、动作、波次和预算组装成 [model::Scenario]，
//! 用 [engine::simulate] 运行一场，再从 [model::BattleResult] 读取战果。节点收益和跨场资源由调用方结算。
//!
//! # 按任务选入口
//!
//! | 我想做什么 | 从这里开始 | 得到什么 |
//! | --- | --- | --- |
//! | 自动打完一场 | [engine::simulate] | 内置策略为双方选招，返回 [model::BattleResult] |
//! | 在界面上让玩家操作 | [engine::BattleSession::new_player] | 玩家决策时暂停，敌方自动选招 |
//! | 用模型选招 | [engine::simulate_with_policy] + [decision::Policy] | 策略在开放的决策窗口收到可见战况和合法操作，可保留记忆 |
//! | 等外部进程返回操作 | [engine::BattleSession::new] | 双方需要外部选招时暂停，等待期间保留整场状态 |
//! | 只按候选列表选招 | [engine::BattleSession::run_with_choices] | 回调选操作，引擎按默认规则选人 |
//! | 从同一局面试两种打法 | [engine::BattleSession::fork] | 复制等待提交的会话，分别推进状态、队列和随机流 |
//! | 同一配置反复开局 | [engine::PreparedBattle::new] | 复用已校验的布阵，每次用新种子启动 |
//! | 统计胜率或找出失败样本 | [batch::run_batch] 或 [batch::run_batch_parallel] | 胜率和完成数。启用 `diagnostics` 后还可查看逐场种子和战果摘要 |
//! | 中途停止计算 | [engine::simulate_cancellable] 或 [engine::BattleSession::advance_cancellable] | 在调度边界检查取消请求 |
//!
//! # 怎样逐步选招
//!
//! 调用 [engine::BattleSession::advance]，按返回的 [engine::BattleStep] 处理。
//!
//! 1. **等待选择**。读取 [decision::Decision] 的编号、窗口、[战况](decision::Observation)和[合法操作](decision::Decision::legal)。重复推进会读到同一个待提交决策。
//! 2. **选择操作**。从列表取出 [decision::Operation]。[执行者位置](decision::Operation::actor)对应当前观测的单位列表。仅在 [插入窗口](decision::DecisionPoint::Insert) 可以用 `None` 放弃插入。
//! 3. **提交选择**。用 [engine::BattleSession::submit] 沿用动作的选人规则。手动点名时，先用 [engine::BattleSession::legal_primary_targets] 查询可选的 [model::UnitId]，再用 [engine::BattleSession::submit_targeted] 提交。目标校验失败时可以在当前决策重试。
//! 4. **继续或结束**。提交成功后重新推进。到达终局后调用 [engine::BattleSession::into_result] 取走战果。
//!
//! [分段窗口](decision::DecisionPoint::SegmentTarget)可能要求选人或选择子动作。每次提交后都用新决策的操作和候选。玩家会话还可以在选招或施放前[登记终结技](engine::BattleSession::new_player)。
//!
//! 做分支搜索时，在提交前调用 [engine::BattleSession::fork]。原会话和副本可各自提交选择，后续分别查询合法操作。外部策略若有记忆，调用方也要为每个分支保存一份。
//!
//! [decision::Automatic] 取合法列表首项。[内置自动战斗](engine::simulate)还考虑角色偏好、助战条件和强化档位。外部决策模式下，[model::Mechanics::automatic_allies] 指定的队员仍由引擎自动选招。
//!
//! # 如何读一场战果
//!
//! 1. 先看 [model::Outcome] 和 [model::Termination]。例如取消会得到 `Incomplete` 和 `Cancelled`。输入或执行错误通过 `Err` 返回。
//! 2. 比较通关速度时一起看 `waves_cleared`、`elapsed_av`（实际推进的行动值）和 `actions`（动作数）。复活罚时单列在 `penalty_av`，核对剩余预算时看 `remaining_av`。
//! 3. 在 [model::BattleResult::units] 中按 [model::UnitId] 查找 [model::UnitResult]。结合 [生命是否为正](model::UnitResult::alive) 和 [是否离场](model::UnitResult::absent) 判断在场情况。双方战技点在战果顶层。
//!
//! # 场景里可以配置哪些机制
//!
//! 把 [model::Effect] 按执行顺序放入 [model::Action::effects]，再将动作加入 [model::Unit::actions]。[model::Mechanics] 提供跨动作和跨单位的规则，货币战争专属乘区使用 [model::Mechanics::currency_wars] 中的开战面板。
//!
//! 例如给指定队友和两侧邻位回能，用 [model::TargetPattern::with_effects] 建立扩散选区，让回能效果逐人读取 [model::Target::ContextTarget]。参见[手动指定扩散中心的示例](engine::BattleSession::submit_targeted)。
//!
//! | 需求 | 配置入口与作用 |
//! | --- | --- |
//! | 选招与选人 | 用 [model::AutoActionRule] 配置选招预检和目标评分，用 [model::Action::target_pattern] 查询整招范围，[model::SkillAudience] 表示施放对象 |
//! | 确定效果接收者 | [model::Target] 引用单位，[model::TargetSelection] 限定选区、顺序和人数，[model::Condition] 判断条件 |
//! | 预选与排队 | [model::Effect::Request] 按名称与 [model::RequestKind] 匹配动作，入队时保留槽位，施放前复查资格 |
//! | 变身选招 | [model::Transformation::required] 声明动作的使用条件，[model::Transformation::actions] 另设自动选招顺序和条件 |
//! | 计算属性和逐击加成 | [expression::Expression] 组合数值，[modifiers::PropertyChange] 决定取值时机，[expression::HitValue] 读取本击数据 |
//! | 组织攻击 | [model::Effect::AttackSegment] 共用段号，[model::Effect::AttackInstance] 独立统计命中，[model::Effect::JointAttack] 跨出手者累计伤害 |
//! | 造成伤害 | [model::Effect::FormulaDamage] 按公式计算伤害，[model::Effect::TrueDamage] 施加真实伤害 |
//! | 结算持续伤害 | [model::Effect::InstantDot] 按攻击力倍率立即造成一次持续伤害，[model::Effect::Detonate] 按倍率引爆已有持续伤害，[model::Effect::RemoveDots] 清除持续伤害状态 |
//! | 治疗、加盾和充能 | [model::Effect::Heal] 恢复生命，[model::Effect::LayeredShield] 施加分层护盾，[model::Effect::RegenerateEnergy] 恢复能量 |
//! | 削韧和击破 | [weakness::WeaknessState] 表示弱点状态，[model::Effect::ElementalToughness] 按属性削韧，[model::Effect::TriggerBreak] 触发击破 |
//! | 读写资源 | 在 [model::Mechanics] 配置余额和范围，用 [model::Resource::read] 查询当前值，用 [model::Effect::ChangeResource] 写入并[读取本笔结果](model::ResourceChangeField::read) |
//! | 保存自定义数值 | 用 [variables!] 登记变量，在 [model::UnitResult::dynamic_values] 中按 [variables::ValueKey] 查看数值 |
//! | 施加和移除状态 | [modifiers::ModifierDefinition] 定义状态，[modifiers::StackMode] 控制叠加，[model::Effect::ApplyModifier] 处理施加结果，[model::Effect::Dispel] 驱散状态 |
//! | 响应事件 | 按 [model::BattleEvent] 选择时点，用 [model::Mechanics::register_trigger] 登记响应，用 [model::Effect::AtHitEnd] 延至命中结束执行 |
//! | 安排行动 | [model::Effect::Advance] 调整行动距离，[model::Effect::Request] 申请插入，[decision::Observation::scheduled_axes] 查看可见排期 |
//! | 召唤和继承 | [model::TraditionalSummon] 配置召唤物，[model::MemospriteInheritance] 指定忆灵继承属性，[model::Effect::SummonEnemy] 让敌方增援入场 |
//! | 单独核对公式 | [math::damage]、[math::heal]、[math::shield] 分别计算伤害、治疗量和盾量 |
//!
//! # 何时读取结算结果
//!
//! - **余额与面板**。一批写入先结清资源上限、共享生命、速度和属性峰值，再发送变化通知。
//!   [本笔结果](model::ResourceChangeField)保留入账时的数值。回调里又扣了能量时，
//!   用 [model::Resource::read] 读取最新余额。
//! - **命中与施放**。用 [model::Effect::AtHitEnd] 等待本击及其分摊完成。
//!   [model::BattleEvent::AfterAttack] 按组派发，[model::BattleEvent::AttackCompleted] 覆盖整次攻击。
//!   分段选人和连击沿用同一次施放，在最后一段返回并结清动作收益后派发 [model::BattleEvent::ActionEnd]。
//! - **后续行动**。调用 [engine::BattleSession::advance] 继续推进。引擎在回合开场和调度时处理转阶段、
//!   亡语和后续请求，再给出合法操作或战果。分段选人时提交的目标用于继续当前动作。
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

- **查整场事件**。调用 [diagnostics::simulate] 并把 `trace` 设为 `true`。读取 [model::BattleResult::events] 前检查 [model::BattleResult::trace_truncated]。
- **逐步刷新界面**。用 [engine::BattleSession::new_player] 或 [engine::BattleSession::with_interval_events] 建场。每次暂停和到达终局时，先用 [engine::BattleSession::interval_events] 读取本段事件。
- **显示候选**。在待提交的决策上用 [engine::BattleSession::legal_operation_names] 取得实例号和动作名，再用 [engine::BattleSession::optional_primary_targets] 列出可选目标。
- **复查操作和随机结果**。用 [diagnostics::replay::ReplayScript] 记录通用会话的决策，按需提供随机记录。参见[严格回放示例](diagnostics::replay::replay)。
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
pub mod loadout;
pub mod mechanics;
pub mod model;
pub mod variables;

pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
