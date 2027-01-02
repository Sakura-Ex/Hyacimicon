# 动作与效果

把 [`Effect`](../../../core/battle/src/model/action.rs) 按执行顺序放入 `Action::effects`。一次施放可以有多个选区、攻击和支援效果。每个效果使用哪个单位的变量和面板，取决于它的声明和执行时的绑定。

## 单体、扩散和群体

[`TargetPattern`](../../../core/battle/src/model/formation.rs) 声明范围，`TargetSide` 以执行者为参照选择友方或对方。用 `with_effects(side, effects)` 构造 `Effect::WithTargets`，子效果中的 `Target::ContextTarget` 依次指向每名接收者。

| 范围 | 主目标 | 默认执行顺序 |
| --- | --- | --- |
| `Single` | 需要 | 作用于指定侧的主目标 |
| `Blast` | 需要 | 先中心，再按阵位处理同排左右各一格的合法邻位。边界外和空格跳过 |
| `All` | 选区本身无需指定 | 按阵位遍历该侧的全部普通候选 |

例如给同排三名队友回能。指定最右侧为扩散中心，子效果给每人 4 点，再按 `TargetContextField::IsPrimary` 给中心多加 1 点。从左到右实得 0、4、5 点。如果子效果改用 `Target::AbilityTarget`，每次都会指向中心。完整示例见 [`BattleSession::submit_targeted`](../../../core/battle/src/engine/session.rs)。

敌方单位可以选择本阵营成员作为单体或扩散技能的主目标。双方的 `AllyActionRule::front_only` 都按施放者所在阵营筛选前排中心。只配置选友资格时，默认选择符合条件且生命比例最低的单位。传统召唤物按主人所属阵营选友，缺省时以可选友方中生命比例最低的单位为中心。

### 查询范围与施放对象

