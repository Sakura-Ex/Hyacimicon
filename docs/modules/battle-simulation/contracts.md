# 施放与事件契约

以下行为由 [战斗引擎](../../../core/battle/src/lib.rs) 的合成场景验证。编号的有效期是一场战斗，分支沿用分叉前的编号和随机流。具体技能的触发条件、费用和优先级由场景声明。

## 让追击在动作中间执行

1. 在响应者的动作表声明 `ActionKind::FollowUp` 或 `Action::insert_effects`。用 `Mechanics::set_insert_ability_priority` 指定档位。同档按入队顺序执行。
2. 在 `Hit` 上登记 `Effect::RequestAttackInsert` 可以逐击申请。改用 `AttackCompleted` 时，同一次攻击的所有段和组只触发一次。每条请求保留自己的来源和名单。
3. 在施放正文放置 `ResolveAttackInserts`，可嵌入 `WithDynamicScope`、`WithAttachedAbility` 和 `Conditional`。当前列表、外层后缀和后续选段都能独立执行时，先通知攻击完成。若还有命中，插入后沿用原攻击帧。结算点取走本次施放已登记的攻击插入，返回后从下一项继续。其他请求按[原调度窗口](timing.md)执行。
4. 出队时先复查资格，再按插入动作的选人规则检查原主目标。失效时重新选取，必需的主目标缺失时取消。追击按一次独立动作付费和计数，纯效果沿用零收支约定。

`Target::InsertRequester`、`InsertAttacker`、`InsertPrimary` 分别指申请者、关联攻击者和原中心。`TargetArea::InsertTargets` 按原名单筛选仍在场的可选实例，`AbilityTarget` 指本次实际落点。通过 `Expression::Field` 读取 `FieldValue::CastId`、`InsertCastId` 和 `InsertAttackId`，分别取得本次施放、上级施放和关联攻击的编号。缺少对应上下文时数值读取报错。

[插入测试](../../../core/battle/tests/timeline/attack_inserts.rs) 覆盖三段命中、次数限制、优先级、死亡后重选、内联能力、跨层恢复和动作间执行。

用 `Effect::request_attack_insert(name)` 沿用本人和原中心。`RequestAttackInsert` 的 `performer` 和 `primary` 可分别指定一个执行者和新中心。入队时在申请者上下文解析，缺席时跳过，执行者使用自己的动作表和优先级。原中心仍可通过 `InsertPrimary` 查询。执行者换命后原请求失效，普通中心失效时按动作规则重选。

`arguments` 在申请时求值，按槽号写入本次执行者的 `DynamicScope::Ability` 帧。两次入队各自保存数值，返回时释放。`InsertAbilityRule::condition` 在实际中心绑定后检查，纯效果在开始通知后再检查。失败时先释放名额，再发 `InsertActionAbort` 或 `InsertEffectsAbort`。

`ReviveAlly`（55）供纯效果在同一次归零期间救援队友，排在 `HealAlly`（58）之前。受击一方可在 `Hit` 申请，由攻击者在延迟死亡窗口关闭前执行 `ResolveAttackInserts`。用 `AvertDeath` 恢复生命。患者已恢复、退场或再次归零时，旧请求中止。该档位沿用执行者权限，不延长待死亡窗口。

## 按状态切换技能和费用

在 `Mechanics::skill_overrides` 按单位登记 `SkillOverride`。用原动作名指定 `slot`，用 `modifier` 指定持有者身上的状态。替代动作 `replacement` 必须是同类的另一项唯一主动技能。每个替代项归属一个原槽，建场时拒绝链式替换。菜单沿用原槽次序，命名查询和申请解析到当前形态。排队后形态失效会中止已绑定动作。

状态安装时生效。形态、战技点和普通能量标价分别采用最近安装且仍有效的覆盖。移除后重读外层或当前动作定义，叠层保持安装顺序。付款前按最新状态试算，付款后的回调读取已结清的数额。准备输入、免费施放和强化档位沿用各自的规则。

独立充能沿用 `Mechanics::resources` 和 `Effect::UltimateResource`。可用 `Condition::UltimateChargeReady` 检查门槛，`UltimateQueued` 检查付费终结技是否占用名额。入队时核对门槛，出队后复查并按 `ResourceDefinition::cost` 付款一次。`CancelUltimate` 先撤销请求，再发送中止事件。独立余额的写入和扣款均跳过普通能量通知。

