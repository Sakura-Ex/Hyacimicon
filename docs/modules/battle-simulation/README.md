# 单场战斗

[`battle-core`](../../../core/battle/src/lib.rs) 接收明确的参战单位、波次、动作、效果和战斗参数。调用方提供随机种子。战斗返回胜负、停止原因、耗时和单位状态，节点收益与跨场资源由调用方处理。

## 规则与执行

[场景模型](../../../core/battle/src/model.rs)定义动作、监听器和联动接口。建场时通过 `Bindings` 读取规则，关闭角色特性时使用[空规则集](../../../core/battle/src/empty.rs)。[战斗会话](../../../core/battle/src/engine/session.rs)按分支复制联动状态。

手写场景可直接提供[共享时刻与压轴规则](../../../core/battle/src/model/moment.rs)。指定队友的动作必须是施放者唯一的同名战技，并在 `ally_target_actions` 中登记。关闭角色特性时，回放加载会拒绝依赖外部角色配置的场景。

## 独立构建战斗核心

默认特性 `roster` 提供角色注册、整队组装和玩法角色。手写场景直接提供动作和效果，关闭默认特性即可单独构建战斗核心。作为依赖使用时设置 `default-features = false`。诊断和回放可单独开启，含角色专属配置的输入会被拒绝。

```powershell
cargo test --locked -p battle-core --no-default-features
cargo test --locked -p battle-core --no-default-features --features diagnostics
```

## 新增角色或规则

战斗保留一个 crate。调用方从 `battle_core::model` 读取场景类型，从 `battle_core::content` 导入角色与整队组装接口。[入口](../../../core/battle/src/lib.rs)按构建特性选用内置角色或空规则集。

- [content](../../../core/battle/src/content.rs) 管理整队组装、基础角色和玩法形态。角色在这里读取养成配置，生成动作、数值和规则。
- [model](../../../core/battle/src/model.rs) 定义核心所需的场景、结果和规则接口。建场时通过 `Bindings` 读取监听器并绑定联动实例。
- [engine](../../../core/battle/src/engine.rs) 处理战斗结算。联动的可变状态随战斗分支复制。内容通过回调读取战况和请求操作，不能直接操作引擎状态。

星神压轴的场景字段 `mechanics.finale` 保存解析后的 `FinaleRules`。回放会重新核对参演者、指定动作和联动主人。

[边界测试](../../../core/battle/tests/boundaries.rs)检查引用方向。独立验收时可在副本中移走 `src/content.rs` 和 `src/content/`，再执行上面的两条命令。

### 装配角色、光锥和遗器

在友方列表为空的场景上调用 `Scenario::install_units`。每位队员提供一份 [UnitDefinition](../../../core/battle/src/content/assembly/units.rs)，数组顺序就是阵容顺序。角色图鉴编号用于查表。装配自动按顺序给队友编号，`TeamBuild` 中的队友引用填 `UnitId(输入下标)`。手写敌人从 `UnitId(units.len())` 开始，按波次和波内顺序连续编号。

```rust
let mut clara = UnitDefinition::new(1107, stats);
clara.character.eidolons = 1;
clara.initial_energy = Some(0.);
scene.install_units(&[clara], TeamBuild::default(), UnitCatalog::default())?;
```

构造时默认满生命。初始能量为 `None` 时使用实际形态的入场值，`Some(0.)` 表示从零开始。账号层计算静态面板，汇总六个遗器槽位，只传激活的套装。三个可选条目最多容纳两套外圈二件套和一套位面饰品。外圈四件套只传一个四件条目，安装函数同时处理两个档位。

已有手写队友的场景用 `install_units_with_fixed_allies` 传入下标与定义的配对。指定位置使用定义中的面板和资源，其余队友保留手写规则。已有面板的手写场景可用 `install_lineup`。运营装备通过 `install_units_with_items` 按下标取出。

