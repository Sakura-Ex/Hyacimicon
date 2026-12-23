# 战斗模拟验证与测试指南

本文档阐述 `core/battle` 战斗模拟核心的自动化验证体系、测试分层、确定性保障原则以及本地回归执行方式。

---

## 控制与状态判定

运行 `cargo test --locked -p battle-core --features diagnostics control`。[控制用例](../../../core/battle/tests/currency_wars/control.rs)让机械臂先拘束，队友在角色跳过回合后削韧并群疗。击破施加者时，角色立即收到 50 点治疗，下一回合恢复攻击。仅击破另一名敌人时，两项权限继续受限。另测部分驱散、免疫、封招、排队动作的费用检查和非法声明。

[回放用例](../../../core/battle/tests/diagnostics/recorded_random.rs)用 80% 基础概率、50% 效果命中、25% 效果抵抗和 50% 控制抵抗验证最终 45% 的判定记录，并核对目标和随机记录消耗顺序。

## 站位与目标选择

[站位测试](../../../core/battle/tests/currency_wars/formation.rs)用打乱的编队顺序、空格、后援和界外验证指定目标、扩散、前台发盾、属性排序及随机抽取。[会话测试](../../../core/battle/tests/session/manual_primary_target.rs)手选敌方主目标并检查补位后的相邻关系。`friendly_choice_binds_once_and_replays_the_same_recipient` 用同一招切换后台与后援，逐项核对治疗、回能和回放。`queued_friendly_ultimate_keeps_energy_when_target_becomes_unselectable` 在排队后禁止指定目标，核对取消事件和保留能量。[回放测试](../../../core/battle/tests/diagnostics/recorded_random.rs)拒绝候选范围外的随机结果。运行 `cargo test --locked -p battle-core --features diagnostics` 覆盖上述场景，运行 `cargo test --locked -p run-core reentry_rebinds` 验证暂离换位。

## 自动战斗性能基准

