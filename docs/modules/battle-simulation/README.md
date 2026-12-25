# 单场战斗

[`battle-core`](../../../core/battle/src/lib.rs) 接收明确的参战单位、波次、动作、效果和战斗参数。调用方提供随机种子。战斗返回胜负、停止原因、耗时和单位状态，节点收益与跨场资源由调用方处理。

## 规则与执行

[场景模型](../../../core/battle/src/model.rs)定义动作、监听器和联动接口。建场时通过 `Bindings` 读取规则，独立引擎使用[空规则集](../../../core/battle/src/empty.rs)。[战斗会话](../../../core/battle/src/engine/session.rs)按分支复制联动状态。

手写场景可直接提供[共享时刻与压轴规则](../../../core/battle/src/model/moment.rs)。指定队友的动作必须是施放者唯一的同名战技，并在 `ally_target_actions` 中登记。回放加载会拒绝依赖外部角色配置的场景。

## 从内容注册表生成场景（原型）

[装配接口](../../../core/battle/src/assembly.rs)提供角色与光锥的登记方法。具体定义由调用方传入，核心不含角色或光锥清单。直接手写 `Scenario` 的用法保持不变。

1. 用 `BattleCatalog::new(&characters, &cones)` 建立可复用的注册表。编号在各自类别内唯一。只测试光锥时可传空角色表。
2. 准备场景模板。面板已包含静态属性，站位和入场转化已确定。每位参战队员提供一份 `UnitBuild`，按实例 ID 匹配。仅占名册的单位不传。注册角色的动作表留空，手写队员保留原动作并提供本体编号和命途。
3. 调用 `catalog.builder(&template).unit(a).unit(b).build()?`。每次 `unit` 只收集一份配装，`build` 才执行校验和安装。已有切片可以直接调用 `catalog.assemble(&template, &builds)?`。按场景顺序生成全部角色动作，再按同样的顺序安装光锥。后台和命途不匹配的单位跳过动态被动。叠影超出 1 至 5 或编号未登记时返回错误，模板可直接重试。
4. 将返回的场景交给 `simulate` 或 `BattleSession`。注册表和安装函数不会写入场景。需要换装时使用原模板重新装配。

角色和光锥共用 `UnitSetup`。用 `variable` 返回的句柄构造表达式与效果，用 `register_modifier` 登记修饰定义。变量按持有者和来源隔离，修饰定义还包含实例 ID。监听器可以响应队友事件，但必须归属当前单位。当前原型仅覆盖局部状态，不处理跨来源互斥、角色完整养成或静态面板计算。

### 局部变量

角色和光锥的安装函数可以分别使用相同的声明。下面的代码生成一个读取表达式和一个写入效果，使用时把它们放进动作或监听器。

```rust
let count = setup.variable("count", 0.)?;
let current = count.read();
let reset = count.set(Expression::Constant { value: 0. });
```

第二个参数是初始值。同一来源内名字唯一，角色和光锥可以各自声明同名变量。引擎按每个持有者的安装顺序自动分配连续槽。场景保存来源、槽号和观测名称。战斗分支共享布局，分别保存数值。句柄只在本场及其分支内有效，读取时核对实例，跨单位表达式可用 `count.read_from(Target::ActionCaster)` 指定原持有者。

装配后可用 `instances.bound_variable(source, "count")` 查询句柄。字符串表达式、诊断回放和快照通过稳定名称访问相同的值，例如 `character/101/count` 和 `lc/201/count`。旧场景缺少布局时保留原有名称读取方式。

### 跨技能共享变量

单个变量可继续直接调用 `setup.variable`。多个技能共用字段时，在内容模块中用 [variables!](../../../core/battle/src/assembly/declarations.rs) 集中声明。宏生成普通 Rust 结构体，每个字段都是 `BoundVariable`。

```rust
use battle_core::assembly::variables;

variables! {
    pub Variables {
        count = 1.;
        recorded = 0.;
    }
}
```

[角色安装函数](../../../core/battle/tests/assembly/hero.rs)调用一次 `Variables::bind(setup)?`，将结果保存在 `Hero.vars`。[普攻](../../../core/battle/tests/assembly/hero/basic.rs)与[战技](../../../core/battle/tests/assembly/hero/skill.rs)分别通过 `self.vars.count.read()` 访问同一变量。固定初值必须是常量表达式，可通过 `Variables::DEFINITIONS` 在装配前枚举名称和初值。

