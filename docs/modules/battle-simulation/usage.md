# 战斗核心与 CLI 使用手册

`battle-core` 是崩铁货币战争 AI 系统的独立战斗模拟核心，提供纯 Rust 编写的确定性战斗规则演算、蒙特卡洛批次评估以及命令行工具 `hcwa-battle`。

默认构建接收已组装的 Rust `Scenario`，执行单场战斗或批次评估。启用 `diagnostics` 特性后，可读取开发用 JSON、生成输入指纹并导出回放。

系统设计、分步 API 和验证入口见[战斗模拟模块文档](README.md)。

---

## 1. 命令行工具 (`hcwa-battle`)

命令行工具 [`hcwa-battle`](../../../core/battle/src/main.rs) 要求启用 `diagnostics` 特性，用于解析开发场景、重放单局和批次评估。

### 1.1 子命令手册

从仓库根目录执行（统一使用锁定工具链）：

```powershell
# 1. 解析开发场景并输出场景指纹、来源与随机算法
cargo run -p battle-core --features diagnostics --bin hcwa-battle -- inspect <SCENARIO.json>

# 2. 单局确定性模拟（参数：场景文件 随机种子）
cargo run -p battle-core --features diagnostics --bin hcwa-battle -- simulate <SCENARIO.json> <SEED_U64>

# 3. 蒙特卡洛批次评估（参数：场景文件 试验场次 主随机种子）
cargo run -p battle-core --features diagnostics --bin hcwa-battle -- batch <SCENARIO.json> <TRIALS> <MASTER_SEED_U64>

# 4. 按明确的操作序列逐步回放
cargo run -p battle-core --features diagnostics --bin hcwa-battle -- replay core/battle/examples/team-waves.json 42 core/battle/examples/team-waves-operations.json
```

### 1.2 退出码与错误输出

- **退出码 0**：执行成功，标准输出（stdout）打印格式化的 JSON 结果。
- **退出码 2**：文件读取、结构解析、参数、模拟执行或输出出错，错误详情以 JSON 写入标准错误（stderr）。
- 建议将大量批次运行结果重定向至本地忽略目录，如 `runs/result.json`。

### 1.3 固定操作回放

`replay SCENARIO.json SEED OPERATIONS.json` 使用相同的 `BattleSession` 执行外部指定的操作。操作文件使用 `schema_version: 1`，`steps` 的每一项与一个决策点对应。参见[换波操作文件](../../../core/battle/examples/team-waves-operations.json)和[复活操作文件](../../../core/battle/examples/revival-budget-operations.json)。