[性能记录](interaction-review.md#2026-12-14-选人决策与结果生成优化)列出同机对照耗时、测量条件与结果核对范围。

`audit_interactions` 的 `select` 组每场执行 100 次单目标选择，分别给出隐式格号与显式格号。`select-pair` 在隐式站位下按当前生命值选前两人，生命值与格号交错，每场同样选 100 次。两组都用种子 5，每轮 30 场。单位入场时缓存站位，前后台各自计数。补位直接使用腾出的格号，换波重新从零编号。[站位用例](../../../core/battle/tests/currency_wars/formation.rs)核对交错行、空格、补位和换波。

直接指定目标与非随机单选省去临时名单。普通最低生命比例按运行下标打破平局，编队单选与多选共用比较顺序，依次比较属性值、扩散中心、站位和运行下标。随机编队选择先排好候选，再按原顺序抽取。用 `single_target_ties_keep_runtime_slot_and_center_order` 核对三种平局与属性优先的结果。

编队多选在栈上存放最多 8 个排序键。名单超过 8 人、按确定顺序选取 2 至 8 人时，[选人逻辑](../../../core/battle/src/engine/operations/formation.rs)边遍历边维护有序的入选名单。名额已满时，落后于末位的候选直接跳过。其余情况收集候选，再按名额完整排序或划分前缀。随机抽取保留完整候选顺序，不放回时按原顺序移除已选目标。用 `equal_hp_at_the_cutoff_uses_formation_order` 核对名次临界处的同血量目标。用 `random_group_preserves_the_order_of_the_remaining_pool` 对照一次抽完和逐个击倒后重选的命中顺序。

终结技按优先级、入场下标和技能下标建立索引，补位与换波时更新。每个决策点重新检查资源、行动权限和已排队的请求。自动战斗取首个合法操作，省去完整列表、单位快照和行动轴排序。分步会话和外部策略继续接收完整观测与列表。[分步用例](../../../core/battle/tests/session/stepping.rs)核对隐藏开场事件之后的公开下标、双向优先级、同优先级的排列和消耗能量后的列表。

没有监听、到期或状态计时任务的事件直接维护动作和回合的次数边界。全体选人、随机敌人和监听者的短名单在迭代器中存放至多 6 个下标，更多目标按原顺序转入动态数组。[交互用例](../../../core/battle/tests/interactions.rs)覆盖 1、5、6、7、15 个同名实例和末位嘲讽候选。[次数用例](../../../core/battle/tests/effects/event_context.rs)核对没有监听时的动作和回合计数重置。

分步会话对外借出只读观测，通过操作与主目标校验后回收列表。单位按入场顺序追加，历史记录保留原实例 ID。下次暂停时原地刷新生命、护盾、能量、专属余额、韧性与行动进度等字段。行动轴按当前活跃单位重写，按等待时间稳定排序。用 `refreshed_observation_keeps_history_and_replaces_inactive_axes` 核对换波后的历史单位、行动轴缩短、同刻顺序和过期提交后的决策内容。[连携充能测试](../../../core/battle/tests/session/stepping.rs)对照相邻决策中的 5 点和 6 点余额与终结技选项。另用四个场景各 32 个种子核对自动和分步执行的终局及事件。

变量键相同时逐项覆盖数值，状态列表按当前位置重写标识、来源、层数和剩余计时。`observations_refresh_variables_and_statuses_when_slots_are_reused` 对照了标识替换、新增变量、负零和清空状态后的分步与自动结果。

[动态变量写入](../../../core/battle/src/engine/effects/values.rs)按目标顺序执行。一次写入的常量或事件字段只求值一次，生命、属性和变量表达式由每个接收者分别求值。没有目标时跳过求值。重复写入已有变量时原位更新数值，新增变量时分配键名。直接结算先读取减伤和弱点，再把单位的变量表与状态文本移入结果。分步结算沿用已生成的观测存储。`audit_interactions` 的 `variable writes` 让 4 人从空表开始，各写 4 个变量，比较写 1 轮和写 32 轮的耗时，每组用种子 5 运行 100 场。`automatic_and_stepped_results_preserve_statuses_variables_and_derived_stats` 对照两种结算的完整结果和回放。

同一入场实例的自然弱点输入固定。分步观测保留未提供自然弱点时的空值。已提供输入时，仅在附加弱点集合改变后重建该单位的三份集合。回放用七位掩码比较附加弱点，状态到期时按实例合并同批记录。先输出该批全部到期记录，再按单位顺序输出附加集合有变化的弱点数。[弱点回归](../../../core/battle/tests/combat/weakness_attachments.rs)覆盖多来源重合、自然与附加重合、同一回合换成等量的其他元素，以及自然弱点未知和已知为空。

在仓库根目录运行下列命令。两项基准分别预热，单线程计时，每项取七轮单场平均耗时的中位数，单位为微秒。计时包含初始化和结算，排除场景构造、解析和预热。

```powershell
cargo run --locked --release -p battle-core --features diagnostics --example audit_interactions
cargo run --locked --release -p battle-core --features diagnostics --example benchmark_auto
```

`benchmark_auto` 的单挑、多波次、那刻夏每轮分别运行 600、120、20 场。默认自动战斗关闭回放，种子从 0 开始递增。`team-waves-128-idle` 在多波次场景加入 128 条灼烧前监听器，场景中没有灼烧，便于测量未触发监听器的开销。

多波次、那刻夏的 `-policy` 组用外部策略接口读取完整观测并选择首个合法操作，`-trace` 组记录自动战斗的逐事件回放。`-batch` 组以主种子 0 调用批量评估，按场数折算平均耗时。各组使用相同的每轮场数。批量评估独立派生每场种子，比较版本时应使用同名组。

批量评估在每场结束时直接读胜负、终止条件、行动数、波次和 AV 摘要。单场自动战斗按同一份摘要生成完整结果。分步会话首次返回结束结果时生成快照并保留，重复读取沿用这份结果和回放。用 [批量测试](../../../core/battle/tests/diagnostics/batch.rs) 核对复活罚时、补位、换波和行动上限下的每一项摘要，用 [分步测试](../../../core/battle/tests/session/stepping.rs) 核对取消后重复读取的完整记录。

`automatic_matches_observed_choices_and_trace_for_fixed_seeds` 用这三个场景的种子 0 到 31 核对自动选招和外部策略的完整回放，并比较关闭回放后的结算结果。

## 1. 验证体系架构

战斗模块的正确性由多层次测试套件共同保障：

```mermaid
flowchart TD
    subgraph RustUnit["Rust 核心测试 (core/battle/tests/)"]
        Formula["手算与参考公式验证 (math, reference_math)"]
        StateTests["时序与生命周期测试 (session, runtime_control)"]
        QueueTests["队列与结算边界测试 (queue_deadline, full_battle)"]
        BatchTests["批次蒙特卡洛与种子测试 (batch)"]
    end

    subgraph ToolTests["工具与配置测试 (core/battle/tools/tests/)"]
        RawConfig["Raw Config 技能编译器解析测试"]
        RuntimeLowering["运行时效果与弱点生成测试"]
    end

    subgraph Determinism["确定性与精度保障"]
        FloatRoundtrip["浮点序列化往返精度 (float_roundtrip)"]
        SeedIsolation["按用途隔离随机流"]
        ReplayBit["固定种子的结果与事件顺序"]
    end

    Formula --> Determinism
    StateTests --> Determinism
    QueueTests --> Determinism
    BatchTests --> Determinism
```

### 反击、连携和终结技的组合回放

在仓库根目录运行 `cargo test --offline --locked -p battle-core --features diagnostics --test battle diagnostics::linked_counter`。两项[组合回归](../../../core/battle/tests/diagnostics/linked_counter.rs)分别核对八笔终结技前的伤害、专属资源三次入账与一次支付，以及少半点时的操作拒绝和跳过插入后的战果。手动复现命令见[评估记录](model-evaluation.md#复现)。

### 测试用例分布

集成测试共用 [`tests/battle.rs`](../../../core/battle/tests/battle.rs) 入口和 `tests/common.rs` 构造方法。按伤害与韧性（`combat`）、行动时序（`timeline`）、效果与事件（`effects`）、货币战争（`currency_wars`）、会话与决策（`session`）、诊断与回放（`diagnostics`）分组。新增文件时，在对应的组入口声明模块。依赖诊断的模块在声明处标记 `#[cfg(feature = "diagnostics")]`。

从仓库根目录运行 `cargo test --locked -p battle-core --features diagnostics --test battle currency_wars::` 可验证货币战争组。去掉末尾的筛选条件可运行所有集成测试。

| 测试目录 / 文件 | 覆盖范围与验证要点 |
| --- | --- |
| `tests/combat/reference_math.rs` | 用 18 组参考值核对直接伤害乘区。 |
| `tests/session/stepping.rs` | 核对暂停期间重复读取、拒绝过期 ID 和非法操作、终结技扣能、取消及回合收尾顺序。 |
| `tests/session/extra_turn.rs`、`boundary_cases.rs` | 检查额外回合收尾、同刻插入、复活罚时、补位和动作上限。 |
| `tests/session/assist.rs`、`segmented_turn.rs` | 核对助战付款、选招权、多段目标和一次攻击的完成事件。 |
| `tests/session/charge_sequence.rs`、`enhancement.rs` | 核对蓄力、强化切换、取消和内置策略与外部首项策略的差异。 |
| `tests/effects/attributes.rs` | 核对复活、保命、治疗与直接恢复生命后的速度和剩余距离。 |
| `tests/timeline/queue_deadline.rs` | 覆盖有限敌人队列与轮次耗尽边界：动作彻底完成后补位、超时快照保全、同刻 Cycle 结算次序。 |
| `tests/timeline/enemy_spawn_delay.rs` | Covers assembly, delay before wave effects, strict birth-order replay for waves and queue refill, revival, and independent seeded streams. |
| `tests/session/runtime_control.rs`、`tests/effects/dynamic_scopes.rs` | 核对条件分支、循环次数上限、动作内目标绑定和调用帧变量隔离。 |
| `tests/currency_wars/speed.rs` | 皮靴与螺旋桨前后台联动、同动作跨档与退档、跨来源移除、保留行动距离、到期、快照与实时转化、插入动作及召唤物隔离。 |
| `tests/effects/event_context/resources.rs` | 固定和常规回能、受益者倍率、费用预扣、战技点上下限和阵营隔离、行动值回能排除复活罚时。另查专属终结技资源与外部回能隔离、两个选招窗口的扣费回放和出队余额不足。 |
| `tests/effects/event_context/shields.rs` | 同编号跨来源计时、单层上限和覆盖策略、破盾顺序、开场盾、到期与破盾事件。 |
| `tests/effects/event_context/health.rs` | 按目标当前生命和上限耗血、保底与归零、护盾和减伤、按实付量治疗、满血与部分溢出、嵌套事件、与受击共享限次、非法负值。 |
| `tests/effects/event_context.rs` | 暴击与幸运一击、过量伤害与盾、群攻嵌套命中、复活与击杀归属、多段受击、动作和自然回合限次、缺失伤害上下文。另测低血量阈值、归零回满、队友保命、复活罚时、嵌套扣血、全额吸收和开场扣血。 |
| [保命下限](../../../core/battle/tests/effects/event_context/prevention.rs) | 对照固定点数、比例、可回复上限、诊断事件和非法输入。用[遐蝶后台天赋](model-evaluation.md#遐蝶的后台保命)核对三档新蕊消耗、群攻保护顺序和复活次数。 |
| `tests/timeline/memosprites.rs` 和 [忆灵用例](../../../core/battle/tests/timeline/memosprites/) | 用合成数值核对各忆灵的比例、快照与动态读数。覆盖入退场、换波、重召、生命截断、行动进度、常规属性、七元素和货币战争专属倍率。另测入退场事件归属、同名实例隔离、双向追击与非法请求。[状态传递](../../../core/battle/tests/timeline/memosprites/status_links.rs)检查双向隔离、寿命和重召。[弹射联动](../../../core/battle/tests/timeline/memosprites/linked_hits.rs)检查首段击杀收回、致命伤和即时复活对下一段的影响。 |
| [连携攻击](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)与[中途中断](../../../core/battle/tests/timeline/memosprites/joint_attack/interruptions.rs) | 检查一次付费、两份命中名单、共享施放者的生命上限、双方独立增伤、击杀与反击。严格回放核对控制、退场、重召、失效主目标和嵌套回调后的随机抽取。 |
| [攻击实例](../../../core/battle/tests/timeline/attack_instances.rs)与[伤害结算](../../../core/battle/tests/effects/damage_resolved.rs) | 核对一次施放多次攻击、群攻与弹射的段号、累计命中数和去重人数，验证嵌套恢复、旧标记收尾、破盾顺序、独立击破与主动耗血的区别。 |
| [队友追击](../../../core/battle/tests/effects/ally_follow_up.rs)和[本人反击](../../../core/battle/tests/effects/attack_reactions.rs) | 核对队友弹射的原主目标、群攻无主目标、死亡和禁选后的重选、取消时的随机记录与费用、本人回合重置、传统召唤物来源、反击去重和终结技优先级。 |
| [弹射分段](../../../core/battle/tests/effects/bounce.rs) | 用合成场景核对主目标、逐段随机回放、击杀后重选、按实例衰减、候选耗尽与非法参数。 |
| [逐目标参数](../../../core/battle/tests/effects/target_parameters.rs) | 按命中时生命、主副目标、距离与段数计算伤害，核对重复选人、嵌套恢复、治疗、层数、削韧、非法上下文及固定参数等价性。 |
| `tests/effects/attributes.rs` | 同源击破特攻分别计入增伤和治疗、基本区与额外区、跨单位实时与快照、叠层、移除、到期和循环依赖。 |
| `tests/effects/property_modifiers.rs` | 覆盖状态（Modifier）生命周期：叠层上限、按来源独立叠加、回合到期扣减、即时监听修改后续同 Action 命中数值。 |
| `tests/diagnostics/batch.rs` | 核对种子派生参考值、逐场复现、已完成场次的胜负统计、取消与 95% Wilson 区间。 |
| `tools/tests/` | 核对开发用原始配置转换、表达式解析、效果和弱点转换及那刻夏场景构建。 |

---

## 2. 确定性与回归原则

固定场景、种子与操作序列后，可按以下规则核对模拟结果：

1. **按用途隔离随机流**
   - 每场从同一种子派生目标、暴击、效果概率和元素随机流。记者拍照、幸运一击和敌人入场延迟按配置启用各自的随机流，见[初始化代码](../../../core/battle/src/engine/state.rs)。
   - 各类抽样各自推进随机流。同一流上的抽样次数仍取决于实际执行路径。
2. **64 位种子无损传输**：
   - 随机种子在 Rust 内部为 `u64`。
   - 在 JSON 格式中序列化为十进制字符串（如 `"18446744073709551615"`），防止外部语言或前端运行时解析为 JavaScript Number 时发生精度截断。
3. **浮点往返序列化一致性**：
   - 开发 JSON 使用 `serde_json` 的 `float_roundtrip` 特性。场景指纹基于解析后重新序列化的完整 JSON，包含开发元数据。
4. **单局与批次对齐**：
   - 用批次摘要里的派生种子重新运行同一场景，可比对完成场次的胜负、终止原因、AV 和动作数。逐事件回放由单局 `simulate` 输出。

---

## 3. 本地验证执行方式

### 3.1 核心 Rust 测试与代码质量检查

在仓库根目录下运行：

```powershell
# 1. 运行默认构建的核心流程测试
cargo test -p battle-core --locked

# 2. 运行含 diagnostics 的战斗测试
cargo test -p battle-core --all-features --locked

# 3. 执行严格静态代码检查（禁止任何 Warning）
cargo clippy -p battle-core --all-targets --all-features --locked -- -D warnings

# 4. 检查代码格式
cargo fmt --all -- --check
```

### 3.2 Python 配置与工具测试

在 `core/battle/` 目录下运行：

```powershell
python -m unittest discover -s tools/tests -t . -p "test_*.py"
```

The 4.7 S2 Welt basic attack was checked against the fixed configuration snapshot
`dad9155eb00fdeda31fb8456507c53590d49071f`. Save the [base ability][welt-base],
[S2 ability][welt-s2] and [camera ability][welt-camera] in a local folder. From
`core/battle`, create `full-entry-request.json` with those paths in `ability_files`,
`entry` set to `Avatar_Advanced_Welt_00_Skill01_Phase01`,
`bindings` set to `{"-1126825319":0.9,"1659254037":30}`, `active_points` set to
`[]` and `hit_energy` set to `0`. These are explicit fixture values. Copy the
request to `hit-phase-request.json` and change only `entry` to
`Avatar_Advanced_Welt_00_Skill01_Phase02`.

[welt-base]: https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Advanced/Avatar_Advanced_Welt_00_Ability.json
[welt-s2]: https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/GridFight/4.7/Avatar_GridFight_S2_Welt_00_Ability.json
[welt-camera]: https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Camera/Advanced/Avatar_Advanced_Welt_00_Camera.json

```powershell
python -m tools.raw_config ./full-entry-request.json ./full-entry-report.json
python -m tools.raw_config ./hit-phase-request.json ./hit-phase-report.json
```

For the inspected basic attack, the two reports have equal `effects`. The
full-entry report also records the camera and hit-phase references in
`operations`. Animation waits can use a target alias or a `TargetFetchCaster`
object with only its type field. The compiler validates those waits,
`LookAt.Duration`, and visual `TriggerEffect` with `SkillPointEntity` and
`ForceSimulateImmediately: false` without emitting battle effects or advancing
action value. A missing ability or an unknown field inside the
referenced camera payload returns exit code 2 and a source pointer. The
synthetic Python test exercises both failures without requiring game files.

The compile request and source ability JSON reject duplicate fields and nonzero
float literals that would round to zero. Diagnostic paths identify the input
field before lowering.

Set `hit_energy` in the compile request to the resolved receiving-side energy
amount before the attack's `SPHitRatio` is applied. An explicit `0` is a known
value, including when a fixture declares no recipient energy. Set it to
`null` when the amount is unknown. With an unknown amount, the compiler
accepts a resolved zero ratio and rejects any nonzero ratio at its source
pointer. Omitting `SPHitRatio` still uses the existing default ratio of 1.

### 3.3 示例场景对照与冒烟测试

使用内建的四个基础场景运行单局与批次模拟（需开启 `diagnostics` 特性），确认无 Panic 与非正常退出：

```powershell
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate core/battle/examples/duel.json 42
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate core/battle/examples/team-waves.json 42
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate core/battle/examples/revival-budget.json 42
cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- simulate core/battle/examples/anaxa-s2-full-battle.json 42

cargo run -p battle-core --features diagnostics --bin hcwa-battle --release --locked -- batch core/battle/examples/duel.json 100 42
```

### 固定操作回放

按[固定操作回放用法](usage.md#13-固定操作回放)用种子 `42` 分别运行换波和复活样例。`cli` 回归核对每步的实际操作、事件区间与同种子 `simulate` 的完整报告，并重跑比较结果。两份固定脚本选择与这些样例的默认策略一致。

| 样例 | 核对结果 |
| --- | --- |
| `team-waves` | 49 个决策点、18 个 Action。AV 约 272.73 时第一波清空，终结技先入队，推进时扣 60 能量，命中第二波的 `wave2_boss`。两波清场获胜，剩余约 954.55 AV。 |
| `revival-budget` | 13 个决策点、4 个 Action。两次死亡后各恢复到 100 HP 并扣 25 AV，罚时没有推进实际时钟。本场推进 300 AV，耗尽预算判负，剩余 0 AV。 |

两组均为合成场景。脚本核对换波后终结技的登记能量、实际扣能和首段伤害，以及两次复活的生命和罚时。将第一次复活的预期罚时改为 26 AV，诊断在第 4 步的事件 16 返回错误，报告实际为 25 AV。用真实战斗记录时，按操作核对执行者、目标、事件顺序和可见数值，再对照终局结算。

### 那刻夏 S2 样例

[`anaxa-s2-full-battle.json`](../../../core/battle/examples/anaxa-s2-full-battle.json) 在种子 42 下返回 `victory / enemies_defeated`。场上容量为 2，最终清空 6 名敌人，执行 36 个动作，消耗约 1083.33 AV，剩余约 1316.67 AV。样例诊断 `settlement.hp_after` 为 63。普通与额外战技合计施放 11 次，使用同一个战技 ID。

[元素回放用例](../../../core/battle/tests/diagnostics/recorded_random/elements.rs)另行预置那刻夏的计数与层数，限制为一次战技，按实际执行顺序提供 11 条随机结果。首段主目标已指定，第二段仅有一个未选目标，前两段均无选人记录。后续三段各记录一次抽取，五段各记录一次暴击。附伤依次记录命中名单改选、量子属性、暴击。预期五段风伤后对第二名敌人追加 309.582 点量子伤害。调换最后三条记录的顺序会在首个不匹配处报错。该用例使用人工输入。

### 开拓银轨开场事件

4.7 赛季 2 配置为中立战斗事件 `62603`，伤害计入我方，初始列车在首波向全体敌人登记插入。基础列车为五段 15% 和末段 25%，模板的命中类别为 `Insert`。 [首波配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/BattleEvent/GridFight/4.7/OriginAbility/GridFight_Origin_100502_StageAbility.json#L193-L274) · [六段效果与结束事件](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/BattleEvent/GridFight/4.7/OriginAbility/BattleEvent_GridFight_Origin_100502_01_Ability.json#L1131-L1245)

运行 `cargo test -p battle-core --features diagnostics --locked --test battle timeline::opening_battle_event::`。合成三目标样例把 18 笔命中结算为 AV 0 的一个动作，事件来源均为 `62603`。开场清空首波时在换波前清理待执行的开场请求，第二波顺序保持一次插入选择后进入正常回合。换波和补位后的合法操作均使用公开单位列表的执行者索引。回归还覆盖来源 ID 冲突、全灭判定以及普通直伤系数的对照。

样例验收事件身份、动作时序和配置接口。列车的绝对伤害仍需同场 `LevelBaseAttack`、原生 `ByBaseDamage` 乘区和有效目标面板。

### 七属性击破与削韧

运行 `cargo test --locked -p battle-core --features diagnostics elemental_break`。[合成场景](../../../core/battle/tests/combat/elemental_break.rs)取等级倍率 100、韧性上限 20、单位 10，首次击破基数为 100。角色在 50 AV 行动，敌人原定在 100 AV 行动。冻结使敌人在 125 AV 解冻，下一次行动在 175 AV。虚数击破特攻 100% 时，剩余距离由 5000 增至 13500，速度由 100 降至 90。

运行 `cargo test --locked -p battle-core --features diagnostics toughness_condition` 核对[实时击破条件](../../../core/battle/tests/combat/toughness_condition.rs)。合成样例手选第二名敌人，前六段交替使用两种招式，最后补一击。各段先结算直伤，随后削韧。前两段各削韧 10，第二段后击破。余下五段读到已击破。攻击收尾统计 1 次攻击、7 段、7 次命中、1 名目标，风击破另结 150。人工倍率用于区分分支，时序待实机核对。

其余用例检查群体逐目标削韧、实时植入与移除、无视弱点保留抗性、动作和状态效率加算、普通与精英的附带伤害、第二次伤害读取已恢复的韧性、纠缠叠层、控制免疫和驱散。旧虚数接口继续运行下节回归。

### 超击破

2026-12-14 按[结算设计与参考资料](design.md#超击破)验证。运行 `cargo test --offline --locked -p battle-core --all-features combat::super_break`，覆盖打空当段与后续段、多目标、七属性抗性、增益移除、叠层、击破易伤、回韧、护盾、复活、参数校验和旧 JSON 兼容。

另用图鉴快照 `encyclopedia-4.6.54-679438c4be1c` 的 `character_details` 条目 `characters-026`，读取乱破后台技能 `1317029901` 至 `1317029903` 的效率、击破特攻和转化倍率。令等级倍率为 100，削韧量和韧性单位均为 10，目标已击破，各防护乘区为 1，排除额外易伤。命令行模拟的一至三星伤害依次为 150、281.25、450，与手算和生命差值一致。这组数据验证转化公式，货币战争 4.7 的角色完整技能和实际伤害仍待核对。

### 普通虚数击破

赛季 2 所用的 4.7 公共解包配置在普通虚数击破模板中读取目标最大韧性。解码后的韧性与元素项为 `0.5 × (2 + 最大韧性 / StanceUnit) / 4`。本模块以 HSR_Nous 的击破公式为数值参考，应用击破来源的等级倍率和击破特攻，以及防御、抗性、穿透和易伤乘区。普通增伤、暴击、独立增伤、通用减伤及货币战争我方直接伤害系数在这条计算中均取中性值。 [4.7 普通虚数击破模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigGlobalTaskListTemplate/GlobalTaskListTemplate.json#L1350-L1431) · [HSR_Nous 固定版本规则](https://github.com/pzc2004/HSR_Nous/blob/00185ddc4d57039894caf19467f602e716329e40/src/hsr_nous/sim_schema/rulebook.yaml#L389-L395)

从仓库根目录运行 `cargo test -p battle-core --features diagnostics --locked --test battle combat::imaginary_break::`。基准用 80 级来源、100% 击破特攻、1000 目标防御、120 最大韧性和 10 韧性单位，击破伤害为 `6593.218275`。回归核对单次归零、多目标、护盾吸收、监听器导致的复活、缺少最大韧性和直接伤害乘区隔离。

护盾优先吸收沿用本引擎的结算约定。游戏中普通虚数击破与护盾、通用减伤及货币战争难度系数的关系待实机确认。虚数禁锢单独核对。4.7 货币战争 1-1 开战录像出现的三次 `231` 仍需确认伤害来源、目标有效面板和削韧时序。

## 4. 实机核对

当前验证覆盖人工场景和参考公式。那刻夏样例的资料版本、近似规则和覆盖范围见场景的 `provenance` 与 `mechanics.assumptions`，技能链、队列补位和轮次同刻顺序待按实机样本核对。

以一场连续录像为单位，记录游戏版本、赛季、关卡和难度。保留实际阵容、装备、战前有效面板、初始能量和战技点、各轮 AV、敌人入场顺序及操作序列。将击中、回能、追击、补位、复活罚时和终止时点与模拟事件逐项对照。节点结算按[项目验证计划](../../project/roadmap.md#战斗与节点结算核对)采样。
### 持续伤害与引爆

2026-12-14 核对图鉴快照 `encyclopedia-4.6.54-679438c4be1c` 的 `character_details` 条目 `characters-005`，卡芙卡后台技能 `1005029901` 描述了立即造成雷属性持续伤害、随后按倍率结算已有持续伤害两个步骤。该条目用于确定效果拆分。4.7 实机仍需核对原施加者归属、快照、引爆顺序、计时和击破类增幅。心控及其目标选择另行实现。

运行 `cargo test --offline --locked -p battle-core --all-features --test battle -- combat::`。多来源测试比较同名触电、叠层风化、不同属性抗性和连续引爆。混合灼烧用例中首次击破造成 200 点，技能与击破灼烧每次合计 110 点，两倍引爆后仍自然跳两次，总计 640 点。另测回调中新挂状态的寿命、复活中断、三种控制状态排除、无效参数及 JSON 读取。

### Fire Burn validation

The [4.7 S2 Guinaifen state definition](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/GridFight/4.7/Avatar_GridFight_S2_Guinaifen_00_Ability.json#L900-L1064)
specifies a snapshot source, a Fire damage-over-time hit on the holder in
`OnPhase1`, and expiry at `ModifierPhase1End`. The
[Oil callback](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Avatar_Guinaifen_00_Ability.json#L1722-L1845)
attempts Firekiss before incoming Burn damage.

`cargo test -p battle-core --features diagnostics --locked --test battle combat::burn_ticks::`
checks three recipient starts, the last tick before expiry, extra and
ultimate turns, pre-tick vulnerability from a separate source, and
elimination before action selection. It also checks independent same-ID
owners and sources, and new or replaced Burns created during a tick.
The first-source snapshot on refresh
follows the pinned [HSR_Nous simulation](https://github.com/pzc2004/HSR_Nous/blob/00185ddc4d57039894caf19467f602e716329e40/src/hsr_nous/sim/modifiers.py#L94-L111).
Native snapshot fields and refresh behavior, including the rank-2 coefficient
on reapplication, still need a controlled comparison. Application probability
and version-specific damage factors also require independent inputs.

## Natural enemy toughness recovery

The regression scenario breaks an enemy, resolves opening damage while it
is still broken, then restores its main gauge before its normal action.
The next direct hit uses the restored defense multiplier and can break the
enemy again. Separate cases cover a lethal Burn on the enemy, an opening
listener defeating the last ally, an extra turn and invalid gauges in
later waves. The last ally test checks immediate settlement with and
without gauge recovery enabled.

The 4.7 S2 node 1-4 recording shows damage, a weakness recovery prompt, then
the rain troupe's attack. This establishes the observed order for that
turn. The local test inputs use a 90-point gauge and a synthetic damage
effect. The original damage source, effective gauge value and recovery
order for other statuses still need independent confirmation.
[Recording at the troupe's turn](https://www.bilibili.com/video/BV1RB17zuEkL/?t=212)

## Reference attribution

The battle simulator uses [HSR_Nous at f8935dd](https://github.com/pzc2004/HSR_Nous/tree/f8935ddb407b297732fbd3c624d55897e3e648b9)
as a reference for damage, healing, and shield formulas and for action-value
scheduling. The [HSR_Nous MIT notice](../../../core/battle/HSR_NOUS_LICENSE)
is included alongside the battle core. Hyacimicon is licensed under
[GPL-3.0-only](../../../LICENSE).

### 后台反击

[前台受击回归](../../../core/battle/tests/effects/attack_reactions/front.rs)核对群攻、多次独立攻击、重复手动收尾、扣层与出队资格。诊断构建通过固定随机结果核对原攻击者失效后的重选和取消。运行 `cargo test --locked -p battle-core --features diagnostics --test battle attack_reactions::` 可同时核对原有的本人反击。

## Receiver event and source-bound counter

An owning `attack_finish` has a separate receiver list from the existing
attacker-side hit list. The receiver test uses two equally named units,
repeated hits, an empty finish, and a second attack segment. A queued
counter keeps the actual attacking instance even when another enemy has
lower HP. A same-ID replacement after that attacker's death is not hit.
The session test gives the defender two explicit energy gains from
separate effects, then submits an ultimate at the next insert decision.
It checks that the ultimate spends its energy first and the subsequent counter hits the original attacker.

For the fixed 4.7 Yunli slice, the sample uses the received attack's
`SPHitBase` and `SPHitRatio` in the hit and the talent's `ModifySPNew` in the
receiver event. The original talent passes the attacking enemy to its queued
counter. The simulator uses the project owner’s confirmed priority for inserted turns over follow-ups.
[Fixed source](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Avatar_Yunli_00_Ability.json#L3554-L3685)

## Temporary incoming damage reduction

The guard test compares a 20% active reduction with and without a 25%
assembled reduction. It then applies the same hit again after the counter
action removes guard. The counter only queues if guard was still present at
the receiver event. The bounds test evaluates the reducer during application
and rejects out-of-range results before any unit gains the modifier. It checks
both endpoints before the first action.

For the 4.7 comparison, Yunli's unlocked PointB2 adds a 20% reduction on
Blocking, and the enhanced counter's successful start removes Blocking.
Use an active modifier for the interval. Independent remaining-damage
factors follow the fixed HSR_Nous reference. The data and this sample
do not determine the native cross-source stacking rule.
[Blocking source](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Avatar_Yunli_00_Ability.json#L5885-L5925) ·
[Source removal](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Avatar/Avatar_Yunli_00_Ability.json#L1148-L1167) ·
[Reference factors](https://github.com/pzc2004/HSR_Nous/blob/00185ddc4d57039894caf19467f602e716329e40/src/hsr_nous/sim/pipeline.py#L284-L292)

## Death rattle order

The same session advances lethal damage, immediate revival, the defeated
unit's reaction, and elimination. Use the end of the complete lethal action
as the ordering check, including effects that occur after the lethal hit.
With a reserve opponent, the death rattle action finishes before the slot
refills. With no reserve, it can change the battle outcome before elimination
is evaluated. At a shared AV, use the event sequence to identify the order.

In the fixed 4.7 Currency Wars reporter example, the first reporter takes
a photo of Yunli after her enhanced counter completes and before the
security hound enters. The replay represents the observed A grade with a
fixed, unit-local diagnostic increase from 6 to 11 and a separate modifier
marker. Game damage, grade selection, team Punchline and Elation require
further comparison with the client.
[4.7 reporter configuration](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Monster/Monster_W5_Limao_00_Ability.json#L2194-L2312)

### Reporter mark and alternate target

The 4.7 reporter's hit listener replaces its own mark on eligible hits.
Avatar sources can be marked directly, while certain non-avatar sources
can attribute to their avatar creator. An unowned BattleEvent such as the
starskiff instead takes the hit-level random selection for its `Insert`
segment. The `TrueDamage` segment leaves the mark intact. In the
permanent-death callback, an absent living mark or the reporter's own
turn-opening phase can trigger a separate selection.
[Hit listener](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Monster/Monster_W5_Limao_00_Ability.json#L275-L555) ·
[Death rattle](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/Monster/Monster_W5_Limao_00_Ability.json#L2194-L2312)

The fixed first-star replay supplies a recorded mark target and an explicit
reward witness. Compare it with a nonlethal Fire hit followed by lethal
true damage. The second case retains the mark set by Fire and does not
consume an extra death-target draw. A dead mark and a death in the reporter's
own opening phase exercise the separate death-target draw. Neither a single
fixture target nor the assumed grade estimates the original game's random
choice frequencies.

## Starskiff action and damage split

The fleet fixture puts the assist and ordinary units on one axis and
compares the first attack with the later attack after the ledger clears.
For the split test, Fire defeats an opponent before the extra hit and
the remaining enemies receive equal shares. Matching controls change
only the source's fleet membership or the tier. Check complete action
counts, shield and HP, the absence of an assist selection, and the recorded
snapshot, hit categories and reset.

The 4.7 S2 stage config supplies the event `62606` and its own turn-opening
insertion. It listens to member or summon damage, snapshots the ledger,
selects live targets for the extra segment after Fire, and clears the ledger
after the finish. Native `OneHitDamage` accounting and the role of target
stats in `ByBaseDamage` still require client evidence. The test inputs make
the simulator's calculation explicit.
[Own-turn insertion](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/BattleEvent/GridFight/4.7/OriginAbility/GridFight_Origin_100102_StageAbility.json#L1854-L1928) ·
[Damage segments and reset](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/Config/ConfigAbility/BattleEvent/GridFight/4.7/OriginAbility/GridFight_Origin_100102_StageAbility.json#L2820-L2987)
