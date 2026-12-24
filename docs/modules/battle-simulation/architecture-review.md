# 战斗代码导航与架构审查

2026-12-14 以 `5085ae57` 为基线核对，以下入口已随重构更新。修改战斗机制时，先按下表找入口，再沿图检查会触发的回调。具体数值和时序见[战斗设计](design.md)，实现进度见[机制清单](mechanics-audit.md)。

## 改一项机制先看哪里

| 任务 | 从这里读起 | 需要一起检查的地方 | 定向测试 |
| --- | --- | --- | --- |
| 新增可选主目标 | [targets.rs](../../../core/battle/src/engine/operations/targets.rs) 的 `primary_candidates` 和 `has_bound_enemy_hit` | [formation.rs](../../../core/battle/src/engine/operations/formation.rs) 的 `selectable` 决定能否指定，`select_group` 处理范围与顺序。检查自动选择与手动绑定是否一致 | [手动主目标与回放](../../../core/battle/tests/session/manual_primary_target.rs) |
| 新增状态、叠层或刷新 | [modifiers.rs](../../../core/battle/src/mechanics/modifiers.rs) 的 `ModifierBook::apply` 与 `tick` | [status.rs](../../../core/battle/src/engine/effects/status.rs) 施加与移除，[control.rs](../../../core/battle/src/engine/effects/control.rs) 驱散，[events.rs](../../../core/battle/src/engine/effects/events.rs) 到期。变速还要检查 [sync_speeds](../../../core/battle/src/engine/attributes.rs) | [同名实例与补位](../../../core/battle/tests/interactions.rs) |
| 增加伤害乘区 | [damage.rs](../../../core/battle/src/engine/combat/damage.rs) 组装面板，[formula.rs](../../../core/battle/src/engine/combat/formula.rs) 计算单次伤害 | [货币战争倍率](../../../core/battle/src/engine/currency_wars/damage.rs) 按类型选择加成。区分施加时、每段开始和每次扣盾前读取的值 | [超击破快照](../../../core/battle/tests/combat/super_break.rs) |
| 调整引爆或自然跳伤 | [dots.rs](../../../core/battle/src/engine/combat/damage/dots.rs) 的 `resolve_dots` | [breaks.rs](../../../core/battle/src/engine/effects/breaks.rs) 的 `resolve_break_ticks` 负责击破附带状态。新挂、驱散、复活会改变剩余待结算项 | [引爆和寿命](../../../core/battle/tests/combat/dots.rs) |
| 调整耗血、治疗或保命 | [health.rs](../../../core/battle/src/engine/effects/health.rs) 的 `consume_hp`、`heal_targets` 与 `pay_hp` | [events.rs](../../../core/battle/src/engine/effects/events.rs) 的 `settle_hp_loss` 和 `resolve_death`。主动耗血与伤害分别产生损失，检查累计、零血回调和复活次数 | [生命属性](../../../core/battle/tests/effects/attributes/health.rs) |
| 调整行动优先级 | [session.rs](../../../core/battle/src/engine/session.rs) 的 `advance_inner` 和 `advance_boundary` | [scheduler.rs](../../../core/battle/src/engine/state/scheduler.rs) 的 `ready_request` 按窗口和优先级选请求。[requests.rs](../../../core/battle/src/engine/session/requests.rs) 处理出队和插入回合，[inserts.rs](../../../core/battle/src/engine/operations/inserts.rs) 复查并执行纯效果 | [暂停、取消和同刻顺序](../../../core/battle/tests/session/stepping.rs) |
| 调整自然回合 | [natural.rs](../../../core/battle/src/engine/session/natural.rs) 的 `start_axis` 与 `end_normal_turn` | [axis.rs](../../../core/battle/src/engine/timeline/axis.rs) 选出行动轴。回合开始事件和持续伤害可能触发亡语或换波 | [亡语与换波](../../../core/battle/tests/effects/death_rattle.rs)、[倒计时补位](../../../core/battle/tests/timeline/queue_deadline.rs) |
| 新增场上单位或行动轴 | [field.rs](../../../core/battle/src/engine/state/field.rs) 的 `enter_unit`、`retire_enemies` 和 `append_axis` | 分别核对场上索引、观察索引、队伍存活判定和[独立行动](../../../core/battle/src/engine/independent.rs)。传统召唤物用主人的单位和自己的轴 | [开场与补位](../../../core/battle/tests/timeline/opening_battle_event.rs)、[召唤物归属](../../../core/battle/tests/timeline/traditional_summons.rs) |