`UnitCatalog` 提供本场用到的光锥和套装规则。缺失或重复的编号会使整队装配回滚。装配先完成全队角色安装，再按最终友方下标逐人处理。每人先安装光锥，再按套装编号升序安装遗器，然后处理下一人。全队装配完成后绑定队伍联动。前台光锥按角色实际命途激活，后台光锥按后台规则激活。静态面板保留调用方传入的数值。

旧版已装配的非空阵容若缺少 `mechanics.characters.units`，请从原始阵容和未装配的场景模板重新装配，再导出诊断场景。回放按最终下标检查队员数量和身份。未装配的手写场景可以省略该字段。

`Scenario::unit_definition(i)` 用最终友方下标查询完整定义，角色编号取实际生效形态。手写队友和未参战成员保留下标，查询返回空。战斗效果通过 [UnitSetup](../../../core/battle/src/content/assembly/unit_setup.rs) 登记，修饰器按下标和来源区分，变量按持有者和来源区分。复活时给队伍加速用 `add_speed_aura`，确保速度快照取得加速后的值。参见[整队测试](../../../core/battle/tests/units.rs)。

开启 `diagnostics` 时，角色、光锥和套装注册项提供 `name`。装配后的场景在 `mechanics.characters.names` 中按队员标识保存展示名，套装名称与排序后的套装条目一一对应。运行时按原有编号和规则执行，展示名不参与匹配。

### 声明装配变量

[`variables!`](../../../core/battle/src/variables.rs) 把初值和名称集中声明，装配时用 `bind` 取得字段句柄。安装上下文通过 `VariableRegistrar` 检查名称冲突，为每个持有者分别分配 `VariableId`。同一持有者的不同来源共用编号空间，两个持有者可以分别使用 0 号槽。多字段绑定中途失败时由外层装配事务回滚。

```rust
use battle_core::{model::Mechanics, variables};

variables! {
    Fields {
        stacks = 0.;
        limit = 3.;
    }
}

let mut rules = Mechanics::default();
let fields = Fields::bind(&mut rules.variables_for("actor")).unwrap();
let effect = fields.stacks.set(fields.limit.read());
```

`read()` 与 `read_or()` 按当前求值单位的编号读取，`set()` 写入施放者自身。不要拿一个持有者的编号指代另一个持有者的同名字段。已登记的空槽可用 `read_or()` 指定默认值，未登记的编号会报错。字段默认使用 Rust 标识符，显式命名可写 `count as "stacks" = 0.;`。

### 怎样选择变量标识

| 使用场景 | 标识与访问方式 |
| --- | --- |
| 只在一次能力或任务模板调用中使用 | 用 `VariableId` 标记当前帧内的槽位。同号槽在内外层调用中相互独立。 |
| 本人已登记的固定字段 | 通过字段的 `read()`、`read_or()` 和 `set()` 直接读写。对其他单位施加效果时，先确认表达式的求值单位。 |
| 终结技余额和纯计时条剩余行动值 | 分别在建场和创建计时条时绑定持有者内的数值槽。局部写入和共享字段写入遵循相同的限幅与占用检查。 |
| 参演者计数器 | 建场时绑定为 `ResourceId`，写入时保留资源奖励与续时规则。 |
| 目标随战斗变化、动态添加字段或从结果读取 | 用 `ValueKey` 在实际持有者的布局中定位字段。计时条重设和到期监听也用它识别同一来源。 |

`ValueKey` 从完整声明名生成。开启 `diagnostics` 后保留原名，供追踪和回放使用。持有者内部追加的运行时槽按各自的写入顺序分配，清除只移除数值，分支各自追加字段。外部禁止猜测运行时槽号。

### 接收者和字段检查

`SetDynamicValue` 在每个接收者身上求值。例如甲给乙写入标记时，右侧的本地读取使用乙的布局。若需要甲的充能，应显式指定读取目标，或先在甲的求值环境中保存快照。