固定费用账户设置 `cost`，留空 `dynamic_key`。正文扣款账户设置 `dynamic_key`、`initial: 0`、`cost: None`，变量须已声明且初值在普通上限以内。两项同时设置会在建场时报错。例如门槛 6、正文扣 4，余额从 6 变到 2。

[技能槽与充能测试](../../../core/battle/tests/session/skill_overrides.rs) 逐项核对选招、查价、付款、中断和回退。

## 跨选段保留待死亡者

在施放正文放置 `OpenDeathWindow`，再执行致死攻击。开闭操作可以跨条件分支、临时作用域和连击选段。窗口按本次施放编号和事件深度绑定。后续选段沿用致死帧，插入和独立监听各用自己的判定范围。同一生命池只保留致死的一击，恢复正生命后撤销该记录。单个子列表可继续用 `DeferDeathSettlement`。

- 用 `Condition::TargetLife` 匹配 `UnitLifeState::PendingDeath`。群体遍历时可用 `TargetArea::AllIncludingPendingDeath`，施加标记时打开 `ModifierOptions::include_pending_death`。普通效果仍要求目标存活。
- `ContextSplash` 取当前中心两侧的邻格。归零邻位仅在登记致死命中的同一窗口内可继续命中，插入动作、独立监听和关闭后的新窗口不能借用该资格。开启待死亡选项仍保留 `HpLost` 自救和变身暂离时的自身状态写入。
- `CloseDeathWindow` 先取出名单，再按顺序处理救援、保护、死亡和击杀。重复关闭保持原状，中断或收尾时自动补结算。
- 在 `BeforeIncapacitation` 登记 `AvertDeath { hp }`，按表达式保留正生命，受可回复上限约束。首次救援成功后，后续豁免跳过该次死亡。次数由监听或状态寿命控制。
- 实例退场通知结束后释放对应的场景监听绑定和时钟。重召取得新实例的计数，复活、转阶段与暂离沿用旧计数。

[跨段测试](../../../core/battle/tests/session/segmented_turn/death_window.rs) 覆盖会话分叉、补结算、救援和嵌套插入。[锁定目标测试](../../../core/battle/tests/session/charge_sequence.rs) 覆盖连击选段。

## 同一模板的多个独立事件

在 `scheduled_events` 声明动作、速度与阵营。在 `event_instances` 用 `EventInstance::new(实例名, 模板名)` 预留独立轴。模板同名轴仍可使用。按实例名发送 `ScheduleEvent` 激活排期，初始主人与面板来源均为发起者。再次排期覆盖该实例，`delay: None` 静默撤销。可见轴的 `AxisPosition::event` 提供两项公开编号。

| 操作 | 结算 |
| --- | --- |
| `AdvanceEvent` | 用 `EventSelector::Instance` 指定一条轴，或用 `Earliest` 在同模板内按等待时间选择一个，可限定主人。同刻按登记顺序。 |
| `TransferEvent` | 用目标绑定选择新主人和可选面板。动作事件匹配实例轴，命中与击杀归当前主人。省略面板时随新主人切换，其他实例保留原绑定。 |
| `EventInstance::speed` | 表达式以主人为求值者，在部署、改主和面板提交时读取。`KeepProgress` 保持已走距离，`KeepDeadline` 按新旧速度比换算剩余距离。 |
| `RetireEvent` | 先撤销本次排期。开启 `notify_removal` 时，正常退场或到期动作结束后向最后的主人派发一次 `EventRetired`，动作名为实例名。`silent: true` 跳过通知，随后重复撤销也不会补发。 |

可以在到期动作或退场监听中撤销形态状态。[独立事件测试](../../../core/battle/tests/event_rules/instances.rs) 核对主人与面板分离、改速、同刻推进、过期排期和静默退场。

## 复用一次技能选区

设置 `Action::preselection` 后，引擎在绑定中心后、动作开始通知前冻结初选。`BeforeSkillUse` 可通过 `SkillTargets` 和 `SkillTargetCount` 读取名单和人数。例如中心左右各有一人时，预选扩散读到 3 人。省略预选时起手仅记录中心，此时读到 1 人，首次展开选区才补齐名单。

`TargetOrder::Stable(n)` 使用 `Mechanics::target_orders[n]` 的非空键列表。按 `MostStacks`、`HighestHp`、`HighestLevel` 排列时，先比较各来源总层数，再比较当前生命，最后比较等级。全同按阵位和入场顺序决定，排序后再截取人数。