新增角色时按[图鉴顺序](characters.md)用 Rust 组合现有接口。确需新效果时，从 [Effect 枚举](../../../core/battle/src/model/action.rs) 和 [apply_effect_inner](../../../core/battle/src/engine/effects.rs) 开始。若效果接受手动选敌，同步检查 `has_bound_enemy_hit`。用一组固定输入比较自动选择、手动提交和回放结果。

## 运行时调用关系

箭头表示调用方向，省略中间辅助函数和部分条件分支。从会话入口沿箭头可看到监听器怎样再次执行效果。

```mermaid
flowchart LR
    S["会话 advance_inner"] --> G["advance_boundary"]
    S --> I["execute_request"]
    S --> O["start_axis"]
    S --> C["选招 execute_choice"]
    G --> Q["drain_death_rattles"]
    O --> Q
    Q --> A["行动 act → execute_action"]
    C --> A
    I --> A
    A --> E["apply_effects → apply_effect → apply_effect_inner"]
    E --> M["add_modifier / remove_modifier"]
    M --> N["ModifierBook::apply / remove"]
    E --> H["直伤 damage_hits"]
    E --> B["削韧 reduce_toughness"]
    E -->|引爆| D["resolve_dots"]
    O -->|自然回合| D
    O -->|自然回合| T["tick_breaks"]
    T --> K["resolve_break_ticks"]
    D -->|引爆击破状态| K
    D -->|技能持续伤害| R["resolve_hit"]
    H --> R
    B -->|已破韧| U["try_super_break"]
    B -->|首次击破| P["apply_damage"]
    K --> P
    U --> P
    R --> P
    P -->|调用方传递扣盾和损血结果| L["settle_hp_loss"]
    E -->|主动耗血| L
    L --> V["dispatch_event → run_listeners"]
    V -->|监听器效果| E
```

**沿图排查重复结算。** 先找谁持有本次目标和伤害来源，再看回调回来后是否仍是同一状态实例和同一次生命。比如在 `BeforeDotDamage` 中挂火并引爆，新灼烧可参加这次引爆，但自然跳伤列表已在回合开始时确定。若引爆也设置 `ticked`，新灼烧会少一次自然跳伤。[对应反例](../../../core/battle/tests/combat/dots.rs) 为 `detonating_inside_opening_listener_does_not_expire_unprocessed_dots`。

**保留两处执行约束。** `apply_effect` 管理递归深度、步数和变速同步。新增嵌套效果沿用该入口。`dispatch_event` 保存并恢复事件上下文，空监听路径仍更新次数限制的边界。把监听器改成延后处理会改变当前段的状态读取顺序。

## 为什么要跨文件确认

审查基线的 64 个 Rust 源文件中，25 个文件给 `State` 实现方法。`apply_effect_inner` 约 900 行，包含 42 个顶层效果分支。修改一个效果时，需要区分它自己的逻辑、分派器负责的执行约束和事件回调对共享状态的修改。

下表按重构前的文件统计直接出现的字段访问，包含读和写。统计范围是 `core/battle/src/engine/`，匹配 `self.字段` 和 `self.state.字段`，不追踪别名和间接调用。各行有重叠。