开启 `diagnostics` 时，`VariableKey` 和 `variables!` 生成的持久变量句柄携带登记名的 96 位摘要。引擎先核对槽号和字段身份，再读取、使用缺省值或写入。甲乙的 0 号槽分别登记为充能和层数时，错用甲的句柄会报错。同名同槽的变身可以复用句柄。显式构造的 `VariableId::new` 没有字段身份，临时帧按编号独立寻址。关闭诊断时编号仍为 `u16`。

### 写入与清除

战斗中的数值变更由[写入入口](../../../core/battle/src/engine/state/dynamic/mutation.rs)检查。普通效果、助战、连击和时刻奖励按接收者的规则更新。终结技余额按实际持有者的上限限幅，活动纯计时条的余量由时间轴维护。变身归队交还已经结算的值，限幅并按需刷新面板，避免重复发放资源奖励或延长增益。

`Battle::clear` 用于消费普通标记，调用方用 `?` 传递错误。重复清除同一标记成功，清除后读取可使用缺省值。清除终结技余额、参演者绑定资源或活动纯计时条会返回错误并保留原值。需要取消计时条时，用 `SetTimer` 将余量设为零。

## 运行示例

在仓库根目录执行。下列场景都随代码提供。

```powershell
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- simulate core/battle/examples/duel.json 42
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- replay core/battle/examples/team-waves.json 42 core/battle/examples/team-waves-operations.json
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- batch core/battle/examples/duel.json 16 42
```

[单挑](../../../core/battle/examples/duel.json)适合检查伤害和行动顺序。[多波战斗](../../../core/battle/examples/team-waves.json)搭配[操作记录](../../../core/battle/examples/team-waves-operations.json)验证选招、目标和换波。批量示例用主种子 42 派生 16 个子种子。查看批次结果时同时检查完成数和未完成数。[那刻夏样例](anaxa-scenario.md)演示排队补位、弹射选敌和额外施放。

## Rust 接口

| 用途 | 入口 | 使用约定 |
| --- | --- | --- |
| 组装输入 | [`Scenario` 和 `Mechanics`](../../../core/battle/src/model/scenario.rs) | 每个参战实例有独立 ID。调用方准备阵容、站位、面板、初始资源和[动作效果](../../../core/battle/src/model/action.rs) |
| 单场执行 | [`engine::simulate`](../../../core/battle/src/engine.rs) | 传入只读场景和种子。需要自定义策略时使用 `simulate_with_policy` |
| 外部决策 | [`BattleSession`](../../../core/battle/src/engine/session.rs) | 用 `advance` 推进到决策或结束。按[当前合法操作](../../../core/battle/src/decision.rs)提交决策编号、动作及可选主目标 |
| 比较两种操作 | [`BattleSession::fork`](../../../core/battle/src/engine/session.rs) | 在决策等待提交时复制会话。两边共享场景，各自推进队列、状态和随机流 |
| 批量评估 | [`batch::run_batch`](../../../core/battle/src/batch.rs) | 使用 `BatchRequest` 提供场数和主种子。调用方可请求取消 |
| 诊断与回放 | [`ScenarioFile`](../../../core/battle/src/diagnostics.rs) 和 [`replay`](../../../core/battle/src/diagnostics/replay.rs) | 启用 `diagnostics` 后读取 JSON、检查场景指纹并记录事件 |

手写场景使用显式动作和效果。使用图鉴中的角色时，先按[角色开发与进度](characters.md)选择形态、配置养成和组装阵容。两种场景共用同一套战斗入口。运营棋子跨战持久化。整局层在每场战斗装配时重新建立对应关系。

### 实例号与操作位置

[身份绑定与验证](unit-id-migration.md)说明单位、技能和修饰器编号的作用域及回放检查。

