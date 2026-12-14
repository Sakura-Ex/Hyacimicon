# 战斗代码导航与架构审查

2026-12-14 在 `5085ae57` 核对。修改战斗机制时，先按下表找入口，再沿图检查会触发的回调。具体数值和时序见[战斗设计](design.md)，实现进度见[机制清单](mechanics-audit.md)。

## 改一项机制先看哪里

| 任务 | 从这里读起 | 需要一起检查的地方 | 定向测试 |
| --- | --- | --- | --- |
| 新增可选主目标 | [targets.rs](../../../core/battle/src/engine/operations/targets.rs) 的 `primary_candidates` 和 `has_bound_enemy_hit` | [formation.rs](../../../core/battle/src/engine/operations/formation.rs) 的 `selectable` 决定能否指定，`select_group` 处理范围与顺序。检查自动选择与手动绑定是否一致 | [手动主目标与回放](../../../core/battle/tests/session/manual_primary_target.rs) |
| 新增状态、叠层或刷新 | [modifiers.rs](../../../core/battle/src/mechanics/modifiers.rs) 的 `ModifierBook::apply` 与 `tick` | [effects.rs](../../../core/battle/src/engine/effects.rs) 施加与移除，[control.rs](../../../core/battle/src/engine/effects/control.rs) 驱散，[events.rs](../../../core/battle/src/engine/effects/events.rs) 到期。变速还要检查 [sync_speeds](../../../core/battle/src/engine/attributes.rs) | [同名实例与补位](../../../core/battle/tests/interactions.rs) |
| 增加伤害乘区 | [damage.rs](../../../core/battle/src/engine/combat/damage.rs) 组装面板，[formula.rs](../../../core/battle/src/engine/combat/formula.rs) 计算单次伤害 | [货币战争倍率](../../../core/battle/src/engine/currency_wars/damage.rs) 按类型选择加成。区分施加时、每段开始和每次扣盾前读取的值 | [超击破快照](../../../core/battle/tests/combat/super_break.rs) |
| 调整引爆或自然跳伤 | [dots.rs](../../../core/battle/src/engine/combat/damage/dots.rs) 的 `resolve_dots` | [breaks.rs](../../../core/battle/src/engine/effects/breaks.rs) 的 `resolve_break_ticks` 负责击破附带状态。新挂、驱散、复活会改变剩余待结算项 | [引爆和寿命](../../../core/battle/tests/combat/dots.rs) |
| 调整耗血、治疗或保命 | [health.rs](../../../core/battle/src/engine/effects/health.rs) 的 `consume_hp`、`heal_targets` 与 `pay_hp` | [events.rs](../../../core/battle/src/engine/effects/events.rs) 的 `settle_hp_loss` 和 `resolve_death`。主动耗血与伤害分别产生损失，检查累计、零血回调和复活次数 | [生命属性](../../../core/battle/tests/effects/attributes/health.rs) |
| 调整行动优先级 | [session.rs](../../../core/battle/src/engine/session.rs) 的 `advance_inner` 和 `execute_choice` | [state.rs](../../../core/battle/src/engine/state.rs) 的 `ready_request` 选插入请求，[axis.rs](../../../core/battle/src/engine/timeline/axis.rs) 的 `advance_to_next_axis` 推进时间 | [暂停、取消和同刻顺序](../../../core/battle/tests/session/stepping.rs) |
| 新增场上单位或行动轴 | [state.rs](../../../core/battle/src/engine/state.rs) 的 `spawn_enemy`、`retire_enemies` 和 `append_axis` | 分别核对场上索引、观察索引、队伍存活判定和[独立行动](../../../core/battle/src/engine/independent.rs)。传统召唤物用主人的单位和自己的轴 | [开场与补位](../../../core/battle/tests/timeline/opening_battle_event.rs)、[召唤物归属](../../../core/battle/tests/timeline/traditional_summons.rs) |

新增机制时先查[天赋模板](talent-templates.md)。已有效果可以组合时，在模板层表达触发条件和参数。确需新效果时，从 [Effect 枚举](../../../core/battle/src/model/action.rs) 和 [apply_effect_inner](../../../core/battle/src/engine/effects.rs) 开始。若效果接受手动选敌，同步检查 `has_bound_enemy_hit`。用一组固定输入比较自动选择、手动提交和回放结果。

## 运行时调用关系

