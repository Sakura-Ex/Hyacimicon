# 整局运营架构

`run-core` 有两种用法。训练或搜索从 [`simulation::RunSession`](simulation.md) 开始，交给策略的输入是 [`Observation`](observation.md)。复现实测时，从[开局环境](environment.md)和已知阵容创建 `MatchSession`，再用 `route::session::DecisionSession` 逐步提交实际看到的候选。两种用法共享运营状态、事件处理和战斗交接。

## 调用层次

实线表示调用或提交，虚线表示返回给调用方的数据。战斗驱动负责运行战斗。策略通过驱动提交操作，驱动持有会话和随机源。

```mermaid
flowchart TB
    Policy["策略与搜索"] -->|"选一项操作"| Driver["整局驱动"]
    Driver -->|"submit · Operation"| Sim["simulation · RunSession"]
    Sim -.->|"observe · Observation 含 LegalActions"| Policy
    Sim -->|"确定候选和种子"| Decision["route::session · DecisionSession"]
    Replay["已知候选与战果的回放"] -->|"step · Action"| Decision
    Decision --> Match["MatchSession · 当前尝试"]
    Match --> Route["route · RouteProgress"]
    Match --> Run["RunState · 局面与跨模块操作"]
    Route -->|"入场和结算"| Run
    Run --> Local["场格、商店、装备、羁绊和经济"]
    Run -->|"同步分发 RunEvent"| Effects["投资、光环、伙伴和环境规则"]
    Effects -->|"发放或修改资源"| Local
    Match -.->|"BattleStart 与 BattleInput"| Battle["战斗驱动"]
    Battle -->|"最终战报与掉落回执"| Driver
```