[`UnitId`](../../../core/battle/src/model/unit.rs) 在一场战斗内标识一个具体实例。手写场景从零依次编号，顺序为友方、全部波次的敌人、忆灵和按主人排序的变身实体。转阶段、复活、暂离再归队都沿用原编号。另一只同模板敌人、退场后重召的忆灵各有自己的编号。

组装前用 `Scenario::replace_planned_enemies` 依次处理各波敌人。替换保留原位置的编号和计分权重，移除原敌人的专属规则与关联监听。组装后敌人仍沿用输入时的实例号。

例如一名队员对两波各一名敌人，三者编号依次为 0、1、2。队员的忆灵预留 3 号。若第一波就召唤，公开单位列表依次为 0、1、3，此时 `Operation.actor == 2` 对应 `observation.units[2].id == UnitId(3)`。第二波出场后 2 号追加在列表末尾。按 ID 取战果时用 `result.units.iter().find(|unit| unit.id == id)`。

`legal_primary_targets` 按当前可选目标的在场顺序返回 `Vec<UnitId>`。`submit_targeted` 接收其中一个实例号。策略需要最低血量或特定站位时，应读取对应单位的观测值再决定。诊断 JSON 中单位身份用整数，独立轴用名字，计时条用 `{"owner": 0, "key": "countdown"}`。示例见[队伍换波](../../../core/battle/examples/team-waves.json)和[配套操作](../../../core/battle/examples/team-waves-operations.json)。

新增运行时逻辑时，先看调用方是否已有编号。下表列出从名称进入引擎的位置和绑定后的用法。

| 对象 | 名称入口 | 已绑定时 |
| --- | --- | --- |
| 动作 | `ActionTable::named`、`find` | 用当前表的 `ActionId` 调用 `get`，遍历用 `entries`。换表后重新绑定 |
| 状态 | `ModifierIndex::resolve`、`required`、`known` | 用 `ModifierId` 索引条目或查询状态簿。按元素取击破编号用 `break_id` |
| 监听事件 | `EventNames::bind`、`lookup` | 比较本场 `EventNameId`，同名事件可来自不同单位 |
| 变量 | `VariableRegistrar::variable` | 用持有者自己的 `VariableId` 或 `BoundVariable` 读写 |
| 传统召唤轴 | `bind_summon` | 通过监听持有者取得本场 `SummonId` |

建场时按每个单位的动作表绑定连击、蓄力、吐息、助战、选人评分和插入优先级。传统召唤物按动作名预绑定指定队友的规则，行动时核对当前主人，匹配后优先选择队友。变身实体和首领后续阶段各自绑定。转阶段时撤销旧表的待执行请求。执行者由目标决定时，从接收者当前动作表取对应的动作槽。同名候选有多项时，沿用请求原有的选择顺序或唯一性检查。

[效果和条件绑定](../../../core/battle/src/engine/declarations.rs)覆盖嵌套效果、监听器、状态层数表达式和属性修正。角色继续用名称声明。施加和重新分配修饰器都需要配置定义，缺失时建场报告名称。内置击破状态的编号可用于查询，单凭编号无法施加普通修饰器。查询未注册状态时视为未命中，直接以该状态存在为前提的分支无需安装对应角色。各来源的层数和持续时间仍由状态实例维护。重召后旧状态保留原施加者。

绑定表随战斗分支共享。引擎按借用切片的地址与长度定位不可变声明，表内保存动作或修饰器编号。地址仅在借用期内使用，不参与排序、序列化和回放。运行期间新建或复制的声明仍按名称解析。

### 状态监听单位事件

角色在 `CharacterSetup::register_modifier` 后用 `add_modifier_trigger(key.name(), trigger)` 登记。光锥和套装使用 `UnitSetup::register_modifier` 返回的完整 ID 调用 `add_modifier_trigger(&id, trigger)`。登记时检查定义和事件类型，装备还校验持有者与来源。错误通过 `?` 返回时，整队组装回滚。符玄的穷观阵使用 `UnitAttacked`，每名直接持阵的受击者按组为符玄回能。