箭头表示调用方向，省略中间辅助函数和部分条件分支。从会话入口沿箭头可看到监听器怎样再次执行效果。

```mermaid
flowchart LR
    S["会话 advance_inner / execute_choice"] --> A["行动 act → execute_action"]
    A --> E["apply_effects → apply_effect → apply_effect_inner"]
    E --> H["直伤 damage_hits"]
    E --> B["削韧 reduce_toughness"]
    E -->|引爆| D["resolve_dots"]
    S -->|自然回合| D
    S -->|自然回合| T["tick_breaks"]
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

当前 64 个 Rust 源文件中，25 个文件给 `State` 实现方法。`apply_effect_inner` 约 900 行，包含 42 个顶层效果分支。修改一个效果时，需要区分它自己的逻辑、分派器负责的执行约束和事件回调对共享状态的修改。

下面按文件统计直接出现的字段访问，包含读和写。统计范围是 `core/battle/src/engine/`，匹配 `self.字段` 和 `self.state.字段`，不追踪别名和间接调用。各行有重叠。

| 字段 | 文件数 | 重构时优先核对 |
| --- | ---: | --- |
| `units` | 25 | 区分运行时存储、在场单位和可选目标 |
| `axes` | 9 | 区分单位身份、行动轴和轴是否活跃 |
| `damage_attack_type` | 6 | 嵌套伤害返回后恢复外层类型 |
| `context_target`、`bound_target` | 各 4 | 区分监听器临时目标与技能绑定目标 |
| `field_units` | 3 | 维护出入场顺序，保证选人、到期与监听器遍历一致 |

### 忆灵入场前先处理阵营索引

目前 `units` 保存运行时实例，`field_units` 保存场上索引。开场事件可占运行时位置，`observed_actor_index` 和 `runtime_actor_index` 在公开操作与内部下标之间转换。另有 `field_axes` 管理行动轴。三份列表有不同用途。

假设我方 A、B 和敌人 X 的场上索引为 `[0, 1, 2]`。如果将新友方 M 直接追加，得到 `[0, 1, 2, 3]`。`field_side` 仍在初始人数 2 处分割，敌方切片变成 `[2, 3]`。普通站位下，`primary_candidates` 依赖切片完成阵营筛选，M 可能成为 A 的敌方目标。这是对拟新增入场方式的反例。当前[传统召唤物测试](../../../core/battle/tests/timeline/traditional_summons.rs)把名为 memosprite 的单位预先放进初始阵容，未覆盖动态入场。

## 建议的重构顺序

以下步骤均为计划。每步独立提交，保留现有场景、随机抽取顺序、回放和策略接口。

1. **先集中管理场上索引。** 在 `state` 下收拢场上索引的登记、退场和分队查询。让 `field_side` 使用运行时友方边界，保持友方在前、各方按入场顺序排列。运行时单位仍按追加顺序存储，保留公开索引转换。先用上述 A、B、X、M 的索引级测试验证分队，再测同名补位、换波和开场隐藏执行者。单独保留 `allies_present`、`targets_allies` 和货币战争面板的初始阵容语义。忆灵能否维持战斗、能否被指定和从谁继承属性，等规则确认后分别实现。
2. **把状态施加和移除从效果分派中提取出来。** 先迁移 `AddModifier` 和 `RemoveModifier`，保留 `apply_effect` 的预算检查和同步时点。用同名异源状态、驱散重挂、引爆中复活、动态速度和下一段超击破检查行为。其余分支按实际修改需要迁移。
3. **最后提取自然回合开始阶段。** 保持护盾计时、回合开始监听、技能跳伤、击破跳伤、寿命结算、亡语与全灭检查的顺序。冻结和行动权限检查通过后，普通单位才进入回韧和选择。保留会话层的暂停与取消处理。验收时对比自动与分步运行的动作、目标、事件顺序和终局结果。

### 复核入口

从仓库根目录运行本次审查的定向测试。基线通过 88 项，覆盖现有机制。新增动态入场仍需另加反例测试。

```powershell
cargo test --offline --locked -p battle-core --all-features --test battle -- session::manual_primary_target timeline::opening_battle_event interactions:: combat::dots combat::super_break timeline::traditional_summons session::stepping
```

跨文件移动前后用同一场景与种子对照，计时条件见[性能基准](interaction-review.md)。新功能的实机验收见[机制清单](mechanics-audit.md)。