[光锥](../../../core/battle/tests/assembly/cone.rs)可以在自己的模块中使用同名结构体，并把叠影等级和队伍人数作为安装参数。

```rust
variables! {
    pub Variables(rank: u8, allies: usize) {
        count = f64::from(rank) * allies as f64;
    }
}
```

调用 `Variables::bind(setup, rank, allies)?` 登记。两种形式都能通过 `Variables::NAMES` 列出所有观测名。带参数的初值可用 `Variables::definitions(rank, allies)` 预览。初值表达式应避免副作用。字段默认使用 Rust 标识符作为局部名。重命名时可写 `turns as "remaining" = 2.;` 保留旧观测名。绑定失败时安装函数应使用 `?` 返回错误，整次装配会丢弃未完成的场景。

[可执行示例](../../../core/battle/tests/assembly.rs)使用合成数值演示角色与光锥共用局部名、手写队员独立装备、失败重试和场景序列化往返。数据不对应实机技能。

```powershell
cargo test --locked -p battle-core --all-features assembly::
```

### 定义、固定实例与分支状态

| 生命周期 | 存放位置 | 维护内容 |
| --- | --- | --- |
| 可跨阵容复用的定义 | [BattleCatalog](../../../core/battle/src/assembly.rs) | 按类别和游戏编号登记一次。角色形态编号和本体编号可以不同。安装函数只在组装时调用。 |
| 本场共享的固定实例 | [Scenario::instances()](../../../core/battle/src/model/instances.rs) | 参战角色、已装备的光锥、持有者、叠影与开场被动资格。未生效的光锥也保留记录。 |
| 每个分支独立的状态 | [State 与 CombatUnit](../../../core/battle/src/engine/state.rs)、[ModifierBook](../../../core/battle/src/mechanics/modifiers.rs) | 战斗中更新动态变量、活动状态、快照、计时和剩余触发次数。初值来自场景。 |

角色表按参战顺序排列，跳过仅占名册的单位。光锥表只含已装备的行，按角色顺序排列。光锥通过 `owner: CharacterInstanceId` 指向持有者，每个持有者最多一件。实例编号只在本场及其分支间有效，与账号背包编号、场上单位下标和游戏定义编号分开。重新配装请使用原模板，禁止叠加装配，战斗中不换装。

两名角色装备同一光锥时，注册定义只有一条，光锥实例有两行。用 `instances.light_cones()` 遍历，或从角色编号调用 `instances.equipped(id)`。`InstanceSource` 表示登记规则的内容实例，与事件施放者和效果接收者区分。按来源和局部名查询 `variable_key` 得到持有者及变量键，查询 `modifier_id` 得到修饰器编号。键用于查询现有结果，不复制一份光锥计数。详细示例见 [forks_share_equipment_and_isolate_live_counts](../../../core/battle/tests/assembly.rs)。

[BattleSession::fork](../../../core/battle/src/engine/session.rs) 继续借用同一份场景。诊断格式随场景保存实例表，空表省略，旧场景可直接读取。建场检查实例归属、顺序、叠影及生效资格。加载已经展开的场景不重新运行内容回调，也不根据注册表校验具体版本的数值。

## 运行示例

在仓库根目录执行。下列场景都随代码提供。

```powershell
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- simulate core/battle/examples/duel.json 42
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- replay core/battle/examples/team-waves.json 42 core/battle/examples/team-waves-operations.json
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- batch core/battle/examples/duel.json 16 42
```

[单挑](../../../core/battle/examples/duel.json)适合检查伤害和行动顺序。[多波战斗](../../../core/battle/examples/team-waves.json)搭配[操作记录](../../../core/battle/examples/team-waves-operations.json)验证选招、目标和换波。批量示例用主种子 42 派生 16 个子种子。查看批次结果时同时检查完成数和未完成数。

## Rust 接口