手写场景在 `Mechanics.modifier_triggers` 中按状态 ID 注册 `ModifierTrigger`。事件主体存活时，引擎先处理到期状态，再依次执行主体直接持有的状态响应，最后执行单位监听。每个实例按规则响应一次，层数和忆灵共享副本不增加次数。同源叠层和满层刷新保留本次事件尚未执行的响应。移除再重加或替换后的新实例从下次事件开始响应。

效果沿用状态原施加者的身份，即使施加者已倒下。`SelfUnit` 指施加者，事件来源和目标保持原义。例如在 `AfterBeingAttacked` 中，`EventTarget` 指受击的状态持有者。

### 联合攻击与受击累计

伤害事件（含致命伤害的 DeathRattle）可用 `EventValue::TargetAttackDamage` 读取截至本击、该受击者本组的扣盾前伤害。普通攻击沿用逐目标统计，独立伤害取本击。UnitAttacked 保留原先的单组口径。各目标分别累计，包含溢出。场景声明读取该字段时才额外启用逐目标记录。

同一效果列表中相邻的 AttackInstance 与 LinkedAttackInstance 自动组成联合攻击。其他带联合标签的攻击可用 `Effect::JointAttack` 包住各次出手。伤害事件的 `EventFlag::JointAttack` 在范围内成立，逐目标累计跨出手者保留，嵌套监听独立。攻击编号、来源、每次攻击的收尾和整场实际伤害保持各自原有语义。参见[联合攻击用例](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)和[亡语用例](../../../core/battle/tests/effects/death_rattle.rs)。

### 亡语与同阵营受击

在本人 `DeathRattle` 中用 `RequestDeathRattle` 对仍可选中的击杀者反击。自爆等自行选择作用范围的动作使用 `RequestUntargetedDeathRattle`，引擎跳过主目标绑定，同阵营击杀也能触发。两种请求共用免费追击校验、亡语队列、行动额度和补位时序。

单位直接攻击同阵营的其他单位时，受击者可以响应 `BeforeBeingAttacked` 和 `AfterBeingAttacked`。旁观者的 `UnitAttacked` 和前台受击通知仍限定敌对攻击。参见[连锁亡语与屏障用例](../../../core/battle/tests/effects/untargeted_death_rattle.rs)。

在 `AttackCompleted` 上判断监听者是否被其他单位命中时，组合使用 `AttackHitSelf` 和 `AttackFromOtherUnit`。前者检查命中名单，后者按本次攻击记录的出手单位排除自身。[传统召唤物](../../../core/battle/tests/timeline/traditional_summons.rs)按本次攻击的主人判断，受控召唤物的事件主体仍是召唤轴。

### 屏障

技能持续伤害可用 `Property::BaseDamageDot(element)` 在施加时保存表达式给出的每层基础伤害。自然结算和引爆按 `ByBaseDamage` 处理，保留原施加者、属性、持续伤害事件、分摊及护盾结算。`StackMode::Independent` 让同源每次施加各自计层、计时和取快照。查询、延长、引爆按实际实例的元素筛选，虚数等特殊元素也可匹配。普通攻击力倍率持续伤害和击破持续伤害仍限物理、火、雷、风。

`Property::BlockDamageExcludeDot` 使持有者在分摊和扣盾前抵挡普通伤害、真实伤害和直接击破伤害。技能及击破持续伤害的自然结算和引爆均可穿透。锁定韧性时同时配置 `Property::ToughnessLock`。

用 `ModifierTrigger` 监听 `AfterBeingAttacked`，以 `Condition::TriggeredBlockDamage` 判断该目标在本攻击组是否实际抵挡过正伤害，再由状态决定扣次或移除。一次多段攻击按受击组判断，群攻逐人记录。前台角色的充能保护仍由 `GuardAttackTarget` 处理。