| 要判断的内容 | 查询方式 |
| --- | --- |
| 一份选区声明的范围 | `TargetSelection::pattern()`。只剩一名敌人时群体仍返回 `Some(All)`。设置 `count`、有放回抽取或只取邻位时返回 `None` |
| 整招的范围 | [`Action::target_pattern()`](../../../core/battle/src/model/action/semantics/targets.rs) 优先合并伤害、削韧和对敌施加状态等效果的范围，再考虑支援。群攻附带自身回能仍是群体。混合攻击范围、弹射或无法归类时返回 `None` |
| 技能主要面向谁 | `Condition::Audience` 检查 [`SkillAudience`](../../../core/battle/src/model/profiles.rs)。友方扩散默认面向一名队友。复合技可在 `BattleProfile::audiences` 按动作名指定 |
| 当前能点选谁 | 在待提交的决策上[查询候选实例号](#提交主目标)。扩散返回可选中心，邻位在效果执行时确定 |

建场时沿效果声明检查主目标阵营。友方单体和友方扩散都可直接使用[自动选友配置](automatic.md#选友与同分顺序)。也可以用 `Mechanics::ally_target_actions` 显式绑定友方，此时对方的 `TargetArea::Primary` 选不到该队友。选友动作与 `self_target_actions`、`required_enemy_marks` 互斥。同一选人窗口声明两侧中心时建场失败。先选友、后选敌的回合动作可用顶层 `SelectNextEnemy` 开启下一段。

`PreparedBattle::new` 在启动战斗前检查每个动作的声明，包括[开场事件](../../../core/battle/tests/timeline/opening_battle_event.rs)、[固定控制和心控](../../../core/battle/tests/session/control_actions.rs)、[传统召唤物](../../../core/battle/tests/timeline/traditional_summons.rs)。即使开场没有可选目标或召唤物仍在待命，同一窗口的阵营冲突也会报错。群体选区无需中心，可以和另一侧的单体或扩散共用窗口。

回合动作按首个 `SelectNextEnemy` 之前的效果检查起手资格。手动菜单、自动选招和准备输入都要求友方单体或扩散有可选中心，以施放者所在阵营为准。仅后段需要敌方中心时，起手仍接受合法点名，缺少主目标候选也能发动。受控普攻同样按起手要求检查，只有点名受限的对手仍可被群攻命中。[动作复制](../../../core/battle/tests/effects/action_copy.rs)前后复查原目标时也按这项要求判断。扩散起手可以自由点选合法中心，后段单体的嘲讽限制在重选时生效。`ChoosePartyMember` 只给子效果绑定 `ContextTarget`，不替换主目标。见[分段选人回归](../../../core/battle/tests/session/segmented_turn/eligibility.rs)。

`other_character` 和 `front_only` 可单独要求其他参战队员或前排单位在场。目标为友方时，所选中心必须满足这些条件。目标为敌方时，起手点名和后段重选按各自的选敌规则处理。每次[准备输入](../../../core/battle/tests/session/preparation.rs)都会重新检查是否有符合条件的队友。

`ComboSequence` 在启动时锁定敌人，外层终结技的效果列表为空时也必须有合法中心。无候选时菜单不提供该动作，自动战斗也保留费用。开场、各段和尾击从同一主目标开始。脚本中的 `SelectNextEnemy` 影响该脚本余下的效果，返回连击后恢复起手绑定。原目标退场时结束连击。`ChargeSequence` 和启动后逐段点名的终结技在各自的后续步骤确定落点。见[连续动作回归](../../../core/battle/tests/session/charge_sequence.rs)。

未开放点名的普通动作仍为表达式和监听器保留默认敌人，缺少可选敌人时也能发动。未声明主目标的准备输入、助战和群体额外战技保留空绑定。已排队的友方点名在付款前复查阵营、可选性和队员条件，含忆灵与主人合并的规则。原目标失效时普通请求取消并通知中止，免费复放按当前候选重新选择。

### 提交主目标

1. 调用 [`BattleSession::advance`](../../../core/battle/src/engine/session.rs)，从当前决策的 `legal` 中选取操作。`Operation::actor` 是观测位置，主目标使用[实例号 `UnitId`](README.md#实例号与操作位置)。
2. 沿用默认选人规则时调用 `submit(decision_id, Some(op))`。手动点名时用 `legal_primary_targets(decision_id, &op)` 查询候选，再用 `submit_targeted(decision_id, op, target)` 提交其中一个实例号。目标校验失败时可在当前决策重试。
3. 提交成功后重新推进。每次分段选择都使用新窗口的操作和候选。若执行中报错，会话终止，修正输入后从原场景重新建场。

启用 `diagnostics` 后，遍历菜单时可用 `optional_primary_targets`。动作无需主目标或终结技启动后才选敌时，它返回空列表，`legal_primary_targets` 返回错误。两者都会拒绝过期决策和非法操作。

[`DecisionPoint::SegmentTarget`](../../../core/battle/src/decision.rs) 也用于吐息、蓄力和连击的子动作选择。此时两个查询都返回空列表，用 `submit` 提交子动作。`segment_index` 表示施放段号，回合动作的首次续选从第 2 段开始，分段终结技启动后的首次选择从第 1 段开始。

### 从选招到施放

手动提交必须引用当前决策里的操作。自动策略同样从合法菜单取出操作。会话在开放终结技登记前保留原动作定义、选招者、点名和请求来源。恢复时先确认动作槽仍绑定该定义，再按当前阶段检查权限、费用和目标。额外回合的开始监听可补充资源，支付检查在监听结束后进行。受控普攻按本人动作表检查起手条件，在首个实际读取点按原施放者的阵列抽取一次。

[提交动作](../../../core/battle/src/engine/operations/submission.rs)时先核对资格，再执行默认选人和追击的随机补选。普通插入请求失效时保留原动作和对象供 `InsertActionAbort` 清理。允许改选的追击优先沿用有效目标。免费复放缺少原目标时使用当前默认选择，整招不可用时按复放规则申请额外回合。付款回调沿用这次绑定，后续效果按各自的命中规则复查目标。见[复制窗口与付款目标](../../../core/battle/tests/effects/action_copy.rs)。

[一次施放](../../../core/battle/src/engine/operations/completion.rs)在复制窗口前绑定执行者。窗口或副本执行期间，原施放者复活或转阶段时，取消尚未付款的原动作，保留副本已经结算的效果。付款后在开始响应、消耗通知或 `BeforeSkillUse` 中失去原执行者时，保留费用和本次动作计数，跳过尚未开始的技能与动作收益，照常派发一次 `ActionEnd`。

吐息、蓄力和连击的可用按钮与自动偏好由[连续动作](../../../core/battle/src/engine/operations/sequence.rs)一同计算。子动作沿用外层施放，手动提交与自动续段都在当前可用按钮中选择。见[切表、复放与随机流回归](../../../core/battle/src/engine/operations/targets/tests.rs)。

`Conditional` 的两个分支都要求敌方主目标时，普通动作才会为这项条件预选敌人。准备战技以 `PrepareSkill` 开头，只要任一分支需要敌方主目标，就在准备时考虑该要求。静态分类保留分支可能的范围，实际执行只进入满足条件的分支。

[受控普攻](README.md#控制状态指定动作)在选队员后仍按首次读取的时点选敌。队员的子效果首次读取 `AbilityTarget` 时，后续效果沿用这次抽取。子效果内的 `SelectNextEnemy` 在返回时释放，外层仍保留原绑定或等待首次读取。

### 施放费用与实付记录

菜单、预选请求和现场选招共用[费用规则](../../../core/battle/src/engine/operations/payment.rs)。选招时试算，登记窗口保存操作、动作定义和选人意图。正式施放在绑定主目标、处理适用的复制窗口后，按当时的状态重新计算费用。分段暂停和恢复共用这一次付款。

1. 确认战技免耗或普攻抵扣。普攻按状态簿顺序取首个[本地同源抵扣标记](../../../core/battle/src/engine/state/status/payment.rs)，剩余费用用战技点支付。专属终结技按自己的门槛和费用结算。
2. 核对能量、战技点、次数和标记。费用须为非负有限值，整数资源按整数扣费。同一字段只能声明一次。同笔指定上限和余额时，按新上限核对。每个指定值都须能原值写入，受影响的其他余额按依赖顺序收紧。
3. 一起提交抵扣层数、战技点、能量或专属余额以及本次标记。面板结算后按声明顺序处理字段变化，再处理连带调整。随后通知耗尽标记的移除，按助战配置给交出行动的队员回能。
4. 派发 `ActionStart`，将参战角色实付的战技点计入本回合支出，依次通知适用的 `SkillPointsSpent` 和普通能量变化，再派发 `BeforeSkillUse`。即使前面的回调已补回资源，本次消耗仍按实付记录报告一次。专属终结技扣减独立余额，`EnergyChanged` 只报告普通能量的变化。见[付款时序测试](../../../core/battle/tests/effects/resource_access.rs)。

动作副本、免费终结技、亡语和 `CastMode::Controlled` 跳过动作扣费。[受控者使用本人普攻](README.md#控制状态指定动作)时照常付费。[预备输入](README.md#预备输入动作复制和额外战技)直接报告费用并执行准备效果，`count_free_sp` 可按标价通知，回合累计使用实付点数。

[助战](../../../core/battle/src/engine/assist.rs)由登记者付费和出手，回合与分段选择权归交出行动的队员。本人使用标记、搭档序号、剩余次数按此顺序写入。搭档按配置从 1 编号，未匹配时写 0。本人使用时由 `self_free` 决定是否扣次，队友使用时扣一次。额外战技保留次数和战技点，仍写入标记并支付能量。回合内的助战在最后一段完成后结算本人或队友效果、搭档效果及适用的额外回合。见[助战资格与结算](../../../core/battle/tests/session/assist.rs)。

助战开始时分别记录交出行动的队员和登记者的[本次生命](#单位生命与状态实例)。前者失去资格时，尚未发放的回能、额外回合和后续选敌权随之失效，已付费的助战按默认规则选敌。本人或队友效果、搭档效果在各组开始前分别复查登记者。第一组让登记者复活时，第二组随原施放者失效。

### 效果回执的记录范围

[`WithResult`](README.md#按效果回执继续执行) 和 `WithCommittedHit` 收集被包装操作直接产生的记录。后者接受下表中的伤害操作。状态监听的执行者在直接命中的 `Hit` 中复活时，逐笔分支跳过 `Interrupted`，完成分支保留整批统计。`BeforeDamage`、损血通知、`DamageResolved` 和分摊通知中的复活沿用原响应的生命检查。见[状态监听与嵌套回执测试](../../../core/battle/tests/outcomes/runtime.rs)。执行顺序为内层操作的开始通知、直接操作及原有同步回调、逐笔分支、整批分支、面板提交、内层操作的结束通知。通过包装对象的 `on_start()` 或 `on_end()` 可订阅内层操作。按类型订阅时直接使用对应的 `EffectKind`。监听和子效果产生的操作各自结算。需要读取它们的结果时，在对应子列表中单独包装。

| 操作 | 记录与读数 |
| --- | --- |
| [资源](../../../core/battle/tests/outcomes/resource.rs) | `ChangeResource` 按实际账户记账，同阵营战技点只记一次。增减请求和实际变化带符号，设值请求取目标余额。`Overflow` 和 `Underflow` 分别表示溢出与缺口。原有 `on_result` 可读取本笔变更前后的余额 |
| [状态施加](../../../core/battle/tests/outcomes/status.rs) | `ApplyModifier`、`AddModifier` 按接收者记录判定。用 `Applied` 判断施加成功，用 `Actual` 读取新增层数。满层刷新可成功且新增零层。抵抗记为 `Resisted`，免疫记为 `Blocked`，固定概率未命中记为 `Skipped` |
| [驱散](../../../core/battle/tests/outcomes/status.rs) | `Dispel`、`DispelLatest`、`DispelMatching`、`DispelWith` 记录实际移除的实例数。用 `TotalActual` 统计全体移除数。无匹配实例时记为 `Skipped` |
| [治疗](../../../core/battle/tests/outcomes/vitals.rs) | `Heal`、`DynamicHeal`、`HealBy` 记录实际恢复的生命值 |
| [护盾](../../../core/battle/tests/outcomes/vitals.rs) | `Shield`、`LayeredShield`、`TeamShield` 记录护盾净增量。较弱护盾替换原盾时净增量为零，队伍盾按提供者记一笔 |
| [伤害](../../../core/battle/tests/outcomes/damage.rs) | `Damage`、`DynamicDamage`、`DynamicElementalDamage`、`ElementalDamage`、`ElementalDamageBy`、`FormulaDamage` 按段及目标顺序记录。已预留的命中在提交前撤销时记为 `Interrupted`。`Requested` 取分摊后、扣盾前的伤害，`Overflow` 取扣盾后超过生命实扣的余量。用 `Actual` 读取实际扣除的生命值，用 `Absorbed` 读取护盾吸收量。护盾全额吸收时仍可命中 |

`FormulaDamage` 的 `Direct`、`Pursued`、`Insert`、`Maze` 和 `Ultimate` 沿用元素命中流程。`Dot` 要求默认公式且关闭暴击，按即时持续伤害逐目标记录，跳过攻击预告。`TrueDamage` 和 `Elation` 使用各自的专用效果。分摊者承接的份额和回调触发的独立命中均排除在原回执之外。

非致死命中按生命下限截取实扣。例如，目标剩余 11 点生命，40 点伤害先由护盾吸收 12 点，再扣除 10 点生命，余下 18 点计入 `Overflow`。目标已在 1 点生命时，提交成功仍记为 `Applied`，`Actual` 为 0。

逐笔分支沿用原接收者的生命、入选序号、名单长度和选人规则。后续命中复查原落点的权限。重新选人时独立编号，显式引用当前目标时沿用原序号和生命绑定。状态成功回调等嵌套步骤同样遵循这条规则。接收者换命后，回执仍能读取，指向 `ContextTarget` 的后续效果跳过旧目标。按阵营直接定位战技点或操作全场笑点时，逐笔分支沿用调用处的选区。见[嵌套与换命测试](../../../core/battle/tests/outcomes/runtime.rs)。

用 `Count` 统计记录数，用 `TotalRequested`、`TotalActual`、`TotalOverflow`、`TotalUnderflow`、`TotalAbsorbed` 读取各项合计。需要分别判断操作结果和数值变化时，分别使用结果条件和数值比较。

### 预告与实际命中

`Damage`、`DynamicDamage` 和 `DynamicElementalDamage` 每段按声明的选区选人一次。选人前的预告回调可以改变名单。名单确定后，逐人检查出手者和接收者能否继续结算。动态表达式绑定当前接收者时沿用这份名单。显式写出 `ContextTarget` 的子效果在执行时按外层选区的来源检查落点。

例如两段 `AllEnemies` 打两名敌人，首人结算后回调给全体敌人施加 `Permission::Target`，第一段仍命中第二人，第二段重选时无人可选。若仅限制 `Permission::PrimaryTarget`，两段都命中两人。这是引擎沿用的[合成用例约定](../../../core/battle/tests/effects/primary_target.rs)，实机时序待核对。

显式攻击从 `AttackInstance` 的首项开始预告。隐式攻击在首次开启攻击帧时，从当前效果沿已进入的分支查看本段剩余效果。已经完成的重选使用新中心。例如先重选、再伤害自身、最后攻击主目标时，`BeforeAttackHit` 在自身伤害前通知新中心。尚未执行的分支只要可能重选，依赖该中心的命中就等实际选定后再通知。跨过下一次选人决策的落点留给后续分段。

[效果分类](../../../core/battle/src/model/action/semantics.rs)同时决定当前节点能否开启攻击、是否预告直击以及上一组能否收尾。普通直击与借用面板的直击按声明预告。`DotAttack` 开启攻击并在执行时记录落点。用默认公式且关闭暴击的 `FormulaDamage` 指定 `AttackType::Dot` 时，按即时持续伤害独立结算，跳过直击预告。

[效果声明](../../../core/battle/src/model/action/semantics.rs)按顺序列出子列表及其作用，包括条件两侧、选区与空名单、状态施加结果、资源变更结果、循环体和连携。建场时检查条件与循环上限，静态零次循环中的任务也保留声明。选人分析跳过确定为零次的循环。挂载与解除引用的能力任务按能力定义登记，实际触发时独立进入。运行时只求值本次经过的条件，下一次迭代是否执行留到循环回到入口时判断。

嵌套使用 [`ChangeResource`](README.md#结算一笔资源变更) 时，金额表达式可读取外层回执。进入 `on_result` 后改读本笔回执，返回后恢复外层回执。指定实例或重新选择接收者时，结果列表内重选的主目标在返回时释放。使用 `ContextTarget`、按阵营直接定位战技点或变更全场笑点时，重选会影响同层后续效果，依赖主目标的预告等到选定后再发出。

[执行器](../../../core/battle/src/engine/state/scope/execution.rs)在进入列表时登记本次执行位置，在进入选区或响应时登记返回位置。挂载与解除能力的任务也走响应入口。预告沿这些返回位置读取外层后缀，采用和任务实际返回时相同的主目标与首读规则。独立攻击以自己的列表为界，连击子动作先登记列表再开始攻击。循环在本次迭代结束后仍可能重选时，外层依赖中心的预告等到实际命中。

[固定次数的重复体](../../../core/battle/src/model/action/semantics/targets.rs)按实际进入路径分析阵营和范围。重复两次及以上时，首轮从原主目标进入，下一轮还可能沿用上一轮重选的敌人。选区内的局部重选在返回时释放。重复零次时跳过整个列表。见[阵营与范围测试](../../../core/battle/src/model/action/semantics/tests.rs)和[分段选人测试](../../../core/battle/tests/session/segmented_turn.rs)。

逐人列表中的直接命中沿用这次选区的剩余名单。某次入选进入条件、概率或循环子列表时，子列表只预告当前接收者，返回后继续读取逐人列表的后缀。名单保留选区的来源，普通敌方落点由实际出手者复查可达性。离开选区或空名单分支时，后续预告使用外层主目标。预告本身不抽取随机目标。`BeforeAttackHit` 在同一攻击中按敌方目标去重，`ActionTargetResolved` 按整次施放去重。核对实际命中时用 `Hit`，核对伤害结算时用 `DamageResolved`。见[命中确认](README.md#攻击帧与命中确认)和[预告与选人回放](../../../core/battle/tests/diagnostics/recorded_random/callback_targets.rs)。

攻击帧在出手时记录单位、共享生命池的版本和当时的存活状态。活着出手的单位须保持原生命且仍在场。亡语和反伤可由已经倒下的原生命发起。监听器中的独立攻击和新开的 `AttackInstance` 各自绑定，返回外层后继续核对外层帧。

`AttackStart` 返回后、逐人登记预告前和受击前响应返回后都要复查出手者。例如，首名敌人的 `BeforeAttackHit` 使出手者复活，本次攻击保留首人的预告，跳过其余名单、后续段和未抽取的目标、元素与暴击。施放收尾时仍向符合条件的首人派发 `ActionTargetResolved`。若两人都已预告才发生中断，两人都保留登记。已经扣除的伤害、确认的命中和已开启的段、组与攻击的收尾也保留。目标换命只撤销该目标待确认的命中，后续段可重新选中它。

以上时序由[分段合成测试](../../../core/battle/tests/effects/damage_resolved/segments.rs)验证，实机时序待核对。弹射首段在开帧前确定落点。见[开始响应与随机记录](../../../core/battle/tests/diagnostics/recorded_random/callback_targets.rs)和[攻击收尾顺序](README.md#攻击收尾与触发次数)。

### 主目标与副阵列

施放前按待执行的动作类别确定对方阵列。手动列举、自动选人、强制普攻和排队战技重选共用存活、阵位、可选性和来源标记检查。自动评分分别读取候选普攻和战技能攻击的阵列，受控者的固定普攻也按动作类别重定向。强制嘲讽只在该动作可到达的阵列中生效。

联动攻击中，搭档首次读取主目标或用 `SelectNextEnemy` 重选时，按施放者的动作阵列、点名权限和嘲讽选人。需要点名的 `WithScoredEnemy` 同样遵循这些限制。搭档实际命中时还要能触及该目标。见[联动选人测试](../../../core/battle/tests/timeline/memosprites/joint_attack.rs)。

`WithScoredEnemy` 的手动点名、自动评分与普通对敌选区会在目标帧中保留落点来源。伤害效果读取 `ContextTarget` 时用实际出手者的阵列、可命中生命范围和禁选状态复查该对象，失效时跳过该次命中。表达式和非伤害效果仍按各自的有效性读取同一对象。具名绑定、历史受击名单和显式包含不可选者的选区保留自己的规则。

状态施加和资源变更的结果分支保留接收者的选取方式。例如对普通敌方目标施加状态后，成功分支先限制其 `Permission::Target`，随后指向 `ContextTarget` 的伤害会跳过该目标，回能仍可送达。见[状态结果分支](../../../core/battle/tests/effects/status_events/outcome.rs)与[资源回执](README.md#结算一笔资源变更)。

排队战技在实际执行时复查原目标。主阵列普攻排队的战技转向副阵列时，先检查副阵列内合法的强制嘲讽来源，再按需重选。受控普攻和排队战技由嘲讽确定主目标时，严格回放中这次选敌没有随机记录。解除嘲讽后的随机效果使用下一条记录。参见[副阵列测试](../../../core/battle/tests/session/detached.rs)。

双方用普攻、战技和终结技主动选敌时，`Permission::PrimaryTarget` 会排除对方受限的单位。手动指定、自动评分、嘲讽、排队复查和分段选人共用这一限制。扩散仍按完整阵列计算邻位，群攻与随机命中也能波及受限目标。需要禁止这些命中时使用 `Permission::Target`。见[主目标选取测试](../../../core/battle/tests/effects/primary_target.rs)。

准备战技在条件分支中重选敌人时，沿用战技阵列和主动选敌权限。准备输入可以携带合法的起手目标，分支内按效果声明自动选人。见[准备输入回归](../../../core/battle/tests/session/preparation.rs)。

每条监听器和能力挂载、解除任务都可以用 `AbilityTarget` 读取入口的主目标。响应中的 `SelectNextEnemy` 和 `WithScoredEnemy` 独立选敌，不受外层动作的主目标禁选和强制嘲讽限制。直接调用 `WithAttachedAbility` 的子效果沿用调用方的选敌规则。响应返回时恢复原主目标、当前接收者和选人序号。逐人执行时，每次入选都独立保存这些绑定。空名单分支沿用外层目标和序号，分支内重选的目标在返回时释放。受控普攻在子效果中首次读取的主目标由整段共用。见[严格回放用例](../../../core/battle/tests/diagnostics/recorded_random/callback_targets.rs)。

一次选人使用同一阵列。回调、命中或退场改变战场后，下一次选人重新读取当前状态。参见[单体、扩散与群体回归](../../../core/battle/tests/session/manual_primary_target/pattern.rs)。

## 选区与重复入选

`Condition::SkillTargetsSelf` 在施放前检查已绑定的友方主目标和直接辅助选区。按分数选一人时，所有并列第一的单位都能通过检查。加权抽取有正权重时只保留正权重单位，全部为零时保留全部候选。预告沿用当前状态，效果执行时重新选人并按需抽取。

用 `TargetPattern::selection` 生成可调整的选区，或用 `TargetSelection::new` 从一侧全体开始配置。`WithTargets` 直接排序和抽取。需要按条件筛选或指定无人入选的处理方式时，用 `WithFilteredTargets`。

1. 先确定阵营、中心和候选。过滤条件中的 `ContextTarget` 是当前候选，`TargetIndex` 按候选遍历顺序从 1 开始，此时还没有 `SelectionCount`。
2. 对通过者排序、限人数或抽取。`repeat: true` 要求 `TargetOrder::Random` 和正数 `count`。名单为空时，`empty_effects` 在外层目标和序号下执行一次。`BreakBlast` 中心评分不接受条件筛选。
3. 固定名单后，按入选顺序重新从 1 编号。`SelectionCount` 包含重复项。轮到时跳过失效位置，后续序号和 `Expression::split_in_targets` 的分母保持不变。嵌套选人返回后恢复外层中心、序号和人数。

例如对同一名敌人有放回抽取两次。每次都执行伤害效果，`TargetIndex` 依次为 1、2。若两击属于同一次攻击且均结算，`EventValue::HitIndex` 累计至 2，`EventValue::TargetCount` 为 1。`ForEachAttackTarget` 按首次命中顺序访问不同单位。参见 [`TargetSelection` 的逐击回能示例](../../../core/battle/src/model/formation.rs)和[重复命中回归](../../../core/battle/tests/effects/damage_resolved/after_hit.rs)。

每段都需重新选择落点时，用 `DynamicBounce`。`RandomCycle` 在本轮候选都选过后开始下一轮，`PreferUnhit` 优先选本次弹射中从未选过的单位。`PreviousHits` 按实例累计，重新开轮后继续计数。需要先抽完所有落点、再执行起手效果时用 `PreselectedVolley`，失效的落点跳过。

`TargetOrder::HighestBuffCountRandom` 从指定范围内选择增益实例最多的一人。独立实例分别计数，同一实例的层数只算一次。同分时使用战斗随机源等概率抽取。配合 `TargetArea::Participants` 可限定为参战角色。见[增益数量选人测试](../../../core/battle/tests/effects/buff_order.rs)。

按 `TargetOrder::NextAction` 选择下一个行动者时，比较普通行动轴的预计等待 AV（剩余距离除以速度，加上适用的暂停时间），默认全体范围也会跳过无普通行动轴、行动轴未激活或速度非正的单位。没有合格者时返回空集。

用 `Condition::OnBattleSide { target, ally }` 核对场景中的固定阵营。玩家方填 `true`，敌方填 `false`，敌方执行动作时含义保持不变。缺少单位绑定和独立开场事件时，两侧均不匹配。相对施放者选人仍用 `TargetSide`。

用 `Condition::HasModifierFrom { id, target, source }` 分别绑定状态持有者和施加者。例如筛选被事件来源标记的候选时，持有者填 `ContextTarget`，施加者填 `EventSource`。同名状态按施加者实例区分，零层仍算存在，共享镜像不参与匹配。逐击加成中，`SelfUnit` 指实际攻击者，`ContextTarget` 指本次受击者。对整个查询用 `Condition::Not` 取反，可筛出缺少该来源标记的目标。

4.8.0 数据快照 `dde48a738` 中的 `Retarget` 配置可同时指定条件、随机、人数和失败分支。上述序号与空集上下文是模拟接口约定，见[选区回归](../../../core/battle/tests/effects/target_parameters.rs)和[随机回放](../../../core/battle/tests/diagnostics/recorded_random.rs)。

## 执行者、出手者与面板

`Target::SelfUnit` 指当前效果执行者，`Target::ActionCaster` 指发起完整动作的单位。监听器可通过 `EventSource` 和 `EventTarget` 读取事件来源与目标。

可控召唤物攻击时，`EventSource` 选取出手时的主人。忆灵攻击时选取忆灵自身。[一次性召唤物](../../../core/battle/tests/timeline/traditional_summons/attack_source.rs)的普通攻击、分摊和主动真伤沿用独立轴来源。用轴名监听 `Hit` 和 `DamageResolved`，用受击者监听 `AfterBeingAttacked`。这些事件中的 `EventSource` 没有可选的单位。攻击属性和命中别名仍按出手时的主人与招式声明读取。

攻击开始时把攻击事件的监听主体和来源与编号一起保存，组末受击、`AfterAttack` 和 `AttackCompleted` 都按这次出手通知。每个命中沿用所属效果绑定的来源。同一帧中，付款者以自己的单位身份出手，原召唤物的命中和收尾仍按原来的轴身份通知。见[召唤身份与作用域回归](../../../core/battle/src/engine/effects/identity_tests.rs)。

传统召唤物的 `ActionStart`、`BeforeSkillUse` 和 `ActionEnd` 以主人为单位主体。登记 `Mechanics::battle_event_ids` 后也能按轴名监听这次施放。计时条和倒计时的来源没有对应的战斗单位。

| 效果 | 基础量或倍率由谁求值 | 面板与事件归属 |
| --- | --- | --- |
| `ElementalDamageBy` | 执行者计算倍率和固定值 | `panel` 提供属性，命中、来源标记和暴击抽取归执行者 |
| `AdditionalDamage` 开启 `from_context` | 当前 `ContextTarget` | 同一目标提供面板并取得伤害归属 |
| `AdditionalDamageBy`、`AdditionalBreakDamageBy` | 执行者 | `attacker` 出手，`panel` 提供属性。两者在执行者的作用域中依次解析 |
| `DerivedDamage` | 执行者在原目标上下文计算基础量 | `source` 提供面板和伤害来源，按其阵营选取接收者 |
| `HealBy` | 执行者计算基础治疗量并选人 | `healer` 提供治疗加成和治疗事件来源 |

附伤和额外击破显式指定出手者后，按该单位和指定面板结算。外层召唤轴专属加成和监听状态的攻击快照留给原效果。该次命中结束后，后续效果恢复原出手身份。

借用面板时记录提供者的生命、共享生命池和适用的召唤部署。只指定面板时，原提供者须存活，出手资格由当前效果决定。`DerivedDamage` 要求指定来源存活。显式指定出手者和面板的附伤、额外击破要求两者均存活，即使两者指向同一人。见[欢愉伤害的面板与归属](README.md#指定欢愉伤害面板)。

通过 `EventSource` 指定出手者、治疗者或面板时，沿用事件保存的原生命和部署。`HealBy` 逐人核对治疗来源。`EventSourceTrueDamage` 沿用原命中的单位或独立轴来源，来源倒下后仍可结算，复活或转阶段后跳过。见[委托伤害与治疗](../../../core/battle/tests/effects/damage_resolved/sources.rs)和[派生真伤](../../../core/battle/tests/effects/damage_resolved/after_hit.rs)。

攻击开始、受击响应和伤害预览返回后复查绑定。每份实扣前以及计算监听、保命付款返回后，原命中和分摊沿用同一份绑定。被借用的单位退场、复活、转阶段或改绑生命池时，取消仍依赖该角色的份额，保留已付费用、已扣的盾和已经结算的份额。自身出手沿用原有效果的执行资格，亡语、反伤与已提交削韧的转化可以继续结算。见[付款期间替换参与者的回归](../../../core/battle/tests/effects/pending_hits/guard_payment/participants.rs)。

[共享生命](README.md#共享生命池)的部位保留自己的站位、护盾和状态。治疗先检查直接目标和生命池持有者的受疗权限。受治疗量加成和自疗关系按直接目标判断，缺血比例、可回复上限和生命写入按生命池计算。忆灵或临时形态治疗原主按自疗处理，其他部位共用血条时仍按各自的身份判断。参见[治疗和救援](README.md#来源与状态分组)。

## 单位、生命与状态实例

- **单位**。`UnitId` 在移动、复活和原地转阶段时保持不变。忆灵和预留敌人重召时分配新编号。要跨回调锁定原实例，用[按名绑定](README.md#跨回调引用同一个单位)。需要当前的忆灵时用 `Target::OwnedMemosprite`。
- **生命**。`Condition::TargetLife` 查询存活、待死亡判定、倒下或离场。[状态层](../../../core/battle/src/engine/state/instance.rs)一起记录单位和生命池主体的编号与生命版本。版本由阶段和剩余复活次数确定。保命和普通治疗延续本次生命，复活或转阶段开启新生命。施放、[命中](../../../core/battle/src/engine/combat/damage.rs)、助战和延迟任务在恢复执行时核对各自的参与者。任一必要参与者换命或改绑生命池时，保留已结算的结果，撤销依赖原绑定的后续工作。
- **召唤部署**。传统召唤物的轴名可以复用。撤下重召会更新部署，原施放和依赖它的[命中结束任务](README.md#在命中结束时执行子效果)随旧部署失效。单纯延后行动保留部署。见[召唤物回归](../../../core/battle/tests/timeline/traditional_summons.rs)。
- **状态**。同源累加和续期沿用原实例。原位替换、转入或移除后重施会产生新实例。回调期间替换的状态不能接手旧实例尚未执行的响应。技能持续伤害另行保留同源刷新时的伤害快照。单位和独立召唤轴各自维护状态与计时。见[状态传递](timing.md#忆灵如何接收状态)、[状态变量](README.md#状态实例变量)和[驱散计数](README.md#筛选驱散实例并读取结果)。

`Effect::RemoveSelfModifier` 消耗触发当前响应的那份状态。主体监听和目标监听都在收集响应时记录持有者的单位实例、生命及生命池版本、状态槽位和安装序号。出手者、施加者和事件目标可以是不同单位。需要按名称清理一组状态时，使用 `Effect::RemoveModifier`。

- 嵌套状态响应使用自己的实例，返回后恢复外层绑定。场景监听和普通动作没有绑定，执行时跳过。联动命中按实际触发的监听确定持有者，`AtHitEnd` 保留登记时的绑定。
- 执行时复查原持有者和安装实例。濒死响应可在死亡判定前消耗状态。持有者离场、换命、改绑生命池或状态已经移除、替换时跳过这一步。移除通知中重挂的同名状态会保留。
- 成功移除后按常规流程同步共享镜像和生命上限，结算符合条件的回能，再派发 `ModifierRemoved`。同源同名的其他独立实例分别响应。参见[状态自移除回归](../../../core/battle/tests/effects/status_events/remove_self.rs)。

### 攻击中途换命

隐式攻击和显式 `AttackInstance` 在 `AttackStart` 前绑定出手者和共享生命池。同一攻击内的连续伤害、`AttackSegment` 和弹射沿用这份绑定。活着出手的单位倒下、离场或换命后，跳过同段剩余目标和后续段。后续段不再选人、抽取元素或派发段末事件。亡语和反伤可以从已经倒下的原生命发起。

已开的段照常派发一次 `AttackSegmentEnd`。已完成的命中保留在原攻击中，按原有顺序收组并通知 `AttackCompleted`。例如两段群攻在首位敌人受伤后触发出手者复活，只有这次命中计入原攻击。后续独立的 `AttackInstance` 可绑定复活后的生命。见[分段与收尾测试](../../../core/battle/tests/effects/damage_resolved/segments.rs)和[元素抽取回放](../../../core/battle/tests/diagnostics/recorded_random/elements.rs)。

## 数值何时确定

同一个 [`Expression`](../../../core/battle/src/mechanics/expression.rs) 可以用于不同效果。按需要的求值单位和时机选择对应写法。

| 需要的读数 | 写法和取值时机 |
| --- | --- |
| 动作内固定基础量或逐段重算 | `Damage` 共用初始基础量。`DynamicDamage` 和 `DynamicElementalDamage` 每段选人后逐目标求值，段内共用从 1 开始的段序号。后者在每段选人前确定一次元素，段末通知恢复外层元素。逐击攻击力修正见[实时属性](README.md#实时属性与场上数据) |
| 施加时的普通属性 | `Property::Snapshot` 等在一次施加前按来源求值，所有接收者共用。把 `AddModifier` 放进 `WithTargets` 可逐人重新施加 |
| 当前面板或当前命中 | `Conversion` 在属性查询时读来源，`HolderConversion` 读持有者。`HitBonus` 在筛选通过后按本击计算 |
| 技能持续伤害 | 各目标在成功获得状态时分别保存。独立实例各自取值。同源刷新对任务槽和固定基础量的处理见 [`PropertyChange`](../../../core/battle/src/mechanics/modifiers.rs) |
| 持续治疗和受击治疗 | 保存施加时的基础量和治疗者面板。逐次读取受治疗量加成和生命缺口。回合治疗乘当前层数。[受击治疗](../../../core/battle/tests/timeline/attack_instances.rs)在持有者实际受击的每一组结算，每个有效实例回复一次，同组多段命中合并处理 |
| 持久变量 | `SetDynamicValue` 按接收者求值。直接传 `Expression::Event` 时，首次写入前读取一次并供整批使用。详见[接收者和字段检查](README.md#接收者和字段检查) |
| 资源增减与设值 | `ChangeResource` 为每个有效余额计算一次请求。`on_result` 中的 `ResourceChange` 读取本笔快照，`Resource` 读取实时余额。详见[结算一笔资源变更](README.md#结算一笔资源变更) |

例如给两名单位同时施加状态，来源变量起初为 7，第一人成功后改为 11，整次施加结束后改为 13。普通属性快照都保存 7，按来源实时转化时都读到 13。若同一状态还用该变量声明 `BaseDamageDot`，两人首次取得的每层基础伤害分别是 7 和 11。见[取值时机回归](../../../core/battle/src/engine/attributes/binding_tests.rs)。

## 同批结算与计数

- **伤害**。`AttackSegment` 包住选区时各人共用段号，`AttackInstance` 各自统计命中，`JointAttack` 可跨出手者按目标累计伤害。同段存在分摊时，先登记份额，再复查存续的生命和共享池，扣盾扣血后派发结算通知。若独立分摊者在回调中复活，原目标仍承担自己的份额。见[攻击期间的伤害分摊](README.md#攻击期间的伤害分摊)。
- **行动提前**。直接群体提前和选区内单独对 `ContextTarget` 执行 `Advance` 的效果按一批排序。每次入选都调整距离，同一条轴到零只排一次。`AdvanceWithSummons` 的 `after` 则按成功入选次数执行，见[行动条变更来源](README.md#行动条变更来源)。
- **资源与护盾**。事件按一笔变化记录。能量请求 20 点、余额从 95 增至 100 时，`RequestedEnergy` 为 20，`EnergyDelta` 为 5，`EnergyOverflowAmount` 为 15。`ShieldGained` 按盾量净增加值通知。见[队伍资源](README.md#阵容身份与队伍资源)和[护盾](README.md#屏障)。

## 开发说明

建场时，[动作分析](../../../core/battle/src/model/action/semantics.rs)沿子效果追踪目标绑定，区分需要主目标、受嘲讽限制、对敌施放和可申请群体战技等条件。例如单独对全体施加 `TrueDamage` 时，范围是群体，`RequestAreaSkill` 仍要求符合群体战技的效果。执行时，[选人](../../../core/battle/src/engine/operations/targets.rs)在需要目标时读取阵列和随机源，[伤害与治疗](../../../core/battle/src/engine/effects/participants.rs)分别绑定执行者、出手者和面板。

[数值读取](../../../core/battle/src/mechanics/binding.rs)按效果选择固定值、实时求值或在指定步骤保存结果。[批次结算](../../../core/battle/src/engine/resolution_batch.rs)区分逐次执行和按首次登记去重。[跨回调引用](../../../core/battle/src/engine/state/instance.rs)在当前分支按实例和版本复查，单位与召唤轴分别查找状态。[效果与响应的执行顺序](timing.md#效果与响应的执行顺序)说明回调返回后如何继续执行。

以上行为按 4.8 模拟约定用合成场景验证。选人、命中与回调中的具体游戏时序仍待实测。