| 字段 | 用法 |
| --- | --- |
| `point` | 填 `normal_turn`、`extra_turn` 或 `insert`，与会话给出的窗口一致。 |
| `choice` | 选招填 `{"kind":"action","actor":"fighter","action":"skill"}`。每个放弃的插入窗口填 `{"kind":"skip"}`，包括实际返回且合法列表为空的窗口。作废请求和纯效果后的[重复窗口处理](stepping.md#31-终结技排队与能量扣减时机)与分步会话一致。`skip` 只接受 `kind` 字段。 |
| `expect` | 可选列表，按填写顺序检查。每项填写 `offset`、`kind`、`actor`、`action` 和 `target`。`offset` 从本步首条事件数起，第一条为 `0`。`action`、`target` 无值时可省略。填写 `amount` 时必须给出数值，按事件自身的单位精确核对。只核对事件身份时省略 `amount`。 |

To select an enemy for an action with an unconditional damage effect bound to `AbilityTarget`,
add its unit ID to the action choice, such as
`{"kind":"action","actor":"fighter","action":"skill","target":"enemy_2"}`.
The action event includes the explicit target. Check the damage events to
verify the units actually hit. Omit the field or pass `null` to use the scene's default
targeting behavior. The replay schema remains at version 1.

For strict replay of observed random branches, supply a top-level
`random_outcomes` array in execution order. Each entry identifies the
zero-based replay step, the executing unit, and the action, followed by the
observed result.

```json
{"step":2,"actor":"fighter","action":"skill","result":{"kind":"critical","target":"enemy_2","critical":true}}
```

For each nontrivial status or `Effect::Chance` roll, record a result such as
`{"kind":"effect_chance","target":"left","success":true}`.
Immunity and rates of 0 or 1 consume no draw. Nested effects use
`ContextTarget` for the recipient that passed the check.

Target draws include `uniform_enemy`, `taunt_enemy`, `formation`, and
`hit_retarget`. Use `formation` for random `WithTargets` draws with more than one eligible candidate. For example, use
`{"kind":"uniform_enemy","target":"enemy_2"}`. All target results must match
one eligible instance at the draw. A recorded actor or critical target must
also have a name that identifies its instance among units in play. Strict taunt draws require nonnegative
weights and a positive total, with only positive-weight targets eligible.
Hit retargeting selects from living targets already hit by the current
action. Omit `step` for draws before the first decision. A step includes
submission and advance to its next decision or the end, so use the step
where a queued action executes.

For a variable enemy birth delay, record the born unit as `actor`,
`enemy_spawn` as `action`, and the zero-based index in
`mechanics.enemy_spawn_delay_ratios` as the result's `option`.
Records follow birth order, including when several instances share an ID.
Omit `step` for any birth before the first decision, including a wave
change or queue refill caused by an opening effect. After the first
decision, use the step whose advance produces the birth.

```json
{"actor":"enemy_2","action":"enemy_spawn","result":{"kind":"enemy_spawn_delay","option":1}}
```

An empty array enables strict replay with no expected variable outcomes.
Omitting the array uses seeded replay. In strict mode, guaranteed critical or
noncritical hits and single eligible targets follow from the scene and consume
no entries.
Errors give the opening or step and the failing draw or illegal target. A
successful report echoes the consumed inputs. The engine still calculates all
damage, resource and result values.

对 `DamageElement::RandomAll`，每段在该段各目标的暴击判定前提供一次元素记录，同段目标共用这个元素。固定元素不消耗记录。元素字段取七种属性的英文名称字符串。以那刻夏的收尾附伤为例，有多名存活候选时先记录 `hit_retarget`，再记录元素，最后按需记录 `critical`。

```json
{"step":1,"actor":"anaxa","action":"140502_skill","result":{"kind":"damage_element","element":"quantum"}}
```

例如，复活罚时事件 `revival_av_penalty` 的 `amount: 25` 表示实际扣除 25 AV。生命减少量用 `hp_loss` 核对，名义伤害用 `damage` 核对。填入数值后，回放在对应事件缺少数值或数值不一致时报错，给出步骤、事件和预期与实际值。录像只显示舍入结果时，可以保留原读数并另按游戏显示精度对照报告。

报告保留常规战斗字段和 `events`，另有 `steps`，每步包含决策编号、波次、提交前观测、合法列表和选择。用 `[event_start, event_after_submit)` 查看提交期间的事件，用 `[event_after_submit, event_end)` 查看推进到下一决策或终局期间的事件。提交终结技登记入队。实际扣能和执行发生在它获准进入回合的推进阶段；队首可能先产生其他决策，已登记的请求也可能因战斗状态变化而失效。`expect` 的偏移以该事件实际出现的步骤为准。同一 AV 上的事件按索引区分。首个决策前的开战事件保留在全局 `events` 中。每步后的状态参照下一步的 `observation`，最后一步参照报告中的终局状态。

`expect` 对照运行产生的事件。脚本提前结束、终局后多给操作、非法选择、事件不符或记录截断会返回错误。对局受动作上限等保护规则终止时，报告的 `outcome` 仍为 `incomplete`。

### Optional state checks

Add `expect_opening` to check the state at the first decision. If the battle
finishes during opening, it checks the terminal state. Add `expect_after` to a
step to check the state after submission and advance to the next decision or
the end. This includes any insertions, wave changes, or timer events processed
during that advance. Existing event expectations run before the step state
check. Use `expect_result` to check the terminal outcome independently.

```json
{
  "expect_after": {
    "cycle": 2,
    "cycle_remaining_av": 20,
    "remaining_av": 20,
    "units": [{"id": "enemy_2", "hp": {"value": 89.5, "abs_tol": 0.25}, "alive": true}]
  }
}
```

Opening, post-step and nested result `state` use the same fields. Check
`wave`, `cycle`, `elapsed_av`, `cycle_remaining_av`, `remaining_av`,
`ally_skill_points`, `enemy_skill_points` or specific units. Unit fields are
`hp`, `shield`, `energy`, `toughness`, `alive` and `revivals_left`.
Resolve each unit ID to a unique instance in the snapshot. A missing unit or
ambiguous ID fails the check, including duplicate IDs in dead-unit history.

Use a JSON number for exact comparison. A numeric object with `value` and a
finite nonnegative `abs_tol` accepts values within that absolute tolerance.
Supply tolerances from observation precision. The output keeps raw values.
Omit unobserved fields and checkpoints. Explicit nulls are rejected.
`expect_result` also accepts `outcome` and `termination` as snake-case strings
and numeric `penalty_av`, `actions` and `waves_cleared`. These checks leave the report format and the simulation
inputs unchanged.

---

## 2. 场景输入与输出格式规范

### 2.1 核心输入结构 (`Scenario`)

使用 [`duel.json`](../../../core/battle/examples/duel.json) 作为可运行的输入模板。正式字段由 [`Scenario`](../../../core/battle/src/model/scenario.rs) 定义，包含 `max_av`、`max_actions`、双方共享战技点、我方单位、敌方波次和 `mechanics`。开发文件中的 `schema_version`、`ruleset`（样例标为 `battle_v2`）等元数据由 [`ScenarioFile`](../../../core/battle/src/diagnostics.rs) 在构造 `Scenario` 前移除。组装方负责保证静态数值和规则引用有效，`inspect` 检查 JSON 和字段结构。

Scenario JSON objects must use unique keys, including inside `mechanics` and unit definitions. The diagnostic loader rejects duplicates before extracting scenario metadata.

### 2.2 核心机制字段 (`mechanics`) 说明

- `cycles` lists the AV allowance for each cycle. The battle session requires finite, non-negative allowances whose sum equals `max_av` within floating-point rounding. An empty list uses `max_av` as the only allowance.
- `ally_damage_factor` 是我方直接伤害的可选乘数。Rust `Mechanics::default()` 与省略此字段的开发 JSON 均取 `1.0`。填入有限非负数，`0.0` 表示该次直接伤害量为零。我方直接伤害命中存活目标时，在护盾和生命结算前乘算一次。敌方伤害使用 `1.0`。用于命中的值为负数或非有限值时返回 `ally_damage_factor must be finite and non-negative`。
- `ally_damage_percent` 按 `allies` 顺序给每名角色指定 `dealt`（造成伤害）和 `taken`（承受伤害）的整数百分比。省略或传空表时全员取 100，非空表的长度必须与我方角色数量相同。直接伤害和击破伤害在扣盾前依次乘以来源和目标的对应倍率。传统召唤物的攻击使用主人的倍率，开场事件使用 100%。
- `opening_ally_shield_percent` 按 `allies` 的顺序给出开场护盾占各自生命上限的百分比。空表表示无开场盾。非空表长度与我方角色数相同。
- `opening_enemy_hp_loss_percent` 是首批敌人开场时失去的生命占各自生命上限的百分比，默认值为 0。两个开场参数均使用整数百分比，填 25 表示 25%。
- `queue_capacity`：有限敌人队列的在场槽位数。启用时，组装方将所有敌人按入场顺序放入唯一一波 `waves[0]`。敌人阵亡并结束当前 Action 后，引擎依序补足空槽。
- `triggers`: 战局全局或单位级事件监听器（`BattleStart`、`WaveStart`、`Hit`、`Break`、`Death`、`TurnEnd` 等）。

The battle session requires `duration` to be positive for a trigger with
`expires_on`. Use `expires_on: null` with `duration: 0` for a listener without
a time limit. The separate `uses` field still limits calls when positive.
A modifier definition with a `lifetime` requires positive `lifetime.ticks`.
Omit `lifetime` for a modifier that persists until removed.

#### Enemy birth delay

`enemy_spawn_delay_ratios` is an optional list of equally likely
nonnegative ratios. For example, `[0.3, 0.62]` gives each new enemy
a distance of 13000 or 16200 before subsequent battle or wave entry
effects. The engine uses `10000 × (1 + ratio)`. Supply the options
for the assembled scenario. An empty list uses the default distance
of 10000. A single option is deterministic and consumes no draw.
Multiple options use a dedicated seeded stream or the explicit strict
replay records above.

The rule applies to the opening roster, subsequent waves, and enemies
entering the finite queue. An existing unit keeps its current distance
on revival and follows its usual reschedule rule after an action.
The `enemy_spawn_delay` event records the distance at birth before
other effects modify it.
All configured options must produce finite waiting AV at each enemy's
assembled positive speed.

#### 七属性击破与削韧

所有削韧量均须为非负有限数。自定义状态请避开引擎保留的七个 ID，包括 `break/bleed`、`break/burn`、`break/freeze`、`break/shock`、`break/wind_shear`、`break/entanglement` 和 `break/imprisonment`。重名定义会在场景初始化时返回错误。

给目标配置 `mechanics.toughness`、`max_toughness` 和 `natural_weaknesses`。已知没有弱点时填空数组。将精英与首领 ID 列入 `elite_enemies`，需要自然回合回韧的敌人列入 `toughness_recovery`。以下效果在命中火弱点时削韧 15，其他目标削韧 7.5。

```json
{
  "type": "elemental_toughness",
  "element": "fire",
  "amount": 10,
  "efficiency": 0.5,
  "ignore_weakness": 0.5,
  "target": "all_enemies",
  "break_damage": {"level_multiplier": 3767.5533, "break_effect": 0, "stance_unit": 10}
}
```

`element` 可取 `physical`、`fire`、`ice`、`thunder`、`wind`、`quantum`、`imaginary`。动作的 `efficiency` 和 `ignore_weakness` 默认均为 0。后者范围为 0 到 1，填 1 时全额削韧，可省略弱点资料。来源的动态效率加成使用 `Property::BreakEfficiency`。目标有元素面板时提供相应抗性。配合直接伤害时，两项效果使用同一 `ability_target` 或 `context_target`。

在 `conditional` 的 `condition` 中填 `{"type":"toughness_broken","target":"ability_target"}`，可根据主目标当前是否已击破选择倍率或削韧量。逐目标循环用 `context_target`。也可以检查 `self_unit`、`event_source`、`event_target`。缺少主目标、事件对象或对应单位已退场时条件为假。离开当前目标作用域使用 `context_target`、传入群体或需要重新选人的选择器会报错。手选主目标的动作仍需有可绑定的效果，例如循环后的单体尾击。

[结算规则](design.md#七属性击破与削韧)和[回归测试](validation.md#七属性击破与削韧)涵盖首次击破和附带状态。已算好削韧量的旧场景可以继续使用 `toughness` 或下节的 `imaginary_toughness`，两者保留原有行为。

#### 超击破

把一次多段攻击拆成逐段效果，每段的直伤和属性削韧指向同一个已绑定目标。下例命中已击破目标时，在来源无额外加成、目标各乘区为 1 时造成 `100 × 10 / 10 × 1.5 × 2 × 0.5 = 150` 点超击破伤害。

```json
{
  "type": "elemental_toughness",
  "target": "ability_target",
  "element": "imaginary",
  "amount": 10,
  "efficiency": 0.5,
  "ignore_weakness": 0.5,
  "super_break": 0.5,
  "break_damage": { "level_multiplier": 100, "stance_unit": 10, "break_effect": 1 }
}
```

省略 `super_break` 或填 0 可关闭技能自带的转化。旧 JSON 可直接使用，Rust 构造 `Effect::ElementalToughness` 时对应填写 `super_break: None`。状态可以提供以下属性，数值均按小数填写。

| 属性 | 持有者 | 效果 |
| --- | --- | --- |
| `super_break` | 攻击方 | 独立提供一次转化，倍率须为非负有限数，0 跳过 |
| `super_break_bonus` | 攻击方 | 提高各份超击破伤害 |
| `break_vulnerability` | 目标 | 与通用易伤相加，适用于首次击破、击破附带状态的跳伤和超击破 |

用回放的 `super_break_damage` 核对各份伤害，用 `hp_loss` 核对实际扣血。见[结算顺序](design.md#超击破)。

#### 普通虚数击破伤害

在动作或事件监听器中加入 `imaginary_toughness`，并给可能被击破的单位提供 `mechanics.max_toughness`。该表以单位 ID 为键，`mechanics.toughness` 仍填写当前韧性。削韧量、当前韧性、最大韧性和 `stance_unit` 使用同一单位。例如目标最大韧性为 120 时，`stance_unit` 为 10 的计算与最大韧性 360、`stance_unit` 为 30 相同。施加虚数削韧时，当前韧性须为有限非负数，并且小于或等于已配置的最大韧性。

```json
{
  "type": "imaginary_toughness",
  "amount": 10,
  "target": "all_enemies",
  "break_damage": {
    "level_multiplier": 3767.5533,
    "break_effect": 1.0,
    "stance_unit": 10
  }
}
```

示例采用 80 级参考倍率与 100% 击破特攻。组装方填入伤害来源对应的 `level_multiplier` 和 `break_effect`。目标有 `element_profiles` 条目时须填虚数抗性，省略目标条目时使用 `stats.resistance`。

For a single-target attack that reduces toughness only on weakness, wrap its `imaginary_toughness` effect in a `conditional` with `{"type":"ability_target_has_weakness","element":"imaginary"}` as the condition. Use `ability_target` for the hit and the toughness effect. The check reads the same live target and its current natural and modifier-contributed weaknesses without another target draw. Supply `mechanics.natural_weaknesses` for that target, using an empty list for a known absence of natural weaknesses. Missing data returns an error. A dead or absent primary target makes the condition false. An unwrapped `imaginary_toughness` effect still applies its configured reduction.

For a segment that uses one target for several effects, use
`with_enemy_targets` with `selection` set to `all` or `random_uniform`.
The first runs the sequence for each selected living opponent in battle order.
The second selects one current opponent using the regular `uniform_enemy`
replay draw. Use `context_target` for the hit and its companion effects. A
`context_target_has_weakness` condition reads that unit's active weaknesses
without selecting again. Supply its natural weaknesses just as for a primary
target. The check is false if the context target is no longer alive.

Within that sequence, `has_modifier` with `target: "context_target"`
checks the selected living unit for the given modifier ID. When the
triggering hit uses `context_target`, synchronous hit listeners can read
that same target. Nested sequences restore the outer binding when they
return. Each effect selects its target independently unless it uses that
binding. A context modifier check outside a target scope returns an error.

存活目标的当前韧性从正数降至零时，引擎先计算伤害，再记录 `break` 并处理其监听器。目标在同一次存活中才继续结算 `break_damage`，由现有护盾、扣血和死亡逻辑处理。普通 `toughness` 效果继续只削韧并派发击破事件。回放用 `break_damage` 核对击破伤害量，用 `hp_loss` 核对实际扣血。击破伤害无普通命中事件或暴击判定。公式核对和实机待确认项见[普通虚数击破验证](validation.md#普通虚数击破)。

#### In-battle defense ratios

Use `defense_added_ratio` in a modifier definition for changes proportional to
the holder's base defense. Keep the assembled starting defense in
`stats.defense` and supply the base separately in `mechanics.base_defense`,
keyed by unit ID. Direct hits and ordinary Imaginary Break add
`base defense × sum of active ratios` to the assembled value before applying
the attacker's defense reduction and ignore. Effects that scale with their
source's defense use the same active defense value. A unit with a zero total
active ratio can still use its original panel alone. Reading defense with a
nonzero total requires finite, non-negative base and resulting defense.

Apply the modifier after the hit when the status application is known to have
succeeded. Set stacking and lifetime in the modifier definition. The base
chance, resistance, and native clock mapping for an individual skill require
their own evidence.

#### Technique hits and damage taken modifiers

Set `attack_type` to `maze` on a Technique hit. Hit listeners can read this
classification while the caller supplies activation and scheduling.

A `vulnerability` modifier adds to the holder's assembled damage-taken ratio.
Direct and elemental damage and ordinary Imaginary Break read this combined
ratio alongside effective defense. The combined ratio must be at least −100%.

Use a `damage_reduction` property change for an independent reduction on the
recipient. Each active stack with ratio `r` multiplies the retained damage
factor by `1 - r`. A panel with assembled reduction `0.25` plus an active
reduction of `0.20` retains `0.75 × 0.80 = 0.60` of the otherwise resolved
damage. Enter active reductions from zero to one. When an active reduction
changes the factor, the assembled ratio must be finite and at most one.
Direct hits and Burn read the holder's active reductions at damage time.

#### 弹射与额外战技

[那刻夏样例](../../../core/battle/examples/anaxa-s2-full-battle.json)中 `140502_skill` 用 `dynamic_bounce`，将 `hits` 设为常量 5，`selection` 设为 `prefer_unhit`。如果一段内还要削韧，就让直伤与削韧共同使用 `context_target`。首段也随机时改为 `random`，每次落点周围的扩散范围用 `context_blast` 或 `context_splash`。固定首段、后续全体随机且段数固定的动作可以继续用 `bounce`。见[弹射选人规则](design.md#弹射分段)。

需要免费追加同一个战技时，在本人普攻或战技的条件监听中登记 `{"type":"request","kind":"extra_skill","action":"140502_skill","target":"self_unit"}`。用 `{"type":"extra_skill"}` 条件识别本次是否为额外施放。两次施放分别计算攻击和回能，额外施放免战技点。见[严格回放与资源对照](model-evaluation.md#多角色回放)。

#### Attack recipient scopes

普通攻击型动作自动建立命中名单并收尾。在监听器中另发独立攻击，或在同一动作中依次发起多次攻击时，用 `{"type":"attack_instance","effects":[...]}` 包裹每次攻击。每个实例分配新编号、独立记录命中并在结束时恢复外层名单。

主人与忆灵可以在同一次动作中先后出手。把原施放者的攻击放入 `attack_instance`，把搭档的攻击放入 `{"type":"linked_attack_instance","memosprite":"sprite","effects":[...]}`。`memosprite` 始终填忆灵 ID。搭档用 `self_unit` 读取自身，用 `action_caster` 读取原施放者。双方各有一份命中名单，沿用同一主目标，动作费用只付一次。行动权限和中断处理见[连携攻击](design.md#同一施放中的连携攻击)。

在 `after_attack` 的直接回调里，队友可用 `for_each_attack_target` 按首次命中顺序逐个访问仍存活的目标，或用 `retarget_attack_random` 从中抽一个。子效果通过 `context_target` 读取目标。没有存活候选时随机分支执行 `empty_effects`。队友看到的是收尾时的名单，攻击者自己的随机选择还包括自己在收尾回调中新命中的目标。嵌套攻击单独记录名单。

在攻击者的 `after_attack` 监听结束后，按首次命中顺序对仍存活的敌方受击者逐个派发 `after_being_attacked`。持续伤害单独结算，跳过受击通知。

旧配置用 `with_attack_scope` 隔离名单并手动调用 `attack_finish`。每次手动收尾通知上次收尾以来新增的受击者。普通动作在首次命中前遇到空的收尾标记仍保留自动收尾。

`after_being_attacked` 交给受击者本人的监听器。天赋给自己回能时选择 `self_unit`。每个运行时实例单独记录触发次数与到期时间。按受击计时的状态按运行时实例识别持有者和来源。

按触发条件为 `follow_up` 动作选择请求。下表的动作均配置 `ability_target` 作为主目标。

| 时机 | 效果 | 出队时如何选敌 |
| --- | --- | --- |
| 队友攻击命中敌人后的 `after_attack` | `{"type":"request_follow_up_on_ally_attack","action":"chase"}` | 保留原主目标。主目标失效或没有主目标时，从可选敌人中随机选一人。 |
| 本人受击后的 `after_being_attacked` | `{"type":"request_counter","action":"counter"}` | 锁定实际攻击者。攻击者失效时取消。相同执行者、相同动作的反击仍在排队时，保留最早请求。 |
| 后台响应 `after_front_character_attacked` 或 `after_front_target_attacked` | `{"type":"request_counter_on_ally_attacked","action":"counter","on_invalid":"random_enemy"}` | 反击原攻击者。`on_invalid` 必填，失效重选用 `random_enemy`，失效取消用 `cancel`。 |

只看前台阵容角色时用前者，包含前台忆灵时用后者。可在请求中加入 `on_queued` 效果数组，成功登记一次就扣一层。用 `conditional` 在请求前检查余量。见[两种受击范围和扣层示例](../../../core/battle/tests/effects/attack_reactions/front.rs)。

上述请求均使用[插入能力队列](design.md#22-插入动作与回合优先级)。插入窗口新选择的终结技可先于在队反击执行，见[顺序测试](../../../core/battle/tests/effects/attack_reactions.rs)。受击事件绑定局限于本次回调。在嵌套 `hit` 中无法请求外层反击。

为飞霄单独设置飞黄时，在 `mechanics` 中加入 `"resources":{"hunter":{"initial":3.5,"maximum":12,"threshold":6,"cost":6}}`。将 `hunter` 换成唯一的单位 ID。该单位须有终结技，每个终结技的 `energy_cost` 都填 0。初值允许从 0 到上限，门槛须大于 0 且不超过上限，费用须大于 0 且不超过门槛，四项都须为有限数。

读取旧场景时，`ultimate_resources` 的费用同时用作门槛和实付点数。同一单位同时出现在两张表会报错。组装后的角色配置和装队记录保存在 `mechanics.characters`。旧场景可沿用原来的字段位置，同一场景应统一使用一种格式。

在持有者的 `after_attack` 监听器中按攻击来源过滤。以下效果给监听者增加半点，后台攻击可将 `value` 改为 1。目标须有专属资源，填负数可以扣减。

```json
{"type":"ultimate_resource","target":"self_unit","amount":{"op":"constant","value":0.5}}
```

观测、终局和回放的单位余额字段为 `ultimate_resource`。诊断中的同名事件记录实际变化量，`ultimate_resource_cost` 记录支付的正数。未配置时单位结果省略该字段。见[结算顺序](design.md#能量与战技点)。

飞霄式追击可在多个队友的监听器里共用一个可用次数变量。初值设为 1，在有效的队友攻击回调中检查并扣减，本人 `turn_start` 时恢复。按角色的触发条件筛选队友，避免无条件互相触发追击。

#### 保留指定生命值

在 `hp_lost` 或 `before_incapacitation` 监听器内，可把事件目标的生命提高至指定点数。以下效果将下限设为 1 点。

```json
{"type":"restore_event_hp_points","amount":1}
```

`amount` 取有限正数。当前生命已高于下限时保持原值，可回复上限较低时以该上限为准。需要按比例保命时，使用 `{"type":"restore_event_hp","fraction":0.25}`，表示面板生命上限的 25%。两种配置都产生 `restore_hp` 记录，跳过治疗加成与治疗事件。见[生命归零与无法战斗](design.md#生命归零与无法战斗)。

#### Death rattle actions

Use a `death_rattle` trigger on the defeated unit and add
`{"type":"request_death_rattle","action":"photo"}` to its effects. The named
action must uniquely identify a `follow_up` on that unit with zero skill-point
and energy costs and gains. Use `ability_target` in the queued action for the
actual living regular opponent that dealt the lethal damage. Each matching
unit instance has its own listener uses. Immediate revivals continue to
dispatch `death` and skip `death_rattle`.

The session completes the causing action or the current turn-opening or
cycle-closing effects, then runs the queued death rattle actions in order
at the same AV. They execute before enemy refill, wave changes and the
elimination check, and count toward the complete action limit. If the source
is no longer an eligible opponent when a request is queued or executed, the
session skips that request. Cancellation and the action limit can end the
session before the next queued action, with an incomplete result. Diagnostics
use `death_rattle_queued`, `death_rattle_start` and
`death_rattle_target_invalid` to locate these transitions.

Use the reporter fixture's fixed photo grade when comparing a recorded
selection. The game's grade and team resource rules need their own inputs.

To enable the reporter's marker-based photo targeting, map its enemy unit
ID to a resource-free follow-up in `mechanics.reporter_photos`. The engine
validates the action for every matching unit in the roster, including
reserves. For these reporters, the map also registers the photo on permanent
death. The usual `death_rattle` trigger and explicit `request_death_rattle`
remain available for direct-source reactions.

A qualifying resolved hit replaces that reporter instance's mark with the
eligible living character who dealt damage, or its traditional summon's
living owner. If there is no eligible character source, draw one from the
living regular opponents at the hit. `pursued` and `true_damage` leave the
previous mark intact. The software maps the stored Burn applier to its
source. Native avatar ownership and selectability can also depend on
game-only states.

At permanent death the reporter uses its living mark. With no eligible
mark, or during its own opening turn effects, it draws a fresh living
regular opposing target. The queued photo uses that instance through
execution. For replay, record `reporter_mark` under the reporter and incoming
action ID, and `reporter_death_target` under the reporter and photo action ID.
When multiple reporter instances share an ID, record their draws in
hit or death order. Target names must still identify one candidate.
A single eligible target requires no record. Seeded draws use their own
stream. The replay supplies grade and reward effects separately.

#### Hit classification aliases

Use `with_attack_type_alias` with `original`, `regarded_as`, and `effects`
to make matching hits from the current source satisfy both
`hit_attack_type` conditions while the effects run. A nested scope can
override the same source and original category for its own effects. Hits
from other sources keep their own classification. Diagnostics preserve
`attack_type` and include `regarded_attack_type` when an alias applies.

For a triggered action, the `follow_up` action and request still use the
existing queue and listener flow. The alias leaves action selection,
resource costs, AV and `action_kind` conditions unchanged. For the Yunli
technique sequence, scope the alias from `insert` to `ultimate` around
its hits and put `attack_finish` after the scope.

#### Fleet assist event

Set `mechanics.starskiff` to the assembled S2 fleet inputs. Supply a unique
event `id`, the effective `stats` panel with its final speed, the starting
ally IDs in `members`, the `fire_base_damage`, raw `trait_level`, and
`true_damage_ratio` as a fraction. Include the event's Fire damage bonus and
the enemies' Fire resistance in `element_profiles`.

The event appears in `observation.axis` and spends one complete action
when its own distance reaches zero. The event has no life pool or policy
operation. It keeps the same distance and damage ledger through waves,
with regular enemy refill and terminal checks after the complete action.
When the event and a unit are due at the cycle boundary, the same
`unit_before_cycle` policy applies to both slots.

The ledger counts positive hits whose source is a named member or its
traditional summon. It records the resolved amount before shield absorption
and the HP cap. At its own slot the event takes a snapshot,
applies its noncritical Fire damage using the regular element formula,
then at raw tier 2 or higher shares the snapshot times
`true_damage_ratio` across the opponents still alive after Fire. The split
bypasses the ordinary damage multipliers and uses the normal shield and HP
settlement. Attack finish belongs to the full action, then the ledger
clears. Diagnostics record the cumulative value, each action's snapshot
and reset, and the `insert` and `true_damage` hit categories.

Use the scenario's effective values for Fire base damage, speed, and
ratio. Comparing them with native equipment, damage accounting and
Fire resolution still requires same-battle observations.

#### 持续伤害与引爆

在 `mechanics.modifier_definitions` 中定义状态，用 `add_modifier` 施加。下面的触电每层按来源攻击力的 100% 结算，两次自然跳伤后到期。来源和目标在 `element_profiles` 中提供对应属性的增伤和抗性。

```json
{
  "shock": {
    "stack_mode": "add_by_source",
    "max_stacks": 3,
    "lifetime": {"event": "normal_turn_start_end", "unit": "owner", "ticks": 2},
    "properties": [{"property":{"dot":"thunder"},"value":{"op":"constant","value":1.0}}]
  }
}
```

`dot` 可选 `physical`、`fire`、`thunder`、`wind`。每个状态最多配置一项持续伤害。旧配置的 `burn_ratio` 等效于火属性技能持续伤害。

下面的效果先立即造成一段雷属性持续伤害，再按四倍引爆目标身上已有的持续伤害。第一段不挂状态。给 `detonate` 增加 `"element":"thunder"` 可仅引爆触电。倍率使用非负有限数，0 倍引爆跳过结算。

```json
[
  {"type":"instant_dot","target":"ability_target","element":"thunder","ratio":1.0},
  {"type":"detonate","target":"ability_target","ratio":4.0}
]
```

多来源的伤害归属、快照和引爆顺序见[结算设计](design.md#持续伤害与引爆)。

#### Fire Burn on a natural turn

Set `burn_ratio` on a modifier definition to an expression for Fire damage
per stack, as a multiple of the applying unit's attack. Provide that unit's
Fire damage bonus and the recipient's Fire resistance in `element_profiles`.
Use a positive owner `normal_turn_start_end` lifetime. The stack mode and
cap are configured on the modifier. A same-source refresh keeps the first
outgoing damage snapshot, updates the stack count, and restarts the lifetime.

At the recipient's natural turn start, the battle session runs turn-start
listeners, resolves each active Burn, and then ticks the
`normal_turn_start_end` lifetime before offering an action. The last tick
therefore deals damage before expiry. Inserted ultimates and extra turns run
their existing `turn_start` listeners without ticking this timer. A tick
reads the recipient's current defense, Fire resistance, vulnerability, and
toughness, and uses the normal shield and death paths. Its trace attack type
is `dot`. It consumes no critical or target draw and does not enter attack
recipient tracking. The direct-hit `ally_damage_factor` has no effect here.
An application created during a Burn callback first ticks on the next
eligible turn. The lifetime advances only for an application that dealt a
scheduled tick and has not since been refreshed or removed.

To grant vulnerability before a Burn tick, bind a `before_burn_damage`
listener to the recipient. The recipient is the event subject and can be
addressed as `context_target`. The listener owner remains the source of
its own effects. Application and resistance outcomes are supplied by the
caller. See [Burn validation](validation.md#fire-burn-validation) for the
4.7 S2 evidence and the remaining measurements.

#### Natural enemy toughness recovery

Add an enemy ID to the `mechanics.toughness_recovery` array to restore that
enemy's main toughness gauge on a natural turn. Give the ID an initial
`mechanics.toughness` and a positive `mechanics.max_toughness`. All enemy
specs with that ID, including reserves, must mark `toughness_broken` when the
initial gauge is zero. The array defaults to empty.

After opening effects and their death reactions resolve, a living broken
enemy restores its gauge before the normal action decision. Diagnostics emit
`toughness_recovered` with the restored gauge. Extra turns and inserted
actions keep their existing behavior. See
[natural recovery validation](validation.md#natural-enemy-toughness-recovery)
for the replay and the game comparison.

#### 首波独立战斗事件

`mechanics.opening_battle_event` 可配置一次首波自动插入。用全场唯一的 `id` 记录来源，例如开拓银轨的 `"62603"`，填入已组装的 `stats` 和一个零费用、零收益的 `follow_up` 动作。把各段效果按执行顺序放入 `action.effects`。首波的开战与入波监听器处理完毕后登记事件，它只在首波执行。

事件 ID 出现在诊断的请求和伤害来源中。事件只通过预登记动作参与战斗，生命、行动轴和策略操作由参战单位维护。`follow_up` 用于复用队列，事件以独立插入命中 `insert` 默认结算。普通追击的动作条件用于角色自身动作。伤害使用显式面板及效果参数，当前我方直伤占位系数在这条路径上取中性值。首波时序的验收方法和列车数值的实机待确认项见[开拓银轨开场事件验证](validation.md#开拓银轨开场事件)。

#### 传统召唤物

`mechanics.traditional_summons` 为开战时仍存活的主人配置召唤物，召唤物在 `BattleStart` 前入场。每条配置包含非空且全场唯一的 `id`、开战我方名单中的主人 `owner`、调度参数 `stats` 以及一个自动执行的 `action`。为兼容现有场景，输入沿用 `Stats` 结构。引擎仅读取 `stats.speed`，其值须为有限正数。`action.kind` 设为 `follow_up`，`sp_cost`、`sp_gain`、`energy_cost` 和 `energy_gain` 均填 `0`。

用 `elemental_damage` 表达元素伤害，并将 `attack_type` 设为 `pursued`，命中时会带上追击类型供监听器筛选。`mechanics.element_profiles` 以单位 ID 为键，每个可能使用的元素都需要主人对应的 `damage_bonus` 和每个可能命中目标对应的 `resistance`。

以下 PowerShell 命令从仓库根目录运行。它读取[开战召唤物合成场景](../../../core/battle/examples/opening-summon.json)，在临时文件中将原有伤害替换为风属性追击，然后以种子 42 运行并取出召唤物的伤害事件。

```powershell
$scenario = Get-Content -Raw core/battle/examples/opening-summon.json | ConvertFrom-Json
$scenario.mechanics.traditional_summons[0].action.effects = @(
    @{
        type = 'elemental_damage'
        scale = 'attack'
        ratio = @{ op = 'constant'; value = 0 }
        flat = @{ op = 'constant'; value = 40 }
        can_crit = $false
        target = 'enemy_lowest_hp'
        element = @{ selection = 'fixed'; element = 'wind' }
        attack_type = 'pursued'
    }
)
$scenario.mechanics | Add-Member -NotePropertyName element_profiles -NotePropertyValue @{
    owner = @{ damage_bonus = @{ wind = 0 }; resistance = @{ wind = 0 } }
    enemy = @{ damage_bonus = @{ wind = 0 }; resistance = @{ wind = 0 } }
}

$scenarioPath = [IO.Path]::GetTempFileName()
try {
    [IO.File]::WriteAllText($scenarioPath, ($scenario | ConvertTo-Json -Depth 30))
    $reportJson = cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate $scenarioPath 42
    if ($LASTEXITCODE -ne 0) { throw "hcwa-battle exited with $LASTEXITCODE" }
    $report = ($reportJson -join [Environment]::NewLine) | ConvertFrom-Json
    $report.events |
        Where-Object { $_.kind -eq 'damage' -and $_.actor -eq 'owner' -and $_.action -eq 'summon_strike' } |
        Select-Object kind, actor, target, av, amount, attack_type |
        ConvertTo-Json
} finally {
    Remove-Item -LiteralPath $scenarioPath
}
```

主人在 AV 100 行动，随后命令输出一条召唤物伤害事件。

```json
{
  "kind": "damage",
  "actor": "owner",
  "target": "enemy",
  "av": 125.0,
  "amount": 40.0,
  "attack_type": "pursued"
}
```

召唤物的回合时序及输出字段见[调度设计](design.md#23-传统召唤物回合)和[分步观测](stepping.md#22-局面观测-observation)。

#### 雪衣的枷锁灵柩

[前台雪衣](../../../core/battle/src/currency_wars/characters/destruction/xueyi.rs)在终结技中请求暂停敌方行动轴。一星每场 2 次，每次 25 AV。二星每场 3 次，每次 25 AV。三星每场 1 次，持续 999 AV。计次保存在雪衣自己的动态变量 `xueyi.shackle_coffin_uses`。已有暂停时再次施放不刷新时间，也不消耗次数。基础形态 1214 不附加此效果。

通用效果 `Effect::SuspendEnemyTimeline { duration_av: 25.0 }` 接收正且有限的行动值。诊断 JSON 写成 `{"type":"suspend_enemy_timeline","duration_av":25.0}`。旧场景中的 `{"type":"shackle_coffin","stars":1}` 仍可通过 `ScenarioFile::from_slice` 读取。新观测与结果使用 `enemy_timeline_suspension.remaining_av` 表示剩余时间，使用次数见施放者的 `dynamic_values`。没有成功触发过时，次数键缺省为零。直接反序列化 Effect 不经过旧格式转换。新诊断事件名为 `enemy_timeline_suspension_start` 和 `enemy_timeline_suspension_end`。

持续时间与次数来自 4.7 S2 TurnBasedGameData 版本 dfdfe3337 的 GridFightFrontSkill 1214020301 至 1214020303，详见[雪衣回归](../../../core/battle/tests/currency_wars/xueyi.rs)和[调度回归](../../../core/battle/tests/effects/enemy_timeline_suspension.rs)。

按项目负责人确认的行动限制，锁定期间我方、传统召唤物和星槎照常行动，敌方自然行动条暂停。实际时间继续推进，倒计时先消耗缓冲。敌方的追击和反击轮到执行时若仍被锁定，立即丢弃。受击获得能量等即时效果仍会触发。

以下两项采用模拟假设，待实测。

- 已排队的敌方普通额外回合与终结技等解锁后执行。
- 复活罚时直接扣当前轮额度，超出部分舍弃。若本轮因此结束，锁定剩余时间带入下一轮。

### 2.3 输出结果结构 (`BattleResult` 与 `BattleReport`)

- **运行时原生结果 (`BattleResult`)**：
  纯内存核心直接产出的对局结果，包含：
  - `outcome`：`Victory`（胜利）、`Defeat`（失败）、`Draw`（双方全灭）或 `Incomplete`（未完成）。
  - `termination`：具体终止原因，包括敌方全灭、我方全灭、双方全灭、轮次耗尽、达到动作上限和调用方取消。
  - `elapsed_av` 与 `remaining_av`: 实际消耗 AV 与剩余总预算。
  - `actions`: 本场已完成的完整动作总数。
  - `units`：已入场单位的终态快照，保留阵亡记录及生命、护盾、能量、剩余行动距离、速度和状态等字段。

- **CLI 诊断报告 (`BattleReport`，需 `diagnostics` 特性)**：
  CLI 工具 `hcwa-battle` 导出的 JSON 诊断包装，在 `BattleResult` 的基础上增加审计字段：
  - `provenance` 与 `scenario_sha256`：输入来源及对重新序列化的完整 JSON 计算的 SHA-256 指纹。
  - `seed`: 64 位无符号整型种子的十进制无损字符串。
  - `events` 与 `trace_truncated`：CLI 的 `simulate` 记录有序事件，并标明记录是否达到上限。
  - `settlement`：[那刻夏开发样例](anaxa-scenario.md)使用的临时诊断结果。

---

## 3. Rust 库调用示例

### 3.1 同步快速模拟

默认构建直接运行组装好的场景：

```rust
use battle_core::engine::simulate;
use battle_core::model::Scenario;

fn run_single_battle(scenario: &Scenario, seed: u64) -> Result<(), String> {
    // 纯内存核心直接执行单局模拟
    let result = simulate(scenario, seed)?;

    println!("对局结果: {:?}, 动作数: {}", result.outcome, result.actions);
    println!("消耗 AV: {:.2}", result.elapsed_av);
    Ok(())
}
```

启用 `diagnostics` 特性时，支持从 JSON 文件读取并记录逐事件回放（trace）：

```rust
use battle_core::diagnostics::{simulate as diag_simulate, ScenarioFile};

fn run_diagnostic_battle(scenario_json: &str, seed: u64) -> Result<(), String> {
    let file = ScenarioFile::from_slice(scenario_json.as_bytes())?;
    // trace = true 记录详细事件流
    let result = diag_simulate(&file.battle, seed, true)?;
    let report = file.report(result, seed);

    println!("对局结果: {:?}, 终止原因: {:?}", report.result.outcome, report.result.termination);
    Ok(())
}
```

### 3.2 外部策略分步交互 (`BattleSession`)

对于需要逐步观察战局并执行策略的场景，使用 [`BattleSession`](stepping.md)：

```rust
use battle_core::engine::{BattleSession, BattleStep};
use battle_core::model::Scenario;

fn run_interactive_battle(scenario: &Scenario, seed: u64) -> Result<(), String> {
    // 初始化会话（默认纯内存模式只需传入场景引用与种子）
    let mut session = BattleSession::new(scenario, seed)?;

    loop {
        let (id, choice) = match session.advance()? {
            BattleStep::Decision(decision) => (decision.id, decision.legal.first().cloned()),
            BattleStep::Finished(result) => {
                println!("战斗结束，胜负状态: {:?}", result.outcome);
                break;
            }
        };
        session.submit(id, choice)?;
    }

    Ok(())
}
```

---

## 4. 示例场景资源

场景文件位于 [`core/battle/examples/`](../../../core/battle/examples/)：

- [`duel.json`](../../../core/battle/examples/duel.json)：人工单挑场景，展示基础伤害、暴击和行动顺序。
- [`team-waves.json`](../../../core/battle/examples/team-waves.json)：多角色队伍对战两波敌人，展示波次衔接与战技点共享。
- [`revival-budget.json`](../../../core/battle/examples/revival-budget.json)：展示复活时扣减当前轮次额度。
- [传统召唤物](#传统召唤物)：展示开战入场、独立回合和元素追击的诊断步骤。
- [`linked-counter.json`](../../../core/battle/examples/linked-counter.json) 搭配[操作脚本](../../../core/battle/examples/linked-counter-operations.json)，复现后台反击和连携后[半点充能的胜负差异](model-evaluation.md#半点充能如何改变战果)。
- [`anaxa-s2-full-battle.json`](../../../core/battle/examples/anaxa-s2-full-battle.json)：那刻夏 S2 的部分技能链与有限队列开发样例，见[样例说明](anaxa-scenario.md)。
