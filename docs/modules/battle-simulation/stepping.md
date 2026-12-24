# 外部选招与分步执行 (Stepping & Decision API)

`BattleSession` 是战斗引擎提供给外部决策系统（如强化学习训练、蒙特卡洛树搜索 MCTS、启发式策略及前端交互界面）的核心分步推进接口。

调用方将会话推进到下一个决策点，读取当前观测与合法操作，再提交选择。

`Decision.legal` 供整场战斗的调用方使用，可包含敌方和后台动作。玩家排轴时要逐个动作确认控制权。例如敌方自然回合里，玩家仍可能插入我方终结技。配置依据和回放对照见[战斗选招与排轴](action-selection.md)。

---

## 1. 会话生命周期与调用流程

```mermaid
flowchart TD
    Init["BattleSession::new(scenario, seed)"] --> Advance["session.advance() / advance_cancellable()"]
    Advance --> Check{"返回结果判定"}
    Check -- "BattleStep::Decision(decision)" --> Policy["外部策略/模型读取 Observation 并计算合法操作"]
    Policy --> Submit["session.submit(decision.id, chosen_operation)"]
    Submit --> Advance
    Check -- "BattleStep::Finished(result)" --> Done["获取最终对局 BattleResult"]
```

### 核心方法与契约

| 方法签名 | 说明与前置条件 |
| --- | --- |
| [`BattleSession::new(input, seed)`](../../../core/battle/src/engine/session.rs) | 根据纯内存场景配置和随机种子构建独立战斗会话。完成战前初始化并分派 `BattleStart` 与首波事件。 |
| [`BattleSession::with_trace(input, seed, trace)`](../../../core/battle/src/engine/session.rs) | （仅 `diagnostics` 特性）创建支持记录逐事件回放轨迹（trace）的开发会话。 |
| [`advance(&mut self) -> Result<BattleStep, String>`](../../../core/battle/src/engine/session.rs) | 驱动状态机推进至下一个需要外部决策的点，或直到战斗结束。若当前已存在待答复决策，多次调用将安全返回相同决策。 |
| [`advance_cancellable(&mut self, cancel) -> Result<BattleStep, String>`](../../../core/battle/src/engine/session.rs) | 接收 `FnMut() -> bool` 取消检查。在调度边界和等待恢复时检查，取消时返回 `Incomplete/Cancelled` 快照。 |
| [`submit(&mut self, id, choice) -> Result<(), String>`](../../../core/battle/src/engine/session.rs) | 检查决策 ID 和操作，登记插入请求或执行当前回合动作。校验失败时可更正后重试。执行中出错则结束会话，后续调用返回同一错误。 |

---

## 2. 决策类型与观测结构

### 2.1 决策点类型 ([`DecisionPoint`](../../../core/battle/src/decision.rs))

引擎在以下四个时机产出决策点：

1. **`DecisionPoint::NormalTurn`**。合法列表先列可用的助战、本人的普攻和战技，再列就绪的终结技。提交终结技后，下一次选招使用新的决策 ID。若前面已排有普通额外回合，终结技保留在队列中，当前角色继续选招。
2. **`DecisionPoint::ExtraTurn`**。额外回合使用预选动作或现场选招，不消耗自然行动值。没有可用动作时直接收尾。先结算有执行权的终结技，再派发 `ExtraTurnEnd`，再开始下一次额外回合。镜流在这里判断朔望是否仍为零。
3. **`DecisionPoint::Insert`**。提交就绪的终结技或用 `None` 放弃本次选择。收尾或补位时若有新终结技就绪，同一窗口只补充此前未放弃的操作。新动作、换波或换轮会重新开放选择。
4. **`DecisionPoint::SegmentTarget`**。当前行动等待本段的目标或操作。观测中的 `segment_index` 从 1 开始，其他窗口为 `None`。

[`simulate`](../../../core/battle/src/engine.rs) 使用[内置自动战斗](../../../core/battle/src/engine/automatic.rs)选招、选择默认目标和决定分段操作。外部策略 `decision::Automatic` 选择合法列表首项。内置策略跳过某个强化档位时，外部策略仍可选择该档。