## 自动战斗与外部策略

[`simulate`](../../../core/battle/src/engine.rs) 用[内置自动战斗](../../../core/battle/src/engine/automatic.rs)选择动作、默认主目标和分段技能。它从合法操作中按声明顺序和终结技优先级选招，再考虑状态、助战、变身与强化偏好。批量模拟直接读取当前战况，省去每次选招构造完整观测的开销。

动作需要锁定施放者标记的敌人时，组装阶段通过 `require_enemy_mark` 登记动作和修饰器。手动选人、自动选人和动作请求共享这一限制。需要逐段重选目标的动作使用各自的决策窗口。

外部策略通过 [`Policy`](../../../core/battle/src/decision.rs) 或分步会话接管可手动操作的单位。`decision::Automatic` 是取合法列表首项的外部策略，可用于对照。[强化普攻测试](../../../core/battle/tests/session/enhancement.rs)展示了内置策略跳过强化时，外部策略仍可选用强化的场景。

[会话](../../../core/battle/src/engine/session.rs)处理后台单位的控制权、插入顺序和已指定的强制行动。[操作规则](../../../core/battle/src/engine/operations.rs)检查权限、资源和合法目标，并执行提交的操作。省略主目标时沿用内置选人规则。

## 调度与场景输入

- 状态默认由原施加者执行。需要另指定治疗者时，使用 `Effect::HealBy` 选择提供治疗加成和触发治疗事件的单位。效果仍在原执行者的上下文计算基础量和选择受疗者。
- 我方、敌人和独立轴提供的笑点共用余额。正增量触发全局事件 `PunchlinesGained`，通过 `ResourceAmount` 和 `PunchlineTotal` 读取本次增量和增加后的总量。单位提供时 `EventSource` 指向提供者。开场发放和时刻返还没有单位来源。无阿哈时刻轴也能获得笑点。`SpendPunchlines` 按当前余额扣除整点，将实际扣除量写入执行者指定变量，保留不足一点的余额。扣除不触发获得事件。`GainDynamicPunchlines` 读取表达式并复用笑点获得流程。
- [优先级表](../../../core/battle/src/model/priority.rs)区分事件、插入行动和插入能力。持续条件在结算边界复查，纯效果用 `Action::insert_effects` 登记。追击通过独立动作执行。敌人战吼在救援队友之后、阶段切换之前执行。纯效果可用 `InsertAbilityRule.condition` 在出队和开始通知后复查资格，失败时分派 `InsertEffectsAbort`。持续监听还会在申请前检查该条件。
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

建场按各单位的动作表绑定连击、蓄力、吐息和助战，按修饰器定义绑定动作门槛。建场还会检查首领所有后续阶段的替换动作，未登记的修饰器会报告所属单位和名称。转阶段时使用已绑定的动作表，撤销旧表的待执行请求。运行时才确定施放者的请求使用实际执行者的动作表解析。部分自动选人规则、通用效果和条件仍按声明名查找定义。按来源叠层的状态通过施加者实例号区分，重召后旧状态保留原施加者。

## 共享阶段

在 `Mechanics.shared_phases` 登记 [SharedPhase](../../../core/battle/src/model/scenario.rs)，用 `phase_members` 关联单位。至少有一名参与者存活时，同阵营的指定事件每次累计一点。建场时检查阈值在 1 到 10000 之间，且不超过进度状态的层数上限。进度层数显示当前累计值，累加型状态只补差额。入场或复活的成员按当前阶段同步状态，入场或复活本身也可计数。达到阈值后按插入能力优先级切换，进度状态替换为生效状态。成员可按指定事件提前退出，最后一名参与者退场时清空进度和待执行的切换。

[运行时](../../../core/battle/src/engine/independent/phase.rs)按场次保存进度。配置速度时，阶段开始会启动一条独立行动轴，到期后插入结束效果。轴的阵营跟随阶段，成员更替不改变剩余时间。参见[共享阶段测试](../../../core/battle/tests/effects/shared_phase.rs)。