- **开局**。`environment::EnvironmentSelection` 核对菜单和开局输入。固定模拟先生成备选环境、账号进度对应的权限和难度配置，再走同一个选择流程。`MatchSession::new(run, route)` 接收同一次开局产生的两项状态。
- **备战**。直接驱动时用 `MatchSession::preparation` 借用局面。调用 `into_decisions(below)` 后由决策会话持有它，外部用 `decision` 读菜单、用 `step` 改变局面。`below(n)` 的返回值在 `0..n` 内。外部随机源的保存与恢复由调用方负责。
- **模拟**。`RunSession` 维护分开的随机流。`legal_actions` 从当前菜单和可见物品中枚举候选，`validate_action` 做只读检查。`submit` 成功后提交本次抽取和新凭证。`diagnostics` 可记录隐藏抽取，供[诊断回放](simulation.md#复现与诊断)使用。

## 单局生命周期

下图以带环境的固定模拟为例。读取观察和验证操作不推进对局。拒绝过期或非法操作后，从同一决策重新选择。

```mermaid
flowchart TD
    Open["RunSession · 选择难度和开局环境"] -->|"确认环境"| Ready["MatchSession 接收局面与路线"]
    Ready -->|"into_decisions"| Read["DecisionSession · 读取当前决策"]
    Read -->|"observe 与 legal_actions"| Next{"当前输入"}
    Next -->|"投资、备战、补给或茶歇"| Play["提交菜单选择或备战指令"]
    Play --> Events["按触发时点同步处理 RunEvent"]
    Events -->|"处理完奖励与待选项"| Read
    Next -->|"开战或选定遭遇"| Start["签发 BattleStart 和 AttemptId"]
    Start -->|"battle_input 按编号组装"| Input["BattleInput · 名单、规则、敌人和统计需求"]
    Input --> Fight{"战斗驱动"}
    Fight -->|"重开，沿用种子和战前抽取"| Start
    Fight -->|"暂离，旧编号失效"| Pause["受限换位"]
    Pause -->|"重进，重新抽取"| Start
    Fight -->|"提交最终尝试"| Settle["核对战报与掉落，结算节点"]
    Settle --> Events
    Next -->|"Finished"| End["读取 RunOutcome 和最终局面"]
```

同一操作可能触发多次[同步事件](README.md#运营事件顺序)。例如手动刷新先校验牌库和支付方式。付款后 `ManualRefresh` 更新计数与奖励，随后发牌，`OffersDealt` 处理货架相关效果。预览价格和枚举候选保留这些进度。

| 凭证 | 取得和使用 | 失效时点 |
| --- | --- | --- |
| `EnvironmentAction` | 选择编号、版本和本格选项编号来自同一份环境菜单 | 全盘刷新成功后整组换号，确认后选择关闭 |
| `DecisionId` | `DecisionSession::decision` 返回，交给 `step` | 成功一步后递增。复制决策会话时副本分配独立编号 |
| `StepId` | `RunSession::decision` 或 `observation.actions.step` 返回，交给 `submit` | 分叉继承当前凭证。每个分支成功提交后各自换号 |
| `AttemptId` | `ActionResult::Battle(start)` 中的 `start.id`，用于读战斗输入和提交战果 | 重开、暂离或结算后原编号失效。重进取得新编号 |

战斗签发时，`route::session` 复用 [`simulation` 的掉落规则](../../../core/run/src/simulation/actions/loot.rs)生成投资矿、固定掉落计划和银狼替换结果。这些计算读取本次签发和敌方计划，查询战斗输入保留整局随机进度。

战斗驱动按[交接顺序](battle-handoff.md)组装战斗。`BattleStart` 保存签发时的条件。`BattleInput` 按实际场格汇总成员和全队效果。回传最终尝试的实际进度、统计与[逐怪回执](loot.md)，由运营侧结算生命、奖励和路线。

## 模块职责和依赖

从 [`RunState`](../../../core/run/src/lib.rs) 取得各部分的只读引用。查询单个子系统时直接调用它的方法。涉及库存、支付和羁绊等多处变化时，用 `RunState` 或会话的操作统一提交。下表的路径以 `run_core` 为起点。

| 模块 | 维护的状态或规则 | 与其他模块的关系 |
| --- | --- | --- |
| [`route`](../../../core/run/src/route.rs) | `RouteProgress` 记录位面、节点、阶段和待选项。[`session`](../../../core/run/src/route/session.rs) 维护战斗尝试和菜单 | 入场与结算驱动 `RunState`。签发后由[名单](../../../core/run/src/route/session/roster.rs)和[战斗输入](../../../core/run/src/route/session/input.rs)按编号读取同一局面 |
| [`board`](../../../core/run/src/board.rs) | `run.board()` 提供场格、备战席、溢出格和特殊单位 | 换位按实例检查站位，变化后更新穿戴与羁绊。`CharacterId` 指定义，`UnitId` 指本局实例 |
| [`shop`](../../../core/run/src/shop.rs) | `run.shop()` 提供货架、库存、锁店和难度。难度曲线与发牌概率分别维护 | [交易](../../../core/run/src/shop/purchase.rs)检查资源与位置，确认付款后扣还牌库、获得或合并角色 |
| [`items`](../../../core/run/src/items.rs) | `run.items()` 管理装备实例、部品栏和消耗品。`run.crystals()` 记录已发放与待揭示的晶矿 | 穿戴结合位置与装备目录。星徽变化通知羁绊，开矿走[奖励发放](../../../core/run/src/reward.rs) |
| [`traits`](../../../core/run/src/traits.rs) | `run.traits()` 提供成员档位、专属商店和指定目标 | 读取场上成员与星徽，更新角色形态和战斗加成。成员离场时按对应规则暂停或清除指定 |
| [`spotlight`](../../../core/run/src/spotlight.rs) | `run.spotlights()` 区分当前持有、选择历史和重选额度 | 选定时登记来源。监听入场、购买和战果，签发时按当前持有者计算加成 |
| [`environment`](../../../core/run/src/environment.rs) | `run.environment()` 为可选的 `ActiveEnvironment`，保留初选和生效编号 | 检查开局输入，按入场、发牌等时点更新进度。模拟器按规则揭示当前效果 |
| [`effect`](../../../core/run/src/effect.rs) | `run.effects()` 管理来源、进度、修正、替换和监听 | 投资、环境与光环登记效果。按来源和时点执行，资源变化通过交易与奖励入口提交 |
| [`transaction`](../../../core/run/src/transaction.rs) | `run.economy()` 提供经济进度，预先计算资源变更和支付结果 | 商店及奖励复用校验和提交逻辑。拒绝支付时保留原资源 |
| [`companion`](../../../core/run/src/companion.rs) | `run.companion()` 提供伙伴事件、委托、宝库与茶歇进度 | 与路线共用入场、离场和结算时点，按当前伙伴效果修改货架或奖励 |
| [`simulation`](../../../core/run/src/simulation.rs) | `RunSession` 管理开局、随机流、可见操作、分叉和诊断 | 调用决策会话，从局面生成观察。规则模块可独立用于已知输入的回放 |

## 接入 S2 规则

1. 在[游戏规则](../../project/game-rules.md)约定的位置记录游戏版本、证据和验证状态。先用最小局面复现实测结果，标出触发时点、作用对象、消费时机与失效条件。暂用权重单列在[模拟参数](simulation.md#抽取和试算值)。
2. 将长期进度交给上表中拥有对应资源的模块。已有的支付、奖励与[事件](../../../core/run/src/event.rs)能表达该规则时，复用它们。新增时点要写明与相邻事件的顺序，并测试失败重试和重复调用。
3. 新增玩家操作时，在[备战命令](../../../core/run/src/route/session/decision/preparation.rs)或[菜单](../../../core/run/src/route/session/decision/menus.rs)定义输入。固定模拟在[动作转换](../../../core/run/src/simulation/actions.rs)中解析请求，在[合法动作](../../../core/run/src/simulation/legal.rs)中列出可见目标。核对[预检](../../../core/run/src/route/session/decision/preview.rs)、执行、观察和[诊断记录](../../../core/run/src/simulation/diagnostics/operation.rs)对同一目标的处理。
4. 影响战斗时，区分签发时固定的数值与战斗中触发的规则。新增统计应同步检查 `required_stats`、战报校验和节点结算。覆盖重开、暂离重进、旧编号和最终一次结算。
5. 用[操作一致性测试](../../../core/run/tests/simulation/audit.rs)核对所列指令，在[整局测试](../../../core/run/tests/simulation/campaign.rs)覆盖分叉与回放。默认构建和 `diagnostics` 构建分别验证，检查策略观察只含已揭晓的信息。

### 投资策略

1. 在[投资目录](investments.md)核对赛季编号、品质和首次可选位面。目录由生成器维护，效果按白银、黄金、棱彩或共用声明放在 [`route/investment`](../../../core/run/src/route/investment)。
2. 在[选择入口](../../../core/run/src/route/investment/selection.rs)区分常规、追加和直接获得。即时奖励走发放流程，持续效果按来源[绑定](../../../core/run/src/effect/bind.rs)，跨节点计数登记到[变量表](../../../core/run/src/effect/variables.rs)。
3. 在[目录测试](../../../core/run/src/route/investment/tests/catalog.rs)验证首次可选位面，并补足刷新、同目标覆盖、到期和结算顺序中与该效果相关的边界。

### 开局环境

1. 在[环境清单](environment-audit.md)核对赛季关联、入册状态、解锁条件和规则参数。明确哪些输入来自已知回放，哪些由固定模拟抽取。
2. 在 `EnvironmentInputs` 声明输入，在[解析流程](../../../core/run/src/environment/resolve.rs)核对缺项与非法值，按[开局错误](environment.md#开局错误与重试)返回可定位的原因。检查失败后原菜单可重试。
3. 在[模拟开局](../../../core/run/src/simulation/opening.rs)登记可抽取项目，使用传入的随机流构造输入。用[环境用例](../../../core/run/tests/environment)核对直选、蓝海转入、跨位面进度和信息揭示，再检查整局可达终局。
