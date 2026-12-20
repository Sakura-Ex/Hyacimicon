# 角色开发与进度

## 开发顺序

按[角色图鉴顺序](skill-granularity.md)逐个实现。第一版按完整机制验收，逐项核对每个角色的形态、星级、前后台、技能、天赋、行迹、星魂、自动行为和操作权限。同一角色对应多个玩法 ID 时分别检查。

1. 在 [characters](../../../core/battle/src/characters/) 下用 Rust 编写角色。优先组合现有动作、效果、状态和事件。记录游戏版本、数据来源和验证状态。
2. 角色模块与 `engine` 平级，通过明确的接口读取信息、请求操作。由组装端校验并写入场景。运行时状态保持私有，生命结算、行动队列和随机选择由引擎维护。
3. 遇到无法正确表达的规则，先写一个能区分正确与错误结果的用例。已有功能缺少入口时补接口，缺少结算语义时再扩展引擎。回查此前受影响的角色，确认目标、时点和来源一致后再简化。
4. 每完成一个角色，更新下表。分别记录实现范围、回归结果、实机依据和待核对项。

## 开发记录

本次先迁移已有规则，图鉴开发顺序仍从 [001 星神★阿哈、002 翡翠](skill-granularity-01.md) 开始。

| 角色 | 实现范围 | 回归 | 实机依据和缺口 |
| --- | --- | --- | --- |
| 刃（部分） | 4.7 前台一至三星「此身未尽」「倏忽恩赐」 | [刃](../../../core/battle/tests/currency_wars/blade.rs)、[安装与隔离](../../../core/battle/tests/currency_wars/installation.rs)，迁移回归通过 | [规则与录像](design.md#刃的前台天赋)。耗血和充能顺序按录像推断，恰好扣至零待复测。常规技能、后台和自动行为另需实现 |

## 组装入口

[刃](../../../core/battle/src/characters/blade.rs)接收持有者 ID 和星级，返回追击动作、监听器、增伤状态、初始变量与转化参数。[组装端](../../../core/battle/src/model/currency_wars.rs)提供 `scene.add_blade_front_talents(owner, stars)?`，显式站位优先。调用前准备普通动作、生命上限和双方风属性面板。两种追击在耗血前占用本行动的充能次数，满充能追击在耗血后清空充能。

[词缀与状态](../../../core/battle/src/model/currency_wars/affix.rs)沿用 4.7 图鉴和[面板观察](design.md)。

| 入口 | 行为 |
| --- | --- |
| `scene.add_permanent_wound()?` | 组队后安装永久创伤（affixes-036）。先检查全队，再分别累计实际损血的 20%，按入场生命上限的 60% 封顶，降低可回复上限。 |
| `scene.register_life_drain()?` | 将返回效果放入敌方「玄气噬身」（202303005）命中后的效果列表。噬命按录像降低 30% 可回复上限，跨来源覆盖。 |
| `scene.register_restraint()?` | 将返回效果放入辅助机械臂「巨掌之间」（101401003）。主目标无法行动或被选中，击破施加者后解除对应拘束。 |

自定义状态用 `scene.register_status(id, definition, rule, target)?` 传入短名、`ModifierDefinition`、`StatusRule` 和目标。完整 ID 为 `cw/status/{id}`。基础概率可大于 1，固定概率范围为 0 至 1，省略概率时仍检查免疫。限时控制与免疫示例见[控制测试](../../../core/battle/tests/currency_wars/control.rs)。

## 验证与基准

在仓库根目录运行以下命令。

```powershell
cargo test --locked -p battle-core currency_wars
cargo run --release --locked -p battle-core --features diagnostics --example benchmark_talents
```

[刃的基准](../../../core/battle/examples/benchmark_talents.rs)按星级输出场景指纹、种子 0 至 127 的战果指纹、组装耗时与单场耗时。跨版本比较前先核对输入和战果。历史性能数据见[机制交互审查](interaction-review.md)。

本次迁移以 `b393fd06` 为对照。前台刃一至三星的合成场景指纹逐星级相同，三个星级各 128 场的战果指纹也一致。此项检查验证迁移前后的模拟结果，实机规则仍按上表单独核对。