扩散先列中心，再按阵位列邻位。可在攻击前用 `CaptureSkillTargets { selection, trigger, flags }` 显式取样，指定触发者和行为标记。再次捕获会替换当前名单，已排队的插入保留入队时的名单。普通选区首次展开时沿用起手中心的原生命，只有显式重新取样才能更新该绑定。没有选区名单时，插入沿用原中心及各单位首次命中时的生命，攻击完成前复活的新生命会被跳过。

- `TargetArea::SkillTargets` 从原名单过滤离场、阵亡和换命者，再应用 `exclude_self`、条件、排序和人数限制。`TargetOrder::Random` 使用会话的目标随机流。
- 直接使用 `Blast` 等普通范围会按当前阵位重选，可以选中新入场的单位。仅遍历一次新范围时保留已冻结的旧名单。
- `Target::SkillPrimary`、`SkillTrigger`、`SkillAttacker` 分别绑定中心、触发者和攻击者的生命。选区排除中心仍保留原中心，换命后旧引用失效。`FieldValue::SkillTargetCount` 是原人数，`SkillFlags` 与 `Condition::SkillHasFlags` 用于读取或匹配标记。首次出手后用 `SkillAttackId` 读取快照关联的攻击编号，当前事件编号用 `EventValue::AttackId`。

[选区测试](../../../core/battle/tests/timeline/skill_targets.rs) 同时检查中途补位、即时复活、带种子的抽取、首次命中入队及回调归属。

## 首次层数和重建

`Effect::apply_modifier` 默认新建一层。需要指定首层表达式时使用 `Effect::ApplyModifier.stacks`。已有加层实例使用 `ModifierOptions::stack_increment`，省略时按声明层数增加。新建和叠层均以本次 `max_stacks` 或定义上限封顶。

要按余量重建，先读出并保存原层数减消耗量的结果，按来源移除，再设置 `initial_stacks: InitialStacks::Increment`、`stack_increment` 和 `skip_nonpositive_initial: true`。同次施加共用一次增量求值，每个持有者分别匹配来源。余量为正时依次通知移除、新建，余量为零或负整数时止于移除，跳过命中判定和结果分支。对已有实例的负增量仍须保留至少一层。

例如从 7 层扣 7 或 9 层后，余量为 0 或 −2，均不新建实例。

[重建测试](../../../core/battle/tests/effects/status_events/rebuild.rs) 覆盖扣减、独立来源、上限、混合接收者和通知顺序。

## 按来源暂停行动和联动推进

在按来源保存的状态上登记 `Property::Restrict(Permission::ActionBar)`，值为正时暂停持有者的自然行动条，同时拒绝提前和立即就绪。持有者仍可响应队友命中并追加伤害。用 `RevokeModifier` 或同源 `RemoveModifier` 撤销一份限制。要按时间恢复，可按施加者回合计时。最后一份限制消失后，持有者按原距离恢复排期。

主人和召唤物同步就绪使用 `Effect::AdvanceWithSummons`。选中主人后，按主人、传统召唤物、在场忆灵的顺序排入同一组。重复选中的轴只入队一次，其他主人的召唤物维持原排期。单独调整传统召唤轴的距离可用 `AdvanceAxes`。

两名来源同时暂停同一单位时，撤销其中一份后仍拒绝提前，期间被拒绝的提前量不累计。

[行动条测试](../../../core/battle/tests/timeline/advance_order/action_bar.rs) 检查双来源撤销、六种全队提前、暂停时附伤、归零后暂停、定时恢复和两组主从的独立排期。

## 单次静默和按来源撤盾

`ModifierOptions::silent` 仅影响本次成功写入，跳过新增、刷新、叠层、分类和成功通知。写入数值、结果分支、即时寿命步进和真实移除仍按原顺序执行。静默新建一层，下一次普通施加后为两层，派发正常叠层通知。通过 `ApplyModifier` 和 `stack_increment` 指定本次静默叠层。

`Effect::ClearShieldLayers { source, layer_key, target }` 先解析施加者身份，再从各持盾者的个人盾层移除匹配项。`Some(key)` 匹配 `LayeredShield` 的同源同键层，`None` 还包括该来源的普通盾。保留其他来源的余额、开场盾和队伍共享盾。提前撤回会同步面板，破盾和到期事件分别留给伤害耗尽与自然计时。

[静默测试](../../../core/battle/tests/effects/status_events/parameters.rs) 与[盾层测试](../../../core/battle/tests/effects/event_context/shields.rs) 验证后续叠层、到期移除、同键异源、重复撤盾和受击余量。
