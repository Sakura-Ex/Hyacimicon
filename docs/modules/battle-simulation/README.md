# 单场战斗

[`battle-core`](../../../core/battle/src/lib.rs) 接收明确的参战单位、波次、动作、效果和战斗参数。调用方提供随机种子。战斗返回胜负、停止原因、耗时和单位状态，节点收益与跨场资源由调用方处理。

## 按任务查接口

在仓库根目录执行以下命令，生成并打开 `battle-core` 接口手册。首页位于 `target/doc/battle_core/index.html`。

```powershell
cargo doc --locked --no-deps --lib -p battle-core --all-features --open
```

| 要解决的问题 | 推荐起点 |
| --- | --- |
| 组装跨动作的通用效果 | [施放与事件契约](contracts.md) |
| 运行一场战斗或比较两种操作 | [运行示例](#运行示例)、[Rust 接口](#rust-接口)、[分步示例](../../../core/battle/examples/step_battle.rs) |
| 配置技能和选人规则 | [动作范围](effects.md#查询范围与施放对象)、[自动选招](automatic.md)、[提交主目标](effects.md#提交主目标)、[分段选择与预告](effects.md#预告与实际命中) |
| 核对命中和结算 | [执行者、出手者与面板](effects.md#执行者出手者与面板)、[逐命中条件](#逐命中条件)、[攻击收尾](#攻击收尾与触发次数)、[最终伤害公式](#最终伤害公式)、[命中结束时的子效果](#在命中结束时执行子效果) |
| 读取前一步的结算结果 | [逐笔与整批分支](#按效果回执继续执行)、[可包装操作](effects.md#效果回执的记录范围) |
| 配置资源和变量 | [定义余额和范围](#定义资源和范围)、[查询余额](#读资源和实时范围)、[写入和读取本笔结果](#结算一笔资源变更)、[施放付款](effects.md#施放费用与实付记录)、[变量标识](#怎样选择变量标识) |
| 施加状态并响应事件 | [施加结果](#按本次状态施加结果执行效果)、[状态传递](timing.md#忆灵如何接收状态)、[写入完成后的面板](timing.md#状态提交与观察顺序)、[效果与响应的执行顺序](timing.md#效果与响应的执行顺序) |
| 判断何时行动 | [行动条显示与排序](#行动条显示与排序)、[当前回合的行动距离](#当前回合的行动距离)、[登记终结技](#在玩家回合中登记终结技)、[战场结算与下一次行动](timing.md#战场结算与下一次行动)、[独立事件](#独立事件与状态选招) |
| 接入策略或装配阵容 | [自动战斗与外部策略](#自动战斗与外部策略)、[实例号与操作位置](#实例号与操作位置)、[整队装配](assembly.md) |
| 读取战果或复现失败 | [观测与战果](#观测与战果)、[种子与决策脚本](#复现一场战斗) |

默认功能提供单场、分步和批量接口。上述命令也启用了 `diagnostics`，可查 JSON 加载、事件跟踪和回放接口。

## 运行示例

在仓库根目录执行。[单挑场景](../../../core/battle/examples/duel.json)适合检查伤害和行动顺序。[多波场景](../../../core/battle/examples/team-waves.json)搭配[操作记录](../../../core/battle/examples/team-waves-operations.json)验证选招、目标和换波。批量示例用主种子 42 派生 16 个子种子，核对胜率时同时查看完成数和未完成数。

```powershell
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- simulate core/battle/examples/duel.json 42
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- replay core/battle/examples/team-waves.json 42 core/battle/examples/team-waves-operations.json
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- batch core/battle/examples/duel.json 16 42
```

反复运行同一场景时，先用 [`PreparedBattle::new`](../../../core/battle/src/engine/session.rs) 校验并绑定动作、状态和监听器。用 `start(seed)` 启动分步会话，或用 `simulate(seed)` 取得完整战果。每场从初始布阵独立抽取入场延迟并执行开战效果。批量评估在首场通过取消检查后准备一次，按场次派生种子并复用布阵。

在 `advance()` 返回决策后、提交操作前，调用 `BattleSession::fork()` 可以从当前位置试选。分支保留相同的决策编号、可选操作和随机流位置，各自推进。用 `submit` 让引擎按动作规则选人，或用 `submit_targeted` 指定可选的主目标。参见[分支试选与事件记录对照](../../../core/battle/tests/diagnostics/menu_forks.rs)。

## Rust 接口

| 用途 | 入口 | 使用约定 |
| --- | --- | --- |
| 组装输入 | [`Scenario` 和 `Mechanics`](../../../core/battle/src/model/scenario.rs) | 每个参战实例有独立 ID。调用方准备阵容、站位、面板、初始资源和[动作效果](../../../core/battle/src/model/action.rs) |
| 单场执行 | [`engine::simulate`](../../../core/battle/src/engine.rs) | 传入只读场景和种子。需要自定义策略时使用 `simulate_with_policy` |
| 外部决策 | [`BattleSession`](../../../core/battle/src/engine/session.rs) | 用 `advance` 推进到决策或结束。按[当前合法操作](../../../core/battle/src/decision.rs)提交决策编号、动作及可选主目标 |
| 仅按合法操作选招 | [`BattleSession::run_with_choices`](../../../core/battle/src/engine/session.rs) | 回调读取当前窗口和候选操作，返回选中的操作。插入窗口可放弃。使用默认选敌，结束时取得完整战果 |
| 比较两种操作 | [`BattleSession::fork`](../../../core/battle/src/engine/session.rs) | 在决策等待提交时复制会话。两边共享场景和当前只读决策，各自推进队列、状态和随机流 |
| 批量评估 | [`batch::run_batch`](../../../core/battle/src/batch.rs) | 使用 `BatchRequest` 提供场数和主种子。调用方可请求取消 |
| 并行批量评估 | [`batch::run_batch_parallel`](../../../core/battle/src/batch/parallel.rs) | 指定线程上限，按串行编号派生种子。取消回调可并发调用，诊断摘要按场次排序。参见[性能基准](performance.md) |
| 诊断与回放 | [`ScenarioFile`](../../../core/battle/src/diagnostics.rs) 和 [`replay`](../../../core/battle/src/diagnostics/replay.rs) | 启用 `diagnostics` 后加载 JSON，取得场景指纹，按脚本核对事件和战果 |

### 观测与战果

在每个决策点，从 [`Observation::units`](../../../core/battle/src/decision.rs) 按当前位置读取单位，用 `id` 跨决策跟踪同一实例。`axis` 给出[可见行动条](#行动条显示与排序)，`scheduled_axes()` 只遍历其中有自然排期的条目。

在 [`BattleResult`](../../../core/battle/src/model/result.rs) 中先看 `outcome` 和 `termination`，再按实例号查 `units`。`alive` 表示生命值为正，`absent` 标明离场。普通能量和专属终结技余额分别见 `energy` 和 `ultimate_resource`，持久变量按 `ValueKey` 查 `dynamic_values`。双方战技点见战果顶层的 `ally_skill_points` 和 `enemy_skill_points`。

启用 `diagnostics` 后，调用 `diagnostics::simulate(&scene, seed, true)` 可记录整场事件，读取 `events` 时检查 `trace_truncated`。使用 `BattleSession::new_player` 或 `with_interval_events` 时，每次暂停和到达终局后先读 `interval_events()`，战果中的 `events` 为空。

### 诊断 JSON 的字段校验

[场景加载器](../../../core/battle/src/diagnostics.rs)按标签检查效果、条件、数值表达式、元素选择和资源定位。带参数的选项只接受本项声明的字段，省略可选字段时使用该字段的默认值。无参数的选项只填写标签。例如 `{"scope":"punchlines"}` 访问全场笑点，`{"scope":"unit","unit":1,"kind":{"kind":"energy"}}` 访问 1 号单位的普通能量。

多余字段即使写为 `null` 也会在加载时报告错误。遇到 `{"scope":"punchlines","unit":1}` 时，若意图访问全场笑点，移除 `unit`。要指定单位，则使用 `unit` 定位并明确资源种类。效果、条件和表达式的执行资格与动态读数仍在执行时检查。见[资源输入测试](../../../core/battle/tests/effects/resource_access/json.rs)。

### 复现一场战斗

自动战斗使用相同版本、场景和单场种子重新运行。批量评估用 [`derive_trial_seed`](../../../core/battle/src/batch.rs) 从主种子和从零开始的场次编号派生单场种子。启用 `diagnostics` 后也可直接取 `ledger` 中的 `seed`。

手动回放按 [`BattleSession::new`](../../../core/battle/src/engine/session.rs) 开放的决策顺序编写 [`ReplayScript`](../../../core/battle/src/diagnostics/replay.rs)。`schema_version` 填 `1`。`steps` 包括敌方选招、分段选择和空插入窗口的跳过操作。用 `legal_operation_names(decision_id, &op)` 取得执行者实例号和动作名，手动指定的 `target` 填当前目标的实例号。

同一决策有多个同名操作时，调用 `legal_operation_identity(decision_id, &op)` 取得执行者实例号、动作名和动作类别。例如 `{"kind":"action","actor":0,"action":"shared","action_kind":"skill"}` 选择 0 号单位的同名战技。`action_kind` 可省略。填写时，候选表和已提交操作都会记录类别。回放只在当前合法操作中匹配，缺少匹配项或有多个匹配项时报告步骤和决策编号。见[同名动作的提交与回放](../../../core/battle/tests/diagnostics/input_binding.rs)。

省略 `random_outcomes` 时按种子抽取。提供数组时按顺序严格匹配随机判定，空数组表示全程无需记录抽取。开场记录省略 `step`，后续记录填从零开始的步骤下标，覆盖本次提交到下一决策或终局。漏记、多记或判定不匹配都会报错。见[反击场景](../../../core/battle/examples/linked-counter.json)及其[开场、分步和终局检查](../../../core/battle/examples/linked-counter-operations.json)。

## 规则与执行

[场景模型](../../../core/battle/src/model.rs)定义单位、动作、监听器和联动规则。独立引擎使用[空规则集](../../../core/battle/src/empty.rs)，联动状态随战斗分支分别保存。手写场景可直接提供[共享时刻与压轴规则](../../../core/battle/src/model/moment.rs)。压轴规则中指定队友的动作须为施放者动作表中唯一的同名战技，并通过友方单体、友方扩散或 `ally_target_actions` 绑定队友。回放加载会拒绝依赖外部角色配置的场景。

从[单体、扩散和群体](effects.md#单体扩散和群体)开始配置效果。Rustdoc 中的 `BattleSession::submit_targeted`、`TargetSelection` 和 `StackMode` 分别演示手动指定扩散中心、重复命中后回能和独立受击治疗。

### 实时属性与场上数据

[表达式](../../../core/battle/src/mechanics/expression.rs)中的 `Field` 读取当前阵营的敌方存活数、持盾角色数、笑点、战技点上限或求值者的基础面板。`Test` 与条件树使用同一套比较运算，输出 0 或 1。属性转化可按来源或持有者求值，读数随查询更新。取值时机见[动作与效果](effects.md#数值何时确定)。

命中条件中的 `ContextTargetHasWeakness` 读取本击受击者的有效弱点。逐击无视防御可以覆盖全部命中，也可以用 `HitFilter::Break` 限定击破，或用 `HitFilter::SuperBreak` 只选超击破。超击破同时满足两种筛选。击破持续伤害按每个匹配项各计一次。命中表达式读取的击破特攻包含当前加成与该削韧段传入的面板值。同一攻击组内，面板不同的削韧段分别计算无视防御，仍按原目标和来源合计为一次扣血。

命中表达式按实际受击单位逐次读取状态。`HitValue::DotCount` 统计持续伤害实例，包含可引爆的击破持续伤害，同一实例的层数与多种属性别名只计一次。`HitValue::Imprisoned` 识别虚数击破的禁锢和带 `Property::Imprisonment` 标记的控制。后者的标记值须为 1，减速与推迟行动由调用方另行声明。

状态是否已经存在与刚刚施加的状态种类分别查询。`HitValue::DefenseDown` 检查目标是否有正值 `DefenseReductionTaken` 贡献。`EventFlag::DefenseDownApplied` 只检查当前 `DebuffApplied` 回调对应实例的贡献快照。同一次回调可用 `AppliedModifier` 或 `AppliedModifierGroup` 识别状态或互斥组。成功刷新会通知，抵抗和免疫跳过通知，目标已有减防时新增其他负面状态不会携带此标记。

`FieldValue::Banger` 读取表达式所属单位当前持有的好活当赏。它与队伍共享的笑点分别计数。

`Property::CritDamageWhileShieldedBySource` 在读取暴伤时检查提供者和剩余盾层。同一来源有任意一层护盾仍有效即可，无来源的初始护盾和其他角色的盾单独处理。

使用 `Property::BaseHpRatio` 前，按最终单位编号填写 `Mechanics::base_hp`。穿戴者取生命白值，忆灵取自身独立白值，完全继承的忆灵填零。继承份额由原有继承规则决定，未使用该属性时可省略这张表。

`Property::HitAttackAddedRatio` 按基础攻击比例计入面板。以攻击力为标尺的直接伤害在命中前回调后补入该项相对快照的变化。固定值、其他标尺和附加伤害仍使用原有结算时点。

`Effect::TrackAttributePeak` 从登记时的属性总值开始记录当前实例的峰值。用 `FieldValue::AttributePeak` 读取，登记前读取会返回错误，重复登记保留历史。每次[提交面板](timing.md#状态提交与观察顺序)都更新峰值。峰值与速度、生命上限相互影响时，以稳定后的读数计入历史。同一效果内分次提交的变化各自采样。

### 攻击帧与命中确认

[攻击帧](../../../core/battle/src/engine/combat/damage/frame.rs)维护整次攻击的确认顺序、首次响应和当前组。普通直击、主动持续伤害、主动真伤和独立轴火伤在首次受击响应前取得一份预留，绑定攻击、组、受击部位与实际生命池。即时结算持有本击的预留，[分摊段](../../../core/battle/src/engine/combat/damage/segment.rs)按登记顺序持有各原命中及其份额。

- 受击前的回调读取已确认命中和本批仍有效的前序原命中。直接伤害的 `BeforeDamage` 再计入本击。预览在副本上使用正式计数规则。付款重入读取当时已确认的次数和已结算金额。
- 每组首次受击前记录盾层。单位对敌时按组派发 `BeforeGroupHit`，按整次攻击派发 `BeforeFirstHit`。受击者本人的 `BeforeBeingAttacked` 也按整次攻击派发，包含同阵营其他单位的直接命中。派发前即记下该次响应，同一生命重入时沿用。首次确认前换命或改绑生命池时，新生命重新进入首次响应。
- 扣盾、付款和生命复查通过后，原命中在扣血处确认，伤害为零也可确认。每次确认递增 `HitIndex`，首次确认某单位才增加 `TargetCount`。确认的非自身直接命中按首次确认顺序取得本组受击资格。撤销只丢弃对应的预留与未结算份额。已付费用、已扣的盾和已结算的伤害都保留。
- 付款中执行有效的 [`AttackFinish`](#攻击收尾与触发次数) 时，已确认的受击者在原组收尾。待处理的原命中在下一份分摊或自身扣血前接续当前组，重新检查组内首次响应和盾层。如果响应使原目标退出，剩余份额随原命中一起撤销。整次攻击的命中次数、去重目标和首次响应跨组保留。见[付款重入测试](../../../core/battle/tests/effects/pending_hits/guard_payment/reentry.rs)。

[分段事件](#观测与战果)只为每次攻击中每个目标首次确认的命中保留 `hit_target`，位置取该击受击前响应结束后、幸运一击和分摊之前。撤销的预留不占位置，整场回放省略这个标记。见[回放顺序测试](../../../core/battle/tests/session/player/hit_order.rs)。

星槎沿用独立轴来源和原有火伤公式，按已确认的火伤通知受击者。额外真伤仍由原选区中存活的目标均分。独立轴沿用自身的攻击结束标记，不分配单位攻击编号。见[独立轴回归](../../../core/battle/tests/effects/barrier.rs)。

### 同段分摊与保命

同一分摊段先逐份结算伤害和抵挡致命伤害的费用，再依次派发损血通知、处理濒死救援和死亡。仍在场且等待死亡判定的单位可响应队友的 `BeforeIncapacitation`，用自己的变量和状态支付救援次数。本人损血时也可以消耗自身状态。普通损血监听仍要求旁观者存活。

[前台保命](../../../core/battle/tests/effects/pending_hits/guard_payment.rs)在抵扣护盾后、扣除生命前付款。使用标记、余额和已消耗的盾层一起提交。依次处理标记和余额变化，再执行 `after_payment`。各响应内的重选在返回时释放。返回来袭动作时恢复原主目标。付款结束后重新核对受击者、生命池和[本击借用的角色](effects.md#执行者出手者与面板)，分摊还要核对原目标和它的生命池。复活、转阶段、退场或改绑生命池会取消对应的待结算伤害。只替换付款者时，原受击者仍获得保护。

[忆灵代偿](../../../core/battle/tests/timeline/memosprites.rs)先按保底生命结算受击者的实际损失，再消耗守护者的生命。代偿回调让受击者复活时，攻击仍保留这次命中及伤害总量，新的生命跳过旧命中尚未派发的损血、命中和破盾通知。主动耗血先完成本人的损血回调，代偿者在此期间复活或离场时跳过旧费用。这些时点是引擎约定，仍待实测。

`HpGuardCheck` 在损血回调结束后对存活者派发，也在生命从零恢复为正值时派发，早于对应的 `HpChanged`。同段暂时归零的防护者可以响应这个检查，查询并消耗自己的防护状态和次数。用 `EventFlag::RecoveredFromZero` 区分恢复与普通损血，标记按本次写入生命的结果确定。普通治疗引起的生命变化只触发后者。见[分摊救援测试](../../../core/battle/tests/combat/attack_share.rs)和[生命变化测试](../../../core/battle/tests/effects/event_context/health.rs)。

### 好活抵挡

在 `Mechanics::banger_guards` 为提供者登记 `BangerGuard`，并配置共享时刻。提供者的好活按常态或升格上限存储，普通回合结束时保留余额。受击时先判断屏障，再按提供者编号依次消耗好活，剩余伤害交给护盾和生命池。[好活消耗](../../../core/battle/src/engine/state/credits/guard.rs)随本击实扣或前台保命费用一起提交。抵挡量可按提供者的护盾量加成换算，支持小数余额。开启 `front_only` 时仅保护前台，同段归零的提供者在死亡判定前继续保护其他受击者。

压轴施放者失去最后一个升格标记时，参演者的好活立即回落到常态上限以内。同组换源或转移后，压轴施放者仍持有同名升格原件或共享镜像时，参演者保留好活余额。移除原件、忆灵退场或拒收换源后的共享状态时，先撤销失效的镜像，再按剩余标记计算上限。普攻抵扣战技点耗尽标记时，移除回调也会读到调整后的余额。见[好活抵挡测试](../../../core/battle/tests/effects/elation.rs)。

### 共享时刻收尾

每次共享时刻在发放好活、处理回能和补入笑点后派发一次 `BattleEvent::AhaMomentEnd`。常规时刻在结束通知后重排行动轴。中途登记和分叉沿用本次排期，额外时刻期间的提前仍可作用于常规轴。

每名参演者的一次欢愉技是一个完整动作。4.8 的 `OnWaveMonster` 在时刻暂停时以 `RestartElationTime` 优先级请求续放。引擎保留下一名参演者的位置与累计伤害，新波次入场后从该位置续放，沿用原行动额度。通过 `RequestElation` 单独施放欢愉技时，监听者按普通动作事件响应。见[跨波与单次施放测试](../../../core/battle/tests/effects/elation/moment.rs)。

参演者和压轴出手结束后，按施放顺序发放好活。[常规时刻的兑换](../../../core/battle/src/engine/state/credits.rs)把笑点清零和第一笔实际获得的好活一起提交，包括先收到分流的单位。后续发放保留回调中新获得的笑点。无人获得好活时，在发放结束后清零。额外时刻保留原有笑点。见[兑换和到期测试](../../../core/battle/tests/effects/attributes/health/settlement.rs)。

两次欢愉技之间若有敌人存活且无需转阶段，下一位参演者或压轴先出手，亡语和空槽补位留到下一次战场结算。玩家登记终结技、放弃登记和分叉都沿用这一顺序。需要转阶段或清场后仍有后备或下一波时，先结算战场再续放。

### 额外回合的临时笑点与好活

`Effect::RequestElationTurn` 为选中的队友申请一次额外回合。可用笑点和好活在 `ExtraTurnStart` 前入账，直到 `ExtraTurnEnd` 监听结束。用 `FieldValue::Punchlines` 读取队伍余额，用 `FieldValue::Banger` 或 `Expression::TargetBanger` 读取本人或指定队友的余额。实际获得的好活受持有者上限约束。

消耗先从最近的临时额度扣除。申请者在发放时已升格，结算时可保留实际授予量乘保留比例再减去已使用量，最低为零。结束监听返回后，两种资源的保留量一并入账。另行获得的资源按通常规则保存。同一来源重复为同一人申请时，仅最新一轮附带额度。行动者死亡时撤销其临时额度。见[临时资源测试](../../../core/battle/tests/effects/elation/turn.rs)。

### 参演者加成范围

`Scope::AlliesExceptRow(row)` 以受益者当前阵位判断。指定排以外的友方可获得加成，包括没有所在排的单位。参演者的属性加成与 `Rule::ScopedMerrymaking` 共用这项判断。团队加成要求来源存活，个人常驻项跟随本人。原有的 `TeamMerrymaking` 保留全场判定。见[参演者规则和换位测试](../../../core/battle/src/engine/performers.rs)。

### 指定欢愉伤害面板

`Effect::ElationDamageBy` 用已绑定的单位提供欢愉度、点数、暴击和装备面板。显式和隐式攻击都会在 `AttackStart` 回调后检查提供者。提供者已退场时跳过本击，命中数和伤害奖励保持不变。逐击加成的定义、层数和属性取自面板持有者，`SelfUnit`、`MarkedByAttacker` 和 `WeaknessByAttacker` 按实际攻击者判断。命中登记、随机流和伤害事件随攻击者。目标在命中预览中复活或换阶段时，旧生命的命中取消。各分摊接收者分别结算防御、减伤与易伤。

附加伤害使用 `Target::EventSource` 提供面板时，实际出手者也是事件来源。固定和动态倍率均使用来源本次的面板，监听状态保存的穿透、暴击等属性留给原施加者。攻击收尾时，目标为 `AllEnemies` 的附伤按本次已命中的敌人名单逐人结算，重复命中同一人只追加一次。整份名单共用一个分摊批次，首位护卫受到致命伤时仍承担同段后续份额。见[借用面板与收尾测试](../../../core/battle/tests/effects/elation/damage.rs)。

### 来源与状态分组

监听 `DebuffApplied` 时，`AppliedModifier` 按本次写入的状态名匹配，`AppliedModifierGroup` 按定义的 `ReplaceGroup` 组号匹配。刷新同名状态仍通知监听者。读取事件时保留实际写入的编号，避免把目标身上已有的其他负面状态也计入。

`Property::IncomingHealingFromOthers` 按实际治疗者和直接受疗者判断。自疗、忆灵或临时形态治疗自己的主人时沿用原受治疗量。其他来源的修正与通用受治疗量加成相加，持续治疗在每一跳读取。`HealBy` 以指定的治疗者判定归属，治疗事件仍指向该治疗者。

按 4.8 的模拟约定，主人生命归零、等待救援时，忆灵仍按声明判定主人归属。普通选人要求主人存活。`PreventDeathByHealer` 在驱散前后核对救援者和目标，已退场的忆灵不能继续救援。见[治疗来源、救援及溢出测试](../../../core/battle/tests/effects/event_context/health.rs)。救援归属已用合成场景验证，游戏内表现待实测。

在 `BeforeIncapacitation` 回调中，`PreventDeathHealPoints` 按执行者的表达式计算基础点数，直接治疗本次归零的单位。治疗加成和 `Heal` 事件归执行者。`dispel_after` 开启时，治疗结算后清除可驱散负面，关闭时保留状态。同一回调内的后续救援会跳过已获救的目标。

`Permission::ReceiveHealing` 受限时，统一治疗结算跳过本次回复、溢出转换和治疗事件。直接接收者和共享生命的实际持有者都要允许治疗。移除限制后，仍在生效的持续治疗从下一跳正常结算。

状态名由装配者分配。需要在同一目标上跨来源互相覆盖时，将不同定义设为相同的 `StackMode::ReplaceGroup` 组号。免疫与概率检查成功后才移除旧实例，此后可通过 `Condition::HasModifierGroup` 检查该目标。转移也遵守组互斥，接收者免疫时保留双方原状态，成功时沿用转入实例的层数、属性快照和剩余寿命。旧件的回能或移除回调重施同组状态时，以最后成功安装的本地实例为准。

[忆灵状态链接](timing.md#忆灵如何接收状态)可以双向传递状态。共享镜像跟随原件计时和撤销，独立副本保存自己的快照和寿命。替换期间先撤下失效镜像，再按接收者当前的免疫和保护处理新状态。

有限次数的受击治疗按移除时的满血状态回能。整组保护、同一时点到期的状态和单个目标一次移除的多个实例，各自在同批面板更新后、首个回能或移除回调前确定资格。回调改变生命或上限时，原实例保留已确定的资格。发放时仍在场且存活的持有者按每个符合条件的实例各获得一次固定能量。

按攻击者查询的标记、持续伤害、弱点和负面状态数均保留来源。命中类别支持普攻或终结技、追加或终结技、助战技、持续伤害、欢愉伤害和元素筛选。命中前用 `BeforeDamage`，结算后用 `DamageResolved`，两处可用 `EventFlag::BreakDamage` 筛选击破伤害。

三种直接伤害公式都在计算前派发 `BeforeDamage`。此时 `HitIndex` 和 `TargetCount` 预览本击生效后的序号与去重目标数。若回调让目标死亡、复活或转阶段，原命中取消，攻击收尾仅统计实际命中的目标。联动出手者在 `BeforeBreak` 或 `BeforeDamage` 回调中被召回时，取消待结算的直接命中、尚未扣除的主韧性及其击破伤害、独立追加的击破伤害。超击破倍率在削韧段开始时取快照，取消的段不计入攻击组，先前有效段仍按原值结算。共生部位和主体任一方复活或换阶段时，旧生命的逐段转化、攻击组转化和自然韧性回填停止。后续新段重新累计。同一段跨多条韧性时，一旦扣过韧，后续击破被中断也保留该段的一次完整转化。重召的忆灵无法接续原命中。已扣除韧性并派发击破事件的结算继续完成。

### 定义资源和范围

在 [`Mechanics::resources`](../../../core/battle/src/model/scenario.rs) 按实例号登记专属终结技余额，持有者的终结技将 `energy_cost` 设为零。门槛和费用相同时用 `ResourceDefinition::paid`，两者不同时分别填 `threshold` 和 `cost`。

要与已有变量共用余额，用 `dynamic_key` 指定持有者的字段，`initial` 填零，`cost` 填 `None`。初值取自变量，扣减由效果完成。要限制变量的取值范围，按同一个键[声明上下限](#为已有资源字段声明范围)。

### 读资源和实时范围

用 [`Resource`](../../../core/battle/src/model/resource.rs) 选择余额 `resource`。`resource.read(ResourceField::Amount)` 生成可用于公式和 `Condition::Compare` 的[表达式](../../../core/battle/src/mechanics/expression.rs)。换用 `Minimum` 或 `Maximum` 可读当前端点。查询无界端点、缺失的余额或未绑定的目标会报错。

- `Resource::Target` 用 `UnitResource` 指定余额，使用求值者、施放者、事件来源、主目标等现有绑定。对群体逐人查询时，在 `WithTargets` 内用 `ContextTarget`。命中加成沿用攻击者和本击目标两种绑定。
- `Resource::Unit` 按场景声明的实例号查找已入场的持有者。读表时可以指定普通能量、专属终结技余额、好活、具名变量或局部编号。计数器用注册时的字段名读取。多个单位可以引用同一持有者的同一字段。
- 战技点可以跟随持有者阵营，也可以通过 `SkillPoints` 按求值者的友方或对方直接定位。`Punchlines` 读取全场笑点。好活和笑点都包含尚未消耗的临时额度。

[合成用例](../../../core/battle/tests/effects/resource_access.rs) 覆盖敌方读取我方变量和能量、同侧余额、显式选人和无效引用。

### 结算一笔资源变更

[`Effect::ChangeResource`](../../../core/battle/src/model/action.rs) 使用[同一份定位](#读资源和实时范围)。`ResourceOperation::Add` 和 `Subtract` 接受非负点数，`Set` 接受目标余额。生命、护盾、伤害与行动计时沿用各自的结算流程。

[逐目标变更](../../../core/battle/src/engine/resources/access.rs)在首笔写入前固定名单、入选位置和人数。轮到每人时复查存活，跳过失效者并保留后续序号。若第二人被第一人的回调击败，三人名单中的最后一人仍读到 `TargetIndex` 为 3、`SelectionCount` 为 3。上一人的通知和结果列表全部完成后，再为下一人计算金额。

金额表达式中的 `SelfUnit` 指执行者，`ContextTarget` 指当前接收者。直接使用 `ContextTarget` 时沿用外层的中心、序号和人数。一个 `ChangeResource` 命中同阵营多人时，战技点按首个有效接收者结算一次。按阵营直接定位和全场笑点都只结算一次，沿用外层目标上下文。放进 `WithTargets` 等显式循环时，每轮各发起一次请求。

每笔结算在派发通知前保存结果，通知结束后执行 `on_result`，实际变化为零时也执行。用 [`ResourceChangeField::read`](../../../core/battle/src/model/resource.rs) 生成表达式，配合条件、`SetDynamicValue`、局部变量或另一笔 `ChangeResource` 使用。嵌套请求的金额表达式可读取外层回执，进入内层 `on_result` 后改读本笔回执，返回后恢复外层快照。`AtHitEnd` 随任务保留登记时的快照。脱离结果列表读这些字段会报错。

| 字段 | 本笔读数 |
| --- | --- |
| `Before`、`After` | 本笔写入前、写入后的余额 |
| `Requested` | 增加取正值，扣除取负值，设值取目标余额 |
| `Actual` | 本笔实际增减量，扣除为负 |
| `Overflow`、`Underflow` | 超出上限的点数、低于下限的缺口，都取非负值 |

例如能量为 97/100，申请设为 108。快照依次给出 97、100、108、3、8、0。`EnergyChanged` 中的 `RequestedEnergy` 为 11。若监听器立即扣掉 20 点，结果列表内查询当前能量得到 80，`After` 仍是 100。可以直接把 `Overflow` 存到持久变量，或把它作为另一种资源的增量。见[跨入口与嵌套回调测试](../../../core/battle/tests/effects/resource_access.rs)。

普通能量走固定点数，按恢复效率回能仍用 `RegenerateEnergy`。普通能量上限为零且持有专属余额的单位收到普通能量请求时，实收、上溢和下限缺口都为零。专属余额使用 `UnitResource::Ultimate`。战技点按整数结算，设值时恢复事件使用目标与原余额之差。正式动作付款要求足额支付。

笑点和好活先消耗[最近一轮的临时额度](#额外回合的临时笑点与好活)，再消耗常驻余额。好活的正向申请先按参演顺序分流，等分流及其回调结束后再按本人当时的余额和上限入账。`Requested` 保留原请求，`Before`、`After` 和 `Actual` 记录本人这笔收支，分出的份额不计入个人溢出。见[好活分流](../../../core/battle/src/engine/elation.rs)。

战斗结束后，从[战果](#观测与战果)按持有者的实例号读取最终余额。

### 阵容身份与队伍资源

[战斗身份](../../../core/battle/src/model/profiles.rs)通过 `Mechanics::battle_profiles` 按单位登记。建场时按每套动作表绑定强化普攻和施放目标，运行时直接读取动作槽中的分类。召唤物和心控另存无槽动作的分类。施放目标先查显式覆盖，再看友方单体绑定、直接攻击、团队支援与自身效果。复合技能和强化普攻由组装者补充明确的动作名。按命途统计参战角色时排除召唤物，按属性结算伤害时优先使用该实体自己的属性，未单独设置的忆灵可沿用主人的属性。

`Condition::PathIs` 按绑定单位当前的战斗身份匹配指定命途。统计选区内符合条件的角色时，在 `WithFilteredTargets` 中组合 `ContextTargetIsCharacter` 和 `PathIs`，按需用 `AllIncludingUnselectable` 包含暂时不可选的队员。不限人数、按阵位遍历时，将每位入选者的 `TargetIndex` 写入临时槽，空集写零。遍历结束后读取一次即可取得人数。见[命途筛选测试](../../../core/battle/tests/profiles.rs)。

恢复战技点时，`RecoverSkillPoints` 按本次恢复前的缺口计算溢出量，先通知恢复，再把溢出量存入指定变量。`RefillSkillPoints` 按开始时的缺口和储备确定本轮最多补回的点数。每点先扣储备，处理变量回调，再按最新余额恢复 1 点。每次补回前重新检查缺口和储备。

例如队伍有 4/5 点战技点和 1 点储备。若扣储备的回调先恢复 1 点，队伍已满，本次补回的 1 点计入恢复请求量，储备剩 0。若在 `SkillPointsGained` 时用 `RecoverSkillPoints` 额外恢复 1 点，溢出会存回储备，最终储备为 1。见[战技点储备回归](../../../core/battle/tests/effects/event_context/resources.rs)。

`Effect::SkillPoints` 修改执行者一侧的战技点，`Effect::TeamSkillPoints` 可用 `TargetSide::Opposing` 修改对方余额。事件保留执行者为主体和来源。监听器用 `EventResourceInTeam` 判断变动的能量或战技点是否属于本方，用 `EventSourceInTeam` 判断执行者阵营。参战角色的回合消费只计入角色自己从本方余额实际支付的点数。见[资源事件测试](../../../core/battle/tests/effects/event_context/resources.rs)。

| 结算 | 读取方式 |
| --- | --- |
| 战技点 | `SkillPointsRestored` 给出含溢出的恢复请求量，`SkillPointsGained` 给出余额实际增加量。上限为基础上限加上各组最大加值的合计，撤销来源时同步收紧余额 |
| 普通能量 | `RegenerateEnergy` 使用接收者的恢复效率。`Energy` 和 `DynamicEnergy` 按固定点数增减，`TaggedEnergy` 可用 `EventFlag::EnergyTag` 区分来源 |
| 终结技专属资源 | `UltimateResource` 按实际余额变化结算。`ActivateUltimate` 补至施放门槛并保留超额余额，`FillUltimate` 补至当前上限。见[终结技资源上限](#终结技资源上限) |

按能量上限比例设置余额时，用 `ChangeResource` 选中接收者的 `UnitResource::Energy`，操作设为 `Set`。金额表达式对 `ContextTarget` 读取该余额的 `Maximum`，再乘所需比例。

`EnergyChanged` 在余额写入后按每笔非零请求或显式带标签的请求通知一次。监听器用 `EventFlag::EnergyTag` 匹配来源标签，用 `RequestedEnergy` 读取截断前的有符号点数，用 `EnergyDelta` 读取实际增减，用 `EnergyOverflowAmount` 读取本笔上溢量。三项读数在同一笔能量事件中保持不变。`ResourceAmount` 在收支事件中返回绝对值，在溢出事件中返回上溢量。随后按实际收支和溢出量分别通知。只有专属资源的单位也可响应普通能量请求，由监听器决定是否转换。通知顺序和零值处理按合成场景验证，见[能量事件测试](../../../core/battle/tests/effects/event_context/resources.rs)。

### 为已有资源字段声明范围

在 `Mechanics::dynamic_values` 或 [`Mechanics::variables_for`](../../../core/battle/src/variables.rs) 中登记初值，再按持有者和同一个键填写 `Mechanics::resource_limits`。[`ResourceLimit`](../../../core/battle/src/model/resource.rs) 指定下限、固定上限或作为上限的同一持有者字段，以及连续数值或整数点数。整数余额和端点的绝对值最多为 2^53 − 1。建场检查初值、端点、上限引用和循环依赖。上限字段和受限字段均须保留，不能清空或兼作计时条。

连续资源按输入的 `f64` 值计算。增减先按精确和限幅，余额、上溢和下限缺口各自舍入。实际增减仍取写入前后的余额差。例如从 `-1e16` 增加 `1e16`，上限为 1 时余额为 0，上限为 −1 时余额为 −1、上溢为 1。余额和费用均为 10、下限为 `1e-16` 时，付款因缺口 `1e-16` 被拒绝。要补到已知上限，直接用 `Set` 指定目标，避免先计算差值再相加产生舍入误差。见[连续资源回归](../../../core/battle/src/engine/resources/tests.rs)。

整数跨零时先按宽整数计算落点和缺口，结果字段按表达式的 `f64` 精度返回。战技点的请求和溢出可以大于 255。设值时直接保留目标余额，笑点和好活按消耗顺序的反向保留各批额度。若余额、实际变化或事件所需的有符号能量请求无法表示为有限数，结算返回错误。

动态上限下降时按依赖顺序收紧余额，再更新面板和行动资格，最后按写入顺序通知。提高上限保留当前余额。键、局部编号、参演者计数器和共用同一字段的专属终结技余额沿用同一范围，专属资源同时受自身实时上限约束。支付要求按原数额完成。参见[限域回归](../../../core/battle/tests/effects/resource_limits.rs)。

支付时要保留字段下限。例如助战次数为 2、下限为 1 时，可付 1 次。仅剩最低余额时，选招列表移除需要扣次的助战，前台守护跳过无法足额支付的持有者，战技点补回停止扣储备。付款的全部标记和余额在第一次回调前一起提交。见[助战资格](../../../core/battle/tests/session/assist.rs)和[守护付款](../../../core/battle/tests/effects/event_context/prevention.rs)。

[变身实体](../../../core/battle/tests/session/extra_turn.rs)继承变量后，在入场效果前按实体自己的声明限幅。归队时保留实体快照，交还的值遵循原主规则。同批归还动态上限和余额时，先更新上限，再处理依赖它的余额。参演者一次回调中同时更新多个计数器也按此顺序提交。以上静默写入都跳过变量通知和奖励。变身剩余回合由调度器更新，通用效果可读这个字段。普通写入、清空、设置或取消同名纯计时条都会报错。

### 声明装配变量

用 [`variables!` 声明字段并绑定](../../../core/battle/src/variables.rs)。调用 `Skill::bind(&mut rules.variables_for(owner))` 时，`owner` 是持有者的 `UnitId`。同一持有者的不同来源共用编号空间，两个持有者可以分别使用 0 号槽。多字段绑定中途失败时，调用方需回滚已登记的字段或丢弃本次装配副本。

`read()` 与 `read_or()` 按当前求值单位的编号读取，`set()` 写入施放者自身。跨持有者访问时，按目标持有者的登记信息选择字段。已登记的空槽可用 `read_or()` 指定默认值，未登记的编号会报错。字段默认使用 Rust 标识符，显式命名可写 `count as "stacks" = 0.;`。

### 怎样选择变量标识

| 使用场景 | 标识与访问方式 |
| --- | --- |
| 只在一次能力或任务模板调用中使用 | 用 `VariableId` 标记当前帧内的槽位。同号槽在内外层调用中相互独立。 |
| 本人已登记的固定字段 | 通过字段的 `read()`、`read_or()` 和 `set()` 直接读写。对其他单位施加效果时，先确认表达式的求值单位。 |
| 终结技余额和纯计时条剩余行动值 | 分别在建场和创建计时条时绑定持有者内的数值槽。局部写入和共享字段写入遵循相同的限幅与占用检查。 |
| 参演者计数器 | 建场时绑定为 `ResourceId`，写入时保留资源奖励与续时规则。 |
| 目标随战斗变化、动态添加字段或从结果读取 | 用 `ValueKey` 在实际持有者的布局中定位字段。计时条重设和到期监听也用它识别同一来源。 |

`ValueKey` 从完整声明名生成。开启 `diagnostics` 后保留原名，供追踪和回放使用。持有者内部追加的运行时槽按各自的写入顺序分配，清除只移除数值，分支各自追加字段。外部禁止猜测运行时槽号。

### 跨回调引用同一个单位

4.8.0 快照 `dde48a738` 中存在召唤部件后按名称施加、移除状态和切换阶段的配置。将 `BindNamedTarget` 放入 `SummonEnemyWith::on_created`，以 `ContextTarget` 记录实际入场的单位。后续动作或监听用 `WithNamedTarget` 取回同一实例。子效果中的目标序号从 1 开始，结束后恢复原目标和序号。原始实例已经离场或没有绑定时，`empty_effects` 在外层上下文执行一次。明确延后死亡的伤害范围中，原命中目标仍可承受后续分段。

名字使用单独的全场键表。不同来源需要同名私有绑定时，装配方应分配不同键。再次显式绑定会更新该键，`ReleaseNamedTarget` 负责解除。同一预留位的下一名单位有新编号，需重新绑定。重名和未命中时的处理是模拟接口约定，具体配置仍待实测。见[按名绑定的合成用例](../../../core/battle/tests/effects/named_targets.rs)。

### 状态实例变量

用 `ModifierVariable { source, holder, id, key }` 指定施加者、持有者、状态名和 `ValueKey`。来源和持有者分别绑定到单个单位，可以是同一人。读写要求变量键非空，且持有者身上恰有一个匹配的非共享实例。缺少实例或匹配多个实例时返回错误。独立召唤轴和共享镜像不参与查找。

`set(expr)` 在效果执行者的上下文中求值，`read()` 读取当前值。可以用 `dst.set(src.read())` 复制，或把 `read_or(0.)` 和增量组成 `Expression::Add` 再写回。未赋值时 `read()` 报错，`read_or` 使用给定初值，已有的零值照常返回。单位同名变量独立存储。

同源累加、满层刷新和续期沿用实例序号，保留原值。`ReplaceBySource` 等替换、换源和移除后重施会创建新实例，变量从空值开始。`TransferModifier` 随快照转移变量，忆灵的 `Copy` 副本在每次传递时取得当前值，之后双方各自写入。战斗分叉后各自修改。

以上按 TurnBasedGameData 4.8.0（`dde48a738`）中的 `SetModifierDynamicValue` 和 `SetDynamicValueByCopying` 设计，见[合成测试](../../../core/battle/tests/effects/modifier_variables.rs)。施加时可用下文的 `ModifierOptions::variables` 提供初值。刷新时机和多实例选择规则仍待实测。

### 接收者和字段检查

`SetDynamicValue` 的右侧在接收者的变量环境中求值。例如甲给乙写入标记时，本地读取使用乙的布局。要读取甲的充能，应显式指定目标，或先在甲的求值环境中保存快照。直接传入 `Expression::Event` 时，整批接收者使用首次写入前的事件读数。

开启 `diagnostics` 时，`VariableKey` 和 `variables!` 生成的持久变量句柄携带登记名的 96 位摘要。引擎先核对槽号和字段身份，再读取、使用缺省值或写入。甲乙的 0 号槽分别登记为充能和层数时，错用甲的句柄会报错。同名同槽的变身可以复用句柄。显式构造的 `VariableId::new` 没有字段身份，临时帧按编号独立寻址。关闭诊断时编号仍为 `u16`。

### 写入与清除

战斗中的数值变更由[写入入口](../../../core/battle/src/engine/state/dynamic/mutation.rs)检查。普通效果、助战、连击和时刻奖励按接收者的规则更新。终结技余额按实际持有者的上限限幅，活动纯计时条的余量由时间轴维护。变身归队交还已经结算的值，限幅并按需刷新面板，避免重复发放资源奖励或延长增益。

同一笔付款的字段在第一个通知前全部生效。回调读到的事件值保留本笔变化，直接查询变量则得到包含嵌套写入的最新余额。具体顺序见[施放费用与实付记录](effects.md#施放费用与实付记录)和[前台保命](#同段分摊与保命)。

`Battle::clear` 用于消费普通标记，调用方用 `?` 传递错误。重复清除同一标记成功，清除后读取可使用缺省值。清除终结技余额、参演者绑定资源、受限字段及其动态上限、活动计时条或变身倒计时会返回错误并保留原值。需要取消计时条时，用 `SetTimer` 将余量设为零。

### 监听持久变量变化

用 `Trigger::on_dynamic_value_change(owner, key, effects)` 让持有者响应指定键的变化。要让其他单位响应，用 `BattleEvent::DynamicValueChanged`，将 `Trigger.subject` 设为持有者、`action` 设为完整键名。`EventSource` 是写入者，`EventTarget` 是持有者。

`SetDynamicValue`、`SetLocalVariable` 和同槽的终结技余额在限幅后比较。初值或空槽首次赋值建立基线，此后值改变才派发。清除、临时帧、计时条同步和变身归还跳过通知。绑定到 `ResourceId` 的计数器沿用专用的 `on_gain` 等规则。

当状态将来源的变量转化为速度时，`DynamicValueChanged` 回调按写入后的速度选人。`DispelMatching` 写入 `count_key` 后，即使没有监听器，下一项效果也按新速度选人。见[速度转化回归](../../../core/battle/tests/effects/attributes/dynamic_speed.rs)。

在 `Expression::Event` 中用 `DynamicValueBefore`、`DynamicValueAfter` 和 `DynamicValueDelta` 读取旧值、新值和新值减旧值。嵌套回调结束后恢复外层快照。用 `Condition::Compare` 和 `All` 明确端点，例如 `[a, b)` 写作 `x >= a 且 x < b`。旧值在区间外且新值在区间内为进入，反向为退出。

以上为对照 4.8.0 脚本 `OnDynamicValueChange` 制定的接口约定，已用[合成用例](../../../core/battle/tests/effects/event_context/resources.rs)验证。游戏中的初次赋值和区间端点行为待实测。

## 玩家操作与动作执行

### 在玩家回合中登记终结技

`BattleSession::new_player` 和 `PreparedBattle::start_player` 创建敌方自动选招的玩家会话。两种入口都能在默认配置下使用。开启 `diagnostics` 后，还可以用 `interval_events` 读取两次决策之间的事件。

- 在自然回合选招时，可以先插入终结技。额外回合选招期间可以逐人登记，登记后继续为当前行动者选招。每次提交后调用 `advance` 并使用新的决策编号。已登记的队员从候选里移除。
- 动作和主目标选定后、开始结算前，玩家可以在 `Insert` 窗口登记终结技。提交 `None` 结束这次登记。若没有可登记者，会话直接推进。当前动作先执行，终结技到达队首后复查资格、目标和费用，实际施放时才扣费。分叉保留待执行的动作、主目标与排队顺序。
- 分步和连续会话在两次登记之间都检查取消。取消后跳过下一次选招，待施放动作和已登记的终结技都保留原有资源。
- 普通 `Insert` 窗口按单位实例和动作定义记录本次放弃的所有选项。补位、纯效果、登记另一名队员或倒计时归零都保留这些记录。结束监听刚解锁的终结技仍可登记。新动作、换波或 `CycleStart` 开放新窗口。见[插入与轮次测试](../../../core/battle/tests/session/extra_turn/field.rs)。
- 敌方动作、召唤物和追击执行前也有登记机会。[传统召唤物](../../../core/battle/src/engine/timeline/summons.rs)在登记和出手时都核对部署、当前主人和控制限制。失效的召唤命令和失去来源的排期事件跳过施放前登记。两次欢愉技之间可以登记，整段阿哈时刻完成后再执行。分段选敌使用独占窗口。
- `Mechanics::action_input_permissions` 按单位和动作标识设置操作权限。可开放给所有就绪队员、独占面板，或保留指定队员的登记权限。未指定时使用组装层的绑定。受控行动按实际选中的动作检查权限，登记期间保留该动作，恢复施放时再选敌。选择助战时，登记人须同时符合交出行动者的准备权限和施放者的助战技能权限。
- 普通回合和各层额外回合分别保留准备记录。手动和自动队员都按回合持有人最近一次准备输入的权限登记终结技。准备限制面板且仍有可用的回合操作时，先完成原回合的选招和施放，再执行已登记的终结技。只剩终结技时，`Insert` 窗口和已登记请求的施放前都沿用准备权限。插入回点后由原队员继续选招。见[准备与登记测试](../../../core/battle/tests/session/registration/preparation.rs)。
- 优先额外回合可以打断选招。若已指定招式，排在它之前的普通或免费终结技先按原回合的准备权限处理登记。额外回合使用自己的面板，收尾后按[原回合的选招资格](timing.md#开场后选招)决定是否恢复。
- 换波时清空所有待执行的插入请求，包括普通和免费终结技。同波补位和转阶段保留仍然有效的请求。

4.8 的登记时机依据玩家反馈与合成场景，面板例外仍待实机确认。参见[登记、分叉与取消](../../../core/battle/tests/session/registration.rs)、[换波和转阶段](../../../core/battle/tests/session/extra_turn.rs)、[召唤物与敌方行动](../../../core/battle/tests/timeline/traditional_summons.rs)。

### 实例号与操作位置

[UnitId](../../../core/battle/src/model/unit.rs) 标识本场战斗中的一个具体实例。手写场景按友方、全部波次的敌人、忆灵、按主人排序的变身实体从零连续编号。移动、暂离、复活和首领原地转阶段沿用原编号。同模板敌人和退场后重召的忆灵各有独立编号。[替换计划敌人](../../../core/battle/src/model/identity.rs)时，位置编号和计分权重保留，移除原敌人的专属规则、动作面板权限和关联监听。自定义登记权限中的单位须在场景中声明，被替换的登记者按未参战处理。

例如一名队员对两波各一名敌人，三者编号依次为 0、1、2。队员的忆灵预留 3 号。若第一波就召唤，公开单位列表依次为 0、1、3，此时 `Operation.actor == 2` 对应 `observation.units[2].id == UnitId(3)`。第二波出场后 2 号追加在列表末尾。按实例号查询战果时用 `result.units.iter().find(|unit| unit.id == id)`。

[手动提交主目标](effects.md#提交主目标)时传入实例号。诊断 JSON 中单位身份用整数，独立轴用名字，计时条用 `{"owner": 0, "key": "countdown"}`。示例见[队伍换波](../../../core/battle/examples/team-waves.json)和[配套操作](../../../core/battle/examples/team-waves-operations.json)。

### 动作和修饰器

场景按名称声明动作与状态。`AddModifier`、`ApplyModifier` 和 `RedistributeModifier` 引用的状态需要在 `Mechanics::modifier_definitions` 中登记，缺失时建场报告名称。查询未注册状态时按未命中处理。各来源的层数和持续时间由实例维护，重召后旧状态保留原施加者。

**引擎内部**按单位当前的动作表绑定选人规则、操作权限和请求。变身实体与首领后续阶段分别绑定，转阶段时撤销旧表的待执行请求。传统召唤物在行动时核对当前主人。[效果和条件绑定](../../../core/battle/src/engine/declarations.rs)覆盖嵌套效果、监听器、状态层数表达式和属性修正。分支共享不可变声明与绑定表，各自维护运行状态。

[`Effect::Request`](../../../core/battle/src/model/action.rs) 用执行者、动作名和 [`RequestKind`](../../../core/battle/src/model/events.rs) 确定动作。动作效果为本人预选的终结技、额外回合动作和追击在建场时校验。执行者由事件或选人决定时，先解析执行者，再查该单位的当前动作表。

| 请求 | 可匹配的动作 | 同名时的选择 |
| --- | --- | --- |
| `Ultimate`、`FreeUltimate` | 终结技 | 按声明顺序取首个终结技 |
| `ExtraTurn` | 普攻或战技 | 取首个匹配的动作。省略动作名时，取得额外回合后再选招 |
| `FollowUp` | 追击 | 取首个同名追击 |
| `ExtraSkill` | 战技 | 同名战技须唯一 |
| `InsertEffects` | 纯效果 | 名称在整张动作表内须唯一 |

例如普攻和终结技都叫 `enter`，`Ultimate` 请求会选中终结技。入队时保存动作槽位，出队时复查该动作的权限、费用和目标。持续监听要求同名且种类匹配的动作唯一，`PersistentResponse::ExtraTurnSkill` 限定战技。见[动作绑定用例](../../../core/battle/tests/session/identifiers.rs)和[变身选招](automatic.md#变身选招)。

### 预备输入、动作复制和额外战技

在普通战技的效果列表首位填写 `PrepareSkill`，设置每回合上限 `max_uses_per_turn`。每次选择按当前战技阵列绑定目标、付费并执行剩余效果，回到同一回合选招前检查取消。取消时保留本次费用和效果，后续动作尚未执行。免耗和返还也计一次。自然回合、嵌套的额外回合和分支分别保存次数。动作自身回能和回点填零，收益由效果声明。`count_free_sp` 开启时，免耗仍按标价通知消耗监听，`TurnRosterSpentAtLeast` 始终使用本方实付额。准备输入不占行动次数，动作开始与复制窗口留给最终施放。见[预备输入测试](../../../core/battle/tests/session/preparation.rs)。

对敌普攻和战技在绑定目标后派发 `BeforeActionCopy`。在该事件中使用 `CopyAction`，多个请求合并为一个先行副本。`BattleProfile::audiences` 显式指定自身、队友或全队时，附带的对敌伤害也沿用该分类。没有身份配置时可用 `Mechanics::self_target_actions` 声明自身指向的动作。副本和原动作各占一次行动，各自结算收益，只有原动作付费。副本按效果中的选择器完成后续分段，原动作保留手动和自动选人窗口。两次施放前分别检查动作次数、本轮剩余行动值与同刻优先级、权限、动作表和当前阵列，原动作还要能支付费用。若副本改变了姿态，使原动作失效，副本明确请求的 `ContinueTurn` 仍可让行动者在同一自然回合或额外回合继续选招。原动作正常施放时，续选由原动作决定。副本触发的复活罚时耗尽本轮行动值时，若倒计时优先，直接结清当前回合，原动作不再施放和扣费。见[复制与重选测试](../../../core/battle/tests/effects/action_copy.rs)。

`Condition::CopiedAction` 和 `Condition::ExtraSkill` 可以同时成立。对敌额外战技的副本可用 `RequestExtraSkillFromCopy` 再申请一次同名战技，派生战技的副本到此为止。指定队友的战技通过 `RequestKind::ExtraSkill` 和 `Target::ContextTarget` 绑定当前选中的队友。见[额外战技测试](../../../core/battle/tests/effects/extra_skill.rs)。

`RequestExtraTurnOrSave` 按指定优先级排队。出队时本人存活但无法行动或没有可选敌人，改为叠加一层指定状态。变身期间，暂离者可通过自身效果更新状态和能量。归队并回写资源后，以原持有者为主体派发 `FormExit`。见[额外回合与归队测试](../../../core/battle/tests/session/extra_turn.rs)。以上行为由合成场景验证，具体游戏版本的触发条件由装配方提供。

### 名称与执行编号

场景可以直接填写动作名、状态名和能力名。建场时，[声明遍历](../../../core/battle/src/engine/declarations.rs)按完整名称登记引用，[动作表](../../../core/battle/src/engine/action.rs)把同名动作的槽位按声明顺序排列。名称区分大小写。普通请求取首个类别符合的动作，需要唯一目标的请求会拒绝同类重名。具名技能属性按读取时目标的动作表查找，名称空白、缺失或对应多个槽时返回错误。读取当前技能则沿用本次施放的槽。

自动预检使用绑定后的编号比较普攻。变身实体和敌方各阶段有各自的动作表，旧表的预选槽不能直接移交给新表。受控动作各自保存施放配置，同名动作仍可触发同一名称监听。状态条件按状态编号匹配，挂载能力按持有者与名称编号定位。命中收尾任务借用原场景的效果列表，延后执行时沿用其中的声明绑定。

会话分支共享只读编号表，各自维护挂载参数与动态变量。重新建场时从声明重新分配编号。诊断和回放沿用原名。外部临时构造的表达式可以按名称查询。

### 按效果回执继续执行

用 [`Effect::WithResult`](../../../core/battle/src/model/action.rs) 包住一项操作，将依赖其结果的步骤放进 `on_each` 或 `on_complete`。需要其他单位响应时，使用[事件监听](#监听动作效果和状态的执行结果)。要查询回调结束后的当前余额，使用[资源查询](#读资源和实时范围)。

例如，队友恢复能量后，将全队本次溢出量存入执行者的变量。示例中的 `"overflow".into()` 在构造效果时生成 `ValueKey`，结算时用该键定位数值槽。某位队友原有 97 点能量，上限 100 点，本次请求恢复 10 点。即使能量通知中立即扣除 5 点，本笔仍记录实收 3 点、溢出 7 点。

```rust
use battle_core::{expression::Expression, model::*};

let restore = Effect::WithResult {
    effect: Box::new(Effect::ChangeResource {
        resource: Resource::Target {
            target: Target::AllAllies,
            kind: UnitResource::Energy,
        },
        operation: ResourceOperation::Add,
        amount: Expression::Constant { value: 10. },
        on_result: vec![],
    }),
    on_each: vec![],
    on_complete: vec![Effect::SetDynamicValue {
        key: "overflow".into(),
        target: Target::SelfUnit,
        value: OutcomeField::TotalOverflow.read(),
    }],
};
```

- `on_each` 按结算顺序读取单笔记录。对有接收者的记录，用 `Target::ContextTarget` 指向该单位。需要对成功的目标追加效果时，在这里用 `Effect::Conditional` 检查 `Condition::OutcomeIs { status: EffectStatus::Applied }`。
- `on_complete` 读取整批统计。空批次的记录数为 0。用 `OutcomeField::SuccessCount` 统计成立次数，用 `OutcomeField::StatusCount { status: EffectStatus::Resisted }` 统计抵抗次数。多段攻击对同一单位的多次命中分别计数。
- 普通动作中，出手者复活后仍可读取已提交命中的回执。状态回调中的 `WithResult` 沿用原生命检查，出手者换命会中止回调。要在本次 `Hit` 响应使出手者复活后继续处理已提交的伤害，可用同字段的 `Effect::WithCommittedHit`。此时仅已提交的记录执行 `on_each`，`on_complete` 仍读取整批统计。原接收者的生命绑定保持不变，外层同级操作仍按原生命检查。若后续效果要求原执行者仍以同一条生命在场，在 `on_each` 或 `on_complete` 中用 `Condition::OutcomeSourceCurrent` 判断。条件在求值时检查执行者，嵌套回执退出后恢复外层执行者。
- [单笔与汇总字段](../../../core/battle/src/model/outcome.rs)均可通过 `.read()` 参与表达式。嵌套回执退出后恢复外层读数。后续独立动作需要引用本次结果时，在结果分支里显式保存。

要在公式命中后对原目标削韧，将 `FormulaDamage` 放入 `WithResult`，在 `on_each` 中对 `ContextTarget` 执行削韧，再用 `AttackSegment` 包住整个 `WithResult`。这样段末和整次攻击收尾都能读取本次削韧量。需要根据实扣决定是否削韧时，显式比较 `OutcomeField::Actual`。见[伤害回执与分段回归](../../../core/battle/tests/outcomes/damage.rs)。

见[效果回执的记录范围](effects.md#效果回执的记录范围)和[资源结算回归](../../../core/battle/tests/outcomes/resource.rs)。

### 监听动作、效果和状态的执行结果

从 `battle_core::model` 导入 [`Lifecycle`](../../../core/battle/src/model/events.rs)，把 `action.on_start()`、`effect.on_end()` 或 `EffectKind::Damage.on_end()` 传给 `Trigger::new`，再用 [`Mechanics::register_trigger`](../../../core/battle/src/model/events.rs) 登记。动作按标识匹配，效果按变体匹配。同一变体的不同参数共享时点。用 `subject` 进一步指定执行者。节点在开始响应后复查执行资格。正文和同步子效果正常返回且面板提交后，才派发结束通知。空目标和判定失败也可能正常返回。见[效果与响应的执行顺序](timing.md#效果与响应的执行顺序)及[执行边界测试](../../../core/battle/tests/effects/task_hooks.rs)。

[写入后的通知顺序](timing.md#写入后怎么通知)按施加、续期、转移和直接加层区分。监听单位身上的状态时，用 `let mark = ModifierKey::new("cw/status/mark");` 选中具体定义。下表列出可以传给 `Trigger::new` 的时点。

| 时点 | 触发条件 |
| --- | --- |
| `mark.on_add()`、`mark.on_refresh()` | 新增实例，或刷新已有实例。满层刷新也能响应 |
| `mark.on_stack()` | 已有实例实际增加层数。用 `EventValue::ModifierStacksBefore` 和 `ModifierStacksAfter` 读本次写入的前后值 |
| `mark.on_success()` | 施加成功，含刷新 |
| `mark.on_immune()`、`mark.on_resisted()` | 分别报告免疫和抵抗，之后再通知 `mark.on_failure()` |
| `mark.on_dispel()`、`mark.on_remove()` | 驱散移除时依次通知。到期或普通移除走移除通知 |

基础概率判定失败和免控保护按抵抗处理，固定概率未命中直接通知失败。施加任务配置的 `on_resisted` 在 `on_failure` 前执行。见[状态事件测试](../../../core/battle/tests/effects/task_hooks/modifier.rs)。

### 在命中结束时执行子效果

在命中回调内登记 `Effect::AtHitEnd { root, effects }`。设 `root: false` 等当前命中结算，设 `root: true` 等最外层命中结算。一次分摊共用一个边界，同一边界按登记顺序执行。整次受击通知已经离开命中时，直接执行子效果。没有受击通知或命中上下文时会报错。

普通伤害和真伤从本击开始结算时就建立命中边界。[保命付款](../../../core/battle/tests/effects/pending_hits/guard_payment/reentry.rs)期间再造成伤害时，内层任务在返回付款流程前执行。根任务等到外层结算结束，届时再核对各方的生命。分摊段的根任务等整段结算完成。

[任务登记](../../../core/battle/src/engine/effects/after_hit.rs)时保存所属攻击。根队列决定执行时机，子攻击返回后仍能借用原帧，追加任务排到指定队列末尾。`AttackDamage` 读取原帧的最新累计，`HitIndex`、`TargetCount` 和单笔事件读数保留登记时的值。恢复任务时沿用已有的收尾结果。没有关联攻击的任务使用独立空帧，附伤与追击记录留在该作用域。

任务保存登记时的临时变量、资源回执、攻击别名、状态面板快照和选人上下文。常驻变量和实时属性取执行时的值。救援、护卫等反应权限在同步回调内有效。

执行前和继续下一项子效果时，复查执行者、原事件来源、受击者及其共享生命池，还要核对显式借用的面板和召唤部署。执行者须存活。回调使任一必要条件失效时，余下效果停止，已经结算的结果保留。来源倒下与复活的区别见[响应资格](timing.md#响应返回后继续执行)和[嵌套命中测试](../../../core/battle/tests/effects/damage_resolved/after_hit.rs)。

以上接口以 4.8.0（dde48a738）配置中的任务和回调为依据。通知先后、抵抗归类和换阶段处理采用合成用例验证的模拟约定，仍待游戏内核对。

### 按本次状态施加结果执行效果

用 `ModifierOptions` 在施加时覆盖层数上限（`max_stacks`）、重施增量（`stack_increment`）和持续计数（`duration_ticks`）。它们和初始层数一起在选人前求值一次。每名接收者的命中判定独立，失败时保留原实例。加层模式下，增量可为零，负值要求有既存实例且扣减后仍有层数。后续加层和重排沿用实例上限。计数为正整数，计时事件沿用定义。同源续期仍按原规则加一。见[参数与判定组合测试](../../../core/battle/tests/effects/status_events/parameters.rs)。

当状态由其他单位提供时，用 `ModifierOptions::source` 指定存活的单一施加者。例如部件替主人施加状态，可绑定 `Target::EnemySummoner`。命中属性、快照、叠层和事件来源归指定施加者，目标、参数表达式和结果分支仍按当前脚本执行者解释。来源在选人前解析，缺席时跳过。若需要每人以自己为来源，在外层逐人绑定 `ContextTarget`。

当本次施加单独提供概率时，使用 `ModifierOptions::chance`。按每名接收者的上下文计算 `Chance::Fixed` 或 `Chance::Base`，替换定义中的概率。免疫检查优先，基础概率继续计入效果命中、效果抵抗和控制抵抗。每个接收者至多判定一次。省略时保留定义中的规则。

在 `ModifierOptions::variables` 中按顺序放入键和表达式。判定成功后，在每名接收者的 `ContextTarget` 中对所有初值求值，再将它们一起写入实例。施加事件和成功分支都能读取初值。刷新同一实例时，仅覆盖本次指定的键。失败分支不读取初值。空键、重复键和向独立召唤轴写入实例变量会报错。见[状态初值测试](../../../core/battle/tests/effects/status_events/inputs.rs)。

[`Effect::ApplyModifier`](../../../core/battle/src/model/action.rs) 沿用 `AddModifier` 的选人、快照和判定顺序。每名接收者至多判定一次概率。写入、刷新或同源续期成功后，先结清状态事件，再执行 `on_success`。免疫、免控保护或概率判定失败时执行 `on_failure`，即使目标仍持有旧状态。子效果用 `ContextTarget` 读取接收者，执行完再处理下一人。已失效的目标和已消耗的免死保护跳过两条分支。

以上是依据 4.8.0（dde48a738）状态施加回调配置制定的接口约定，见[状态回归](../../../core/battle/tests/effects/status_events/outcome.rs)和[随机回放](../../../core/battle/tests/diagnostics/recorded_random.rs)。抵抗回调和失败回调同时出现时的执行顺序仍待实测。

### 状态监听单位事件

`BuffApplied` 和 `DebuffApplied` 以接收者为事件主体和目标，以本次施加者为来源。`AppliedModifier` 和 `AppliedModifierGroup` 可以匹配本次写入的状态。每次成功施加、刷新或 `ExtendBySource` 同源续期，增益派发一次 `BuffApplied`，负面或控制派发一次 `DebuffApplied`。带弱点的状态先派发一次 `WeaknessApplied`。回调按更新后的速度选人。逐个施加全队增益时跳过先前回调已收回的忆灵。`AddModifierStacks` 直接加层时，每个确实增加层数的目标派发一次。满层、状态缺失和同步副本跳过。参见[状态事件测试](../../../core/battle/tests/effects/status_events.rs)。

按状态名登记 `ModifierTrigger`。持有者是事件主体时用 `Mechanics::modifier_triggers`，是事件目标时用 `Mechanics::modifier_target_triggers`。引擎先结清到期，再按优先级执行响应。同档依次执行主体状态、目标状态和场景监听，详见[回调优先级与调度](timing.md#回调优先级与调度)。每个实例按规则响应一次，层数和忆灵共享副本不增加次数。同源叠层和满层刷新保留本次事件尚未执行的响应。移除或替换使原实例尚未执行的响应失效。同档主体状态刚施加的目标状态可参加本档的目标收集。

效果沿用状态原施加者的身份，即使施加者已倒下。`SelfUnit` 指施加者，事件来源和目标保持原义。例如在 `AfterBeingAttacked` 中，`EventTarget` 指受击的状态持有者。

### 按脚本时间合并效果

如果装配时已经知道每条轨道的等待时间，用 [`model::script::parallel`](../../../core/battle/src/model/script.rs) 排列效果或带来源位置的任务。每轨从零秒开始，`Step::WaitUntil` 等到指定时刻，`Step::Wait` 增加一段等待。各轨按秒累计，排序时把任务时刻舍入到最近的纳秒。因此等待 0.1 秒再等 0.2 秒与直接等到 0.3 秒视为同刻。同刻任务按轨道登记顺序执行，同一轨内保持原顺序。此处只确定动作内的先后，战斗行动值和随机源保持不变。

例如按 4.8 的并行攻击配置，先合并双方的命中和结束标记，再把已经绑定的效果交给动作。两次伤害之间的资源变化保留在原位。遇到依赖战斗状态的分支或回调，保留它的执行条件，避免提前执行所有子任务。同刻顺序是模拟约定。

### 执行条件循环和未绑定任务

按 4.8 脚本的条件循环结构，`Effect::RepeatWhile` 每轮开始前读取条件，循环体写入的变量可让下一轮立即停止。`max_count` 在入口求值一次，显式为零时直接跳过条件和循环体。省略上限时，如果执行一万轮后仍需继续，模拟返回错误。固定次数循环仍用 `Effect::Repeat`。

把尚未绑定的任务或缺失引用留在原分支中，用 `Effect::PendingTask` 保存源文件、JSON 指针和任务类型。执行到该位置时，错误包含 `文件#指针` 和任务类型。未进入的分支、零次循环以及未触发的监听不会报告其中的待核查任务。修正输入后从原始场景重试。见[脚本分支测试](../../../core/battle/tests/effects/script.rs)。

### 联合攻击与受击累计

伤害事件（含致命伤害的 DeathRattle）可用 `EventValue::TargetAttackDamage` 读取截至本击、该受击者本组的扣盾前伤害，包含溢出。组内累计启用时，攻击方对敌方造成的附伤、分摊可以先于接收者的第一次直击入账。首次直接确认之前按部位和生命池的本次生命累计，确认后按该单位保留本组累计与资格。只有附伤或分摊的目标没有组末受击资格。见[逐目标累计测试](../../../core/battle/tests/effects/damage_resolved.rs)。

`UnitAttacked` 读取组末受击名单冻结时的组内累计。普通攻击组把持续伤害计入逐目标金额，整次 `AttackDamage` 排除持续伤害。真伤在普通组内保留单笔读数，两项累计均排除真伤。独立伤害取本击。读取逐目标伤害或使用受击回调等机制时，引擎才启用组内记录。

同一列表中相邻的 `AttackInstance` 与 `LinkedAttackInstance` 自动组成联合攻击。两者各有攻击编号、来源和 `AttackCompleted`。`Effect::JointAttack` 也能显式划定联合范围，子效果按自身声明决定是否另开攻击。范围内同一事件深度的伤害带有 `EventFlag::JointAttack`，伤害事件中的 `TargetAttackDamage` 跨出手者累计每名目标的金额，包括持续伤害和真伤。嵌套监听独立结算。见[联合攻击用例](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)和[亡语用例](../../../core/battle/tests/effects/death_rattle.rs)。

4.8 的部分攻击在双方出手结束后才结算死亡。用 `Effect::DeferDeathSettlement` 包住这段效果。每次命中立即计算伤害、扣血并通知损血与命中。对方生命归零后，原主目标、扩散阵位和直接群攻仍可命中它，后续溢出伤害不会重复扣血。固定弹射首段和已预选的齐射落点沿用直接命中的规则。默认选区按血量、评分或随机选敌时仍从存活者中选择。普通状态施加和群体驱散按存活名单选人，并在每人结算前复查。跳过的目标不触发成功或失败分支，也不计入移除数量。普通联合攻击沿用逐段死亡判定。

在 `TargetSelection` 中选用 `TargetArea::AllIncludingPendingDeath`，可让仍在场且等待死亡判定的单位参与条件筛选、排序和抽取。`include_unselectable` 单独控制是否包含暂时不可选者。本人或队友的直接 `AfterAttack` 回调用 `TargetArea::AttackTargetsIncludingPendingDeath`，范围限于攻击结束时固定的命中名单。两种选区都可通过 `ContextTarget` 读取待结算者的生命、状态类别及对应来源的标记。常规选区、攻击者与借用面板仍要求存活。独立监听中的伤害仍需满足原有命中条件。以上是模拟约定，游戏内不同回调的可见时点待实测。

攻击者在 `AfterAttack` 或 `AttackCompleted` 监听器中追加直接命中时，`RetargetAttackRandom` 可在本次回调派发期间选取这些目标。正式命中名单、遍历、队友重选和限定分摊仍使用原攻击的命中记录。显式子攻击有自己的名单。见[收尾重选测试](../../../core/battle/tests/timeline/attack_instances.rs)。

范围结束时先处理所有濒死救援，再逐个处理复活、登记转阶段或退场。搭档被控制或召回也会完成已登记的结算。同层嵌套沿用外层边界，独立监听另行处理。游戏内已确认搭档打完后统一结算死亡。模拟保留致死命中的来源、目标、命中序号和当时的逐目标累计。延后救援、判死及其登记的[命中结束任务](../../../core/battle/tests/effects/damage_resolved/after_hit.rs)回到原攻击，`AttackDamage` 读取该攻击的最新累计。目标在范围内恢复生命时，撤销该实例的记录。再次归零时，按新的致死顺序登记。救援与归属时点仍待实测。见[延后死亡用例](../../../core/battle/tests/timeline/memosprites/joint_attack/deferred.rs)和[恢复后再次致死用例](../../../core/battle/tests/effects/damage_resolved/tags.rs)。

受控普攻由搭档先出手时，先检查搭档的在场与行动资格。首次需要主目标时，按原施放者的动作槽和当前嘲讽选敌，再检查搭档能否攻击该目标。搭档无法行动或命中分支未触发时，保留下一次随机抽取。同段双方共用主目标，原目标死亡后取消依赖它的联动攻击。

忆灵在自身行动的 `DotAttack` 中被召回时，已预留的当前一击继续结算，后续目标停止。联动者在每次出手和处理下一名目标前复查行动资格。联动忆灵使用 `DotAttack` 时，引擎在 `BeforeDamage` 和 `BeforeDotHit` 回调结束后分别复查原实例的行动权限。若忆灵被召回或失去行动权限，跳过本击余下的回调、命中登记、伤害和分摊，目标的隐藏弱点保持原状。先前有效的命中和分摊保留。重召的忆灵可参与下一次联动攻击。见[联动中断测试](../../../core/battle/tests/timeline/memosprites/joint_attack/interruptions.rs)。

### 亡语与同阵营受击

在本人 `DeathRattle` 中用 `RequestDeathRattle` 对仍可选中的击杀者反击。自爆等自行选择作用范围的动作使用 `RequestUntargetedDeathRattle`，引擎跳过主目标绑定，同阵营击杀也能触发。两种请求共用免费追击校验、亡语队列、行动额度和补位时序。

单位直接攻击同阵营的其他单位时，受击者可以响应 `BeforeBeingAttacked` 和 `AfterBeingAttacked`。旁观者的 `UnitAttacked` 和前台受击通知仍限定敌对攻击。参见[连锁亡语与屏障用例](../../../core/battle/tests/effects/untargeted_death_rattle.rs)。

在 `AttackCompleted` 上判断监听者是否被其他单位命中时，组合使用 `AttackHitSelf` 和 `AttackFromOtherUnit`。前者检查命中名单，后者按本次攻击记录的出手单位排除自身。[传统召唤物](../../../core/battle/tests/timeline/traditional_summons.rs)按本次攻击的主人判断，受控召唤物的事件主体仍是召唤轴。

可控召唤物自然行动或收到立即行动指令时，`AttackStart`、`BeforeAttackHit`、`AttackSegmentEnd`、`AfterAttack` 和 `AttackCompleted` 都按轴名匹配监听。事件的单位来源取本次出手时的主人，和伤害结算一致。`Target::EventSource` 可以选到主人，同阵营、队友、敌方和自身判定也使用该单位。按主人 ID 筛选事件主体的监听不会重复触发。一次性召唤物保留独立轴来源。招式内声明的命中别名按本次出手的主人读取，受击前、分组标记、伤害结算和回放都采用这份分类。忆灵用自身单位身份。见[攻击来源回归](../../../core/battle/tests/timeline/traditional_summons/attack_source.rs)。

### 持续伤害与裂伤

裂伤按状态选择计算方式。`Property::MaxHpBleed` 用属性值保存每层生命比例，`Property::CappedBleed` 另以施加时的来源攻击力限制每层伤害。两者在自然结算和引爆时都重读目标生命上限，沿用技能持续伤害的来源快照、层数与普通伤害乘区。

同名状态可以用 `StackMode::AddGlobal` 跨来源累加到同一上限。每次成功施加都刷新寿命和普通属性。换施加者时，后续响应与持续伤害使用新来源及其快照。同源续层保留首次保存的攻击面板。`Property::FormulaDot` 的表达式给出每层基础伤害，直接用 `TaskTemplate` 作用域的变量提供时，同源刷新会更新每层基础值。

技能持续伤害可用 `Property::BaseDamageDot(element)` 在施加时保存表达式给出的每层基础伤害，同源刷新时保留首次基础值。自然结算和引爆按 `ByBaseDamage` 处理，保留原施加者、属性、持续伤害事件、分摊及护盾结算。`StackMode::Independent` 让同源每次施加各自计层、计时和取快照。查询、延长、引爆按实际实例的元素筛选，虚数等特殊元素也可匹配。普通攻击力倍率持续伤害和击破持续伤害仍限物理、火、雷、风。

### 屏障

`Effect::Shield` 按目标现有个人盾总量限制本次新增量。`LayeredShield` 按施加者和编号独立封顶，`ShieldMode::Stack` 在剩余容量内叠加，`Replace` 覆盖盾量与时长，`KeepStronger` 取原余额和封顶后新盾量中的较大值。叠加和保留较强盾时取较长的持续时间。

单独施放 `Effect::TeamShield` 时，技能范围为全队。`ShieldedCharacters` 计入受队伍盾保护的存活角色，同时持有个人盾的角色只计一次。`Effect::TeamShield` 把护盾量加成应用一次，同侧当前及后续入场的单位共用这一份容量。相同来源和编号再次授盾时覆盖余额。不同来源或编号的盾层按授予顺序扣减。伤害先扣队伍盾，再按原顺序扣个人盾，溢出部分扣受击者生命。施加者死亡或永久离场时清除其共享盾。共享生命的部位同步主体的当前生命和生命上限，主体死亡时一并清除部位授予的队伍盾。

每层按上一层留下的伤害继续抵扣。穿透护盾的余量用于扣血，`ShieldAbsorbed` 累计各层实扣量，全部挡下时记录整笔伤害。全额吸收的命中保留破盾通知，跳过损血通知。见[护盾结算测试](../../../core/battle/tests/effects/event_context/shields.rs)。

盾量净增加时才派发 `ShieldGained`，`ShieldAmount` 取增加量。队伍盾以施加者为主体派发一次。`ShieldBroken` 的主体为耗尽这一层的受击者，来源保留授盾者。个人面板和 `TargetHealthField::Shield` 显示个人盾与当前共享余额之和，统计全队容量时共享余额计一次。

`Property::BlockDamageExcludeDot` 使持有者在分摊和扣盾前抵挡普通伤害、真实伤害和直接击破伤害。技能及击破持续伤害的自然结算和引爆均可穿透。锁定韧性时同时配置 `Property::ToughnessLock`。

用 `ModifierTrigger` 监听 `AfterBeingAttacked`，以 `Condition::TriggeredBlockDamage` 判断该目标在本攻击组是否实际抵挡过正伤害，再由状态决定扣次或移除。一次多段攻击按受击组判断，群攻逐人记录。前台角色的充能保护仍由 `GuardAttackTarget` 处理。

## 自动战斗与外部策略

[`simulate`](../../../core/battle/src/engine.rs) 用[内置自动战斗](../../../core/battle/src/engine/automatic.rs)选择动作、默认主目标和分段技能。每个决策窗口先检查动作费用、合法目标和状态限制，结合助战、变身与强化偏好筛选候选。独立动作沿用声明顺序，终结技按插入优先级处理。批量模拟直接读取当前战况，省去每次选招构造完整观测的开销。

扩散、标记群攻和治疗可显式指定对照普攻。两招在当前窗口都可用时，战技得分严格高于普攻才胜出，同分选普攻。调换两招的登记顺序，比较结果保持一致。手动列表保留声明顺序。

普攻和扩散战技各自在当前阵列中比较可选中心，计算邻位分时保留两侧可命中的目标。可通过 [`blast_precheck`](automatic.md#战技预检) 单独配置选招评分。正式选敌重新读取动作的评分和偏好，`enemy_bonuses` 只在正式选敌时加分。

按 4.8 模拟约定，单攻、弱点击破和邻位权重全为零时，默认基础分为 100，`HealthWithBase` 可指定底分。`HealthWithNeighborFactor` 按目标强度档位另加 `strength × 档位` 分，`HealthWithDotBonus` 给带持续伤害的目标另加 50 分，多个来源和层数只加一次。启用 `prefer_lowest_hp` 时，可选主目标中当前生命最低的首个单位再加 1 分。

标记群攻按覆盖范围统计标记，指定队友的治疗按合法人选计算最低生命比例。随机目标在动作执行时抽取。见[自动选招与目标配置](automatic.md)、[阵列与操作顺序测试](../../../core/battle/tests/session/detached.rs)和[自动评分测试](../../../core/battle/tests/session/detached/scoring.rs)。

4.8.0 的黑塔实测记录（内容分支提交 `40a7d075`）中，面对单个约剩 10% 生命的精英且有 2 战技点时，自动选择普攻。按项目模型两招均为 90 分。同分选普攻是据此采用的模拟约定，客户端内部比较顺序和其他角色的同分行为仍待实测。

外部策略通过 [`Policy`](../../../core/battle/src/decision.rs) 或分步会话接管可手动操作的单位。`decision::Automatic` 是取合法列表首项的外部策略，可用于对照。[强化普攻测试](../../../core/battle/tests/session/enhancement.rs)展示了内置策略跳过强化时，外部策略仍可选用强化的场景。

[会话](../../../core/battle/src/engine/session.rs)处理后台单位的控制权、插入顺序和已指定的强制行动。[操作规则](../../../core/battle/src/engine/operations.rs)检查权限、资源和合法目标，并执行提交的操作。省略主目标时沿用内置选人规则。

## 调度与场景输入

- 状态默认由原施加者执行。需要另指定治疗者时，使用 `Effect::HealBy` 选择提供治疗加成和触发治疗事件的单位。效果仍在原执行者的上下文计算基础量和选择受疗者。
- 我方、敌人和独立轴提供的笑点共用余额。正增量触发全局事件 `PunchlinesGained`，通过 `ResourceAmount` 和 `PunchlineTotal` 读取本次增量和增加后的总量。单位提供时 `EventSource` 指向提供者。开场发放和时刻返还没有单位来源。无阿哈时刻轴也能获得笑点。`SpendPunchlines` 按当前余额扣除整点，把新余额和执行者指定变量中的实付量一起提交，保留不足一点的余额。扣除不触发获得事件。`GainDynamicPunchlines` 读取表达式并复用笑点获得流程。
- [优先级表](../../../core/battle/src/model/priority.rs)区分事件、插入行动和插入能力。[持续条件](timing.md#战场结算与下一次行动)在战场结算时复查，纯效果用 `Action::insert_effects` 登记。追击通过独立动作执行。敌人战吼在救援队友之后、阶段切换之前执行。纯效果可用 `InsertAbilityRule.condition` 在出队和开始通知后复查资格，失败时分派 `InsertEffectsAbort`。持续监听还会在申请前检查该条件。
- 普通插入动作出队后若因控制、施放条件、目标或费用失效，在施放前派发一次 `InsertActionAbort`。监听可按执行者和预选动作名清理准备状态，`EventTarget` 沿用原先绑定的主目标。未选招的额外回合没有动作名。改存状态、复放替代回合、召唤命令失效、撤销排队、换波清队列和模拟取消按各自流程处理。开场已有战果时直接返回。见[插入动作中止测试](../../../core/battle/tests/effects/insert_abort.rs)。
- 在逐目标作用域内，使用 `Condition::CanAct` 查询指定单位的行动权限，用 `HasStatusKind` 查询控制等状态，用 `ToughnessBroken` 查询击破。三者读取同一已绑定的存活目标。仅禁止追击时仍可行动，控制状态包含共享状态、不可驱散控制和击破控制。
- `SuspendEnemyActions` 暂停敌方行动，`SuspendCycleCountdown` 暂停轮次。通过 `mechanics.currency_wars_revival` 安装复活倒计时，个人正罚时要求场景已安装倒计时。
- 传统召唤物直接配置 `speed`。`turn_ticks_on_actor` 的计时范围见[到期前后能读到什么](timing.md#到期前后能读到什么)。灼烧采用火属性持续伤害。弹射和盾量上限都接受表达式，固定值使用常量。

## 规则与验证

- [引擎](../../../core/battle/src/engine.rs)推进时间轴、选招、状态与事件。[共用机制](../../../core/battle/src/mechanics.rs)提供属性、表达式和效果计算。[共用规则](../rules/README.md)维护需要与运营一致的输入类型。
- 场景至少提供一波敌人，每波至少一个单位。启用有限队列时，把所有敌人按入场顺序放进同一波，用 `queue_capacity` 指定槽位数，最少一个。首波、换波和补位都遵循 `inactive_turns`。停用的零速敌人可以声明零基础速度，跳过随机入场延迟，仍可受击并响应插入请求。开启自然回合的敌人需要可计算等待时间的正速度。
- 4.8 换波按玩家反馈实现。动作中途清场时，先执行该次施放的剩余效果、结算收益并派发 `ActionEnd`。该次施放的余段留在旧波次结算。亡语结清后、下一波敌人入场前，清空所有待执行队列，包括普通与免费终结技、额外回合、追击、召唤物插入、额外战技、纯效果、单独请求的欢愉技和额外阿哈时刻。已经开始的时刻和联动继续完成[剩余施放与压轴](../../../core/battle/tests/effects/elation/moment.rs)。未执行的请求不扣费、不重新抽取目标。新敌人入场和 `WaveStart` 产生的请求正常排队。同波转阶段、有限队列补位沿用原队列，执行前复查资格和目标。见[换波测试](../../../core/battle/tests/session/wave_queue.rs)与[追击回放](../../../core/battle/tests/effects/ally_follow_up.rs)。具体技能跨波行为待实机核对。
- 开场和结束监听引起的转阶段、亡语和补位先结清，再决定选招或收尾。仍可插入终结技时，补回战技点后可以继续本回合。见[战场结算与下一次行动](timing.md#战场结算与下一次行动)和[会话边界测试](../../../core/battle/tests/session/boundary_cases.rs)。
- 预选和现场选招都在额外回合开始后复查行动权限、目标和费用。换表时核对原动作定义。两者均可在 `SelectNextEnemy` 处重新选敌，整次施放共用一次付费和动作计数。见[从选招到施放](effects.md#从选招到施放)。
- `SelectNextEnemy` 只列出当前可选的敌人，首段的友方选择和权重在这里结束。每个选人点独立判断可用目标。某一段无人可选时跳过该次选择，后续效果解除禁选后，下一段仍提供玩家选择窗口。跨段的[攻击收尾](#攻击收尾与触发次数)按余下效果的声明决定。参见[分段选敌测试](../../../core/battle/tests/session/segmented_turn.rs)。
- [插入、收尾与轮次切换](timing.md#插入收尾与轮次切换)按队列优先级和本轮剩余行动值处理。额外回合打断普通选招时，仍保留结束前的终结技插入机会。
- 助战与普攻强化或取消共用动作时，按当前选招者决定用途。本人预览和取消时不接受主目标，保留助战次数。取消后回到零费档。队友选择同一动作时，按助战配置选人，由登记者消耗助战次数，回合仍归交出行动的队员。见[共享操作测试](../../../core/battle/tests/session/enhancement.rs)。
- 急救执行效果，保留原有动作计数。若时间、动作数、轮次和波次均未变化，连续调度超过 10,000 次会返回错误。这项检查也覆盖同一次施放内的分段操作和反复切换的普攻强化档位。连续策略和分步会话在[切换档位](../../../core/battle/tests/session/enhancement.rs)后都能响应取消。下一档普攻必须可以在当前回合直接选择，才能使用强化。自动策略跳过某一档时，手动选招仍可进入该档。充能必须消耗剩余次数，释放必须减少蓄力值且不能增加剩余次数。整次施放计一个动作，见[蓄力与释放测试](../../../core/battle/tests/session/charge_sequence.rs)。
- 同一事件按[回调优先级](timing.md#回调优先级与调度)执行。监听引发的事件当场结算，然后继续外层事件。状态的快照在施加时读取指定属性区。替换旧状态时，新值的表达式能读到旧状态，刷新时需要排除自身的效果应先移除旧状态。
- 复活、保命、治疗和直接恢复生命会刷新依赖存活或当前生命的速度。行动轴保留已走距离，剩余距离按新速度计算。参见[属性回归](../../../core/battle/tests/effects/attributes.rs)。
- 新机制先在[战斗测试](../../../core/battle/tests/battle.rs)中用可手算的单位复现。检查临界值、触发顺序、目标变化和分支独立性。涉及随机行为时记录场景、种子和操作序列。
- 伤害、治疗、护盾和行动值以 [HSR_Nous 的固定版本](https://github.com/pzc2004/HSR_Nous/tree/f8935ddb407b297732fbd3c624d55897e3e648b9)为参考。随模块保留 [MIT 许可声明](../../../core/battle/HSR_NOUS_LICENSE)。本项目使用 [GPL-3.0-only](../../../LICENSE)。

```powershell
cargo test --locked -p battle-core
cargo test --locked -p battle-core --all-features
cargo clippy --locked -p battle-core --all-targets --all-features -- -D warnings
```

## 共享阶段

建场时将阶段名、规则和成员的单位规则编号绑定到同一阶段。事件发生时按当前场上顺序筛选存活成员，补位或复活的实例沿用模板的成员资格。成员通知使用阶段声明中的原名。无倒计时的阶段可以与排期事件同名，阶段切换和事件改期分别操作各自的状态。

`Effect::SetSharedPhaseThreshold` 修改当前场上这一组成员的进入门槛。调整时保留进度，达标后按原优先级请求切换，调高门槛后进度不足会撤销待进入请求。写入进度标记触发回调时，回调结束后按最新门槛和进度判断是否进入阶段。若回调重设了阶段或推进了进度，当前循环停止向后续成员写入旧进度。生效期间调整时保留倒计时和待退出请求，新门槛用于下一轮累积。最后一名成员离场后恢复场景初始值。

在 `Mechanics.shared_phases` 登记 [SharedPhase](../../../core/battle/src/model/scenario.rs)，用 `phase_members` 关联单位。至少有一名参与者存活时，同阵营的指定事件每次累计一点。建场时检查阈值在 1 到 10000 之间，且不超过进度状态的层数上限。进度层数显示当前累计值，累加型状态只补差额。入场或复活的成员按当前阶段同步状态，入场或复活本身也可计数。达到阈值后按插入能力优先级切换，进度状态替换为生效状态。换波撤销排队中的切换，仍在场的成员保留进度。进度已满时，新波次的下一次计数事件可重新申请切换。若换波前全体成员已经提前退出，换波时同步关闭阶段计时，新波次从第一次计数开始累计。成员可按指定事件提前退出，最后一名参与者退场时清空进度和待执行的切换。

[运行时](../../../core/battle/src/engine/independent/phase.rs)按场次保存进度。配置速度时，阶段开始会启动一条独立行动轴，到期后插入结束效果。轴的阵营跟随阶段，成员更替不改变剩余时间。用 `Effect::SetSharedPhase { key, active }` 立即切换。重设会清空累计进度，取消已排队的切换。开启时让存活成员同步进入，并从头计时，关闭时停止计时。成员获得或失去生效标记时分别派发 `SharedPhaseEntered` 和 `SharedPhaseExited`，触发器按成员和阶段名匹配。刷新倒计时保留已在阶段中的成员，只有标记发生变化的成员收到通知。回调改变阶段开关时，旧切换停止写入和通知，即使回调关闭后立即重新开启也以新一轮为准。主体复活时重新核对所有共生部位的阶段标记，每名变更成员各收到一次通知。退出回调重新积累的进度留给下一轮。参见[共享阶段测试](../../../core/battle/tests/effects/shared_phase.rs)。

## 攻击期间的伤害分摊

在 `Mechanics.damage_shares` 登记状态名与分摊比例。需要限制在攻击内时，在 `attack_damage_shares` 用同一个状态名登记承接资格。Alive 要求实际承接时仍存活，AliveOrPendingZero 也接受零血待结算的施加者。普通分摊和队伍均摊沿用各自原有规则。

攻击帧记录已经受击的目标。限定分摊只对本帧受击者生效，持续伤害跳过，分摊份额直接结算并携带 SharedDamage 标记。每段先分配份额，再按规则复查承接资格。目标归零只结算一次濒死，退场后的新命中重新选取承接者。需要整次攻击后消耗保护时，在状态的 AfterBeingAttacked 监听里移除状态并发放奖励。

`AfterAttack` 追加的普通伤害和欢愉伤害在命中预览和结算时沿用所属攻击的编号和命中序号。攻击者的附伤按收尾时的受击名单判断限定分摊，`GuardAttackTarget` 继续抵挡该攻击对指定目标的伤害。监听器另起攻击时使用自己的受击名单和护卫，结束后恢复父攻击。每份分摊独立扣盾和扣血，`AllyHpLostOncePerAttack` 在同一次攻击内对每名实际损血的友方各通知一次。另起攻击时重新计数。见[分摊命中回归](../../../core/battle/tests/effects/damage_resolved/shared.rs)。

依据 4.8 Monster_W2_Beast01_05_Ability 的 OnBeforeBeingAttacked、HitDamageSplit 和 OnAfterBeingAttacked。Mask_AliveOrLimbo 暂按引擎的 pending_zero 窗口处理。跨命中持续时间待实测。[分摊测试](../../../core/battle/tests/combat/attack_share.rs)覆盖双向群攻、攻击收尾移除、独立持续伤害与退场。

## 控制状态指定动作

把状态名登记到 `Mechanics::control_basics` 时，受控者用本人当前可用的普攻攻击随机对手。引擎检查形态、替代招式、资源与目标限制，按动作表顺序选第一项符合条件的普攻。强制普攻先按普攻类别确定目标阵列，再检查敌人标记等选人条件。普攻照常支付费用、恢复战技点和能量。没有合法普攻或目标时结束本次选招。一个状态同时登记固定控制动作与本人普攻会在建场时报错。参见[控制动作测试](../../../core/battle/tests/session/control_actions.rs)。

按 4.8 模拟约定，受控普攻首次使用 `AbilityTarget` 时，按当前状态从新到旧检查强制嘲讽来源。优先选择仍符合本招要求的来源，没有合格来源时从合法对手中均匀抽取一名。绑定前的效果和回调可以改变这次选择，同段后续命中沿用已绑定的目标。

选招时分析整招可能使用的目标。执行时只为直接攻击预告、主目标选区中心和弹射起点提前绑定。附加伤害使用主目标时，在计算倍率和固定值后、抽取随机元素前绑定目标，借用面板时顺序相同。条件、数值表达式和效果来源也可以首次读取主目标。按实际求值顺序选人，短路跳过的条件和未执行的效果保留随机记录。按接收者计算变量时，仍由施放者的动作槽确定主目标。事件回调和选招检查只读取已有绑定。参见[受控普攻取值测试](../../../core/battle/tests/diagnostics/recorded_random/controlled_reads.rs)。

`DerivedDamage` 先找存活来源，再计算基础量。来源缺席或基础量为零时跳过受击者选择。`ElationDamageBy` 的面板提供者退场、`TrueDamage` 的伤害量为零或 `Detonate` 的倍率为零时也跳过这次选人。来源或表达式本身读取主目标时，仍按原施放者的动作槽绑定。参见[搭档先手与来源召回测试](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)。

显式攻击以主目标命中开头时，攻击开始就能预告该目标。攻击组内先执行条件或概率效果时，按实际执行的分支选人。分支内已选敌时沿用该目标。跳过首击或首段只处理自身效果时，随机记录留给下一次实际抽取。顶层选人点按自身选择器自动结算，`Rescore` 重新评分，`Retain` 优先沿用仍合法的目标。固定种子和[严格回放测试](../../../core/battle/tests/diagnostics/recorded_random.rs)已用合成场景核对抽取顺序。

`Mechanics::control_actions` 以控制状态 ID 登记一项无费用、无收益的普攻。状态由技能按现有命中、抵抗和驱散流程施加。选招前若持有者仍受异阵营存活来源控制，引擎为其随机选择一名其他同阵营目标。受控者占用动作与回合，施加者提供效果上下文，效果中可用 `ActionCaster` 读取受控者。独处时消耗行动并跳过攻击。控制消失后恢复常规选招。多项控制并存时先检查状态实例，再沿用原有主动补控的互妨规则。

固定控制和互妨对 `AbilityTarget` 执行顶层 `InstantDot` 时，提供面板的单位派发一次效果开始和结束。开始响应后固定面板，按受控者的 `mind_control_hits` 分段结算，每段的 `DamageResolved` 来源都是受控者。目标在开始响应或段间换命时，当前节点正常结束，跳过剩余伤害和后续任务。见[受控即时持续伤害测试](../../../core/battle/tests/session/control_actions/instant_dot.rs)。

## 当前回合的行动距离

`Condition::IsTurnOwner` 查询绑定目标的行动轴是否持有当前自然回合。插入技能沿用被打断的回合，独立召唤物行动轴与主人分开判断。`Effect::AdvanceByTurn` 对正在执行的轴累计下次重排量，对其余轴立即调整剩余距离。正数提前，负数延后，群体效果逐人判定。`Property::DelayOnApplication` 在状态成功施加时使用相同的时机。显式的 Advance 和 AdvanceNext 仍分别指定当前距离和下次重排。

`Effect::SetNextTurnDistance` 按执行者的表达式设置目标下次重排的距离。1 表示标准距离，0 表示重排后立即就绪。新值覆盖之前累计的调整，后续 `AdvanceNext` 继续累加。引擎按新距离相对已排定距离的变化检查提前和延后权限。本次等待时间保持不变，重排后恢复常规计时。见[重排距离测试](../../../core/battle/tests/session/engine.rs)。

`Effect::SetActionDistance` 按表达式结果直接设置自然行动轴的剩余距离。比例 1 表示完整一轮，超过 1 可保留多轮等待，0 使用立即就绪的批次顺序。引擎比较写入前后的距离，分别检查提前和延后权限。距离增加时才触发延后移除。正在执行的自然回合与下次重排量保持原状。见[行动距离测试](../../../core/battle/tests/timeline/action_distance.rs)。

4.8 的 Monster_W3_TV_03_Ability 在 ByIsTurnOwnerEntity 成立时同时调用 ModifyCurrentSkillDelayCost 和 ModifyActionDelay。引擎在回合结束时重建距离，因此本回合只计入一次重排量。[行动轴测试](../../../core/battle/tests/session/engine.rs)覆盖队友施放、群体提前与延后、状态附加。插入和召唤物边界按现有行动轴语义处理，待实测。

## 韧性恢复

主韧性数值、剩余主韧性条数和击破状态分别由 `UnitResult.toughness`、`toughness_bars` 和 `toughness_broken` 表示。内容模块用 `Condition::ToughnessBroken` 判断状态，用 `Expression::TargetToughness`、`TargetMaxToughness`、`TargetToughnessBars` 读取已绑定目标。仅凭零韧性无法区分击破和强制退出。

| 4.8 配置 | 引擎接口 | 执行结果 |
| --- | --- | --- |
| ExitBreakState | Effect::ExitBreakState | 从击破切换到未击破，清空附属的额外韧性，保留主韧性。只在切换时派发 BreakEnded。亡语可以对自身使用。 |
| ResetStance | Effect::ResetToughness | ToughnessReset::Full 回满单条，Set 写入指定值，Add 在当前值上增加。按目标计算非负值，上限为单条最大韧性。每次接受重置均派发 ToughnessRecovered，保留击破状态。 |
| ReduceStanceRatio | Effect::ReduceToughnessRatio | 按单条上限的 0 到 1 倍扣减当前值，最低为零。用于重置回调，跳过攻击、击破和重置通知。 |
| SetStanceCount | Effect::ResetToughnessBars | 将剩余条数恢复到 Mechanics.toughness_bars 的装配值，默认一条。 |
| TriggerBreak | Effect::TriggerBreak | 跳过中间条，复用 BeforeBreak、Break 和额外韧性生成，省略属性伤害及攻击削韧统计。ignore_lock 可绕过锁韧。 |

普通削韧沿用弱点、效率和削韧量判定。中间主韧性条耗尽时减一条，切换到下一条满韧性，派发 ToughnessBarDepleted，来源为削韧者，主体和目标为被削韧者。当前段的溢出量丢弃，后续段继续。最后一条耗尽才触发击破及已有的额外韧性机制。额外韧性使用独立的 exo_toughness 和 ExoBreak。

`Property::ToughnessLock` 阻止普通削韧。队伍锁韧通过给受影响的单位施加 `Property::TeamToughnessLock` 表示，同时限制普通削韧和回填。显式重置可用 skip_team_lock 绕过队伍限制，用 forbid_when_empty 跳过零韧性。跳过时不发重置通知。

### 通知顺序

- 在 Mechanics.toughness_recovery 登记的敌人完成自然回合开始结算后，若处于击破且可行动、未被队伍锁韧，先退出击破并派发 BreakEnded，再恢复主韧性条数和数值并派发 ToughnessRecovered，最后开放插入窗口。冻结跳过的回合、召唤物回合和额外回合均跳过自然恢复。
- 两种通知的主体、来源和目标都是该单位。状态可用 ModifierTrigger 监听持有者，其他单位可通过 Trigger 监听。退出通知中重新击破、死亡、复活或切换阶段时，旧回合停止回填。
- 转阶段先更新同批单位的面板和主韧性，随后对原先被击破且恢复的单位通知 BreakEnded，对重置主韧性的单位通知 ToughnessRecovered，再派发 EnemyPhaseChanged。显式技能可独立调用退出和重置，按效果列表顺序结算。

### 配置依据和验证范围

核对 [TurnBasedGameData 4.8](https://github.com/DimbreathBot/TurnBasedGameData/tree/1d1c113d09a6087123687227eb37ebff699fff5f/Config)。GlobalTaskListTemplate 的 Monster_ChangePhase 先退出再回填，Monster_W4_DawnsEye_00_Ability 也有先回填再退出的用例。Monster_W5_Magical_00_Ability 亡语单独退出。Avatar_RuanMei_00_Ability 和 Monster_W3_Clock_01_Ability 监听 OnEndBreak，GridFight_Origin_2002_StageAbility 在 OnStanceReset 后执行 ReduceStanceRatio。Monster_W4_FireProwler_10_Ability_Main03 监听 OnBeingStanceCountDown。

[韧性测试](../../../core/battle/tests/combat/toughness_recovery.rs)和[元素击破测试](../../../core/battle/tests/combat/elemental_break.rs)验证上述模拟行为。强制退出是否派发 OnEndBreak、自然恢复通知顺序、同值重置、队伍锁韧范围、强制击破和跨条溢出规则属于配置推断，待客户端实测。CancelRecoverAnim 仅按表现参数处理。

## 最终伤害公式

状态用 `Property::Restrict(Permission::ReceiveCritical)` 使持有者免受暴击。每次命中按受击前响应后的状态判断。依赖攻击者身份的规则可在 `BeforeBeingAttacked` 施加，在 `AfterBeingAttacked` 移除。同次群攻的其他目标正常判定。免暴将该次暴击率固定为零，保留货币战争的幸运一击判定。

在 Rust 中构造 `Effect::FormulaDamage` 时，常规命中填写 `nonlethal: false`。诊断 JSON 省略该字段时按 `false` 处理。

将 `nonlethal` 设为 `true` 时，本次命中及其分摊伤害先扣盾，再为各自的生命池至少保留 1 点生命。原有生命不足 1 点时保持原值。伤害事件保留结算量，生命损失按实际扣除量计算。回调触发的另一击与同一招的下一段各自判断能否致死。见[非致命命中测试](../../../core/battle/tests/effects/nonlethal.rs)。

默认公式下，`AttackType::Dot` 与 `can_crit: false` 组合按即时持续伤害结算。状态回调优先读取施加者同元素的攻击快照，倍率表达式在回调时求值。显式指定的元素独立于弱点击破的周期伤害类型，量子持续伤害与纠缠可以同时存在。见[公式持续伤害测试](../../../core/battle/tests/combat/dots/formula.rs)。

`Effect::FormulaDamage` 复用元素攻击的来源属性、倍率和固定值表达式。`FinalFormulaType` 选择基础量求值后的计算方式，`AttackType` 保留事件分类。默认公式沿用普通元素伤害。ByBaseDamage 跳过伤害乘区。ByPureDamage 保留目标防御、抗性、易伤、减伤和韧性，跳过常规输出加成和暴击。两者沿用直接命中的阻挡、分摊、护盾与事件流程。已有 TraitDamage 按 ByBaseDamage 结算羁绊基础量，保留 Pursued 分类。击破及超击破的专属计算路径保持原样。

`FormulaDamage` 的 `attack_type` 为 `Dot`、`final_formula` 为 `Default` 且 `can_crit` 为 `false` 时，按 `InstantDot` 的时点结算。需要主动发起攻击并记录持续伤害落点时使用 `DotAttack`。两者都保留持续伤害类别。见[攻击预告与分摊测试](../../../core/battle/tests/combat/attack_share.rs)。

当记录值和实际伤害来源属于不同单位时，使用 `Effect::DerivedDamage`。监听者计算基础量，指定来源提供战斗属性、普通公式面板和伤害归属。它与直接攻击共用三种公式，保留原攻击的目标名单和段号，派发带附伤标记的伤害结算。合成回归覆盖监听者与来源分离、目标抗性、输出加成和事件次数。

规则依据为 4.8 dde48a738 的 AttackData、固定数值伤害奇物和货币战争基础伤害规则。ByPureDamage 的乘区组合暂按击破类配置推断，需实测核对。参见[三种公式的对照测试](../../../core/battle/tests/effects/final_formula.rs)。

## 按状态选敌和植入弱点

手写场景在 `Mechanics::required_enemy_marks` 中按施放者和动作登记修饰器。手动提交、自动选敌和额外请求都检查主目标是否带有该施放者的标记。用 `VulnerabilityFromSource` 把易伤限定到施加者的攻击。

`ImplantRandomWeakness` 以单属性修饰器作为候选。建场时校验候选并绑定编号，执行时排除天然弱点，再按当前附加弱点和缺失属性分配权重。用 `WeaknessCount` 读取去重后的种类数。手写用例见[目标状态测试](../../../core/battle/tests/effects/targeted_status.rs)。

### 已有状态加层

`Effect::AddModifierStacks` 对选中的本地实例逐个加层，沿用各自的上限、来源、快照和剩余时间。缺少状态时跳过。加层后重新计算速度和货币战争属性，忆灵共享状态同步层数，复制状态独立计层。纠缠的自然加层仍按攻击实例去重，技能主动追加与自然加层独立。

### 按命中目标监听状态

`modifier_triggers` 依据事件主体查找持有者，`modifier_target_triggers` 依据事件目标查找，先结算主体。两者均以状态原施加者执行效果。使用 `Hit` 处理每段有效命中，使用 `AfterBeingAttacked` 处理整次攻击。

`modifier_damage_snapshots` 按状态登记元素。施加或替换时复用持续伤害的攻击方面板采集，状态监听中的同属性攻击力附伤沿用该面板，目标防御与易伤实时读取。条件增益和暴击沿用原有结算。切换事件或改由上下文单位出手时隔离快照。

### 共享生命池

在场敌人用 `Effect::ShareHp` 将同伴的生命归入自己的血条。`AllAllies` 可整组绑定，`ContextTarget` 可配合 `WithTargets` 逐个筛选。[绑定前](../../../core/battle/src/engine/state/field.rs)先检查整组选中的成员。主体须在敌方场上存活，且未作为部位加入其他组。新成员须在敌方场上，未加入或持有其他共享组，也没有召唤预留位或独立阶段。重复绑定同一主体时保留原关系。

预留部位通过 `Mechanics::shared_hp_reserves` 声明共享。若召唤者本身是部位，新部位直接接入同一主体。入场时先确定阵位并同步生命池，再派发 `EnemyEntered`。

| 结算对象 | 处理方式 |
| --- | --- |
| 直接受击部位 | 保留站位、速度、韧性、状态和护盾。命中与破盾事件指向部位。群攻击中多个成员时，每击分别结算 |
| 生命池主体 | 统一扣血、回复、记录累计损失和判定死亡。所有关联部位同步当前生命、生命上限和可回复上限。部位受到生命上限修正时仍读取主体上限 |
| 待结算命中 | 同时核对部位和主体的生命版本及绑定关系。任一方换命或改绑到另一生命池时，撤销未结算的相关份额，保留实扣。下一击使用当前生命池 |

启用 `Mechanics::hp_occupation` 时，参战角色或其登记的忆灵使敌方实际损血，且角色存活或正等待判死，才结算[生命占据](../../../core/battle/src/engine/state/vitals.rs)。主体的占据比例增加 `实际损血量 ÷ 主体生命上限 × loss_ratio`，最高为 1。直接受击者或主体的场景编号在 `excluded` 中时跳过本次占据。占据上限和其他回复限制取较低值，随本次扣血同步到全组。见[共享生命与占据测试](../../../core/battle/tests/session/shared_hp.rs)。

主体归零时部位保持关联。部位单独倒下时立即停止同步，死亡清盾引起的上限变化也保留该部位的零生命。若部位有复活次数，复活时重新接入主体并读取当前余额。救援后池内生命仍为零时继续判死或转阶段。见[生命与护盾的结算](timing.md#生命护盾与伤害通知)和[死亡与恢复测试](../../../core/battle/tests/effects/attributes/health/settlement.rs)。

### 战斗中召唤敌方单位

每波先排列正常敌人，再排列召唤预留单位。`replace_planned_enemies` 保留预留位置及其召唤者编号。替换召唤者时清除它登记的副阵列。替换预留单位时清除旧单位的共享生命规则和副阵列成员资格，其他成员保留，最后一名成员被替换时撤销空阵列。见[敌人替换测试](../../../core/battle/tests/session/identifiers.rs)。`enemy_reserves` 将预留编号关联到同波召唤者，预留单位不参与开波、队列补位和全灭判定。`CanSummonEnemy` 同时检查在场人数、队列容量与空闲声明。

`SummonEnemy` 选取施放者的首个空闲声明。多个同类部下共用一组预留位时，`SummonFirstAvailableEnemy` 可为每次召唤指定站位和入场距离。每次从当前召唤者的预留表中选第一个空位。`SummonEnemyAt` 与 `CanSummonEnemyAt` 按波次声明顺序，从零开始数本施放者的预留位。已上场的声明仍参与编号。先校验指定预留编号，越界时返回错误。编号有效但对应单位已在场或队列已满时保留现有阵容。有空位后再检查入场距离和空出阵位的来源。每次入场可选队首、队尾、靠近施放者的一端或施放者前后，后续效果按更新后的站位计算。`EnemyPlacement::NearestAdjacent` 紧邻召唤者插入人数较少的一侧，人数相同时放在后面。该选项对应 TurnBasedGameData 4.8 的 `AroundCaster`。两侧人数相同时的方向沿用 `NearestEnd` 的约定，待实机核对。`EnemyPlacement::Vacated` 在 `EnemyDefeated` 回调中读取事件目标尚未清退的阵位，按在场敌人的先后顺序补入新实例。目标仍占位或已清退时返回错误。[补位回归](../../../core/battle/tests/effects/enemy_entry.rs)覆盖同一位置的连续替换。[战场结算](timing.md#战场结算与下一次行动)时按在场名单清退最终死亡的实例，再补队列空位。新单位原位入场时，下一次决策仅显示新单位占据该格。旧实例保留在历史记录中，退出终结技候选、行动轴和同刻就绪组。

4.8 的 `EnemyPlacement::KeepOnEdge` 用于连续召唤。配置明确要求靠边，首次落侧和不对称阵容的处理待实测。引擎按每次入场前的站位计算，向召唤者两侧人数较少的一端插入，人数相同时先放队首。单人连续召唤四只后，从队首到队尾依次是第 3 只、第 1 只、召唤者、第 2 只、第 4 只。原有单位保持相对顺序。召唤者暂离时按返回位置计数，独立阵列按自身人数从队首开始交替补两端。站位在入场时确定，后续效果可以改变阵位。见[连续召唤测试](../../../core/battle/tests/effects/enemy_entry.rs)。

召唤单位首次入场使用预留编号，重召沿用忆灵的独立实例分配与监听重新绑定。继承生命和设置阵位、行动距离后派发 `EnemyEntered`。显式距离比例直接乘标准距离，入场前用该距离和基础速度检查等待时间是否有限。召唤不额外抽取随机入场延迟。待判定死亡、待转阶段或待复活的敌人仍占用阵位。[共用生命的部位](#共享生命池)随主体保留或释放阵位。死亡回调中，复活次数耗尽且没有后续阶段的敌人才会释放阵位。重召从首阶段技能表开始。挑战总权重按声明计算，同一预留编号仅首次击败计分。

用 `Effect::SummonEnemyWith` 在入场后处理新单位。`reserve` 传 `Some(编号)` 选定预留位，传 `None` 选首个空位。`EnemyInheritance` 默认沿用预留单位的配置。开启 `hp` 复制当前生命和上限，开启 `natural_weaknesses` 用召唤者的自然弱点替换新实例的自然弱点。召唤者的自然弱点表可以为空，缺表时返回错误。临时植入、隐藏弱点和抗性各自独立。

`EnemyEntered` 监听结束后执行 `on_created`，用 `Target::ContextTarget` 指向新实例，`Target::SelfUnit` 指向召唤者。预留位被占用或队列已满时跳过回调。筛选在场部下时，使用 `WithFilteredTargets` 和 `Condition::EnemySummonedBy { summoner: Target::SelfUnit, summon: Target::ContextTarget }`。重召仍按同一预留声明判断归属。见[继承、回调和关系测试](../../../core/battle/tests/effects/enemy_entry.rs)。

4.8.0 的部件技能可用 `Target::EnemySummoner` 取得本波仍存活的直接召唤者。借用面板、指定出手者和命中前复查见[执行者、出手者与面板](effects.md#执行者出手者与面板)。

在复合条件内用 `Condition::ActionName` 匹配正在施放的完整动作。只想监听特定技能事件时用 `Trigger::action`。单段伤害的名字由场景分配编号，用 `WithDamageTag` 包住伤害，回调中用 `Condition::DamageTag` 识别本击。回调另发的伤害默认不继承该标记。见[面板和技能名测试](../../../core/battle/tests/effects/damage_resolved/sources.rs)与[命中标记测试](../../../core/battle/tests/effects/damage_resolved/tags.rs)。

## 独立事件与状态选招

场景按名称分配编号。触发器、排期效果和召唤控制可以分别声明相同的名称。各次运行和会话分支共享具名轴的公开标识、可见性与战斗事件编号，各自维护轴位、当前主人和排期。重新准备场景时重新绑定。观测和诊断沿用声明中的名称。

开场暂存的事件在登记时保留已写入的距离和排期者。阿哈时刻登记后直接使用该轴位。变身转交受控召唤物时，已登记的请求跟随当前主人。撤下再部署会让旧部署的请求失效。多个一次性召唤物共用动作名时，仍按登记顺序选择当前主人的可用模板。

`Mechanics::scheduled_events` 声明事件速度、阵营和效果。`ScheduleEvent` 按标准行动距离排期，同名事件复用一个轴位。到点时核对排期和来源。排期者存活时才开放施放前登记、消耗一次行动并发出独立来源的施放事件，效果在排期者上下文中执行。开场扣血回调可以排期。触发器用 `EventId::Axis` 和独立事件名匹配施放者。开场战斗事件与独立事件、传统召唤或已登记的计时轴重名时，建场返回错误。开始执行时消耗当前排期，保留动作和回调写入的新排期。排期者已倒下时消耗本次排期并回到待命状态。`delay: Some(0.0)` 表示立即就绪，`delay: None` 取消排期。独立事件不占参战位置。

[时间线](../../../core/battle/src/engine/timeline/scheduling.rs)在自然推进时选定部署和排期版本，恢复执行前再核对。相同轴位、排期者和距离重新登记也会更换版本。共享阶段到期时先停表再排队切换。星槎和常规阿哈时刻保留原排期到最后一段，结束时仅重置本次排期。额外阿哈时刻借用轴名派发事件，用指定笑点结算，保留常规时刻的排期。

`action_replacements` 通过状态名关联已经装配的动作 ID，按动作类别替换普攻和战技。替换后的动作仍需满足形态、同伴和目标标记等选招条件。手动与自动共用资格判断，要求敌人标记时按候选动作的类别在重定向后的阵列查找施放者的标记。移除状态后恢复原动作，替换动作退出候选。强制行动继续使用 `control_actions`，`control_by_holder` 中的状态让持有者以自己的面板攻击对面，其余沿用施加者面板攻击持有者的队友。

### 伤害生命下限与行动提前限制

`Property::DamageHpFloor` 按承伤生命池的当前生命上限取比例，多项取最高值。护盾吸收后先限制扣血量，再判断致命保护。已有生命低于下限时保持原值。消耗生命独立结算。

`Permission::ReceiveAdvance` 由接收者限制行动提前和立即就绪。自然计时与延后照常生效。施加者能否提前其他单位仍由 `AdvanceOthers` 判断。

## 按攻击类型增伤

`Property::HitBonus` 的 `HitFilter::Attacks` 可同时选择普攻、战技、终结技和插入攻击。普攻和战技要求当前动作持有者的直接普通命中，终结技和插入攻击同时检查原类别及别名。单个属性项匹配多类时计算一次，不同属性项分别相加。联合攻击中的搭档独立出手，普攻、战技和助战身份仅归动作施放者。分摊伤害按各承伤者自身的欢愉易伤计算。

### 技能身份与命中加成

| 用途 | 配置方式 |
| --- | --- |
| 声明强化普攻和施放对象 | 在 `BattleProfile` 按动作名填写 `enhanced_basics` 和 `audiences`。换表时使用新表的分类 |
| 判断是否连续施放同一技能 | `FieldValue::ActionIdentity` 读取当前动作，无动作时为零。每次施放先和已保存的身份比较，再更新一次。换表后同一槽位可能对应其他技能 |
| 按攻击类别加伤 | `Property::HitBonus` 使用 `HitFilter::Attacks` 选择类别，`stat` 设为 `HitStat::Damage` |
| 组合条件 | 每层数值写入 `PropertyChange::value`，有条件时用 `Expression::When`。同一项满足多个任选条件时仍计一次 |
| 读取层数、减防、来源标记和负面状态数量 | `Expression::Hit` 读取 `HitValue`。层数用于判断门槛，最终贡献自动乘层数 |
| 速度或暴击伤害分档 | 先统一单位，再调用 `Expression::capped_steps`。暴击伤害按百分数分档时先乘 100 |
| 登记互斥状态 | 整队共用 `ModifierGroups::new(&mechanics)`。用模块和规则组成的键调用 `register`，返回编号同时用于替换和查询 |

装配时预留已定义的互斥编号。互斥组仅替换本地状态，按来源统计负面状态、属性与弱点时包含共享链接。按来源计算的 `HitBaseFromSource` 在直接命中的伤害乘区前加算，可配合事件计时限制到指定的一击。

### 待结算命中

击破结算在命中前回调返回后重新核对韧性，取消已被内层击破或恢复打断的外层结算。共生部位受击时同时核对部位和主体的生命。任一方在回调中复活或转阶段时，取消尚未结算的命中、分摊与击破转化，保留已经结算的伤害。

受击前、首次受击前、群体受击前和护卫回调结束时，引擎复查本次受击者与共生主体的生命，并清理同段中因复活或改绑生命池而失效的待结算命中。下一个事件用剩余命中生成快照。直伤和主动持续伤害在 `BeforeDamage` 预览中再计入当前这一击。已派发的事件保留原来的计数。整段扣血前再次复查各份额，独立分摊者复活时，原目标仍承担自己的份额。确认命中有效后，才给原纠缠实例叠层并向角色联动报告分摊后的伤害。附加追击伤害在 `counts_as_hit` 开启且至少有一笔原命中实际结算时，才计入 `AttackIncludesFollowUp`。取消整段附伤时保留此前各段已经确认的追击。见[待结算命中回归](../../../core/battle/tests/effects/pending_hits.rs)。这些回调时点是引擎约定，仍待实测。

### 逐命中条件

独立攻击和监听器发起的普通攻击按自身效果选择元素与命中类别。监听器能读取触发命中的别名。即使攻击者相同，监听器另起攻击时也只沿用监听器内部声明的 `WithAttackTypeAlias`。子攻击结束后恢复外层攻击。`BeforeDamage` 和 `DamageResolved` 分别读取本次待结算和已结算的命中记录。每个目标的命中前回调结束后，引擎固定本击的类别和别名。原命中及其分摊份额共用这份记录，后续目标的回调只影响后续命中。诊断回放中的伤害类别和别名也取自这次命中。`IncomingFollowUp` 包括显式追击、视作追击的命中和隐式追击，`HitAttackType` 按原类别及别名匹配。主动持续伤害从首次派发 `BeforeGroupHit`、`BeforeFirstHit` 或 `BeforeBeingAttacked` 起按本击类别判断追击。持续伤害的逐击加成和 `BeforeDotHit`、`BeforeDamage`、`DamageResolved` 按持续伤害和本击显式别名判定。引爆按各状态的施加者分别检查别名，见[持续伤害测试](../../../core/battle/tests/combat/dots.rs)。参见[嵌套伤害回归](../../../core/battle/tests/effects/damage_resolved.rs)和[分摊命中回归](../../../core/battle/tests/effects/damage_resolved/shared.rs)。

按当前生命或生命上限施放的真实伤害从受击前回调到分组标记、伤害结算都按 `TrueDamage` 判断本击别名。仅为 `Direct` 设置的追击别名对这两类真伤无效。按 4.8 模拟约定验证，见[真伤与分组标记测试](../../../core/battle/tests/effects/pending_hits/group_marks.rs)，实机时序仍待核对。

建场会校验每个命中表达式，包括短路分支。`SelfUnit` 是攻击者，`ContextTarget` 是本次受击者。条件可组合 All、Any、Not、Compare、Slowed、HasDot 和 HasModifierGroup。数值支持生命、能量、弱点数、速度、暴击伤害与命中字段。满能量需要同时检查上限大于零和当前值达到上限。参见 [条件组合与非法读取测试](../../../core/battle/tests/fields.rs) 和 [持续伤害测试](../../../core/battle/tests/combat/dots.rs)。

`Property::HitBonus` 组合命中类别、计数条件和属性。普通攻击按每段实际目标重读生命比例、负面状态、弱点和攻击者资源，按各自规则检查阈值。普攻和战技筛选只接受普通直接命中，追加攻击和终结技也检查攻击别名。两种状态同时满足同一个或条件时计一次。

技能持续伤害和引爆使用原施加者的攻击快照，结算时再读取目标和来源的条件增伤。击破伤害及没有来源快照的固定伤害沿用各自的结算路径。合成用例见 `core/battle/tests/combat/dots.rs`，光锥实例依据 TurnBasedGameData 4.8.0 dde48a738，实机时序待验证。

### 攻击收尾与触发次数

[攻击帧](../../../core/battle/src/engine/combat/damage/frame/finish.rs)分别管理段、组和整次攻击。一次施放可包含多个独立攻击。按需要统计的范围选择监听时点。

| 时点 | 结算范围与顺序 |
| --- | --- |
| `AttackSegmentEnd` | 由发起本段的效果派发一次。嵌套子命中共用段号。弹射使用实际落点，其他段使用当前主目标 |
| `AfterAttack` | 每组先结算组末超击破、适用的联动和参演者奖励，再按当前主目标派发。同步追加的附伤仍可计入本组 |
| `AfterBeingAttacked` | `AfterAttack` 返回后，按首次确认顺序固定本组受击名单。逐人复查存活，依次处理本人响应、适用的受击治疗和 `UnitAttacked`。之后处理前台受击通知，再进入下一组 |
| `AttackCompleted` | 所有组及受击响应完成后，先结算适用的整次攻击附伤，再以开帧时的主目标通知一次。读数覆盖本次攻击的各组 |
| `ActionTargetResolved` | 施放收尾时，按[已成立的预告](effects.md)顺序去重，保留中断前的登记，逐一通知仍存活或待转阶段的目标。动作收益随后结算 |

动作的隐式攻击在首次直接命中确认后可用 `AttackFinish` 手动收组。首击前的标记保留自动收组，已有命中后连续标记可以结束空组。正在收尾的组跳过重入标记。后续直接命中确认或登记新的组末超击破时，重新开启一组。各组共用攻击编号、命中序号和去重目标。

手动收组后，[动作脚本](../../../core/battle/src/engine/effects/attack.rs)在返回顶层时检查剩余效果，包括下一决策点之后的声明。若余下任务均可独立执行，先派发 `AttackCompleted` 再处理尾段。条件、循环、选区和资源结果分支中仍可能追加命中时，等相应节点返回。能力挂载与卸下、评分选敌、配置了压轴奖励的笑点收入也保留当前攻击。检查声明时不求值、不抽取随机数。见[跨组与奖励测试](../../../core/battle/tests/timeline/attack_instances.rs)。

例如 `AttackFinish` 后仅剩一次即时持续伤害时，先完成当前攻击，再结算持续伤害。后续还有 `DotAttack` 时，保留攻击并记录下一组命中。见[预告与实际命中](effects.md#预告与实际命中)及[分段施放测试](../../../core/battle/tests/session/segmented_turn.rs)。

`AttackInstance` 和 `LinkedAttackInstance` 各自在子列表正常返回时收组并完成攻击，内部的 `AttackFinish` 跳过收组。监听器发起的普通直接伤害另记命中名单，可由标记收组。需要完整攻击事件时使用显式实例。当前执行者没有对应攻击帧时，`AttackFinish` 按当前目标派发不带攻击快照的 `AfterAttack`。见[联合攻击](#联合攻击与受击累计)和[跨动作测试](../../../core/battle/tests/operation_completion.rs)。

`AttackIncludesFollowUp` 在整次攻击中累计已结算的追击。4.8 模拟中，三种直伤公式都按命中前回调结束时的攻击类别和别名判断。后续段取消仍保留前段的追击。攻击者在 `AfterAttack` 中追加的追击伤害若计作命中，也会计入本次 `AttackCompleted`。下一组独立判断。主动持续伤害、真伤、分摊份额和未计作命中的附伤均不增加追击记录。见[追击收尾合成测试](../../../core/battle/tests/effects/pending_hits.rs)，实机时序待验证。

`GroupHitOwnedModifier` 在 `AfterAttack` 按状态、施加者和命中类别查询本组标记。同一击可以同时满足普通和追击条件。每次原命中按登记时的状态与别名分别判定，实际结算后才计入本组。主动持续伤害按 `Dot` 的别名登记分组标记，独立于整次攻击的追击奖励。复活或改绑生命池取消待结算的命中时，先前已结算的标记保留。见[分组标记合成测试](../../../core/battle/tests/effects/pending_hits/group_marks.rs)。

`AttackCompleted` 监听可通过 `AttackHitBrokenEnemy` 和 `AttackHitDefenseDownEnemy` 查询整次攻击实际命中的敌人。收尾时检查当前击破状态和正值减防，同一次攻击命中多个符合条件的敌人时条件成立一次。

`Effect::Limited` 按来源和键共享额度。`UntilTurnEnd` 在任意自然回合结束后清零，`OwnerTurn` 在来源自己的自然回合开始时清零。两者均覆盖开场和回合外动作。依据 TurnBasedGameData 4.8.0 dde48a738，见[额度测试](../../../core/battle/tests/effects/event_context.rs)，实机时序待验证。

## 行动条显示与排序

场景通过 `Mechanics::axis_visibility` 逐条配置 `AxisDisplay`，使用单位声明编号、独立轴名或计时条主人和键。重召和补位沿用模板配置，观测返回本次实例的公开编号。

| 策略 | 观测内容 |
| --- | --- |
| `Automatic`（默认） | 已激活的轴，以及在场的零速普通单位 |
| `Persistent` | 额外显示暂停自然回合的正速普通单位，按冻结距离与当前速度计算位置 |
| `Hidden` | 隐藏条目，仍可按原规则行动、到期或参与技能选人 |

计时条和独立事件只在激活期间显示。[`Observation::axis`](../../../core/battle/src/decision.rs) 按 `display_av` 升序排列。无自然排期时，`AxisPosition::waiting_av` 返回 `None`（诊断 JSON 为 `null`）。策略可用 `scheduled_axes()` 遍历有排期的可见条目。引擎选人使用包含隐藏轴的实际排期，`NextAction` 同刻按就绪组优先、其余按轴登记顺序处理。扩散中心限定候选范围，同刻也按行动顺序选择，见[忆灵与主人同刻就绪测试](../../../core/battle/tests/timeline/memosprites/order.rs)。敌方和轮次暂停分别计入预计等待。

按玩家提供的实测，零速单位显示 999 AV，时间推进与拉条均不改变其位置。999 只用于显示排序，实际等待超过 999 的单位仍排在其后。自然回合由 `inactive_turns` 控制，正速休眠单位仍可改变距离，禁止接受拉条另用 `Permission::ReceiveAdvance`。零速轴同时禁止拉条，两种限制在客户端是否独立配置尚待验证。

行动条显示和选人依据 TurnBasedGameData 4.8.0（dde48a738）的 HideInTimeline、TargetSortByActionOrder 及玩家描述。显示策略、同刻排序和群体拉条的批次顺序是模拟器约定，客户端的同值裁决仍待实测。见[行动轴回归](../../../core/battle/tests/session/boundary_cases.rs)。

行动轴有三种需要区分的身份。轴位用于登记、显示和同刻裁决。自然回合从起手、插入到收尾都绑定起手时的部署和本次排期。同一部署的下个自然回合有自己的排期，先前暂停的自然施放随原回合结束而失效。就绪登记还要核对本次归零的版本，延后离开零距离时旧登记失效。三者由[时间线](../../../core/battle/src/engine/timeline/axis.rs)维护。

召唤物在回合开始时被撤下，新部署从自己的排期开始等待。原回合仍以原主体派发结束事件。结束回调里的重召和提前立即作用于新部署，[原回合的收尾](../../../core/battle/src/engine/timeline/turns.rs)仅能重置自己的距离和下次提前量。变身移交控制权时沿用原部署。

[回合记录](../../../core/battle/src/engine/timeline/frames.rs)按嵌套顺序保存主人、准备次数、强化档位、续选和实付点数。优先额外回合打断自然回合或另一额外回合时建立独立记录。结束监听读取当前层，监听完成后先结清战场，再复查[外层的选招资格](timing.md#开场后选招)。追击和终结技沿用所属回合。变身按专用时钟进入额外回合，沿用相同的选招和收尾流程。

[召唤请求](../../../core/battle/src/engine/timeline/summons.rs)随受控出手、`ResumeSummon` 和召唤物自己的追击记录本次部署。撤下时取消该部署的请求，重新部署后可重新申请。续动只合并同一次部署尚未执行的续动，立即出手逐次排队。登记插入操作、恢复施放和命中末尾的回调都核对所持部署。旧动作保留来源，无法替新部署移动行动条或排队。`DeploySingleUseSummon` 的即时副本借用模板动作，模板休眠时也能执行，场上同名轴保留自己的自然行动。

[时间线](../../../core/battle/src/engine/timeline/movement.rs)按实际位移处理当前距离和下回合预存量。当前轴按部署识别，`AdvanceByTurn` 对正在行动的部署预存位移，`AdvanceNext` 始终预存。立即行动参与就绪排序，忆灵机制和互妨触发的自然归零沿用自然同刻顺序。轮次、独立事件和变身时钟按各自的触发点排期。

直接群拉按一批处理。`WithTargets` 或 `WithFilteredTargets` 选人后，若唯一的子效果是对 `ContextTarget` 拉条，整份名单也按一批处理。选区内有多项子效果时，逐人按声明顺序执行。

`Advance`、`AdvanceByTurn`、`MakeTargetReady`、`SetActionDistance`、`AdvanceAxes` 和 `AdvanceWithSummons` 在本批第一次拉条开始回调前记下排期。归零的轴按当时的预计等待时间排列。同刻先沿用批前就绪组的顺序，其余按轴登记顺序排列。`AdvanceAxes` 的各条轴使用各自的排期，`AdvanceWithSummons` 的整组使用领队的排期。

回调中新入场的轴使用首次参与本批拉条时的等待时间。可控召唤物撤下再重召时，即使复用原来的轴位，也按新实例计时。对在场召唤物重复发送出场指令会保留原排期。

每次命中按当时的权限和剩余距离立即移动行动条。联动拉条时，主人和随行召唤物在这次命中时一起归零。后续目标的开始回调可以单独延后其中一条轴，批末按它的新距离排期。放回抽样时逐次调整距离，同一条轴只入队一次。多次提前或先设为非零距离、后归零时，仍按批前排期入队。

回调发起的拉条另算一批，后提交的就绪组排到队首。提交时只登记本批归零且仍在场、可行动的实例。外层只拉到半程，或归零后又被延后，再由回调拉到零时，这条轴保留回调那一批的顺序。外层再次命中并归零时，才重新参与外层排序。见[群体拉条回归](../../../core/battle/tests/timeline/advance_order.rs)。

`AdvanceMoment` 正比例提前后，若阿哈时刻的剩余距离为零，就把它移到队首。已就绪的时刻再次提前也按这个顺序处理。零比例保留原顺序，仍有剩余距离时按新等待时间排期。时刻结束后，下一次自然同刻恢复登记顺序。见[阿哈时刻拉条回归](../../../core/battle/tests/timeline/advance_order/moment.rs)。

### 行动条变更来源

`AdvanceWithSummons` 把同时归零的主人和召唤物排成一组，整组沿用主人的原排期。主人先行动，随后是传统召唤物和在场忆灵，两类各按声明顺序排列。重召的忆灵使用当前实例。主人正在行动时，由组内首条可提前的召唤轴领队。先选中或重复选中忆灵时，联动组内仍只登记一次。单独拉到零的忆灵按自己的排期入队。

[组内次序](../../../core/battle/src/engine/timeline/order.rs)独立于每个成员的原排期。提交前剔除已撤下、被延后或已失去行动资格的成员，再按声明顺序确定领队。若原领队在两次命中间退场，下一位有效成员用自己的批前排期带队。重召后再次被命中的成员按新部署的排期和原声明次序参加。

`excluded` 按声明编号排除主人及其全部召唤物，也可以单独排除一只忆灵。直接选中的忆灵独立检查拉条权限。主人拒绝拉条时，获准的直接目标仍按自己的排期入队。见[多召唤物联动测试](../../../core/battle/tests/timeline/advance_order/summons.rs)。

整批登记后，按选人顺序给每次成功拉到零的主目标施加 `after` 状态。随主人归零的忆灵在名单中也被直接选中时，按自己的选人序号获得状态。重复命中逐次判定状态概率，状态回调发起的拉条另算一批。`after` 改变速度时，后续选人和自然行动都按新速度计算等待时间。直接引用 `ContextTarget` 时沿用当前目标的序号和中心。重新选人时，`TargetIndex` 按新名单从 1 开始，返回外层后恢复之前的目标和序号。见[选人和拉条回归](../../../core/battle/tests/effects/target_parameters.rs)。

`Permission::ExternalAdvance` 拒绝其他单位发起的行动提前与立即就绪，保留本人提前。`ReceiveDelay` 拒绝行动延后。两者可以组合，解除后按当前距离继续结算。剩余距离实际增加时才移除带有 `RemoveOnDelay` 的状态。自然计时由原有时间轴权限控制。

### 终结技资源上限

`TargetMaxUltimateResource` 读取专属资源当前上限，包含提拔和状态扩容。`FillUltimate` 补至这个上限，`ActivateUltimate` 补至施放门槛。两者在普通能量角色上都沿用补满能量的流程。

### 敌人临时离开阵列

`SetEnemyFormation { present: false }` 让施放者暂离所在阵列，左右单位靠拢，释放容量。实例、预留编号、状态和自然行动轴保留。独立阵列中最后一名敌人暂离时，指向该阵列的技能停止重定向，按施放者原有阵列选人。再次设置相同状态没有额外效果。以 `present: true` 回到原下标，越过队尾时追加到末尾。返回前应先腾出空位，满员返回会报错。

以上能力依据 TurnBasedGameData 4.8.0（`dde48a738`）中的阵列移除与恢复、行动条变更限制、专属资源差额结算设计。[合成测试](../../../core/battle/tests/recipient.rs) 验证运行行为。满员和多次进出时的具体站位规则待实机核对。

### 单属性抗性、隐藏弱点与韧性上限

4.8 TurnBasedGameData（dde48a73）中，IceResistanceDelta 对应 `Property::ElementResistanceDelta(Element::Ice)`，随通用抗性叠加。SecretList 可用 `Effect::SetHiddenWeakness` 设置单个隐藏属性。指定 `Target::AbilityTarget` 时，即使动作只设置隐藏弱点，也可以手动选择主目标。目标受到相应属性伤害或相应属性削韧时向观测公开，原有自然弱点和植入弱点继续保留。直接伤害的三种公式、即时持续伤害、引爆和独立击破均按本次命中的属性判断。本击计算时计入匹配的隐藏弱点，实际命中或有效削韧才公开。回调取消的命中保留隐藏状态。传入 None 或换阶段时清除。

MaxStance 通过 `Property::MaxToughnessFlat` 修改单条韧性上限。提高上限保留当前值，降低时截断。需要同时补韧时另用 `ResetToughness`，由重置操作发送恢复事件。合成面板测试见 `tests/combat/elemental_break.rs`。

## 按来源生命上限限制裂伤总量

`Property::TotalCappedBleed { source_hp_percent }` 的属性值是每层的目标生命上限比例。每次自然跳伤和引爆先按当前目标生命上限乘比例与层数，再用来源首次施加时的生命上限快照乘 `source_hp_percent / 100` 截断。引爆倍率和伤害乘区最后应用。同来源叠层保留快照，移除后重施重新取值。技能和击破持续伤害在 `BeforeDamage` 回调后按原实例号复查状态并读取最新层数。旧实例被移除后跳过本次结算，重施的实例从下次开始参与。见[嵌套引爆与击破风化测试](../../../core/battle/tests/combat/dots.rs)。`CappedBleed` 继续按攻击力限制单层。

4.8 敌人组装需求见敌人分支记录 `145bb137` 的 `Monster_W2_Beast01_03_Bleed`。合成用例覆盖自然结算、引爆、来源上限变化和多来源，实机数值待核对。

## 按状态移除重算人数

`BattleEvent::ModifierRemoved` 每个实际移除的单位状态实例通知一次。主体和 `EventTarget` 是原持有者，`EventSource` 是原施加者。按原状态 ID 用 `Condition::RemovedModifier`，按互斥组用 `Condition::RemovedModifierGroup`。免疫、空移除、刷新和加层都跳过通知。独立召唤轴和跟随原件的共享镜像沿用各自的寿命处理。

显式移除按目标和状态结算。普攻抵扣战技点耗尽标记时，按[付款顺序](effects.md#施放费用与实付记录)派发一次 `ModifierRemoved`。普通状态和击破状态使用 `ReplaceGlobal` 时，换来源按旧来源通知一次，并按旧实例结算满血回能。同源刷新和 `AddGlobal` 换源叠层均跳过移除通知。见[状态替换测试](../../../core/battle/tests/effects/status_events/removal.rs)和[击破换源测试](../../../core/battle/tests/combat/elemental_break.rs)。

[状态传递](timing.md#忆灵如何接收状态)和[移除与驱散](timing.md#移除回能和驱散)分别说明共享镜像、独立副本的寿命和通知。回调重施的实例使用自己的安装序号。需要查询持有者人数时，在对应的施加和移除事件中读取当前状态。

忆灵入场时先记录本次实例的属性快照，再按链接顺序接收主人的已有状态。回调中撤场并重召时，先记录旧实例退场，再对完成入场的新实例触发一次 `MemospriteEnter`。见[入场时移除、重施与重召测试](../../../core/battle/tests/effects/status_events/entry.rs)。

`Expression::ModifierGroupCount { group, side, row }` 按相对阵营和前后台统计存活在场、持有指定 `ReplaceGroup` 本地状态的单位。不可选中仍计数，每个持有者计一次。要按人数刷新属性快照，在 `DebuffApplied` 和 `ModifierRemoved` 上分别筛选施加组和移除组，重写同源增益。

4.8 敌人分支 `145bb137` 的异梦联动可用 `0.15 × min(4, 对方前台持有异梦的人数)` 配置。合成用例覆盖同一动作内驱散、主动解除、替换、转移、同批到期和多来源重施。具体敌人的触发条件待实机验证。

### 筛选驱散实例并读取结果

`Effect::Dispel` 按不同状态 ID 限量，`DispelLatest` 移除最新的一个可驱散实例。需要筛选实例或读取成功次数时使用 `DispelMatching`。先用 `kind` 选类别，再用 `any_of` 匹配控制、指定权限限制或击破状态。空列表保留全部候选。共享镜像随原件更新，独立副本可以单独驱散。移除击破状态保留已发生的行动推迟和当前韧性。

`limit` 在选人前求值一次，各目标按安装序号从新到旧移除。原位替换取得新序号，原实例叠层沿用原序号。每个目标在处理前固定本次候选，移除事件仍指向原来源和持有者。回调撤销的实例和重施的新实例都排除在本次计数外。全部目标处理完后，`count_key` 接收执行者本次直接移除的实例总数。上限为零或没有匹配时写零。需要在死亡回调中清理已绑定的单体时，设置 `include_defeated`。群体和随机选择器要求使用常规存活目标。

上述顺序和群体计数是引擎的模拟约定，见[驱散测试](../../../core/battle/tests/effects/status_events/dispel.rs)。

### 引爆后按类别清除持续伤害

`Effect::Detonate` 负责结算当前已有的持续伤害。要在引爆后消耗状态，紧接着对相同的绑定目标执行 `Effect::RemoveDots { target }`。逐目标选人时，两个效果都用 `ContextTarget`，避免第二次选择随机目标。若引爆使目标进入等待换阶段的状态，`ContextTarget` 和 `AbilityTarget` 仍可清除已绑定实例的持续伤害。对共生部位执行时按主体判断换阶段，仅清理该部位。

清除按全属性引爆的筛选规则处理所有来源，包含技能持续伤害和物理、火、雷、风的击破持续伤害。清除时忽略常规驱散限制，保留减速、冻结、纠缠、禁锢等其他状态。每个目标的匹配实例先一起移除，再逐个派发 `ModifierRemoved`，监听器补回的状态可以继续生效。

4.8 敌人分支 `145bb137` 的 `Monster_W3_Figure_01_Skill05_Phase02` 组合 1.25 倍全属性引爆和清除。合成用例验证多来源、叠层、后续自然回合、击破状态、移除回调和主目标绑定。实机验证待补。

[三敌联动用例](../../../core/battle/tests/session/fork/enemy_chain.rs)在第三名敌人出手前分叉。两名前台目标都持有四层裂伤和异梦。两条路线都先按来源生命上限截断，再以 125% 引爆并清除裂伤，每人损失 125,000 生命。保留全部异梦时，第二名敌人的攻击力为 13。先解除一人的异梦时，移除裂伤的监听器立即读到 11.5。