| 用途 | 入口 | 使用约定 |
| --- | --- | --- |
| 组装输入 | [`Scenario` 和 `Mechanics`](../../../core/battle/src/model/scenario.rs) | 每个参战实例有独立 ID。调用方准备阵容、站位、面板、初始资源和[动作效果](../../../core/battle/src/model/action.rs) |
| 单场执行 | [`engine::simulate`](../../../core/battle/src/engine.rs) | 传入只读场景和种子。需要自定义策略时使用 `simulate_with_policy` |
| 外部决策 | [`BattleSession`](../../../core/battle/src/engine/session.rs) | 用 `advance` 推进到决策或结束。按[当前合法操作](../../../core/battle/src/decision.rs)提交决策编号、动作及可选主目标 |
| 比较两种操作 | [`BattleSession::fork`](../../../core/battle/src/engine/session.rs) | 在决策等待提交时复制会话。两边共享场景，各自推进队列、状态和随机流 |
| 批量评估 | [`batch::run_batch`](../../../core/battle/src/batch.rs) | 使用 `BatchRequest` 提供场数和主种子。调用方可请求取消 |
| 诊断与回放 | [`ScenarioFile`](../../../core/battle/src/diagnostics.rs) 和 [`replay`](../../../core/battle/src/diagnostics/replay.rs) | 启用 `diagnostics` 后读取 JSON、检查场景指纹并记录事件 |

当前工作区可以直接用手写场景验证战斗。角色注册、整队装配和整局接入分别在后续改动中提供。场景中出现的角色名可用作实例标识，技能来自场景给出的动作和效果。

## 自动战斗与外部策略

[`simulate`](../../../core/battle/src/engine.rs) 用[内置自动战斗](../../../core/battle/src/engine/automatic.rs)选择动作、默认主目标和分段技能。它从合法操作中按声明顺序和终结技优先级选招，再考虑状态、助战、变身与强化偏好。批量模拟直接读取当前战况，省去每次选招构造完整观测的开销。

外部策略通过 [`Policy`](../../../core/battle/src/decision.rs) 或分步会话接管可手动操作的单位。`decision::Automatic` 是取合法列表首项的外部策略，可用于对照。[强化普攻测试](../../../core/battle/tests/session/enhancement.rs)展示了内置策略跳过强化时，外部策略仍可选用强化的场景。

[会话](../../../core/battle/src/engine/session.rs)处理后台单位的控制权、插入顺序和已指定的强制行动。[操作规则](../../../core/battle/src/engine/operations.rs)检查权限、资源和合法目标，并执行提交的操作。省略主目标时沿用内置选人规则。

## 调度与场景输入

- [优先级表](../../../core/battle/src/model/priority.rs)区分事件、插入行动和插入能力。持续条件在结算边界复查，纯效果用 `Action::insert_effects` 登记。追击通过独立动作执行。
- `SuspendEnemyActions` 暂停敌方行动，`SuspendCycleCountdown` 暂停轮次。通过 `mechanics.currency_wars_revival` 安装复活倒计时，个人正罚时要求场景已安装倒计时。
- 传统召唤物直接配置 `speed`。状态随 `turn_ticks_on_actor` 指定的执行者计时，灼烧采用火属性持续伤害。弹射和盾量上限都接受表达式，固定值使用常量。

## 规则与验证

