# 基础战斗模拟 (Battle Simulation)

`core/battle` 维护确定性、显式输入的离线战斗模拟核心库 `battle-core` 以及命令行工具 `hcwa-battle`。

本模块接收已组装的有效面板、动作定义与规则参数，按种子模拟战斗，返回单场结果与单位快照。调用方可通过分步会话读取局面与合法操作。开发工具可额外导出事件回放。开战输入组装和正式节点结算见[项目目录与模块职责](../../development/project-layout.md)。

---

## 目录导航

| 文档 | 核心内容 |
| --- | --- |
| [前 31 名角色的增益、减益与事件顺序审计](buff-event-audit-031.md) | 查看 9 组边界场景、逐角色检查表和[4.7 插入时序核对](buff-event-audit-031.md#47-插入时序核对) |
| [战斗模型与技能覆盖评估](abstraction-audit.md) | 查看 283 行技能的表达能力、已复现问题与改进顺序 |
| [战斗选招与排轴](action-selection.md) | 区分玩家操作、后台自动施放与怪物决策，按角色和怪物 ID 查 4.7 配置 |
| [战斗代码导航与架构审查](architecture-review.md) | 按修改任务找代码和测试，查看运行时调用图、场上名单和回合调度顺序 |
| [系统架构与逻辑设计](design.md) | 模块分层架构、核心运行时与诊断分离设计、时序状态机、伤害管线与类型系统 |
| [角色开发与进度](characters.md) | 图鉴顺序、阵容注册与组装、角色运行规则和回归 |
| [战斗模型评估与下一阶段验收](model-evaluation.md) | 实机证据范围、那刻夏配对实验、节点选择与开发顺序 |
| [反击与连携回放](model-evaluation.md#半点充能如何改变战果) | 检查前台多人受击、后台反击、主人和忆灵连携后能否开大 |
| [技能事件粒度逐项核对](skill-granularity.md) | 61 个角色条目的施放、攻击、段、命中与附伤计数，已用接口和待补规则 |
| [战斗机制清单与验收备忘录](mechanics-audit.md) | 按战斗流程查已实现机制、现成配置、测试、实机观察和待补能力 |
| [机制交互审查与性能基准](interaction-review.md) | 同名实例、补位、保命、冻结与选人对照，以及算法选择和复现命令 |
| [分步会话与外部决策](stepping.md) | `BattleSession` 接口、推进阶段、合法操作列表与时序边界 |
| [测试与回归验证](validation.md) | 自动化测试、样例参考结果和实机核对 |
| [战斗核心与 CLI 使用手册](usage.md) | `battle-core` 特性、`hcwa-battle` 子命令、开发场景字段与样例 |
| [那刻夏 S2 开发场景](anaxa-scenario.md) | 样例的技能配置、队列和运行方式 |

---

## 核心特性与能力矩阵

[通用机制](mechanics-audit.md#通用机制)按开场、行动、选人、结算和终局列出核心能力。组装战斗时可查[具体机制入口](mechanics-audit.md#可直接配置的具体机制)，核对结果时可查[待复测项](mechanics-audit.md#已有观察与待复测项)和[待补能力](mechanics-audit.md#待补能力与验收场景)。

---

## 核心规则契约

1. **两类独立的终局触发**：
   - **完全淘汰**：我方全灭、敌方全部阵亡或双方全灭。敌方清场覆盖所有波次及待入场队列。
   - **轮次倒计时耗尽**：总 AV 预算归零且最终 Cycle 到期。当 AV 额度归零时，已进入的单位回合（Turn）仍会完整收尾，随后执行到期 Cycle 结算；若未达成清场则判为时限耗尽。
2. **安全停止与未完成状态**：
   - 支持动作数上限（`max_actions`）与调用方提供的取消检查。
   - 触发保护或取消时，战斗标记为 `Incomplete`，保留当时局面快照，不作为战斗失败计入通关分母。

---

## 监听器归属

[登记入口与结算时点](design.md)列出了配置监听、状态时钟、计时条与独立单位的执行约定。新场景可通过 `mechanics.register_trigger(Trigger::on_timer(owner, key, effects))` 登记到期效果。

用 [`Trigger::new`](../../../core/battle/src/model/events.rs) 指定拥有者 ID、事件和效果。默认监听不限次数与期限，按需通过结构体更新语法设置 `subject`、`action`、`uses` 或到期条件。场景仍用原来的 `owner` 字段保存 ID。

- 战斗单位的监听按当前场上实例匹配。补位或换波后，同名单位分别计算使用次数和剩余期限。
- 传统召唤物的监听绑定其自身 ID。组装时用 `add_summon_with_listener` 一起登记召唤物和监听。例如[机械猎犬](../../../core/battle/src/currency_wars/characters/destruction/svarog_parts.rs)监听前台失血，消耗主人持有的充能，提前自己的行动。监听的使用次数、期限与主人的监听分别管理。

## 行动轴暂停与旧接口迁移

| 意图 | 效果 | 策略读取 |
| --- | --- | --- |
| 暂停敌方行动和敌方关联计时条 | `SuspendEnemyActions` | `enemy_timeline_suspension.remaining_av` |
| 暂停轮次自然计时 | `SuspendCycleCountdown` | `cycle_suspension.remaining_av` |
| 同时请求两种暂停 | `SuspendEnemyTimeline` | 分别读取上述两个值 |

两个目标各自按实际经过的 AV 倒数，重复暂停同一目标保留原截止时间。暂停轮次期间仍可扣除复活罚时。友方关联计时条继续推进。旧场景的 `suspend_enemy_timeline` 保留组合语义。

**已弃用**　旧类型名 `EnemyTimelineSuspension` 改用 `TimelineSuspension`。从敌方剩余暂停时间推断轮次等待的做法也已弃用。仅绑定独立倒计时单位时，策略能在 `observation.axis` 中读取 `$countdown` 的 `waiting_av`。所有场景都可用 `cycle_remaining_av` 和 `cycle_suspension.remaining_av` 计算等待时间。余额为正时取两者之和，余额为零时取零。

条件 `EnemyTimelineSuspended` 和 `CycleCountdownSuspended` 分别检查敌方行动与轮次。单独恢复轮次计时会保留已回答的插入窗口。

整队复活规则使用 `mechanics.currency_wars_revival`，逐人重复配置全队罚时的旧写法仅供兼容，个人覆盖仍受支持。

## 货币战争复活倒计时

在场景的 `mechanics.currency_wars_revival` 配置 `charges`、`hp_fraction` 和 `av_penalty`，分别指定每名参战队员的复活次数、恢复生命上限比例和每次请求扣除的行动值。配置由组装方提供，敌人和忆灵不继承队员规则。个人 `revival` 配置优先，旧场景显式指定非零罚时也会安装[复活倒计时](../../../core/battle/src/engine/currency_wars/revival.rs)。

独立单位使用现有轮次轴 `$countdown`。启用时将这个 ID 留给倒计时。策略通过 `observation.axis` 查看它，`remaining_distance` 与 `cycle_remaining_av` 同源，倒计时有余额时，`waiting_av` 还计入轮次轴自身的剩余暂停时间。罚时扣光本轮后，预计等待立即归零，剩余暂停时间延续到下一轮。它在开场效果前就位，归零时沿用轮次结算顺序。

1. 保命成功时保留复活次数和轮次余额。
2. 角色进入无法战斗状态后先结算 `Death` 监听。角色仍无法战斗且有剩余次数时，倒计时单位触发复活，扣除自身当前轮的行动值，再派发 `Revive`。
3. 同一动作击倒多人时逐人结算，最多扣光当前轮。罚时不推进实际时间，也不挪动其他行动条。下一轮重新装载轮次额度，每名队员的剩余次数延续到下一轮。

没有玩法配置且个人复活免罚时，保留普通复活，行动条上省去独立倒计时单位。显式配置样例见[复活与轮次余额](../../../core/battle/examples/revival-budget.json)。

## 关联计时条

[计时条](../../../core/battle/src/engine/timeline/timer.rs)按主人实例和名称复用。主人暂离时暂停，回来后接着计时。它在行动条上显示为 `主人 ID/名称`，召唤物拉条对它无效。到期不消耗自然回合或动作次数。

- 阿格莱雅开启终结技后计时 100 AV。再次开启从当前时刻重计。到期执行衣匠离场，再开放一次常规插入窗口。玩家可以选择终结技或跳过。
- 千冶·刃的结界以速度 70 计时，初始时长为 `10000 / 70` AV。到期监听移除结界，继续推进。触发保命时直接取消计时。

场景可用 `Effect::SetTimer` 设置无附加动作的计时条。用 `speed` 指定展示速度，`remaining_av` 表达式指定剩余行动值。计时期间通过专用变量 `key` 读取剩余量，续时也用 `SetTimer`。设为零会取消计时。自然到期时先执行附带的效果，再派发 `TimerExpired`，监听用 `subject` 匹配主人、`action` 匹配计时条名称。同一时刻的到期结算完成后统一检查输入。

## 快速上手

从仓库根目录执行以下命令（Rust 工具链与依赖由根目录 `rust-toolchain.toml` 及 `Cargo.lock` 统一锁定）：

```powershell
# 解析场景并输出场景指纹
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- inspect core/battle/examples/duel.json

# 单局模拟（参数：场景文件 随机种子）
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate core/battle/examples/team-waves.json 42

# 批次模拟（参数：场景文件 运行场次 主随机种子）
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- batch core/battle/examples/duel.json 10000 20261114

# 分步交互示例
cargo run -p battle-core --features diagnostics --example step_battle --locked -- core/battle/examples/duel.json 42
```

样例列表见[战斗核心与 CLI 使用手册](usage.md#4-示例场景资源)。
