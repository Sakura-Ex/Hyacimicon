# 战斗模拟架构与逻辑设计

本文档阐述 `core/battle` 战斗模拟核心的设计架构、核心运行时与诊断分离机制、时序调度算法以及伤害与效果计算管线。

---

## 1. 架构分层与双层设计 (Runtime vs. Diagnostics)

`battle-core` 遵循单向依赖与职责明确的分层设计，并在架构上实现了**纯内存轻量运行时 (Core Runtime)** 与**诊断及序列化系统 (Diagnostics)** 的解耦：

```mermaid
flowchart TD
    subgraph DiagnosticsLayer["诊断与接入层 (feature = 'diagnostics')"]
        RawJSON["开发 JSON 场景"] --> ParseFile["ScenarioFile::from_slice 解析并计算指纹"]
        ParseFile --> ScenarioFile["ScenarioFile (包含 battle, provenance, settlement, fingerprint)"]
        Report["ScenarioFile::report (开发报告)"]
        CLI["hcwa-battle CLI 工具"]
    end

    subgraph CoreRuntime["纯内存核心运行时 (Default Feature: 无外部序列化依赖)"]
        subgraph InputTypes["输入与接口抽象"]
            ScenarioModel["Scenario (纯内存对局配置)"]
            SessionAPI["BattleSession (分步外部交互会话)"]
            DecisionModel["Decision / Observation / Operation"]
        end

        subgraph Engine["执行引擎层 (Engine)"]
            State["State (对局活跃状态与队列)"]
            Timeline["Timeline (距离/速度/时钟调度)"]
            Operations["Operations (合法操作与资源校验)"]
            Effects["Effects (有序效果树执行器)"]
        end

        subgraph Mechanics["底层规则机制层 (Mechanics)"]
            Math["math (伤害、治疗与护盾公式)"]
            Modifiers["modifiers (状态叠层与计时)"]
            Elements["elements (七元素面板与抗性)"]
            Scope["dynamic_scope (调用帧栈与局部变量)"]
        end

        subgraph Output["原生计算结果"]
            NativeResult["BattleResult / BatchResult"]
        end
    end

    ScenarioFile -->|解构获得 .battle| ScenarioModel
    ScenarioModel --> State
    SessionAPI <--> State
    State --> Timeline
    State --> Operations
    Operations --> Effects
    Effects --> Math
    Effects --> Modifiers
    Effects --> Elements
    Effects --> Scope
    State --> NativeResult
    NativeResult --> Report
    ScenarioFile --> Report
```

### 1.1 运行时与诊断

- **运行时**接收组装好的 `Scenario`，直接推进战斗。组装方保证静态配置和规则引用有效，引擎检查当前动作是否合法、资源是否充足及动态数值是否有效。
- **诊断构建（`diagnostics`）**启用 `serde` 和 `serde_json`，为开发工具提供 JSON 场景解析、输入指纹和回放导出。命令行工具 `hcwa-battle` 与示例 `step_battle` 均使用此特性。

### 1.2 模块职责划分

| 模块目录 | 相对路径 / 命名空间 | 核心职责 |
| --- | --- | --- |
| `src/model/` | [`battle_core::model`](../../../core/battle/src/model.rs) | 纯数据结构定义。包含对局场景配置、单位、动作定义、事件类型及原生结果模型。在 `diagnostics` 特性下提供 Serde 序列化标注。 |
| `src/engine/` | [`battle_core::engine`](../../../core/battle/src/engine.rs) | 战斗执行主循环与状态维护。包含会话状态机、单位队列管理、行动时序推进、动作派发与目标选择。 |
| `src/mechanics/` | [`battle_core::mechanics`](../../../core/battle/src/mechanics.rs) | 无状态或局部状态的通用数学计算与规则子系统。包含多乘区伤害算式、属性状态叠层、七元素属性与表达式求值。 |
| `src/decision.rs` | [`battle_core::decision`](../../../core/battle/src/decision.rs) | 外部决策与策略抽象。提供局面观测快照、合法动作空间定义及策略 Trait。 |
| `src/batch.rs` | [`battle_core::batch`](../../../core/battle/src/batch.rs) | 蒙特卡洛多局批次运行器，管理独立随机种子派生与胜率统计评估。 |
| `src/diagnostics/` | [`battle_core::diagnostics`](../../../core/battle/src/diagnostics.rs) | 解析开发场景（`ScenarioFile`），生成回放和开发报告（`BattleReport`）。 |

---

## 2. 核心执行流程与时序调度

引擎从 [`src/engine.rs`](../../../core/battle/src/engine.rs) 进入。`session.rs` 驱动会话，`state.rs` 保存战斗状态，`result.rs` 生成快照与结果。同名文件声明子模块，目录存放具体实现。

| 引擎模块 | 职责 |
| --- | --- |
| [`timeline`](../../../core/battle/src/engine/timeline.rs) | 时钟、轮次预算和行动条实体 |
| [`operations`](../../../core/battle/src/engine/operations.rs) | 合法操作、资源支付和目标选择 |
| [`combat`](../../../core/battle/src/engine/combat.rs) | 伤害公式接口、普通公式、命中结算和韧性 |
| [`effects`](../../../core/battle/src/engine/effects.rs) | 效果分派、递归与步数限制、速度同步。子模块处理[状态施加与移除](../../../core/battle/src/engine/effects/status.rs)、[事件响应](../../../core/battle/src/engine/effects/events.rs)和[动态数值](../../../core/battle/src/engine/effects/values.rs) |
| [`currency_wars`](../../../core/battle/src/engine/currency_wars.rs) | 货币战争伤害公式、拍照和星槎 |
| [`rng`](../../../core/battle/src/engine/rng.rs) | 随机流与严格回放抽取 |

[`BattleSession`](../../../core/battle/src/engine/session.rs) 管理暂停、提交与取消。`advance_inner` 先处理[就绪请求](../../../core/battle/src/engine/session/requests.rs)，再恢复已有的自然回合。没有待恢复的回合时，时间线选出下一根[行动轴](../../../core/battle/src/engine/session/natural.rs)。

```mermaid
stateDiagram-v2
    [*] --> Ready: 读取 Scenario 并初始化 State
    Ready --> CheckTerminal: 检查终局淘汰与波次切换
    CheckTerminal --> Boundary: 根据时序处理回合收尾、轮次和安全停止
    Boundary --> Insert: 补足敌人空槽，提供插入窗口
    Insert --> Pending: 提交插入选择后处理已排队动作
    Pending --> ApplyEffects: 执行预选动作或追击
    Pending --> TurnChoice: 恢复自然回合选招或开始额外回合
    Pending --> Opening: 推进时间并开始自然回合
    Opening --> TurnChoice: 普通单位通过行动权限检查
    Opening --> ApplyEffects: 召唤物执行固定动作
    Opening --> CheckTerminal: 回合开始结算导致清场、全灭或跳过行动
    TurnChoice --> Pending: 自然回合选招时登记终结技
    TurnChoice --> ApplyEffects: 执行所选普攻或战技
    ApplyEffects --> CheckTerminal: 分派动作及效果事件后回到调度边界
    CheckTerminal --> Finished: 清场或全灭
    Boundary --> Finished: AV 耗尽、取消或达到动作上限
```

### 2.1 行动距离与时间推进算法

选人、终结技候选与调度按入场顺序遍历单位和行动轴下标。完整动作、即时复活和亡语结算后，在补位或换波时移出退场敌人的下标。补位者沿用空格，行动与随机候选顺序排在原有单位之后。动作内仍逐次检查存活和权限。历史数组保留全部实例，供快照、状态计时和回放使用。

行动轴基于经典“行动距离 / 当前速度”模型推进，调度规则严格保证确定性：

1. **基本单位**：每个存活单位持有 `remaining_distance`（初始基础值为 10,000）和当前速度 `speed`。
2. **行动等待时间（Action Value, AV）**：
   $$\Delta \text{AV} = \frac{\text{remaining\_distance}}{\text{speed}}$$
3. **时间步推进**：
   - 从角色、传统召唤物、星槎和倒计时中选取等待时间最短的行动条，其等待时间为步长 $\Delta t$。
   - 所有活动条的行动距离同步扣减：
     $$\text{remaining\_distance} \leftarrow \text{remaining\_distance} - \Delta t \times \text{speed}$$
   - 全局已流逝时间累计 $\text{now} \leftarrow \text{now} + \Delta t$。
4. **变速与拉条规则**：
   - **动态变速**：修改当前速度 `speed` 时，单位已推进到的 `remaining_distance` 保持不变，仅更新后续等待时间。
   - **行动提前 / 推条**：`advance` 修改当前距离，普通回合中的执行者除外。`advance_next` 记录下次重置距离时的偏移。
   - **多条行动条**：`advance_axes` 先用 `target` 选角色，再用 `scope` 指定本体 `primary`、该角色的全部传统召唤物 `summons` 或两者 `all`。例如按项目负责人描述的星期日效果，`all` 配合 `fraction: 1.0` 同时拉满本体和召唤物，正在行动的条保持原状。同一时刻到达的条沿用原有顺序。此规则已用合成场景验证，具体游戏版本待标注。
   - 普通回合结束时，引擎分派 `TurnEnd`，再按基础距离和已登记的下次提前量重置该单位的距离。

倒计时使用独立行动条，速度为 1，距离等于本轮剩余 AV。首轮在 `BattleStart` 后派发 `CycleStart`。倒计时到达零时派发 `CycleEnd`，若战斗继续且还有下一轮，装载新额度后再派发 `CycleStart`。换轮不计入动作数。复活罚时直接缩短当前倒计时，超出部分舍弃。观测仍通过 `cycle_remaining_av` 和 `remaining_av` 读取，回放中 `cycle_end` 来源为 `$countdown`。

### 2.2 插入动作与回合优先级

同一行动中可以有多次攻击，每次攻击又可能分段、命中多个目标。命中时先结算损血、锁血和濒死救援等即时响应。需要插入的技能在此时提交请求，等当前完整动作和 `ActionEnd` 监听完成后再执行。角色决定触发条件和资源消耗，[调度器](../../../core/battle/src/engine/state/scheduler.rs)决定当前可以执行哪一项。

| 比较范围 | 登记方式 | 执行时机 |
| --- | --- | --- |
| 同一事件的监听器 | `register_trigger_at` 指定有符号优先级，普通登记为零 | 先处理到期，再按优先级升序响应。同级保持登记顺序，嵌套事件结清后继续外层监听。 |
| 插入行动 | `set_insert_action_priority` 按执行者、请求类型和预选动作登记。重新选招的回合用 `RequestExtraTurn` 在申请时指定 | 普通终结技和额外回合默认同级。指定助战、连携的请求使用各自的档位。 |
| 插入能力 | `set_insert_ability_priority` 按执行者和能力 ID 登记 | 追击、反击、普通额外战技和纯插入效果共用这条队列。未指定时，友方与敌方攻击分用各自的攻击档，纯效果使用未分类档。 |

两条队列分别按优先级升序排列，同级保持成功入队的先后。撤销后再次申请取得新位置。普通窗口先检查可以执行的插入行动，再检查插入能力。[优先级类型](../../../core/battle/src/model/events.rs)依据 4.7 快照 `dfdfe3337` 的 `PriorityConfig`。同级次序、两条队列之间的先后、未声明技能的分类采用模拟器约定。自动战斗的终结技选择由策略单独处理。