## 持续伤害与羁绊

`Property::AllDotStatuses` 让一个持续伤害实例同时满足四种状态的查询和引爆条件。伤害仍使用实例的原始属性。按属性减抗时，`ResistanceDeltaIfDot` 在每次结算时检查受击者当前持有的状态。

治疗羁绊 201002 的队伍减伤和增伤由整队组装写入一次。成员治疗量按 `TeamBuild.member_traits` 登记，调用方需要同步传入羁绊档位和成员归属。

## 韧性恢复

原韧性耗尽后，战报用 `exo_toughness` 单独记录剩余额外韧性。敌人保持弱点击破状态，恢复原韧性或切换阶段时清空额外韧性。单条虚韧性从下一段开始扣除。多重韧性允许同一段连续击破，优先于单条虚韧性。每次额外击破先触发 `ExoBreak`，再触发 `Break`。队友提供的超击破按攻击组、目标、生命阶段和来源累计。

S2 击破羁绊 200502 按 4.8.0 的 GridFightTraitLayer、GridFightTraitMazebuff 和 GridFight_Origin_200502_StageAbility 登记。档位决定多重韧性，成员的速度和击破伤害加成由 `TeamBuild.member_traits` 指定。原条和额外条击破时的独立随机弱点伤害尚缺关卡施法者的击破参数。单条虚韧性的溢出处理、多重韧性的附带状态与推条、当次击破易伤时点待实战校准。

敌人实际恢复韧性后，开放插入窗口前，派发一次 `BattleEvent::ToughnessRecovered`。主体、来源和目标都是恢复韧性的敌人。冻结跳过行动或韧性原本完好时不派发。依赖击破结束的状态可在此时切换。参见[冰击破测试](../../../core/battle/tests/combat/elemental_break.rs)。

## 最终伤害公式

`Effect::FormulaDamage` 复用元素攻击的来源属性、倍率和固定值表达式。`FinalFormulaType` 选择基础量求值后的计算方式，`AttackType` 保留事件分类。默认公式沿用普通元素伤害。ByBaseDamage 跳过伤害乘区。ByPureDamage 保留目标防御、抗性、易伤、减伤和韧性，跳过常规输出加成和暴击。两者沿用直接命中的阻挡、分摊、护盾与事件流程。已有 TraitDamage 按 ByBaseDamage 结算羁绊基础量，保留 Pursued 分类。击破及超击破的专属计算路径保持原样。

规则依据为 4.8 dde48a738 的 AttackData、固定数值伤害奇物和货币战争基础伤害规则。ByPureDamage 的乘区组合暂按击破类配置推断，需实测核对。参见[三种公式的对照测试](../../../core/battle/tests/effects/final_formula.rs)。

## 按状态选敌和植入弱点

手写场景在 `Mechanics::required_enemy_marks` 中按施放者和动作登记修饰器。手动提交、自动选敌和额外请求都检查主目标是否带有该施放者的标记。用 `VulnerabilityFromSource` 把易伤限定到施加者的攻击。

对敌普攻和战技在主目标确定后分派 `BeforeActionCopy`。在该窗口请求 `CopyAction` 可先执行一次免费副本，用 `Condition::CopiedAction` 区分副本和原动作。副本结束后，重新检查施放资格、剩余额度、费用和目标。以自己为目标但带有对敌效果的动作需登记在 `self_target_actions`，见[复制动作测试](../../../core/battle/tests/effects/action_copy.rs)。

`ImplantRandomWeakness` 以单属性修饰器作为候选。建场时校验候选并绑定编号，执行时排除天然弱点，再按当前附加弱点和缺失属性分配权重。用 `WeaknessCount` 读取去重后的种类数。手写用例见[目标状态测试](../../../core/battle/tests/effects/targeted_status.rs)。