- [引擎](../../../core/battle/src/engine.rs)推进时间轴、选招、状态与事件。[共用机制](../../../core/battle/src/mechanics.rs)提供属性、表达式和效果计算。[共用规则](../rules/README.md)维护需要与运营一致的输入类型。
- 场景至少提供一波敌人，每波至少一个单位。启用有限队列时，把所有敌人按入场顺序放进同一波，用 `queue_capacity` 指定槽位数，最少一个。首波、换波和补位都遵循 `inactive_turns`。
- 补位触发的转阶段、亡语与再次补位在选招前结清。普通回合和额外回合没有合法操作时直接收尾。仅剩终结技时可放弃插入，插入后若恢复了战技点，可在本回合继续选招。自动策略与手动选招共用可用资源和主目标检查，示例见[会话边界测试](../../../core/battle/tests/session/boundary_cases.rs)。
- 额外回合开始后，若敌人换阶段仍沿用动作表，预选动作继续有效。预选和现场选招都能在 `SelectNextEnemy` 处重新选敌，整次施放共用一次付费和动作计数。换表或无法支付费用时取消这次施放，战斗仍在继续就完成回合收尾。额外回合打断普通选招时，仍保留结束前的终结技插入机会。先结算有执行权的终结技，再派发 `ExtraTurnEnd`。
- `SelectNextEnemy` 只列出当前可选的敌人，首段的友方选择和权重在这里结束。分组事件 `AfterAttack` 使用当前目标，完整攻击的 `AttackCompleted` 只触发一次，使用攻击开始时的主目标。手动结束最后一组后若只剩资源或状态效果，先派发完整攻击事件。循环和条件分支里仍有可能命中时，等这些分组执行完再收尾。附加伤害和削韧引发的伤害计入本次攻击。评分选敌沿用当前攻击，手动与自动选择共用收尾判断。参见[分段选敌测试](../../../core/battle/tests/session/segmented_turn.rs)。
- 结束监听引起的转阶段、亡语和补位先结清，再检查行动权限和剩余额度。最后一次额外回合动作仍能触发结束效果。普通回合提前达到动作上限时，保留当前动作完成后的快照。倒计时恰好归零时，先结清到期回合，已无额度的终结技不会推迟收尾。手动放弃插入后，同一窗口跳过已放弃的操作。收尾或补位时刚就绪的终结技仍可插入。新动作、换波或换轮会重新开放选择。参见[额外回合测试](../../../core/battle/tests/session/extra_turn.rs)。
- 复活罚时可能在回合中耗尽本轮行动值。倒计时优先时，先为已开始的回合派发结束事件，再结算轮次。开启 `unit_before_cycle` 时，同刻行动和插入优先，包括回合结束时刚攒满能量的终结技。变身额外回合在开场耗尽额度时照常收尾，单独计数的最后一击等下一轮有额度时再执行。回合开始后的首次选招和 `ContinueTurn` 续选都会启动新动作，已开始的分段施放沿用原动作额度。
- [助战](../../../core/battle/tests/session/assist.rs)先由登记者付费，再给交出行动的队员回能。回能监听能改变剩余资源，施放时用已支付的数额派发一次费用事件。每一段的控制权和回合类型跟随交出行动的队员。助战可按技能配置绑定友方主目标，最后一段结束后再结算返还行动。
- 急救执行效果，保留原有动作计数。若时间、动作数、轮次和波次均未变化，连续调度超过 10,000 次会返回错误。这项检查也覆盖同一次施放内的分段操作和反复切换的普攻强化档位。连续策略和分步会话在[切换档位](../../../core/battle/tests/session/enhancement.rs)后都能响应取消。下一档普攻必须可以在当前回合直接选择，才能使用强化。自动策略跳过某一档时，手动选招仍可进入该档。充能必须消耗剩余次数，释放必须减少蓄力值且不能增加剩余次数。整次施放计一个动作，见[蓄力与释放测试](../../../core/battle/tests/session/charge_sequence.rs)。
- 同一事件先比较优先级，同级按登记顺序执行。监听引发的事件当场结算，然后继续外层事件。状态的快照在施加时读取指定属性区。替换旧状态时，新值的表达式能读到旧状态，刷新时需要排除自身的效果应先移除旧状态。
- 复活、保命、治疗和直接恢复生命会刷新依赖存活或当前生命的速度。行动轴保留已走距离，剩余距离按新速度计算。参见[属性回归](../../../core/battle/tests/effects/attributes.rs)。
- 终结技资源按实例存入 `mechanics.resources`。固定费用用 `ResourceDefinition::paid`，不同的施放门槛和实付费用分别填 `threshold` 与 `cost`。同一实例重复声明余额会报错。
- 新机制先在[战斗测试](../../../core/battle/tests/battle.rs)中用可手算的单位复现。检查临界值、触发顺序、目标变化和分支独立性。涉及随机行为时记录场景、种子和操作序列。
- 伤害、治疗、护盾和行动值以 [HSR_Nous 的固定版本](https://github.com/pzc2004/HSR_Nous/tree/f8935ddb407b297732fbd3c624d55897e3e648b9)为参考。随模块保留 [MIT 许可声明](../../../core/battle/HSR_NOUS_LICENSE)。本项目使用 [GPL-3.0-only](../../../LICENSE)。

```powershell
cargo test --locked -p battle-core
cargo test --locked -p battle-core --all-features
cargo clippy --locked -p battle-core --all-targets --all-features -- -D warnings
```