| 字段 | 文件数 | 重构时优先核对 |
| --- | ---: | --- |
| `units` | 25 | 区分运行时存储、在场单位和可选目标 |
| `axes` | 9 | 区分单位身份、行动轴和轴是否活跃 |
| `damage_attack_type` | 6 | 嵌套伤害返回后恢复外层类型 |
| `context_target`、`bound_target` | 各 4 | 区分监听器临时目标与技能绑定目标 |
| `field_units` | 3 | 另有记者和星槎两处换行访问。出入场和双方查询现已集中在 `FieldIndex` |

### 场上名单与历史下标

[FieldIndex](../../../core/battle/src/engine/state/field.rs) 管理场上名单、调度轴下标、终结技候选和队列槽位。按阵营选人用 `field.side(ally)`，按实例遍历双方用 `field.members()`。敌人名单在亡语和复活结算后更新，动作中仍需按规则检查存活和指定权限。策略操作的公开下标由 `observed_actor_index` 与 `runtime_actor_index` 转换，开场事件执行者保持隐藏。

例如初始友方 A、B 和敌人 X 的运行时下标为 0、1、2。内部测试再登记友方 M，历史存储顺序是 A、B、X、M，场上名单为 `[0, 1, 3, 2]`，友方边界从 2 变为 3。X 退场后同名敌人补位，场上名单变为 `[0, 1, 3, 4]`。A、B 和 M 的行动轴下标保持原值。

[动态忆灵](design.md#动态忆灵)通过 `enter_unit` 登记实例，按实例下标缓存货币战争倍率。`targets_allies` 按阵营与动作配置确定主目标，`allies_present` 仍按初始队员判断。收回时同步清理在场索引与待执行请求，亡语保留原实例下标。

## 重构进度

1. **场上索引已集中管理。** 入场与退场维护同一份名单，查询方只读。验证覆盖同名补位、换波和开场隐藏执行者。
2. **状态施加和移除已拆分。** `apply_effect` 负责预算检查和速度同步。`add_modifier` 每次施加只查一次状态规则，逐目标判定免疫与命中。最后一个目标接收原属性数组。`remove_modifier` 根据已移除实例刷新生命上限。[双来源用例](../../../core/battle/tests/effects/attributes/health.rs)逐步核对生命上限、速度和行动时间。
3. **自然回合和插入请求已分开。** `start_axis` 依次处理护盾计时、回合开始监听、技能跳伤、击破跳伤、寿命结算、亡语和全灭检查。冻结和行动权限检查通过后，普通单位才回韧和选招。插入期间保留行动轴和选招进度。`advance_boundary` 处理换波、同刻行动和插入窗口。

### 外部校验与内部执行

[会话提交](../../../core/battle/src/engine/session.rs)校验决策编号、合法操作和主目标。校验通过后按运行时下标直接执行，自动策略从同一份合法操作中取首项。行动轴由时间线选出，选招时复用刚检查过的行动权限。只有倒计时归零才扫描同刻到达的行动轴。

排队期间可能发生击杀、控制、换波或资源消耗。[插入请求](../../../core/battle/src/engine/session/requests.rs)出队时重新确认行动权限、绑定目标与费用。插入完成后重新生成自然回合选项，已结算的回合开始事件保持原记录。

### 复核入口

在仓库根目录运行以下定向测试。后入场友方的阵营、选人和行动轴另用 `cargo test --offline --locked -p battle-core --all-features --lib later_ally_joins` 验证。

```powershell
cargo test --offline --locked -p battle-core --all-features --test battle -- session::manual_primary_target timeline::opening_battle_event interactions:: combat::dots combat::super_break timeline::traditional_summons session::stepping effects::death_rattle effects::attributes::health currency_wars::speed timeline::queue_deadline
```

跨文件移动前后用同一场景与种子对照，计时条件见[性能基准](interaction-review.md)。新功能的实机验收见[机制清单](mechanics-audit.md)。