召唤物在 `advance` 中自动执行自然回合的配置动作。调度器提供 `Insert` 窗口时，调用方可按该窗口的合法列表选择终结技。回合收尾与中断见[传统召唤物回合](design.md#23-传统召唤物回合)。

### 2.2 局面观测 ([`Observation`](../../../core/battle/src/decision.rs))

决策发生时，调用方可读取以下字段：

- **时钟与轮次**：当前已流逝 AV (`now`)、当前 Cycle 索引、本轮剩余 AV 及对局总剩余 AV 预算。
- **枷锁灵柩**：观测与最终结果的 `enemy_timeline_suspension.remaining_av` 表示剩余锁定时间，雪衣的 `dynamic_values["xueyi.shackle_coffin_uses"]` 记录本场已生效次数。倒计时的 `cycle_remaining_av` 和 `remaining_av` 单独报告原始额度。敌方 `waiting_av` 已含锁定等待时间。例如本轮剩余 60 AV，锁定 25 AV 后自然推进 10 AV，本轮仍余 60 AV，缓冲还剩 15 AV。
- **战技点**：我方与敌方当前持有的共享战技点（Skill Points）。
- **行动轴排序**：所有存活单位按行动顺序排列的 [`AxisPosition`](../../../core/battle/src/decision.rs) 列表（包含单位 ID、剩余行动距离、实时速度与等待 AV）。
- **单位快照**：已入场单位的状态，包含阵亡记录，以及生命、护盾、能量、韧性、动态变量、Modifier 和自然/附加弱点。

在 `Observation.axis` 中，传统召唤物的 `id` 标识行动条，`summon_owner` 指向 `Observation.units` 里的主人 ID。主人离场后，对应行动条退出调度。最终结果的 `BattleResult.summon_axes` 保留各条记录，包括 `owner`、`speed`、`remaining_distance`、`modifiers` 和在场标记 `present`。原先从 `UnitResult.summon_owner` 查找召唤物的调用方应改读这些字段。

`legal` 中的 `Operation` 由单位索引和动作索引组成。

用 `legal_primary_targets(decision_id, &operation)` 查询当前操作可选的唯一单位 ID。使用 `submit_targeted(decision_id, operation, target_id)` 在普通回合、额外回合或插入窗口提交。传入重名或不可选的目标后，可以在原决策上重试。

### 分段操作

乱破在自然回合或额外回合提交 `rappa_enhanced_basic` 时用 `submit_targeted` 指定第一段中心。随后在 `SegmentTarget`（`segment_index = 2`）重新查询合法敌人，用新决策 ID 和同一动作提交第二段中心。第三段自动群攻，清场后跳过后续选人。整次强化普攻计一次行动，完成后回到发起动作的回合流程。

姬子·启行的终结技启动后，按 `SegmentTarget` 当前给出的合法列表选择 `himeko_departure.beam` 或 `himeko_departure.pulse`，通过 `submit(id, Some(op))` 提交。两者均无手选目标。回放逐次使用 `segment_target` 和对应的动作 ID。整段只计一次行动，期间不插入其他技能。充能要消耗剩余次数，释放要减少蓄力值且不得增加剩余次数。

队友回合选择助战时，`Operation.actor` 指向实际施放战技的姬子。诊断事件 `assist` 记录交出回合的角色和姬子。登记者先付费，再给交权者回能。分段选人沿用交权者的控制权，保留回合类型，最后一段结束后再结算助战奖励。追加回合需要重新选招。

预选和现场选招共用分段逻辑。选敌分组结束时，`AfterAttack` 读取当前目标。`AttackCompleted` 每次攻击只触发一次，读取原主目标和累计命中。手动结束最后一组后只剩资源或状态效果时，先结算攻击完成监听。

### 分段选人

黄泉启动终结技时提交 `submit(id, Some(op))`。轮到终结技执行后，每斩产生新的决策 ID，合法操作只有正在执行的终结技。用 `legal_primary_targets` 查询当前目标，调用 `submit_targeted` 选择这一斩的敌人，或用 `submit(id, Some(op))` 让引擎按当前局面选人。提交无效目标后可在同一决策重试。

每次 `advance` 都能看到上一斩结算后的状态。三斩期间时间轴暂停，其他技能等待。清场后跳过剩余选人。诊断回放按顺序记录每次 `segment_target` 决策，`legal[].primary_targets` 列出该斩可选目标。

### 手选友方

在场景 `mechanics` 中按我方单位 ID 列出需要选择队友的技能。例如施法者 `caster` 的 `aid` 可以配置成下列形式。

```json
{"ally_target_actions":{"caster":["aid"]}}
```

施法者和该单位的技能 ID 都要能唯一定位，技能可用普攻、战技或终结技。把治疗、护盾或回能的 `target` 写成 `"ability_target"`。选择 `support` 后，同一动作中的这些效果都会读取 `support`。回放脚本使用已有的 `{"kind":"action","actor":"caster","action":"aid","target":"support"}`。

候选包括符合[站位规则](design.md#站位与目标选择)的自身、队友和后援。界外、已阵亡和被禁止指定的单位从候选中排除。自动战斗和省略目标的 `submit` 在动作开始时绑定当前生命比例最低的可选友方，比例相同时按队伍顺序。这个默认值是模拟策略。

其他技能沿用敌方主目标规则。直接对 `AbilityTarget` 命中，或使用敌方 `Blast`、`Splash` 的技能可以手选敌人。独立的随机、群体和固定下标选人继续按各自配置执行。

---

## 3. 边界处理与时序保障

### 3.1 终结技排队与能量扣减时机

- 在 `Insert` 或 `NormalTurn` 提交终结技时登记请求。恢复自然回合选招时，使用最新的 `legal` 列表和 `legal_primary_targets` 查询结果。
- 同级的终结技和额外回合按成功入队顺序执行。普通额外回合在队首时，先结束当前自然回合，再执行普通额外回合，最后执行同级后到的终结技。助战和连携可以显式指定插入行动优先级。`ContinueTurn` 续选前可以先结算终结技和追击，普通额外回合仍等待当前回合结束。
- 自然回合选招期间插入终结技，恢复选招前先结清可用的纯效果。例如镜流插大达到转魄条件后，恢复选择时直接提供强化战技。
- 失效的请求和纯效果沿用已经回答的插入窗口。若回能等变化解锁新的终结技，会话只补问新出现的操作。旧回放若在同一窗口连续提交多次跳过，请按实际返回的决策重新生成。
- 终结技取得执行权时，引擎核对执行者、资源与原先选定的单位实例。校验通过后扣费一次并执行动作。执行者阵亡、资源不足或目标失效会取消请求并保留能量。目标失效时记录 `request_target_invalid`，补位的同名敌人也需要重新选定。
- 额外回合期间保留按自然回合开始和结束计时的状态，详见[插入动作与回合优先级](design.md#22-插入动作与回合优先级)。

### 3.2 轮次耗尽与回合收尾次序

1. 已开始的完整 Action 先完成动作、效果和即时监听。即使恰好到期，调度器也先检查清场与全灭，命中终局条件时在 `TurnEnd` 前直接结算。
2. 若战斗继续且当前 Cycle 到期，尚未收尾的普通回合先处理有限队列补位，再按 `unit_before_cycle` 及插入、排队状态安排 `TurnEnd`。此后分派 `CycleEnd`，最后一个 Cycle 的额度结算完毕时按超时处理。
3. 回合开始时和 `ContinueTurn` 续选时按新动作检查本轮额度。复活罚时令倒计时归零时，先收尾或允许同刻行动，由 `unit_before_cycle` 决定。已经开始的分段动作沿用原额度。额外回合用完动作上限时仍执行结束监听。
4. 达到 `max_actions` 后，若本轮仍允许插入，结清当前窗口排在下一次行动之前的纯效果。复活罚时恰好耗尽本轮时，按 `unit_before_cycle` 判定先后，见[轮次截止对照](../../../core/battle/tests/session/extra_turn.rs)。若队首需要新行动，保留截断时的状态。见[队首先后对照](../../../core/battle/tests/effects/lifecycle.rs)和[最后一次动作收尾](../../../core/battle/tests/session/boundary_cases.rs)。
4. 连续 10,000 次调度后，若时间、动作数、轮次与波次都没有变化，继续空转会返回错误。强化切换和分段操作也受此限制。
5. 达到动作上限或触发取消时，引擎可在 `TurnEnd` 前返回未完成结果。召唤物的中断回放见[传统召唤物回合](design.md#23-传统召唤物回合)。

### 3.3 有限敌人队列补充时机

有限队列在当前 Action 及其即时监听执行完毕后的调度边界，按空槽顺序补入敌人。补位引发的转阶段、亡语和连锁击杀先结清，再做下一次选招。排队的追加攻击是后续 Action，可以选中新入场敌人。

---

## 4. 调用示例

以下展示通过 Rust 驱动外部选招的基础模板：

```rust
use battle_core::engine::{BattleSession, BattleStep};
use battle_core::model::{BattleResult, Scenario};
use battle_core::decision::{Decision, Operation};

fn run_session_with_custom_policy(
    scenario: &Scenario,
    seed: u64,
) -> Result<BattleResult, String> {
    // 1. 初始化纯内存会话
    let mut battle = BattleSession::new(scenario, seed)?;

    // 2. 分步循环推进
    loop {
        let (id, choice) = match battle.advance()? {
            BattleStep::Decision(decision) => {
                let choice = evaluate_policy(decision);
                (decision.id, choice)
            }
            BattleStep::Finished(result) => {
                // 3. 对局已完成，克隆或消费结果
                return Ok(result.clone());
            }
        };
        // 4. 提交决策选择
        battle.submit(id, choice)?;
    }
}

fn evaluate_policy(decision: &Decision) -> Option<Operation> {
    // 示例简单选择第一个合法操作；对于 Insert 点可返回 None 放弃本次插入
    decision.legal.first().cloned()
}
```

更多可运行的完整示例参见仓库中的 [`step_battle.rs`](../../../core/battle/examples/step_battle.rs)。