1. **自然回合选招**。普攻或战技消耗本次行动。选择终结技会保留选招进度。恢复选招前先结清可用的纯效果，再计算合法技能、资源和目标。普通追击仍等待这次选招完成。使用 `ContinueTurn` 续选时，终结技和追击可先执行，普通额外回合继续等待。回合开始效果只触发一次。
2. **回合边界**。队首为普通额外回合时，先完成本次自然回合的 `TurnEnd` 和行动距离重置。同级后到的终结技随之等待。不可打断的额外回合、交权后的续选和敌方锁轴沿用各自的执行窗口。
3. **执行资格**。请求出队时重新检查行动权限、资源和目标。失效的请求退出队列。声明了[持续监听](#持续监听)的能力，在条件恢复时可以再次申请。

[那刻夏](https://wiki.biligame.com/sr/货币战争/那刻夏)的额外战技复用原战技 ID 和 `ActionKind::Skill`，用 `Condition::ExtraSkill` 识别额外施放。在本人普攻或战技的条件监听中登记 `{"type":"request","kind":"extra_skill","action":"140502_skill","target":"self_unit"}`，指定本人唯一的对敌单体主目标战技。出队检查行动权限、战技权限与能量，原目标无效时从可选敌人中均匀重选，空池取消。额外施放免战技点，保留战技的能量消耗与完成收益。额外施放期间不再登记同类请求。与其他排队动作的相对顺序采用模拟器约定。

[飞霄的雷狩](https://wiki.biligame.com/sr/货币战争/飞霄)可以用 `RequestFollowUpOnAllyAttack` 登记追击。依据为图鉴 4.6.54 的 `characters-031`、`1220020401` 至 `1220020403`。队友实际命中敌方后，在直接 `AfterAttack` 回调里保存动作绑定的主目标。弹射换落点时保留原主目标。纯群攻、全随机攻击和监听器中的独立攻击按无主目标处理。出队时先核对行动权限与费用，再检查主目标。主目标缺失或不可选时，在当前可选的敌方实例中均匀重选。无人可选则取消。

该快照的雷狩在三个星级均写明 110% 追击倍率，[公开图鉴](https://wiki.biligame.com/sr/货币战争/飞霄)可见 138% 的描述。两者的主目标失效重选和本人回合重置规则一致。倍率由具体动作配置提供，版本差异待核。

追击沿用 `FollowUp` 身份与常规费用。本人回合限次由技能配置维护。合成用例在登记追击时扣一次额度，本人 `TurnStart` 时恢复。登记后作废时是否应返还额度、同一时刻的排队顺序与重选概率仍待实机核对。见[队友追击回归用例](../../../core/battle/tests/effects/ally_follow_up.rs)。

额外回合和直接动作保留动作事件，跳过自然回合的 `TurnStart`、`NormalTurnStartEnd` 和 `TurnEnd`，因此按这些事件计时的状态保留原时长。插入期间自然行动条的时间保持不变。诊断记录中的 `ultimate_turn_start`、`extra_turn_start` 和 `extra_turn_end` 供回放定位。

- **同刻平局判定**：当单位行动与 Cycle 到期发生同刻时，支持通过显式策略参数 `unit_before_cycle` 控制优先处理单位回合还是优先倒计时。

#### 货币战争连击

只有开启货币战争面板的战斗才进入[连击判定](../../../core/battle/src/engine/currency_wars/combo.rs)。队员完成普攻或战技后，在行动结束事件前合并基础连击率和动态加成，至多判定一次。成功时清除动态部分，向通用调度器请求一次重新选招的额外回合。基础战斗即使持有同名动态变量也不会读取或消耗它，见[模式对照回归](../../../core/battle/tests/currency_wars/combo.rs)。

#### 前台受击与后台反击

敌方一次攻击结束时，先执行攻击者的 `AfterAttack`，再逐人处理 `AfterBeingAttacked`，最后按首次命中顺序查找存活的前台受击者。只有配置了对应监听时才检查前台名单。

| 监听事件 | 哪些人符合条件 | 每个攻击编号的通知次数 |
| --- | --- | --- |
| `AfterFrontCharacterAttacked` | 前台阵容角色 | 有符合者时一次 |
| `AfterFrontTargetAttacked` | 前台阵容角色和前台忆灵 | 有符合者时一次 |

两种事件的 `subject` 和 `EventSource` 都是攻击者，`EventTarget` 为查到的首位符合者。护盾完全吸收伤害仍算受击。持续伤害和附加伤害均跳过这两种通知。本人反击继续按每名受击者的 `AfterBeingAttacked` 处理。

同一敌对攻击首次命中某个单位时，先发 `BeforeBeingAttacked`，再读取伤害属性。甲虫保护在受击前回调后检查前台阵容角色，抵挡当前攻击对选中者的伤害。战犬按 `FrontCharacterHpLost` 监听前台角色实际损血。

前台角色用 `RequestFrontCounterOnAllyAttacked`、后台角色用 `RequestCounterOnAllyAttacked`，在前台受击通知的直接回调中登记指定的 `FollowUp`。同一攻击编号、执行者和动作只入队一次，独立攻击分开计数。动作须绑定对敌主目标。出队时优先反击原攻击者，若其失效，按配置取消或在当前可选敌人中均匀抽取。执行者无法行动、资源不足或无人可选时，取消且保留动作费用。只有成功新入队才执行 `on_queued`。在此扣掉的层数在取消后仍已消耗。

`RequestAreaSkill` 将本人的无主目标群攻战技放入额外战技队列。终结技或召唤物可以发起该请求，执行时免战技点，额外战技不能递归请求自己。

[云璃与克拉拉对照](model-evaluation.md#前台受击与后台反击)说明哪些规则有文本依据，哪些是待实测的组合方式。

### 阿哈时刻的暂停与续放

[时刻调度](../../../core/battle/src/engine/elation.rs)一次只启动一个时刻。每位参演者完成技能后，若首领待转阶段或当前敌人清空且还有下一波或后备队员，引擎保存下一位参演者的位置、独立行动轴、额外笑点参数和本次累计伤害。已经施放的名单保留到最终收尾。等待期间的战场伤害单独计算。

[会话](../../../core/battle/src/engine/session.rs)先结算转阶段、亡语、换波和补位。战场稳定后从下一位继续，重新检查存活、行动资格和升格状态。压轴位于队尾。续放沿用原来的行动额度，普通追击、终结技和新申请的额外时刻继续等待。全部施放结束后才发放好活当赏、处理笑点消耗或保留余额、触发结束效果。回放用 `aha_moment_pause` 和 `aha_moment_resume` 记录下一位的零基下标。

4.7 快照 `dfdfe3337` 的 `Config/ConfigAbility/BattleEvent/StageAbility_Elation.json` 在 2361–2379 行为换波时已暂停的时刻登记 `RestartElationTime`。2385–2434 行调整时刻内的能力优先级，2490–2582 行区分普通消耗与免消耗。首领转阶段后续放依据玩家观察。当前使用独立轴续放，启动 50 档、恢复 51 档与其他插入行动的跨队列竞争、暂停期间新获得笑点和压轴累计伤害口径仍待实测。

[组合回归](../../../core/battle/tests/currency_wars/aha.rs)让第一名参演者触发转阶段，第二名清场，第三名与压轴在新波次执行。普通与额外时刻各只开始和结束一次，三人各回 10 点能量。压轴按三次伤害 10、20、30 的总和与自身伤害计算分摊。

### 2.3 传统召唤物回合

根据项目负责人的机制说明，同一角色可以拥有多条行动条。角色本体负责生命、护盾、能量和装备。每个传统召唤物拥有独立速度、剩余距离和固定动作。召唤物的回合事件以行动条 ID 匹配，主人的护盾和按主人回合计时的状态保持原有时长。此行为由合成场景验证，游戏版本待标注。

召唤物按自身行动距离和速度进入普通回合。引擎先分派 `TurnStart`，确认召唤物仍在场后自动执行配置的 `ActionKind::FollowUp`，计为一次 Action。随后回到调度边界，依轮次规则处理有限队列补位、终结技插入、已排队动作和 `TurnEnd`。终局或安全停止可在 `TurnEnd` 前结束这次回合，此时诊断回放记录 `normal_turn_interrupted`。

主人即时复活后，召唤物保留原有行动距离。若主人在死亡结算后仍未存活，召唤物离场，引擎丢弃其待执行请求。若主人在召唤物的 `TurnStart` 监听中最终阵亡，该回合跳过动作。若主人在 `ActionStart` 监听中最终阵亡，已开始的 Action 继续执行其效果并分派 `ActionEnd`。

[行动条类型](../../../core/battle/src/engine/timeline/axis.rs)直接记录归属。普通单位持有 `UnitId`，传统召唤物同时持有主人的 `UnitId` 和自身的 `SummonId`。独立行动实体持有 `IndependentId`，倒计时没有主人。三种编号分别指向本场的单位表、召唤物表和独立行动实体表。

全体、最低生命比例和随机等通用阵营选择器只选取存活的普通单位。传统召唤物保留自己的行动条、技能和回合边界。自身调速、拉条与再次排队作用在该轴位。技能使用主人的属性、元素面板、专属乘区和个人伤害倍率，动作与命中监听器按主人身份匹配。回放中的 `action` 和 `action_end` 标记轴位，伤害记录标记主人并保留召唤物技能 ID。我方存活判定以普通我方单位为准。配置方式见[传统召唤物示例](usage.md#传统召唤物)。

---

## 3. 伤害与数值结算 (Damage Pipeline)

每次攻击命中的数值计算均在确定性规则下执行，完整结算流程如下：

```mermaid
flowchart LR
    Base[基础数值与当前属性] --> CritRNG[逐命中暴击判定]
    CritRNG --> Multipliers[检查动态数值并计算直接伤害]
    Multipliers --> AllyFactor[我方伤害系数 ally_damage_factor]
    AllyFactor --> Personal[个人造成与承受伤害倍率]
    Personal --> Shares[分摊段固定各承伤者的份额]
    Shares --> Shield[护盾优先吸收]
    Shield --> HP[扣减剩余生命值]
    HP --> Events[分派损血与命中事件]
    Events --> Guard[濒死拦截与免死]
    Guard --> Death[确认死亡与退场]
```

### 伤害分摊与死亡时点

有分摊的伤害段按以下顺序结算，见[分段实现](../../../core/battle/src/engine/combat/damage/segment.rs)和[符玄回归](../../../core/battle/tests/currency_wars/fu_xuan.rs)。

1. 为整段的直接目标和分摊者确定伤害。一次命中共用暴击及幸运判定，各承伤者分别计算防御和减伤。保留每份伤害的来源与命中上下文。
2. 依次扣盾、扣血，记录实际损血。全段扣完后分派损血、直接命中、破盾等事件。分摊不增加直接命中人数。只有实际把生命从正值扣到零的份额会标记为致命。
3. 对整段归零者先处理濒死拦截，再处理仍需免死的单位，最后确认死亡、复活和退场。死亡回调发出的盾从后续伤害开始抵挡。死亡者仍计入本段的分摊名单，下一段重新按当前阵容计算。
4. 一个多段攻击的每个 hit 各自结算。独立的伤害效果各有边界。普通、动态、羁绊伤害与持续伤害共用分摊流程。独立击破、超击破和派生真实伤害沿用各自原有规则。首领转阶段仍在完整动作结束后执行。

例如后台符玄使伤害降低 10%，三名前台各受一次 800 点群攻时，每人应分得 720 点。若其中一人只有 450 点生命，其实际损血为 450，其他两人仍各损失 720。

己方对敌方的均摊伤害按每段出手时仍存活的可选敌人计算。生命归零的敌人立即退出后续均摊，即使死亡事件或首领转阶段仍在等待结算。昔涟每段冰伤后重算真伤人数，白厄在弹射结束后统计末段人数。同一段已分配的份额保持原值，扣血时跳过已归零敌人的后续分摊份额及其伤害事件。该规则由玩家确认，见[昔涟](../../../core/battle/tests/currency_wars/cyrene.rs)、[白厄](../../../core/battle/tests/currency_wars/phainon.rs)和[同段分摊](../../../core/battle/tests/currency_wars/damage.rs)回归。

### 攻击实例与多段事件

一个动作可以按顺序执行多个 `AttackInstance { effects }`。每个实例独立记录命中次数和受击者，自动收尾。下表按普通两段群攻、每段命中相同的三个存活敌人、没有额外伤害来计数。

| 监听需求 | 事件 | 示例次数 |
| --- | --- | ---: |
| 施放一次 | `ActionStart`、`ActionEnd` | 各 1 |
| 每次攻击 | `AttackStart`、`AttackCompleted` | 各 1 |
| 每段全部目标处理完毕 | `AttackSegmentEnd` | 2 |
| 每次实际命中 | `Hit` | 6 |
| 每笔伤害完成扣盾扣血 | `DamageResolved` | 6 |
| 每位存活敌人在攻击收尾时响应 | `AfterBeingAttacked` | 3 |

按玩家对 4.7 模型规则的确认，施加持续伤害状态的直击按正常命中处理。自然跳伤、即时持续伤害和引爆结算保留持续伤害分类，派发 `DamageResolved`，跳过 `Hit`。见[三种结算的回归用例](../../../core/battle/tests/combat/dots.rs)。

固定和动态伤害各按 `hits` 划分段。弹射每弹算一段，同一弹的多个伤害效果分别累计命中。独立击破伤害会额外触发 `DamageResolved`，主动耗血和开场直接扣血跳过它。统计总伤害时订阅 `DamageResolved` 即可，同时累加 `Hit` 会重复统计。

在攻击事件和带攻击上下文的伤害事件中，使用 `Expression::Event` 读取以下快照。嵌套攻击使用单独编号和名单，返回后恢复外层。缺少攻击上下文时读取这些字段会报错。

- `AttackId` 从 1 开始，在一场战斗内递增。
- `SegmentIndex` 为本次攻击的段号，`HitIndex` 为跨段累计命中次数。开始时均为 0。示例中第二段的命中序号为 4、5、6。
- `TargetCount` 按运行时单位实例去重，示例中第二段结束时仍为 3。

普通动作首次执行直接伤害段时建立隐式攻击。动作效果列表执行完毕后，在动作回能、战技点收益和 `ActionEnd` 前自动收尾一次。`AfterAttack` 的来源为执行者，目标为动作绑定的主目标。纯辅助动作跳过攻击。一个动作包含多次独立攻击时，每次用 `AttackInstance` 包裹，块内旧收尾标记由实例末尾统一处理。

`BeforeAttackHit` 在命中前通知预告目标，可以提前施加本次攻击的增伤。`ActionTargetResolved` 在本次施放的直接攻击全部收尾后、动作收益之前，按首次预告顺序逐目标结算一次。一个动作的多次独立攻击共用这份名单，嵌套监听造成的伤害单独处理。名单保留尚待转阶段的敌人，已经退场的敌人走击杀事件。寒鸦用这份名单结算承负，见[寒鸦测试](../../../core/battle/tests/currency_wars/hanya.rs)。

`AttackCompleted` 在一个攻击编号结束时派发一次。翡翠的签约扣血与附伤、不死途的饲饵回能、卡芙卡的追击和前台克拉拉的反击按这个边界结算。克拉拉直接检查本次命中名单，避免将受击状态带到下一次攻击。旧式 `AfterAttack` 仍按手动收尾标记分组通知。

同阵营监听者可在 `AttackCompleted` 或 `AfterAttack` 直接回调中只读本次攻击的去重名单。按命中时人数计数用 `TargetCount`，已阵亡者仍计入。对存活目标逐人结算用 `ForEachAttackTarget`，随机选一人用 `RetargetAttackRandom`。前者按首次命中顺序处理，后者每次抽取前重新筛选存活者。队友的附伤以监听者为来源，`EventSource` 仍指向触发这次收尾的攻击者。嵌套攻击使用自己的名单。

依据为 4.6.54 图鉴 `characters-002`、`characters-027` 和[货币战争翡翠](https://wiki.biligame.com/sr/货币战争/翡翠)、[货币战争爻光](https://wiki.biligame.com/sr/货币战争/爻光)的不同版本文本。快照中的爻光按所有击中目标处理，玩家截图中的随机版本可用第二种选法。阵亡目标筛选、抽取顺序和归属由模拟器用例验证，尚待实机核对。

`AttackFrame` 集中保存当前攻击的编号快照、归属、段状态、名单与收尾方式。嵌套攻击切换整帧，返回后恢复。收尾期间，原名单按首次命中顺序保存在列表前缀，回调只向末尾追加，返回后截去临时追加项。普通动作复用名单容量。

隐式攻击在首次命中前遇到 `AttackFinish` 会跳过该标记，即使弹射已经开段也保留自动收尾。旧动作在首次命中后执行过 `AttackFinish` 时沿用手动边界，每次通知该边界前新增的存活受击者，累计统计保留到动作结束。`WithAttackScope` 和监听器里的普通伤害沿用各自的独立名单，需要完整起止事件时使用 `AttackInstance`。外部监听单独发出的旧式 `AttackFinish` 沿用无攻击编号的通知，不读取外层名单。

#### 附加伤害

`AdditionalDamage` 的来源是执行效果的单位，目标、倍率、元素、暴击和伤害类型沿用 `ElementalDamage` 的参数。附伤独立结算护盾、生命和击杀，派发 `DamageResolved`。依附攻击或其收尾事件时保留父攻击快照。独立触发时可以没有攻击编号。

附伤不新建攻击、增加段号或改写父攻击命中名单。默认跳过 `Hit`。设置 `counts_as_hit: true` 会额外通知命中监听器，父攻击累计命中数保持原值。监听器可用 `EventFlag::AdditionalDamage` 排除附伤再次触发自身。伤害分类与是否开启新攻击分别配置。

依据为[技能审查](skill-granularity.md)中爻光「大吉大利」和那刻夏「真理解明」的描述。是否通知命中、收尾时点和各角色的伤害分类为模拟约定，待实测。

事件划分是面向 4.7 的模拟器约定，依据合成场景验证。具体技能、装备按哪种事件触发仍需逐项核对。

### 战斗事件参数

同 ID 单位按入场实例分别计时，状态的持有者与施加者使用运行时下标。监听器指定自身 ID 为主体时，由触发事件的实例执行。全局事件和监听其他单位的事件按入场顺序分派给符合条件的实例。每个实例独立消耗次数和寿命，补位与跨波次重新计数。传统召唤物按所属行动轴计时。

监听器用 `Target::EventSource` 和 `Target::EventTarget` 选取本次事件的来源和目标。群攻逐个传入实际命中者。缺席、已倒下或没有单位身份的参与者无法被选中。`EventFlag` 可判断监听器执行者是否为来源或目标，以及本次伤害是否暴击、幸运一击或致死。嵌套事件返回后恢复外层参数。

- `Hit` 结算扣盾和扣血后，`Expression::Event` 可读取最终伤害（含过量）、护盾吸收、实际扣血和有效伤害（护盾吸收加实际扣血）。数值在结算时确定，关闭诊断时同样可用。需要跨事件保存时，在监听器内写入变量。
- `Death` 以倒下者为主体，先于即时复活。复活结算后敌方目标仍死亡时，以击杀来源为主体派发 `Kill`，再处理亡语。仅奖励击杀者时使用 `SourceIsSelf`。这些事件沿用致死伤害参数。开场无来源扣血不发击杀。
- `AfterBeingAttacked` 在攻击收尾时传入攻击者与实际受击者。该事件可能合并多次命中，读取单次伤害数值会报错。需要逐次统计时用 `Hit`。
- `Effect::Limited` 按执行者、范围和数字键共享次数。动作范围从 `ActionStart` 到 `ActionEnd`，自然回合范围从 `TurnStart` 到 `TurnEnd`，均包含两端的监听器。插入动作有自己的动作次数，在当前自然回合内执行时共享该回合次数。范围外跳过。把条件放在限次效果外层，条件满足后再占用次数，随后执行子效果。

货币战争 4.7 的需求依据为数据仓库 `data/encyclopedia/items.json` 中的幻造巨铠和杀红眼。合成用例覆盖多段受击与击杀归属。即时复活的击杀判定和插入动作的限次范围采用模拟器约定，待游戏内复测。

### 能量与战技点

`mechanics.resources` 按单位 ID 登记终结技资源。固定费用使用 `ResourceDefinition::paid`，门槛与实付点数不同时分别填写 `threshold` 和 `cost`。每个入场实例从配置的初值开始，同一实例的所有终结技共用余额和费用。自然选招、自动策略、插入窗口及请求出队都检查当前余额。配置了费用的动作在开始前支付一次，战技点照常结算。余额不足时跳过请求，保留战技点和余额。

`UltimateResource` 效果按带符号的表达式增减余额，范围为零到专属上限。普通能量的收支、回能倍率和事件与这笔余额分开。普通技能可以继续使用能量。飞霄按攻击来源取得半点或一点的用例见[飞黄对照](model-evaluation.md#飞霄的攻击计数)。

建场时检查我方、各波敌人和忆灵模板的 `energy_cost`、`energy_gain`，两项都须为有限非负数。初始能量允许小数，须在零到有效上限之间。忆灵按继承后的上限判断。动作费用可以高于上限，执行时余额不足就跳过。

动作的 `energy_gain` 与显式 `RegenerateEnergy` 按接受者的 `EnergyRegenRate` 结算。运行时检查显式回能量和各接受者的回能倍率，二者均须非负。倍率默认为 1，常规加成通过状态写入，例如加 20% 写入 0.2。`Energy` 和 `DynamicEnergy` 直接增减固定点数。每个目标独立限制到零和能量上限。

动作入场前检查并支付费用。插入终结技和额外回合沿用预扣，两类动作统一在 `ActionStart` 后、`BeforeSkillUse` 前通知支付结果。`SkillPoints` 效果按带符号的整数增减执行者阵营的共享战技点，余额和容量限制实际变化。需要付足费用才允许选招时使用动作的 `sp_cost`。

- `EnergyGained` 和 `EnergySpent` 以能量变化者为主体。`SkillPointsGained` 和 `SkillPointsSpent` 以执行者为主体。`ResourceAmount` 为实际收支的绝对值。变化为零时跳过。每笔收支各派发一次，多点消耗按数量计算收益。
- `TimeAdvanced` 在行动条实际推进后派发，`ElapsedAv` 给出本次经过的行动值。可将该值乘固定系数后交给 `DynamicEnergy`。复活罚时和零时间插入不计入。回调可能改变行动顺序，结束后重新调度。
- 货币战争 4.7 需求参考数据仓库 `data/encyclopedia/items.json` 中蓄能帆、动能激发剑等装备。合成用例验证了倍率、限额与收支通知。按行动条推进分段回能、保留小数和通知顺序均为模拟约定，待实测。

### 主动耗血和治疗

`ConsumeHp` 按目标当前生命（`HpCost::Current`）、目标生命上限（`Max`）或执行者表达式给出的点数（`Amount`）计算消耗。比例用小数表示。每个目标单独扣血，`minimum_hp` 指定最低保留点数。目标生命已低于保底时保持原值，设为 0 时允许耗尽生命。耗血绕过护盾、减伤和攻击判定。

实付量为正时先派发本人 `HpLost`，再以付出生命者为主体派发 `HpConsumed`。事件来源为执行者，目标为付出生命者。可用 `HpConsumption` 判断来源，用 `RequestedHpCost` 读取原定消耗，用 `HpConsumed` 或 `HpLoss` 读取实际消耗。耗尽生命沿用保命和复活流程，跳过击杀与指向攻击者的亡语。开场直接扣血可读取 `HpLoss`，单独统计主动耗血时使用 `HpConsumed`。

`Heal` 和 `DynamicHeal` 共用治疗公式。后者可以通过表达式引用实际消耗等事件数值。每个存活目标结算后派发一次 `Heal`，主体和来源为治疗者。满血时仍派发，全部治疗计入溢出。保命直接设置生命和系统复活沿用各自的事件。

| 事件数值 | 计算方式 |
| --- | --- |
| `Healing` | 基础治疗量 ×（1 + 治疗量加成 + 受治疗加成） |
| `EffectiveHealing` | 理论治疗量与可回复上限减去当前生命值中的较小值 |
| `Overhealing` | 理论治疗量减去实际回复量 |

货币战争 4.7 耗血规则参考数据仓库 `data/encyclopedia/character_details.json` 中翡翠和遐蝶的技能描述。治疗沿用已有公式。零消耗跳过触发、满血治疗派发事件及监听顺序为模拟约定，已用合成用例核对，待游戏内复测。

### 动态生命上限、可回复上限与累计损血

入场生命上限来自 `Stats.max_hp`，配置生命继承的忆灵还要计入[入场继承值](#动态忆灵)。每个单位实例维护以下数值，观测、结算结果和回放断言共用对应字段。

| 结果字段 | 表达式 | 结算约定 |
| --- | --- | --- |
| `max_hp` | `MaxHp` | 入场上限 × (1 + 所有 `MaxHpRatio` 之和) + 所有 `MaxHpFlat` 之和 + 动态继承值相对入场时的变化量，结果必须大于零 |
| `recoverable_hp_cap` | `RecoverableHpCap` | 当前上限减去入场上限 × 所有 `RecoverableHpReduction` 之和，最低保留 1 点且不超过当前上限 |
| `accumulated_hp_loss` | `AccumulatedHpLoss` | 从入场或上次 `ResetHpLoss` 开始，逐次累计实际扣血 |

状态施加、叠层、替换、移除和到期时重算上限。当前生命超过可回复上限时截到上限，解除限制时维持当前血量。这类调整跳过损血与治疗事件。伤害、按上限耗血、血量比例选人和低血判定使用当前上限。普通治疗、直接恢复和复活均受可回复上限限制，治疗溢出按实际可回复的空间计算。

伤害扣血、主动耗血、开场扣血在派发 `HpLost` 前累计。护盾吸收、过量伤害和保底免付部分排除。恢复与复活保留累计值。技能可以用 `Minimum(AccumulatedHpLoss, MaxHp × 比例)` 限制本次读取值，结算完用 `ResetHpLoss` 清空指定目标的记录。不同实例独立记录。

依据为货币战争 4.7 图鉴 `character_details.json` 中刃「大辟万死」和 `affixes-036`。[录像 00:13](https://www.bilibili.com/video/BV1S3WB6QEBx/?t=13) 面板显示 25299，[00:42](https://www.bilibili.com/video/BV1S3WB6QEBx/?t=42) 显示永久创伤降低 60%、噬命降低可回复上限 30%。2026-12-13 玩家确认永久创伤保留面板生命上限，反馈未注明版本。[合成测试](../../../core/battle/tests/effects/attributes/health.rs) 将两项削减相加，面板上限保持 25299，可回复上限为 2529.9，与血条显示 2529 相符。比例基数、最低保留值、上限变化时的血量调整、复活限制和累计清零时机待实测。[永久创伤](../../../core/battle/src/model/currency_wars/affix.rs)已支持通过 `Scenario::add_permanent_wound()` 给全队安装。每次 `HpLost` 累加实际损失的 20%，最多累加到入场上限的 60%。护盾吸收和上限截断的部分不计入。逐次损血达到封顶后，合成测试再施加 30% 的可回复上限削减，复现上述两个上限。「玄气噬身」命中后的噬命可由敌方动作施加，施法顺序和命中判定待配置。刃的终结技见[角色实现](characters.md#018-刃)。

生命暂时归零时，事件目标本人可通过 `SetDynamicValue` 和 `AddModifier` 对自身记录变量和状态。刃单次损失全部生命时，两种监听顺序均能记录创伤并恢复至削减后的可回复上限。实际游戏的监听顺序待复测。

### 生命归零与无法战斗

货币战争 4.7 模拟采用以下结算顺序。生命暂时为零时，单位可响应自身扣血，普通选取仍跳过该单位。`HpLost` 和 `BeforeIncapacitation` 中，`Chance` 可通过本人、事件目标或已绑定的上下文直接判定本次零血单位，成功后可执行 `RestoreEventHp`。

1. 实际扣血后向受影响的单位派发 `HpLost`。护盾挡下全部伤害时跳过。用 `EventHpBelow` 严格比较当前生命比例。例如上限 1000、阈值 1% 时，10 点不触发，9 点和 0 点都触发。
2. 主动耗血派发 `HpConsumed`，常规命中派发 `Hit`。伤害结算随后派发 `DamageResolved`。单独的击破伤害只派发后者，开场直接扣血跳过此步。`Lethal` 记录这次伤害是否扣至零，`HpLoss` 记录实际扣血量，后续恢复保留这两项结果。
3. 生命仍为零时派发 `BeforeIncapacitation`。本人扣血效果和此阶段的保命效果可用 `RestoreEventHp` 按面板生命上限的比例、或用 `RestoreEventHpPoints` 按固定点数设置生命下限。两者都受可回复生命上限约束，跳过治疗倍率和治疗事件。直接恢复生命成功后跳过后续保命监听器，保留复活次数和当前轮行动值。临时实体还能在此事件登记[退场前的保命请求](#临时替换与归队)。
4. 敌人还有下一阶段时，登记[首领原地转阶段](#首领原地转阶段)。其余单位最终检查仍为零时，派发 `Death` 表示进入无法战斗，清空护盾。配置了即时复活且还有次数时，恢复生命、扣除本轮行动值并派发 `Revive`。未复活时沿用击杀、亡语与退场规则。

上述顺序参考数据仓库 `data/encyclopedia/character_details.json` 中刃的前台被动详述。2026-12-13 玩家反馈普通系统复活会触发冷冻冬眠，遐蝶、白露保命时未触发，实测版本未标明。上述顺序是模拟约定，刃归零时能否先回满、是否冻结仍待实测。用例采用合成效果，角色技能和词缀另行配置。

### 首领原地转阶段

第一条血和初始技能填在 `waves` 的敌方单位上。`Mechanics.enemy_phases` 按唯一的敌方实例 ID 列出第二阶段及以后的配置。下面的首领共三条血，第三阶段沿用第二阶段的韧性上限和动作。

```json
{
  "enemy_phases": {
    "boss": [
      { "max_hp": 2000, "toughness": 45, "clear_modifiers": true },
      { "max_hp": 1500 }
    ]
  }
}
```

- 每个阶段的 `max_hp` 是应用状态与生命占据前的生命上限。`actions` 可替换整套动作，省略时沿用上一阶段。替换动作时更新终结技候选，取消已按旧动作下标排队的请求。默认保留状态，`clear_modifiers` 可清空当前状态。阶段共用实例 ID、站位和行动条。观测与战果的 `phase` 从 1 开始。
- 保命判定后生命仍为零且还有下一阶段时，保留槽位，跳过死亡、击杀、亡语、复活与退场。本次攻击余段无法打进下一条血。按玩家确认的强制顺序，当前完整动作的 `ActionEnd` 结算完毕即恢复同批首领，再按归零顺序逐个派发 `EnemyPhaseChanged`。已排队的终结技、追击等独立动作均须等转阶段结束。一次动作内的多段伤害沿用该动作的结算边界。回合开始的周期伤害在该批结算结束后切换阶段，新阶段沿用本次选招机会。
- 阿哈按上一阶段的占据比例应用保留率和上下限，再按新生命上限换算。原有 `HpOccupation.previous_phase` 仅供跨实例旧场景关联占据记录。需要区分转阶段与击杀时使用 `enemy_phases`。
- 依据私有快照 `TurnBasedGameData@dfdfe3337` 的 `GlobalTaskListTemplate.json` 中 `Monster_ChangePhase` 及 4.7 的 `Avatar_GridFight_S2_Nihilux_10_Ability.json`。通用模板在恢复生命、重置韧性前后分别发出事件 13 和 8。周期伤害触发转阶段后如何继续当前自然回合采用模拟约定。具体首领的选择性驱散、行动条重排和专属阶段行为仍需按配置核对。

[阶段回归](../../../core/battle/tests/effects/event_context/enemy_phases.rs)覆盖复活、亡语、同批转阶段、补位、状态清除、技能替换、决策与回放。

### 七属性击破与削韧

货币战争 4.7 场景可通过 [elemental_toughness](usage.md#七属性击破与削韧) 启用基础战斗规则。参考[韧性和击破倍率](https://honkai-star-rail.fandom.com/wiki/Toughness)、[行动条与击破延后](https://hsr.keqingmains.com/misc/speed-guide/)和[削韧效率](https://news.17173.com/content/03082024/130608480.shtml)。以下规则已通过合成测试，货币战争内仍需实测。

单属性查询先查自然弱点，未命中时逐个检查活动状态贡献的弱点，首次命中即返回。快照和诊断记录按需合成完整集合。削韧量为基础量乘以 `max(0, 1 + 动作效率 + 来源效率加成)`，不匹配时再乘无视弱点比例。无视弱点保留目标抗性。韧性从正数降至零时触发一次 Break。监听器结算后，原目标仍在同一条生命中才结算击破伤害。存活目标延后 25%，附带状态按 150% 基础概率检查免疫、命中与抵抗。

`ToughnessBroken` 在条件执行时读取目标当前的击破标记，和伤害公式共用同一份状态。削韧归零后，`Break` 监听能读到已击破，回韧后恢复为未击破。即使场景省略韧性槽，初始状态也以面板标记为准。

[飞霄](https://wiki.biligame.com/sr/货币战争/飞霄)的凿破大荒、闪裂刃舞和钺贯天冲见 `encyclopedia-4.6.54-679438c4be1c` 的 `character_details` 条目 `characters-031`。每段可根据目标的击破标记切换伤害倍率和削韧效率。以一星文本为例，六段均满足对应增幅时，倍率之和为 `6 × (60% + 30%) + 160% = 700%`。这是减伤前的技能倍率，击破伤害另结。模拟时按效果顺序指定读取时点，是否在击破当段提前切换倍率待实测。

记 L 为来源等级倍率，B 为 `L × (2 + 最大韧性 / stance_unit) / 4`。表中伤害基数均乘以 1 加击破特攻，再结算防御、对应属性抗性、易伤和击破增幅。击破特攻取动作参数与来源当前属性之和。后续伤害保存施加时的基数与击破特攻，每次结算读取目标当前面板及破韧状态。

| 属性 | 首次基数 | 附带状态 |
| --- | --- | --- |
| 物理 | 2B | 裂伤两回合，每次取生命上限的 16%，精英及首领取 7%，上限 2B |
| 火 | 2B | 灼烧两回合，每次 L |
| 冰 | B | 解冻时造成 L，跳过本回合，下回合提前 50% |
| 雷 | B | 触电两回合，每次 2L |
| 风 | 1.5B | 风化两回合，每层 L，普通目标一层，精英及首领三层，同来源最多五层 |
| 量子 | 0.5B | 纠缠额外延后 20% × (1 + 击破特攻)，初始一层，后续每次攻击加一层，最多五层，下次回合开始时每层造成 0.6B |
| 虚数 | 0.5B | 禁锢额外延后 30% × (1 + 击破特攻)，减速为基础速度的 10%，缺少基础速度时取入场速度 |

附带状态沿用驱散与寿命系统。自然回合开始时先结算技能持续伤害，再结算击破附带伤害，之后处理回韧。暂按同名击破状态刷新、风化按来源叠层、击破附带伤害共用击破增幅处理。跨来源覆盖、持续伤害增幅与击破增幅是否同时适用，以及货币战争特殊敌人的概率修正待实测。

### 持续伤害与引爆

技能裂伤、灼烧、触电和风化共用状态实例。首次施加时保存施加者、每层攻击力伤害和输出面板。同来源刷新保留快照，重新计时。层数和跨来源覆盖由状态定义控制。自然回合开始时锁定技能状态列表，按实例顺序先派发 `before_dot_damage`，火属性再派发 `before_burn_damage`，每次回调后复查实例。实际自然跳伤才会消耗本回合的寿命。随后结算击破附带状态。

`instant_dot` 立即造成一段技能持续伤害。每次 `detonate` 对每个目标分别锁定已有技能和击破持续伤害，先技能后击破，按指定倍率各结算一次。可按属性筛选，排除冻结、纠缠和禁锢。引爆保留层数和计时，跳过自然跳伤前的监听器。结算中移除再重挂的实例留到下一次，目标死亡或复活时停止该目标的剩余引爆。

技能跳伤和引爆读取目标当前防御、抗性、易伤和护盾，伤害归原施加者。回放沿用状态 ID，技能伤害记为 `damage` 且类型为 `dot`，击破附带伤害记为 `break_damage`。技能使用持续伤害增幅，击破附带状态沿用击破增幅。来源快照、回调次序和增幅组合为模拟约定，见[验证记录](validation.md#持续伤害与引爆)。

### 超击破

每段 `elemental_toughness` 逐目标检查当前韧性和击破标记。打空韧性的那段触发普通击破，溢出量舍弃。后续段命中已击破且韧性为零的目标时，按该段削韧量转化。回韧后重新走普通削韧。参见[分段实测](https://www.miyoushe.com/zzz/article/52911098)、[属性与效率说明](https://www.taptap.cn/moment/538066265365810182)和[伤害公式](https://honkai-star-rail.fandom.com/wiki/Toughness)。

每份超击破基础伤害为 `等级倍率 × 本段削韧量 / stance_unit × max(0, 1 + 本段效率 + 来源效率) × (1 + 击破特攻) × 转化倍率 × max(0, 1 + 超击破增伤)`。击破特攻合并技能配置和来源实时属性。七属性共用公式，按攻击属性计算抗性，沿用击破伤害的防御、易伤和模式修正，超击破另计通用减伤。普通增伤、暴击、目标最大韧性和首次击破属性倍率均不参与。

每段对每个目标先固定攻击方参数和转化列表。第一份转化触发的货币战争击破增幅从下一段生效。先结算技能自带的转化，再按状态实例顺序结算各条转化。同一条的层数合并计算。每份伤害重新读取目标防护，依次结算护盾、扣血和死亡。目标死亡、复活或解除击破时停止余下转化。回放记录 `super_break_damage`，沿用生命损失事件，跳过普通命中、再次击破、延后及附带状态。

货币战争 4.7 暂按完整削韧量计算跨属性转化，`ignore_weakness` 仅影响实际扣韧。跨属性折损、多来源结算顺序、同条叠层合并和模式修正待实机核对。见[验证记录](validation.md#超击破)。

### 控制与状态判定

冰击破的冻结属于控制类负面效果。冻结期间禁止行动，目标仍可被选中。排队动作在执行时检查权限，冻结生效时按现有队列规则丢弃该请求。解冻后是否应由特定技能重新请求追击，待逐项核对。

货币战争 4.7 图鉴 `enemy_details.json` 条目 `101401003`「巨掌之间」记载，拘束使目标无法行动和被指定，辅助机械臂被弱点击破时立即解除。场景以机械臂为施加者，按战斗实例匹配击破事件。多个来源分别保留，任一有效限制都能封锁对应权限。执行排队动作前重新检查权限，受控跳过的自然回合仍结算回合结束。

当前模拟假设禁止选中也覆盖群体选人，事件目标和已经绑定的上下文可继续结算。拘束与噬命默认禁止普通驱散。限时状态按施加顺序驱散，计数按状态 ID，同 ID 的多个来源一并清除。以上细节待实测。显式移除可用于指定机制解除。

状态先检查免疫，再对每个接受者判定。基础概率参考[效果命中公式](https://honkai-star-rail.fandom.com/wiki/Effect_Hit_Rate)，依次乘以 1 加效果命中、1 减效果抵抗，控制状态再乘以 1 减控制抵抗。各乘数下限为零，结果限制在 0 到 1。场景通过 `EffectHit`、`EffectRes`、`ControlRes` 属性提供小数加成。固定概率直接取配置值。各状态的具体概率仍需单独核对。

### 站位与目标选择

场景组装时，`Scenario::roster()` 按原下标列出完整阵容，供站位和双龙吟等绑定使用。`participants()` 只列出有参战资格的队员，`is_participant(i)` 查询单个下标。不参战的队员保留原下标，跳过装备、全队词缀和缇宝生命转化。白厄入场转化会按保留的成员重排下标。

战斗中按效果选择范围。`State::living_participants()` 返回原阵容中在场且存活的参战队员。`living_allies()` 还包含在场的忆灵和临时实体。复活与清理阵亡成员状态时用参战资格判断，再核对该机制的死亡条件。全灭判定允许白厄的临时实体维持战斗，忆灵单独存活时判负。

按玩家对 4.7 的观察，从敌我之间面向己方看，左右顺序与阵容编辑一致。操作栏中显示在主人左边的忆灵，战斗站位在主人右边。组装方显式提供忆灵格号。被拘束者保留原格，选人时跳过该格，两侧单位不相邻。击破对应机械臂后原格恢复可选。

[站位模型](../../../core/battle/src/model/formation.rs)按 `Scenario.allies` 的顺序读取 `Mechanics.ally_positions`。常规单位使用 `Line { row, slot }`，前台和后台从 0 分别编号。同排格号必须唯一，可保留空格。省略列表时沿用货币战争面板的行，缺少面板时默认前台，同排按出场顺序连续编号。运营层在每次组装时从实际场格恢复行与格号。敌人按本波顺序或当前补位槽确定位置。

| 位置 | 友方主动选择 | 敌方主动选择 | 相邻与扩散 |
| --- | --- | --- | --- |
| 常规行内单位 | 可以 | 可以 | 同一行相差一格 |
| 后援 `Support` | 可以 | 排除 | 指定为友方扩散中心时仅作用于本人 |
| 界外 `Beyond` | 排除 | 排除 | 无相邻格 |

2026-12-13 查阅[遐蝶攻略](https://www.taptap.cn/moment/658968231964315244)和[昔涟技能说明](https://starrailstation.com/cn/character/cyrene)。前者描述死龙的后援选中与扩散规则，后者标明德谬歌在场时为界外，[界外条目说明](https://genshin-builds.com/cn/hsr/character/cyrene)限制双方主动选择。用于货币战争 4.7 的模拟约定包括空位不压缩、普通全体选择排除界外、敌方全体排除后援、友方全体包含后援。特殊群体效果范围和后台受击规则待实测。位置描述选中范围，角色类型、速度、行动轴、召唤与离场单独配置。

[目标选择](../../../core/battle/src/engine/operations/formation.rs)在 `WithTargets` 入口冻结名单，依次绑定 `ContextTarget`，轮到已阵亡的对象时跳过。默认按前台、后台、后援的行内顺序执行，扩散优先中心，属性同值按站位打破平局。随机选择复用目标随机流。自身、事件参与者和已绑定的上下文可用于状态结算，明确指定界外范围供间接效果使用。选人参数见 [TargetSelection](../../../core/battle/src/model/formation.rs)。

#### 从本次受击者中选人

在攻击者或同阵营队友的直接 `AfterAttack` 回调中，用 `WithTargets` 选择 `{"side":"opposing","area":"attack_targets","order":"highest_hp","count":1}`。候选范围固定为这次收尾开始时的去重名单。每次选人重新核对存活、可选性和当前属性，同值按站位取舍。选择一人沿用单次遍历，候选为空时跳过效果与随机抽取。对侧、其他事件及友方范围的配置会报错。

- [缇宝](https://wiki.biligame.com/sr/货币战争/缇宝)的后台结界按当前生命点数选择目标，用 `highest_hp`。次数取 `TargetCount`。将 `Repeat` 放在选人块外可逐笔重选，放在块内则锁定同一目标。
- [反击羁绊](https://wiki.biligame.com/sr/货币战争/羁绊/反击)的挑衅按生命上限选人，用 `highest_max_hp`。这里只核对选择条件。

[缇宝对照](../../../core/battle/tests/effects/ally_follow_up/tribbie.rs)取 S2 快照 `encyclopedia-4.6.54-679438c4be1c`、`character_details`、`1403020301` 的 12% 生命上限倍率，省略结界易伤。两名受击者剩 950、890，未受击者剩 1000。两笔附伤各为 120。锁定一次后两人剩 710、890，逐笔重选后剩 830、770。两种配置都跳过未受击者。重选时点和附伤标签待实测。

#### 弹射分段

`Bounce` 把一次攻击拆成 `hits` 段（1 至 255）。第一段使用动作绑定的敌方主目标。若开始时主目标已不可选，跳过这次弹射。之后每段从当时可选的敌人中等概率抽取一个，允许重复，无人可选时停止。击杀、退场和即时复活在下一次抽取前生效。固定参数的普通攻击仍走原有结算路径。

`DynamicBounce` 在入口求值一次 `hits`，要求结果为 1 至 255 的整数。本轮段数在执行期间保持不变。按 `selection` 选择各段落点。

| 选法 | 首段 | 后续段 |
| --- | --- | --- |
| `bound_first` | 动作主目标 | 从所有当前可选敌人中随机抽取 |
| `random` | 随机 | 同上 |
| `prefer_unhit` | 动作主目标 | 优先从本轮尚未选中的可选敌人中抽取，全部选过后恢复全体随机 |

[那刻夏的战技](anaxa-scenario.md)使用第三种选法。每次施放重新记录所选中心，运行时实例独立计数，同 ID 的两个敌人分别记录。额外施放沿用该规则。候选池内采用均匀分布，尚待实机抽样核对。

第二种选法适合首段也随机的攻击。例如[货币战争景元](https://wiki.biligame.com/sr/货币战争/景元)的神君，图鉴 4.6.54 `characters-050` 描述每段随机选一个敌人并伤及相邻目标。使用 `WithTargets` 的 `ContextBlast` 选本段中心和左右各一格，或用 `ContextSplash` 单独处理邻格。两者都沿用本段落点、段号和重复系数。模拟中若中心在同段内先阵亡，邻格按原格定位，空格不跨越。固定中心用 `Blast`、`Splash`，仍以动作主目标定位。`AttackSegmentEnd` 的事件目标是本段落点，`AttackStart` 和 `AfterAttack` 保留动作主目标。

段内用 `ContextTarget` 让伤害和削韧指向同一实例。直接伤害公式中的 `is_primary` 和 `distance` 在固定弹射、`bound_first`、`prefer_unhit` 中始终以原主目标和原格为参照，`random` 按各段落点计算。进入 `ContextBlast` 或 `ContextSplash` 后，两项都按本段落点的原格计算。表达式 `TargetContext` 提供本次弹射的段号 `bounce_index`（从 1 开始）、本轮此前选中该实例的次数 `previous_hits` 和累计系数 `repeat_factor`。子效果自己的 `hit_index` 仍按子效果计数。

例如，将 `Bounce.repeat_factor` 设为 0.5，给 `DynamicDamage.ratio` 填入 `{"op":"target_context","field":"repeat_factor"}`，同一实例前三次受到的攻击倍率分别为 100%、50%、25%。直接填固定削韧值时，削韧量保持不变。保留比例允许 0 至 1。分段规则是面向 4.7 的模拟器配置，具体技能的选人和倍率待实测。

#### 逐目标技能参数

固定倍率用 `Damage`，进入效果时计算一次基础伤害，后续各段复用。固定削韧量用 `Toughness` 或 `ElementalToughness`。这几条路径直接使用数值。

需要逐人计算时，在战斗场景里使用以下效果和[目标表达式](../../../core/battle/src/mechanics/expression.rs)。

| 效果 | 取值时机 |
| --- | --- |
| `DynamicDamage`、`DynamicElementalDamage` | 每段重新选人，对每个存活目标读取来源属性、倍率和固定加值。随机元素每段抽取一次，该段共用。 |
| `DynamicToughness`、`DynamicElementalToughness` | 按目标计算基础削韧量 `amount`。普通削韧为一段，元素削韧可用 `hits` 指定段数。弱点、效率和击破沿用原结算。 |
| `WithTargets` 内的 `DynamicHeal`、`AddModifier` 等 | 把效果目标设为 `ContextTarget`，在每次选中时分别计算治疗量、层数等参数。 |

`TargetAttribute` 按 `Basic` 或 `Total` 读取属性。`TargetHealth` 可读当前生命、生命上限、可回复上限、累计损血。两者的 `target` 支持表达式来源 `SelfUnit`、动作主目标 `AbilityTarget` 和当前对象 `ContextTarget`。

`TargetContext` 的 `target_index` 是本次名单中的序号，重复选中同一单位也分别编号。`hit_index` 是当前动态效果的段序号。两者均从 1 开始。嵌套选人使用自己的序号，返回后恢复外层。显式对 `ContextTarget` 结算时沿用外层目标序号。`is_primary` 对中心返回 1，其余返回 0。`distance` 取同阵营同排的格号差绝对值，空格照计。通常以动作主目标为中心，友方扩散以指定队员为中心，邻格选择以自身为中心。缺少所需上下文或距离无定义时返回错误。

以下诊断场景效果让群攻主目标受到 200% 攻击力伤害，其余目标受到 100%，每人另加自身生命上限的 5%。这些数值用于演示。

```json
{
  "type": "dynamic_damage",
  "scale": "attack",
  "target": "all_enemies",
  "hits": 1,
  "can_crit": true,
  "ratio": {
    "op": "add",
    "left": { "op": "constant", "value": 1 },
    "right": { "op": "target_context", "field": "is_primary" }
  },
  "flat": {
    "op": "multiply",
    "left": { "op": "target_health", "target": "context_target", "field": "max_hp" },
    "right": { "op": "constant", "value": 0.05 }
  }
}
```

### 刃的前台天赋

[前台刃](../../../core/battle/src/currency_wars/characters/destruction/blade.rs) 用 Rust 定义星级参数、变量、追击和监听器，安装与测试见[角色开发与进度](characters.md)。

通过 [`Scenario::add_blade_front_talents(owner, stars)`](../../../core/battle/src/model/currency_wars.rs) 为前台队员组装「此身未尽」和「倏忽恩赐」。先提供最终开战生命上限、普通动作、刃的风属性增伤和敌人的风抗。每次转化与受击时按当前生命上限整千档计算转化率与易伤。该入口用于复现早期双天赋场景，按固定倍率结算。完整战斗使用[整队入口](characters.md#018-刃)，传入星级和技能等级。以下两条描述旧样例。

- 生命损失后严格低于 1% 时直接恢复并叠加增伤，归零也先尝试恢复。只有额外追击消耗 `blade.extra_remaining`，入队前扣次，开场和本人自然回合开始时设为 2。
- `blade.charge` 记录充能。行动内首次损血加一层，达到五层排队一次。两种追击同时满足时，额外追击先入队。两种追击结束均消耗生命，普通追击随后清空充能。两次追击自身的收尾耗血均保留低血判定，暂按不再充能处理。行动外损血沿用 `Limited(Action)` 的限制，跳过充能。
- 规则依据为货币战争 4.7 图鉴 `character_details.json` 的刃前台一至三星详述。[录像 11:36](https://www.bilibili.com/video/BV1e1WB6bEe1/?t=696) 可见连续两次追击耗血和充能变化，[14:49](https://www.bilibili.com/video/BV1e1WB6bEe1/?t=889) 可见耗血前后均为一层。[异常录像 00:13](https://www.bilibili.com/video/BV1S3WB6QEBx/?t=13) 已显示两次限制，重复强化提示未展示实际层数。增伤持续叠加、归零恢复、追击优先级和自身耗血不充能均为待复测约定。[组合测试](../../../core/battle/tests/currency_wars/blade.rs)使用合成开场验证永久创伤与噬命的交互。

#### 噬命与连续追击

货币战争 4.7 图鉴 `enemy_details.json` 中技能 `202303005`「玄气噬身」大概率对我方全体施加噬命。[录像 00:42](https://www.bilibili.com/video/BV1S3WB6QEBx/?t=42) 对应 30% 的削减。实验假设全体命中，按入场生命上限计算削减，同名状态覆盖，保留到显式移除。实际概率、持续时间、重复施加规则及削减基数待实测。

合成首个动作让一星刃连续耗血五次，依靠自身恢复将永久创伤叠满。敌人随后施加噬命。面板上限始终为 25299，可回复上限从 10119.6 降至 2529.9。刃的伤害、耗血和低血判定沿用当前面板上限，恢复结果受可回复上限约束。

刃下一自然回合耗尽生命并恢复，获得第 6 层增伤。两次额外追击各消耗面板上限的 10%（2529.9），每次都触发恢复并叠加增伤。增伤达到 8 层后追击额度用尽，轮到敌人。将该回合额度放宽至 100 的对照测试中，行动值停在 200，连续执行 32 次追击后由测试预算截断，增伤达到 38 层。运行 `cargo test --locked -p battle-core wound_and_life_drain` 可复核两种额度。

### 属性转化

[战斗属性](../../../core/battle/src/mechanics/attributes.rs)将开战面板与普通加成归入基本区。攻击百分比加成按持有者的 Mechanics.base_attack 实例白值计算，再加到有效面板 stats.attack 上。白值须有限且非负，缺省时沿用入场攻击。例如白值 1000、面板 1800、加攻 30% 时，结果为 2100。总值为基本区加额外区。伤害、治疗和按攻击力缩放的效果读取总值。转化公式可为每次读取单独指定范围。

| 接口 | 取值时机与默认行为 |
| --- | --- |
| `Property::Bonus(stat)` | 施加或刷新时计算，写基本区 |
| `Expression::attribute(stat)` | 读施加者基本区。用 `Expression::Attribute { stat, read: Read::Total }` 包含额外区 |
| `Property::conversion(target)` | 读取目标属性时按来源当前值计算，默认写额外区 |
| `Property::snapshot(target)` | 施加或刷新时按来源计算一次，默认写额外区 |

转化和快照均可显式指定 `layer: Layer::Basic`。快照保存整条公式的结果。实时公式按读取时的来源状态求值，临时变量需在读取时仍有效。叠层、替换、移除和到期沿用状态规则。读取时拒绝循环依赖和超过 32 层的转化链。未受过对应加成的属性直接使用开战值。

[可读属性](../../../core/battle/src/mechanics/attributes.rs)覆盖速度、攻防、暴击、伤害修正、抗性、治疗、护盾、回能、嘲讽、效果命中与抵抗、控制抵抗和击破相关加成。生命上限可作为输入。击破特攻初始值用开战状态提供，击破动作配置的 `break_effect` 另行相加，同一份数值只配置一次。速度与行动条的交互见下节。

默认值是模拟器的配置约定。2026-12-13 玩家提供的战斗面板显示，同谐主四魂增加 24 个百分点击破特攻，雪衣增伤同步提高，加拉赫治疗量加成保持 84.8%。流萤过载核心计入玲可四魂的攻击力，排除知更鸟协奏。详见数据仓库 `hand_write_data/战斗属性转化实测.md`。截图未显示版本，货币战争内待复测。测试使用合成效果验证读写组合，角色技能仍需单独配置。

### 动态速度与装备

场景的 `Stats.speed` 是组装完成的入场速度，已经包含装备静态词条。`Mechanics.base_speed` 按持有者 ID 提供速度增幅的基数。施加 `Property::SpeedAddedRatio` 时缓存持有者的基数，读取时用比例换算每层速度。固定加速使用 `Property::Bonus(Attribute::Speed)`。实时转化和快照遵循上面的读写规则。

速度变化保留剩余距离，下一次等待时间为剩余距离除以总速度。直接设速替换入场速度项，已有增益继续叠加。状态移除或到期时按剩余贡献重算。召唤物单独调速使用 `Effect::Speed`，主人变速保留召唤物的轴速。实时速度转化随来源变化重新求值。

[两件进阶装备的战斗效果](../../../core/battle/src/model/currency_wars/speed_equipment.rs)按下列方式加入已组装好货币战争面板的场景，每件调用一次。

| 场景接口 | 战斗效果 |
| --- | --- |
| `add_anti_gravity_boots(owner)` | 反重力皮靴仅在装备者自身自然回合开始时叠加 12% 速度增幅。组装时需提供基础速度。 |
| `add_light_speed_propeller(owner)` | 光速螺旋桨从开战起，每满 10 点总速度提高 2% 前台强度和 1% 后台强度。命中按所在排取值，跨档时更新倍率缓存。 |

例如基础速度 100，入场速度已计入两件装备的 25% 和 10% 速度增幅，共 135。首次行动前按 13 档计算，自然回合开始后速度为 147，前台强度增幅为 28%。装备静态词条和击破效率由组装方处理。

2026-12-13 核对数据仓库 S2 图鉴 `data/encyclopedia/items.json` 的 `items-009`、`items-015` 和玩家对额外回合的说明。货币战争 4.7 的速度增幅基数、完整十点取整和直接设速优先级暂按以上约定模拟，待游戏内复测。

### 3.1 直接伤害公式

每次命中（Hit）的理论伤害计算公式如下：

$$\text{Damage} = \text{Base} \times (1 + \text{DmgBonus}) \times \text{Independent} \times \text{DefMult} \times \text{ResMult} \times \text{BrokenMult} \times (1 + \text{Vulnerability}) \times \text{CritMult} \times (1 - \text{DmgReduction}) \times \text{Factor} \times \frac{\text{Dealt}}{100} \times \frac{\text{Taken}}{100}$$

1. **基础数值 (Base)**：由攻击者面板（攻击力、防御力或生命上限比例）结合动作配置确定。
2. **增伤乘区 (DmgBonus)**：全局增伤与当前命中对应元素的属性增伤之和，加上实时活动的 Modifier 增益。
   - 引擎要求合计增伤 `damage_bonus >= -1.0`、合计暴击伤害加成 `crit_damage >= 0.0`。
3. **易伤乘区 (Vulnerability)**：受击者身上的易伤状态总和。
4. **防御乘区 (DefMult)**：
   $$\text{DefMult} = \frac{10 \times \text{level} + 200}{10 \times \text{level} + 200 + \text{defense} \times \max(0, 1 - \text{defense\_reduction} - \text{defense\_ignore})}$$
5. **抗性乘区 (ResMult)**：将目标抗性减去攻击方抗性穿透，约束到 $[-1.0, 0.9]$ 后以 1 减去所得值。
6. **击破状态乘区 (BrokenMult)**：按受击实例当前的 `toughness_broken` 取 1.0 或 0.9。韧性扣减和 `Break` 事件由对应效果处理。
7. **独立乘区、暴击和减伤**：独立乘区直接使用攻击方面板的 `independent_multiplier`。暴击时乘以 `1 + crit_damage`，其余命中取 1。基础减伤和活动状态分别计算承伤比例，再相乘。
8. **我方伤害系数 (Factor)**：我方单位造成直接伤害时应用 `mechanics.ally_damage_factor`，默认值为 1.0，敌方单位造成伤害时取 1。
9. **货币战争专属乘区** 按下文的开战面板和当前状态计算。
10. **个人伤害倍率** 在护盾吸收前按来源的 Dealt 和目标的 Taken 应用 `mechanics.ally_damage_percent`。直接伤害与击破伤害共用此步骤。默认造成和承受伤害均为 100%。

#### 货币战争 S2 伤害面板

4.7 版本。项目负责人确认各乘区的叠加规则。图鉴数据仓库的 `data/encyclopedia/character_role_stats.json` 提供每魂修正及基础幸运一击率 5%、幸运一击额外伤害 100%。角色修正、站位和星级强度由组装方填写。

将 `CurrencyWarsPanel` 按 `Scenario.allies` 顺序放入 `Mechanics.currency_wars`，每人一份。空列表沿用原场景。每个加成字段填同类来源之和，20% 填 0.2。开战时按 `row` 选择前台或后台强度并计算下列各项的乘积。

| 乘区 | 计算方式 |
| --- | --- |
| 角色修正 | 1 + 基础修正 + 星魂数 × 每魂修正 |
| 站位强度 | 基础强度点数 × (1 + 该站位强度增幅) ÷ 100 |
| 通用增幅 | 1 + 伤害增幅 |
| 类型增幅 | 1 + 当前类型增幅，支持普攻本体、技能持续伤害、七属性击破 |
| 独立倍率 | 货币战争独立增幅相加后再加 1，填入 `CurrencyWarsPanel.independent_multiplier` |

创建战斗会话时，`mechanics.currency_wars` 为空就使用 `StandardDamage`，提供面板时使用 `CurrencyWarsDamage` 并预计算专属倍率。两者实现引擎内部的 `DamageFormula`。直伤、技能持续伤害和七属性击破共用命中入口，货币战争公式复用普通公式，再按命中资格判定幸运一击并应用对应乘区。引擎管理随机流和回放，统一处理护盾、生命及后续事件。星槎按自身规则结算，派生真实伤害直接使用已算出的数值。

战斗中可通过 `Property::CurrencyWars(CurrencyWarsProperty)` 改变前台或后台强度增幅、通用增幅、普攻增幅、持续伤害增幅、击破增幅、幸运一击率、幸运一击伤害和独立倍率。状态沿用现有的来源、层数上限和到期事件。添加、刷新、移除或到期后，下一段命中读取该来源的最新加成。后续命中复用缓存，传统召唤物读取主人的状态。动态减免沿用 `Property::DamageReduction`。

同一增幅与开战值相加。货币战争独立增幅与其他乘区相乘，区内各层、各来源相加。两层 10% 与另一项 50% 合计为 1.7 倍。忆灵按比例继承主人独立倍率超出 1 的部分。依据见[首次清理](cleanup.md)。技能持续伤害保留首次施加的基础伤害快照，专属增幅暂按每次跳伤时的状态取值。持续伤害取值时点已由模拟用例覆盖，待游戏实测。轮次增伤可由轮次事件施加，具体位面和倍率由场景提供。

项目负责人确认，只有允许暴击的伤害才能触发幸运一击。引擎按 `can_crit` 对每次命中、每个目标分别判定两者，实际暴击率为零时仍可幸运一击。幸运一击生效时乘以 1 + 幸运一击伤害。技能持续伤害、七属性击破和派生真实伤害均跳过两次判定。幸运一击与暴击使用不同随机流。回放在成功时记录 `lucky_hit` 事件，严格回放在非必然的幸运判定处按目标读取 `{"kind":"lucky_hit","target":"enemy","lucky":true}`，同一次命中先判暴击。

每个独立减免来源在 `reductions` 中占一项。实际承伤倍率为各项 `1 - 减免` 的乘积。两项 20% 得到 64% 承伤，面板显示 36% 减免。`CurrencyWarsPanel.damage_reduction()` 统计开战面板来源，`UnitResult.damage_reduction` 还包含原始面板和当前活动状态对直接伤害的减免。取值为零时诊断输出省略该字段。既有个人造成和承受倍率单独结算。

项目负责人确认，传统召唤物的攻击可以为主人触发“装备者命中”叠层。配置时将 `Hit` 监听器的 `subject` 设为装备者 ID。忆灵按独立单位处理，组装方为其传入独立的货币战争面板，命中保留忆灵自己的 ID，主人装备不会因此叠层。

#### 动态忆灵

在 `Mechanics.memosprites` 中为每个忆灵配置一份 [Memosprite](../../../core/battle/src/model/unit.rs)。`owner` 指向唯一的初始友方，`unit` 给出独立生命、能量、速度和动作，`position` 给出站位。同排时为忆灵预留独占格号。货币战争场景还要提供忆灵自己的 `currency_wars` 面板，可以逐项指定继承的专属乘区。友方主目标动作可用忆灵 ID 登记到 `ally_target_actions`。

在 `Mechanics.memosprite_inheritance` 中以忆灵 ID 为键，按角色设计逐项填写[继承属性](../../../core/battle/src/model/unit.rs)、模式和比例 `ratio`。同一忆灵的每项属性最多一条规则，比例须有限且非负。不同元素、不同专属乘区可以分别配置。省略规则时沿用忆灵模板面板。配置规则时，模板中只填忆灵自身数值，避免重复计算。

| 模式 | 主人属性的取值时机 |
| --- | --- |
| `snapshot` | 新实例入场时读取一次。在场期间重复召唤保留快照，退场后重新召唤才更新。 |
| `dynamic` | 每次使用时读取主人当前值，增益生效或移除后，下一次读取即反映变化。 |

普通属性将 `主人对应属性总值 × ratio` 加入忆灵的[基本区](#属性转化)。百分比防御和速度加成按忆灵自身白值计算。实时继承和属性转化共用循环依赖检查。

| 属性 | 取值与结算 |
| --- | --- |
| 生命上限 | 读取主人面板上限。入场时保留模板生命比例。后续变化按[生命上限规则](#动态生命上限可回复上限与累计损血)截断，忆灵自身百分比加成和可回复上限扣减沿用含继承的入场基数。 |
| 速度 | 变速时保留已走距离，按新速度计算剩余等待时间。 |
| 能量上限 | 增加上限，初始能量保留模板点数。 |
| 能量恢复效率、常规独立倍率 | 只加 `(主人倍率 − 1) × ratio`。例如主人回能效率 120%，继承比例 0.5 时增加 10 个百分点。 |
| 七元素增伤与抗性 | 分别用 `{"element_damage_bonus":"fire"}` 和 `{"element_resistance":"fire"}` 指定元素。双方须提供对应元素面板。通用加成独立叠加。 |
| 货币战争 | 用 `{"currency_wars":"damage_bonus"}` 等指定专属属性。前后台基础强度和增幅分开配置。修正含星魂贡献。独立倍率增加 `(主人倍率 − 1) × ratio`。主人综合专属减伤乘以比例后作为一项独立减伤。 |

能量上限、元素面板和专属减伤来自静态配置，两种模式读取结果相同。当前血量、能量、层数、剩余行动距离、角色等级和站位由各实例管理。

下面的诊断输入片段用合成比例示范两种模式。若忆灵入场时主人攻击力为 100，防御力为 80，忆灵获得 50 攻击力和 20 防御力。主人两项属性随后都增加 40，忆灵获得的攻击力随之升到 70，防御力仍为 20。

```json
{
  "memosprite_inheritance": {
    "sprite": [
      { "stat": "attack", "mode": "dynamic", "ratio": 0.5 },
      { "stat": "defense", "mode": "snapshot", "ratio": 0.25 }
    ]
  }
}
```

上述继承方式和以下生命周期规则均为模拟器约定。4.7 各角色的实际继承比例、读取范围和时机仍待实测。

- 主人执行 `SummonMemosprite { id }` 后，忆灵以完整行动距离入场。重复召唤保留当前实例和行动进度，换波也保留。
- 主人或忆灵执行 `DismissMemosprite { id }` 后，移除该实例的站位、行动轴、终结技候选和排队动作。历史记录以生命 0、存活为假表示收回，生命损失累计保持原值，跳过死亡和击杀事件。
- 致命伤先结算保命和即时复活。忆灵死亡后退场。主人死亡时按 `dismiss_on_owner_death` 决定是否收回，战败判定沿用初始队员名单。
- 再次召唤按模板新建实例。历史记录可含多个相同 ID，按入场下标区分。见[回归用例](../../../core/battle/tests/timeline/memosprites.rs)。

#### 忆灵状态共享与复制

在 `Mechanics.memosprite_status_links` 中为指定忆灵、状态和方向选择一种模式。默认列表为空。以下配置把主人持有的 `guard` 共享给 `sprite`。反向传递使用 `sprite_to_owner`。

```json
{ "memosprite": "sprite", "modifier": "guard", "direction": "owner_to_sprite", "mode": "shared" }
```

忆灵入场时先接收主人已有的指定状态，再触发入场事件。之后，原持有者成功施加、叠层或刷新本地状态时，传递路径检查接收方对该状态种类的免疫，符合条件时同步层数、施加来源和剩余寿命。退场时先解绑共享状态，再按剩余属性结算角色退场效果。双方各自保留同名本地状态，收到的状态不再转发。百分比速度按各自的基础速度计算。

- `shared` 由原持有者计时和移除。原状态到期、被驱散或忆灵退场时，同步撤销共享效果。接收方无法单独驱散它。即时复活保留连接，重召按新实例重新绑定。
- `copy` 在接收方独立计时和移除。原状态消失或忆灵退场后，主人已收到的副本可继续生效。

配置时检查忆灵和状态定义。同一方向的同一对忆灵与状态只能配置一次。持续伤害状态暂不支持传递。以上行为依据 4.7 模拟需求，通过合成场景验证，各角色的传递名单和持续时间待实测。

#### 忆灵与主人的事件联动

`MemospriteEnter` 在新实例完成站位、面板与行动轴登记后触发。`MemospriteExit` 在收回或确认死亡并清理站位、行动轴和排队动作后触发。重复召唤在场实例和即时复活均保留原实例，跳过这两个事件。

两个事件都以忆灵为 `subject`，以主人为 `EventSource`，以该次忆灵实例为 `EventTarget`，动作 ID 留空。退场忆灵可以响应自己的退场事件，给存活的主人回能。即使先执行的监听器已重召同名忆灵，旧事件的目标仍指向已退场的实例，选取存活目标时跳过它。

在主人或对应忆灵的动作、监听器中配置以下效果，可让另一方执行名为 `assist` 的追加攻击。

```json
{ "type": "request_linked_follow_up", "memosprite": "sprite", "action": "assist" }
```

`memosprite` 始终填忆灵 ID。`action` 必须在执行者的动作列表中唯一且类型为 `FollowUp`。请求时双方须存活且在场。队列绑定执行者的运行时下标，执行者退场后重召的实例无法接手旧请求。出队时沿用追加攻击的行动权限、资源检查和自动选人规则。命中和击杀归实际出手者，装备监听器可按该单位的 ID 过滤。

以上为模拟器约定，[合成用例](../../../core/battle/tests/timeline/memosprites/links.rs)覆盖双向追击和事件归属。4.7 各角色的触发条件、目标选择和次数限制待实测核对。

#### 同一施放中的连携攻击

主人或忆灵可在自己的动作中用 `LinkedAttackInstance` 让另一方立即攻击。动作由原施放者支付费用、获得动作收益，只有一组 `ActionStart` 和 `ActionEnd`。给原施放者的攻击加上 `AttackInstance`，再顺序放置连携块，就能记录两个独立的攻击编号和两份命中名单。两方沿用原动作定义 ID，分别触发攻击和受击事件。要等当前动作结束后再追加行动时，用上节的 `RequestLinkedFollowUp`。

连携块中，`SelfUnit`、增伤、击杀和反击来源按实际出手者结算。`ActionCaster` 指向原施放实例，方便双方用同一人的属性计算伤害。离开动作后，该目标选中集合为空，直接读取其属性会报错。主目标沿用原施放者的选择，依赖主目标的连携在目标失效时跳过。

开攻前检查主人与忆灵的在场关系和搭档的行动权限。限制追击的效果单独约束排队追击。搭档在连携中被控、退场或阵亡时，当前命中或击破结算完毕，跳过后续目标、段和效果，重召实例无法接手。单次连携由施放者发起，拒绝在监听器、传统召唤物和搭档自己的连携块里再次切换出手者。

[遐蝶对照](model-evaluation.md#一次施放中的两名攻击者)给出技能来源和验证范围。[连携用例](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)覆盖双向归属、点选、费用、反击与追击。[中断用例](../../../core/battle/tests/timeline/memosprites/joint_attack/interruptions.rs)用严格回放核对回调后的剩余效果和随机抽取。

普攻增幅暂按普攻本体的直接命中处理。开场事件和星槎独立结算，星槎按成员最终伤害累计，派生真实伤害跳过专属乘区。

### 3.2 护盾吸收与生命扣减

战斗初始化时，先给存活的我方角色发放开场盾，再按首批敌人的生命上限直接扣血。两者均在召唤物入场和 `BattleStart` 事件之前执行一次。开场扣血跳过伤害计算和命中事件，生命归零时照常处理转阶段、死亡与复活。后续波次和队列补位沿用各自的初始生命。

可通过 `Mechanics.support_costs` 为指定队员配置治疗和护盾转耗血。普通治疗取加成后的理论量，发盾取加成后、叠盾前的盾量，开场盾取配置盾量。乘转化率后按单次生命上限比例封顶，由接受者自身支付，可扣至零。沿用耗血事件，跳过原治疗和发盾事件。依据为 4.7 刃前台「此身未尽」，开场盾、溢出和触发顺序属模拟约定，待实测。

开场盾计入总盾量。普通 `Shield` 沿用总盾量上限，各施加者独立计时。`LayeredShield` 按施加者实例与编号区分护盾，按层封顶。基础盾量乘施加者的护盾强度倍率。同一层可选累加、覆盖或保留较高值。覆盖重置时长，其余取较长时长。持续 0 回合表示无时限。

受击先消耗最早到期的盾，同期限按首次施加顺序，随后消耗无时限盾，最后扣开场盾。持盾者本体的普通回合开始时推进时长，死亡清空所有护盾。观察面板持续返回总盾量。

- 技能使某层盾量净增加时派发 `ShieldGained`。打空每层各派发一次 `ShieldBroken`，自然到期派发 `ShieldExpired`。死亡清空和覆盖跳过破盾事件。
- 事件主体和目标为持盾者，来源为施加者。开场盾初始化时跳过获得事件，破盾时无来源。`ShieldKey` 可匹配编号。`ShieldAmount` 分别给出净增加量、打空该层时本次吸收量和过期残量。
- 货币战争 4.7 需求参考数据仓库 `data/encyclopedia/items.json` 的掩体生成枪等装备。消耗顺序、刷新规则和事件时机采用模拟约定，已通过合成用例，待游戏内复测。

- 计算出的实际伤害优先扣减受击者当前持有的 `shield`。
- 护盾不足或耗尽时，超出部分的伤害扣减 `current_hp`。
- 命中扣血后，按[生命归零与无法战斗](#生命归零与无法战斗)的顺序处理阈值效果、保命和复活。

---

## 4. 核心类型规约

### 4.1 输入配置模型 ([`model`](../../../core/battle/src/model.rs))

同一个 `Scenario` 可以供多场战斗同时使用。角色、敌人、召唤物与开场事件借用场景中的属性、动作和效果。[独立行动实体](../../../core/battle/src/engine/independent.rs)在开战时登记，由登记表分配 `IndependentId`。行动条只保存这个类型化的编号，轮到它时由登记表分派动作，完成后重排行动条。星槎拥有独立行动条，直接以行动条 ID 发起攻击，从场景读取伤害基数。命中沿用统一的护盾、生命、死亡和受击流程。受到攻击的单位可以触发受击效果，指向攻击者的反击则没有可选目标。触发器与状态效果也借用场景定义，各场独立维护触发次数和持续时间。

[战斗监听登记表](../../../core/battle/src/engine/listeners.rs)在建场时绑定参演者、配置监听和状态计时。独立单位在创建时登记所需回调。场景格式继续使用 `Mechanics.triggers`，无需序列化函数指针。

| 入口 | 拥有者和时点 |
| --- | --- |
| `CharacterSetup::add_trigger` | 绑定当前角色。空拥有者由组装方补齐，冲突导致本次装队返回错误。事件主体仍由声明决定。 |
| `Mechanics::register_trigger` | 召唤物、忆灵、变身实体、装备与队友联动先确定执行者，再按序追加。手写场景也可直接调用。 |
| `Trigger::on_timer` | 将主人和键名绑定到 `TimerExpired`，不同实例独立计次。计时条有附带动作时先执行该动作。 |
| `Subscription::ModifierClock` | 登记状态需要的时钟，包括运行中首次出现的击破计时。具体层数和寿命留在持有者的状态表。 |
| `Subscription::Damage` | 单位来源的伤害经修正后、护盾吸收前。星槎按成员累计，阿哈时刻按队伍和伤害类型筛选。 |
| `Subscription::TurnClock` | 自然回合结束或指定动作代替回合计时时扣减对应角色的欢愉批次。 |
| `Subscription::AfterDeath` | 死亡监听和护盾清理完毕且仍有复活机会时，依登记顺序询问。首个成功恢复的回调结束本次处理。 |

独立单位使用本场 ID 与无捕获函数登记。调度器仍负责独立单位到点时执行什么动作。参演者的属性查询、命中、施放等保留各自的类型化参数，登记表通过共享的只读索引访问它们。分支会话独立保存可变的监听寿命和计数。

速度快照仍按原位置登记，同事件中后装的队伍加速会把相关快照移到它后面。其他监听保持相对顺序。相同条件的监听可以并存。

初始化时，引擎按事件分别索引监听器的触发和到期条件，并标记哪些事件需要更新状态持续时间。每次事件先结算适用的状态与监听器到期，再按[事件优先级](#22-插入动作与回合优先级)触发效果。嵌套事件独立遍历，返回后从外层的下一条监听器继续。

每个入场实例都有自己的速度、击破状态、韧性、生命值、能量和动态变量。同名敌人分波入场时，各自从初始定义创建实例。行动轴和伤害结算读取实例的当前速度与击破状态。

- [`Scenario`](../../../core/battle/src/model/scenario.rs)：运行时战斗配置结构体。包含队伍列表、波次定义、AV 预算、行动步数上限及底层机制配置（`mechanics`）。
- [`Unit`](../../../core/battle/src/model/unit.rs)：单位基础定义，包含静态面板 [`Stats`](../../../core/battle/src/model/unit.rs)、初始能量/生命、复活配置及技能动作列表。
- [`Action`](../../../core/battle/src/model/action.rs)：动作单元，包含动作类型（普攻/战技/终结技/追击）、费用与能量收益、以及树状嵌套的有序效果列表（`Vec<Effect>`）。
- [`Effect`](../../../core/battle/src/model/action.rs)：具体效果枚举，包含伤害、治疗、加盾、修改变量、拉条、施加状态、条件分支（`Conditional`）与循环（`Repeat`）。
- [`ScenarioFile`](../../../core/battle/src/diagnostics.rs)：开发工具解析 JSON 后得到的结构，包含 `battle: Scenario` 及来源、指纹等报告所需信息。

### 4.2 运行时状态模型 ([`engine::state`](../../../core/battle/src/engine/state.rs))

- [`State`](../../../core/battle/src/engine/state.rs) 保存本场所有已入场实例、行动队列、共享战技点、时钟、监听器和各条随机流。退场实例保留下标，供回放及后续事件引用。
- [`FieldIndex`](../../../core/battle/src/engine/state/field.rs) 维护场上单位、行动轴、终结技候选和有限队列。友方和敌方各自按入场顺序排列，行动轴保持调度顺序。见[场上名单与历史下标](architecture-review.md#场上名单与历史下标)。
- [`CombatUnit`](../../../core/battle/src/engine/state.rs)：单位在局内的活跃实例。维护动态生命值、护盾、能量、韧性、实时速度、剩余行动距离及持有的 Modifier 状态集合。
- [`Timeline`](../../../core/battle/src/engine/timeline.rs)：负责时间步计算、Cycle 额度管理及复活罚时结算。

### 4.3 决策与交互模型 ([`decision`](../../../core/battle/src/decision.rs))

- [`Decision`](../../../core/battle/src/decision.rs)：包含会话内递增的 `id`、决策类型、当前观测及合法操作列表。
- [`Observation`](../../../core/battle/src/decision.rs)：包含当前 AV、本轮和本场剩余 AV、双方战技点、行动轴及已入场单位的状态快照。
- [`Operation`](../../../core/battle/src/decision.rs)：合法操作载体，标明所选单位索引与动作索引。

### 4.4 结果与统计模型

- [`BattleResult`](../../../core/battle/src/model/result.rs)：运行时原生输出。包含：
  - `outcome`：胜利（`Victory`）、失败（`Defeat`）、双方全灭（`Draw`）或未完成（`Incomplete`）。
  - `termination`：具体终止原因，见结果类型中的 `Termination`。
  - `elapsed_av` 与 `remaining_av`: 实际消耗与剩余总 AV。
  - `actions`: 完成动作数。
  - `units`: 单位终态快照。
- [`BattleReport`](../../../core/battle/src/diagnostics.rs)：单局开发报告，补充种子、输入指纹和来源等信息。启用回放时，事件随 `BattleResult` 输出。
- [`BatchResult`](../../../core/battle/src/batch.rs)：批次结果，包含胜负与平局计数、未完成场次及 95% Wilson 置信区间。诊断构建另输出逐场摘要。

### 临时替换与归队

[临时实体调度](../../../core/battle/src/engine/runtime/transformation.rs)在终结技交接时保存当前在场的我方实例，暂停其行动。新实例按独立动作表选招，初始面板来自原主，继承可用增益，单独结算生命、伤害与行动。归队时恢复原队，只按配置传回变量。白厄传回毁伤，激活盗火行者时还传回累计盗取进度。

观测用 `alive` 表示生命状态，用 `absent` 区分暂离和在场。临时实体的 `form_owner` 指向原主。手动操作按观测中的执行者下标查找实例，临时实体使用原主配置的 `entity_actions`。例如白厄实例为 `p`，终结技由 `p` 发动，强化普攻由 `p/khaslana` 发动。旧版原地变身场景和使用原主施放强化技能的操作脚本需要重新组装或更新。

自然耗尽时先执行最终一击，再检查续期条件。续期沿用当前实体和召唤轴。致命伤先派发 `BeforeIncapacitation`，卡厄斯兰那自己的监听登记保命请求。该事件的监听执行后，仍待处理的零血状态按技能比例恢复并标记提前收尾。完成最终一击后直接归队。两条正常退场路径都保留复活次数，均不派发 `Death`。

## 按来源撤销状态

每份独立状态记录施加者在本场的实体下标。需要让同名效果按来源共存时使用 `StackMode::ReplaceBySource`。撤销整个来源的指定效果时，使用 `Effect::RevokeModifier { id }`。引擎按施加者下标和状态 ID 查找所有实体上的原持有者，包括已死亡、离场或受控的单位。撤销沿用状态联动、生命上限和速度更新，忆灵共享副本跟随原件同步。独立召唤轴上的状态仍按轴处理。

罗刹结界正常结束和本人阵亡时均撤销该来源的友方加成与敌方疲劳。同名的其他来源继续生效。同一施加者需要独立关闭的多个效果应使用不同 ID。需要对部分目标驱散或选择多个来源时继续使用 `RemoveModifier`。

## 敌人入场

跨波续放的进度由角色保存，队列按执行者对 `ResumeTurn` 去重。普通额外回合与续放回合可以同时排队。若续放回合开始时又清场，原请求已出队，等有可选敌人时用剩余进度重新申请。[银狼三波回归](../../../core/battle/tests/currency_wars/silver_wolf_999.rs)检查第三波的行动值、弹数和剩余次数。

每批敌人装载后先固定新实例的下标范围。首波在开战和周期开始结算后、后续波次在装载后，均于 `WaveStart` 前按顺序派发 `EnemyEntered`。队列补位在 `EnemyReinforced` 前采用相同规则。事件主体和目标都是新实例，即使前面的监听已经击倒该实例，也保留入场通知。转阶段和原地复活沿用原实例。翡翠按入场通知领取当票，选敌和追击仍在各自的结算时点判断。

## 持续监听

角色用 `add_persistent_listener(condition, response)` 登记条件和响应，组装时自动填入所属队员。普通事件保留技能原有的即时响应。持续监听在回合开始结算后及行动之间复查当前局面，处理解控、转阶段、换波和补位后仍满足的条件。

1. 先检查存活队员的直接效果 `Effects { id, effects }`。按登记顺序执行第一项满足条件的响应，结清它引起的战场变化，再从第一项开始检查。直接效果不占行动次数，条件可以连续成立。需要行动权限的效果应把权限写进条件。
2. 直接效果处理完后，按登记顺序申请追击、免费终结技和插入效果。调度器按各自队列的优先级执行。入队和出队都复查行动权限、消耗、目标及角色条件。普通事件与持续监听共用队列，同一队员的同一响应最多保留一份请求。执行期间禁止重入，执行完后可以再次申请。
3. 角色决定何时停手。消耗后立即补满的追击可以连续执行。引擎在同一行动值累计实际行动、持续监听的直接响应和已登记的插入效果执行次数，时间推进后重新计数。第 10,001 次尝试返回错误，报告行动值、计数和最近六次的所属者与动作或效果 ID。场景自身的行动次数和时间限制仍然有效。见[监听回归](../../../core/battle/tests/effects/lifecycle.rs)。

| 响应 | 战场要求 | 结算方式 |
| --- | --- | --- |
| `FollowUp` | 有可选敌人 | 施放已登记的追击，实际出手时消费资源。 |
| `FreeUltimate` | 有可选敌人且允许施放终结技 | 走已有的免费终结技回合，按终结技的顺序出手。免除普通能量和战技点费用。 |
| `AllyFollowUp` | 有存活敌人，友方资格由角色条件指定 | 正常追击，保留动作事件和行动次数。 |
| `InsertEffects` | 由 `Action::insert_effects` 定义，施放者符合权限条件，仍有存活敌人 | 在插入窗口应用效果，跳过行动计数、追击施放和行动结束事件。 |
| `Ordered` | 施放条件满足，且有合格的可选目标 | 将首个目标绑定为 `AbilityTarget`，按声明执行普通追击或插入效果。 |
| `Effects` | 所属者存活，其他条件由角色指定 | 直接按顺序执行效果。 |

### 纯插入效果

用 `Action::insert_effects` 定义效果，用 `Effect::request_insert_effects` 或持续监听申请。动作本身的能量、战技点收支均为零。技能内部可以显式治疗、消耗层数或回能。旧场景的零收支追击定义仍可用作插入效果。新声明使用独立的 `ActionKind::InsertEffects`，避免被手选或作为普通追击施放。

[插入执行器](../../../core/battle/src/engine/operations/inserts.rs)按以下顺序处理一次请求。

1. 入队成功后派发 `InsertEffectsQueued`，重复申请共用一个位置。持续监听引起的入队回调可以改变战场。会话先重查死亡、转阶段和补位，再生成决策。
2. 出队后检查施放资格和目标。通过后派发 `InsertEffectsStart`，若有开始监听再检查一次。施放者或已绑定的主目标在等待或开始通知期间死亡、退场，原请求失效。立即复活也要重新申请。名单型监听仍在出队时选人。
3. 成功执行后派发 `InsertEffectsFinish`。出队或开始检查失效时派发 `InsertEffectsAbort`，保留技能内尚未使用的资源。主动撤销和退场清理直接移除等待中的请求。

默认权限 `CanAct` 检查行动能力和控制状态。单独限制追加攻击时，插入治疗仍可执行。对允许受控时使用的被动恢复，角色可单独登记 `Alive`。技能自身的条件与敌方锁轴仍生效。

`HpChanged` 在实际失血、有效治疗、直接恢复、锁血恢复和复活时通知生命发生变化的单位。完全溢出的治疗不触发。按损血排序用原损血事件，需要治疗量或来源的机制使用对应的治疗事件。

`RosterHp` 检查指定排存活的阵容角色，排除忆灵和战斗事件。藿藿护灵符用 `include_unselectable` 和 `RosterRowIncludingUnselectable` 同时覆盖仍在前台的受限角色。

### 目标顺序与急救

`AllEnemies` 和 `AllAllies` 沿用阵型选择的阵位顺序，先前台、再后台、最后支援，同排从左到右。弹射按每段实际落点结算，随机抽取仍使用原候选顺序。显式指定主目标优先的扩散保持原有顺序。

`Ordered` 在同一监听入口中为每个施放者和动作维护独立名单。外层条件检查施放资格，`eligible` 通过 `ContextTarget` 读取候选的当前状态。只判断自身资源或形态的监听沿用原响应，无需维护名单。

- `OrderedSource::State` 在状态变化时登记符合条件的目标，同一次观察到多个目标时按阵位登记。条件失效后移出，重新满足时排到末尾。
- `OrderedSource::Events` 由角色通过 `RequestOrdered` 指定登记对象。省略对象时直接申请复查。没有可选候选时，可以用 `fallback` 指定确定的补选顺序。`CancelOrdered` 释放指定动作的名单和队列位置，其他动作继续等待。
- `OrderedSource::Ranked` 在申请时按指定顺序选出首个合格实例，保留到执行前复查。等待期间有人排名更高，原目标仍然有效时继续救原目标。原目标失效时中止这次请求，再由持续监听重新选人。`roster_only` 限制候选为参战阵容角色。首次申请需要目标可选。普通插入效果通过 `EventTarget` 等引用指定目标时也先检查指定权限，显式 `SelfUnit` 保留自用行为。能力声明 `keep_unselectable_target` 后，已绑定的在场患者后来受到指定限制时仍可接受这次治疗。阵亡、退场或失去资格仍会使请求失效。邻位和其他技能按自己的范围选人。

罗刹用事件登记，选择友方前台、当前生命不高于上限一半的角色或忆灵。重复损血保留原位。恢复到半血以上或阵亡时退出，再次符合条件时排到末尾。受控期间保留名单，暂不可选的患者允许后续患者先接受治疗。

损血时可申请插入。当前行动的所有段和 `ActionEnd` 监听结清后才执行急救。出队时按行动权限和剩余次数复查，优先治疗名单中第一位可选患者。冷却到期或后台战技启动扫描时，若没有可选的登记对象，沿用最低生命比例选人。每次急救完成后重新检查，仍在半血或以下的首位患者可以连续接受治疗。`LivingFrontHpAtMost` 保留暂不可选患者的检查。见[罗刹回归](buff-event-audit-031.md#029-罗刹的急救)。

旧版诊断场景中的 `EmergencyHeal`、`OrderedEmergencyHeal` 和 `CancelEmergencyHeal` 已移除。请用新版角色组装重新导出含这些声明的场景。

开发中导出的场景如果含有 `persistent_follow_ups` 或 `persistent_transitions`，请用新版角色组装重新导出。所有响应共用 `persistent_listeners`，资源门槛写在条件里。

### 角色实例

本体刃与货币战争前后台刃在达到上限时立即申请一次满充能追击，结算时清零。持续监听负责恢复错过的机会。前台低血免费追击仍由失血事件独立申请。后台刃的锁血立即生效，当前动作结束后依次恢复至可回复生命上限、获得增伤并申请免费终结技。暂时没有可选敌人或受限时保留免费终结技次数。若免费终结技和满充能追击同时恢复，终结技先读取累计失血，追击的耗血留给下一次。见[刃的队伍测试](../../../core/battle/tests/currency_wars/blade_lineup.rs)。

雪衣的恶报达到上限后申请追击。转阶段或补位期间没有可选敌人时保留层数，等新目标可选后复查。六魂上限为 6，已预存 6 层时，首轮追击后恶报仍为 6，合计层数从 12 降至 6，允许再追击一次。锁轴和倒计时各自维持原有规则。见[雪衣回归](../../../core/battle/tests/currency_wars/xueyi.rs)。

本体镜流获得朔望时申请转魄，在插入窗口执行。若当时敌人正在转阶段或镜流受控，持续监听在目标和行动权限恢复后复查。朔望至少 2 层、尚未转魄且有可选敌人时进入转魄并补层。自然回合内提前下一次行动，回合外提前当前行动条。末层耗尽时仍等插入窗口结束后退出。货币战争前后台保留独立的形态规则。见[镜流回归](../../../core/battle/tests/currency_wars/jingliu.rs)。

黄泉的返渡按 4.7 快照 `dfdfe3337` 中 `Avatar_Acheron_00_Ability` 的 `AllEnemyWithUnSelectable` 清除集真赤。动态层数用 `SetDynamicValue` 的 `EnemyField` 覆盖暂不可选的在场敌人，状态按来源撤销。每次负面结算结束时也对该范围清空本次选敌评分，保留已有层数。普通攻击沿用原有选敌范围。终结技结束时优先分配溢出返还。若场上暂时没有可选敌人，持续监听在终结技结束且目标可选后补发，成功后清空待分配层数。转阶段后首次可选时补发的时点由模拟器推定，仍待实机核对。见[黄泉回归](../../../core/battle/tests/currency_wars/acheron.rs)。

## 解控后的追击复查

需要观察一次解控机会的场景仍可订阅 `FollowUpReadyAfterControl`。实体受到行动或追击限制后，引擎在调度边界等待最后一份限制解除且已有合法敌人，再以恢复权限者为主体通知一次。持续追击直接检查当前局面，也能处理未曾受控、仅目标暂时不可选的情况。
