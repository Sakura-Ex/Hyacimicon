# 候选选择与运营效果共用设计

接入新玩法时，先看[候选池试抽](#候选池试抽)、[环境对照表](#各类环境和投资策略的关系)和[接入步骤](#接入一种新玩法)。[三位面回放](../../../core/run/tests/environment/decisions.rs)给出可运行的完整调用顺序。

路线、环境和光环采用 4.7 S2 的[机制审阅稿 §6](development-plan.md)、[投资环境](environment.md)、[对局接口](../match-interface/contract.md)与本地规则资料 `a2fa24d` 的《整局规则》《优势布局》。投资策略和商店配置使用 4.8.0 TurnBasedGameData `dde48a738` 的[生成目录](../../../core/run/src/route/investment/generated_investment.rs)。文末列出[验收与待核实项](#验收与待核实项)。

## 已接入的能力

[ChoiceState](../../../core/run/src/choice.rs) 保存一轮已展示的候选、额度和计价进度。开局环境已接入，沿用原有选择编号、版本和选项编号。接入新玩法时，先用 `RefreshRule::single` 或 `group` 指定范围和额度，需要扣金时追加 `priced`。调用 `preview` 检查报价，按玩法校验候选资格后把新一组交给 `refresh`。单格刷新保留其他格，收费时传入当前局面。会话负责拒绝过期动作。

[公共刷新测试](../../../core/run/tests/choice.rs) 覆盖二格阶梯价格、独立和共享次数、整组刷新、失败重试和局面分叉。光环价格按机制审阅稿做边界测试。

投资、环境、光环和部分神迹共用[来源登记](../../../core/run/src/effect/source.rs)。`run.effects().records()` 返回本局登记的来源实例，`set_effect_active(handle, active)` 用于局面试算。首次登记执行即时动作，启停按原登记顺序重算监听和修正，复用进度槽。已委托给路线和计时队列的任务独立兑现。激活更低的等级上限会压低当前等级，移除上限后仍需取得经验升级。降低上限导致超员时，原有角色留在场上等待玩家整理。

分支继承复制前已登记的 `EffectHandle`，复制后新登记的句柄只在各自分支有效。即使来源定义与局内下标相同，跨分支启停也会被拒绝。价值投资和阿哈神迹 338、438 的重复招募共用来源记录。停用后暂停入场及补给招募，重新启用时沿用原角色，已发过的首张角色牌保留。

[会话菜单](../../../core/run/src/route/session/decision/menus.rs) 已接入投资、补给、光环、遭遇和好运令牌。追加投资和常规菜单共用 `RefreshBudget`。每轮追加选择在排程时逐格分配独立额度，路线持有这份额度，菜单直接读取。新候选校验通过后才消耗一次，试算分支分别计次。见[会话输入](README.md)。

开局环境通过实际生效的环境 ID 登记[位面、连胜、升星和等级事件](../../../core/run/src/effect/events.rs)。101、102、103、109、118、131、132、邀请与概念股礼包共用位面奖励发放。103 的晶矿随位面发放，诊断隐藏预置品质。109 把指定角色交给常规奖励招募流程。104 的首次五连胜、138 的三次入场经验、152 的开局投影仪和首次成对升星各自保留进度。环境专属的回放输入仍由开局模块校验。

106、120、150 使用[公共商店刷新规则](../../../core/run/src/effect/refresh.rs)。按来源记录手刷目标与位面赠送次数。支付后才推进计数，同一次手刷可以触发多项奖励，达标折扣从下一次起生效。已有位面次数先按登记顺序扣除，再使用常驻次数。停用来源后暂停发放和消费，跨位面失效与限时清空仍按期执行。自动发牌、候选刷新与多次预览均保留手刷进度。

## 交给决策会话的输入

`run_core::route::session` 提供 `Action`、`Offer` 和 `Reroll`。手动回放时，一次 `step` 只提交当前决策的输入。

- 打开菜单用 `Action::Offer(offer)`。例如 `Offer::Supply { options, refreshable }` 同时给出可见补给和刷新权限。
- 替换已展示的候选用 `Action::Reroll(reroll)`。例如 `Reroll::Spotlight { index, replacement }` 只更新一个位置。
- 普通选择用 `Action::Choose(index)`。遭遇另给战斗种子，光环另给目标实例。每次成功后读新编号。整局模拟的 `Operation::Reveal`、`Refresh` 和 `RefreshSlot` 负责对应菜单的抽取，见[按决策提交操作](simulation.md#按决策提交操作)。

## 候选池试抽

[CandidatePool](../../../core/run/src/choice_pool.rs) 按输入顺序和非负整数权重无放回抽取。零权重排除该项，重复的正权重 ID 或权重和溢出返回错误。候选带有加成等属性时，`CandidatePool::by_key` 可按定义 ID 去重。最后一项无需随机数。随机源接收当前权重和，返回从零开始且小于上界的整数。

- 收到 `NeedInvestments` 时，用 [draw_investments](../../../core/run/src/route/session/decision/draw.rs) 输入本次普通品质、权重函数和随机源。路线指定的品质优先。2026-12-27 玩家确认，策略触发的追加选择使用策略指定的品质，优先于常规环境品质。先校验每个品质池，再从左到右抽取。位面、已持有策略、目录和奖励前提沿用 `investment_candidates`。
- 收到 `InvestmentSlots` 时，用 `draw_investment_replacement` 指定格位，试抽同品质候选。2026-12-27 玩家确认，逐格刷新时本轮展示过的策略都不能再出现。试抽和提交都排除当前三项及所有格已刷掉的策略。
- 收到 `Investments` 时，用 `draw_investment_group` 试抽整组。整组回放先检查剩余次数，按原三格品质抽取，排除当前三项。确认刷新用 `Reroll::Investments(options)`。
- 试抽只推进传入的随机源，成功提交对应会话动作才更新候选和额度。权重全部传 1 表示等概率试算。真实权重、刷新能否遇到旧候选仍待核实。

## 遭遇二选一

按 4.7 S2 规则资料 `a2fa24d` 的《整局规则》遭遇小节、《优势布局》S2-12 和 S2-13 处理。在普通或 117 替换出的遭遇节点，队伍满足开战条件时提交 `Offer::Encounters { options, pool, refreshable }`。输入左低右高的两个难度，`refreshable` 来自本局已确认的全盘刷新权限。普通回放缺少分支时仍可通过 `Action::Start { seed }` 直接开战。

- [EncounterPool](../../../core/run/src/route/session/decision/encounter.rs) 用 `Standard` 表示未解锁风险对冲。可选难度为 1 至 3，第三位面首次和刷新都要含 3。`RiskHedge` 表示可出现难度 4。`AllFour` 表示已确认四档都可用，整组刷新必须换成另两档。第一、第二位面的实际组合权重和刷新范围待核实。
- `pool.pairs_for(run, plane, previous)` 按本局投资筛选组合。「二极管」固定给 1 和 3，解锁风险对冲后给 1 和 4，均无刷新。`plane` 取 `game.session().route().plane()`，首次传 `None`，刷新传原组合。按组合给权重后可交给 `CandidatePool`。检查 `Decision::Encounters` 里的 `refresh_available` 后再试抽，用 `Reroll::Encounters(options)` 提交，整组最多一次。
- `ChooseEncounter { index, seed }` 直接开战。`BattleStart.encounter_difficulty` 标识战斗分支，`enemy_difficulty` 包含[分支难度增量](simulation.md#遭遇分支的敌人难度)，`encounter_reward_level` 决定掉落档位。「免费升舱」把奖励提高一档，最高 5 档。重开、暂离和重进保留已选分支。见[遭遇回放测试](../../../core/run/src/route/session/decision/tests/encounter.rs)。

## 主角光环回放与目标替换

S2 的回放入口是 [spotlight](../../../core/run/src/spotlight.rs)。先在开局局面调用 `run.enable_spotlights(rules)`，再交给 `MatchSession` 和 `into_decisions`。默认对照局沿用原来的开战流程。解锁与试算口径按本局显式提供。

调用 `DecisionSession::can_offer_spotlights(mode)` 检查当前能否打开。使用[光环试抽](../../../core/run/src/route/session/decision/spotlight.rs)时，给出本局可用的光环和整数权重。`draw_spotlights` 按定义 ID 无放回抽两项。`draw_spotlight_replacement` 核对格位、金币和去重历史，排除另一格。试抽保留重选机会、金币和决策编号。回放也可直接提交已知结果。

1. 第一、第二位面首领前（149 提前至 1-6、2-4），在 `Preparation` 提交 `Offer::Spotlights { mode: SpotlightMode::Boss, options }`。本轮确认前开战返回 `MissingSpotlight`。候选使用外部已揭晓的 ID、角色加成和难度增量。基础难度已包含该项时，增量填零。
2. `Decision::Spotlights` 返回两项内容、已付费刷新次数和下次单价。`Reroll::Spotlight` 只替换一格，左右共用价格进度。151 每轮前 6 次免费，之后固定 1 金币，主动重选另起一轮。普通环境每轮前 6 次各 1 金币，启用 S2-27 后延至 8 次，此后每次 2 金币。
3. `ReturnToPreparation` 进入 `ChoicePreparation`，仅接受该视图开放的操作。`ReturnToSelection` 恢复原候选与价格。光环待选仅可换位，包括场上与备战席互换，投资和补给的受限备战仅能开矿。视图切换沿用会话版本校验。
4. 提交 `ChooseSpotlight { index, unit }`，目标须在场。通过 [MemberTarget](../../../core/run/src/effect/member.rs) 按角色定义绑定。同名角色同时只能上场一位，换另一张上场或全部卖掉再买回均保留加成。备战席角色须先换上场。生效的角色加成在[战斗输入](README.md#按运营场格组装战斗)的 `member.bonuses` 中合计。同一角色分别获得两枚光环时，两枚都计入 `enemy_difficulty_delta`，只有后一枚提供角色加成。
5. 已确认 S2-11 时，可在第二位面的常规备战用 `Reselect(handle)` 打开一项已生效光环的重选。机会在打开成功时消耗。`CancelSpotlightReselection` 保留旧效果和已付费用。每次重选的价格重新起算。重选可换给另一名场上角色。原角色若仍持有较早的光环，恢复其加成。

2026-12-27 玩家确认上述目标与换位规则。解锁 S2-15「大胜表彰」后设置 `great_victory`，首屏两项从左至右计入历史，每次刷新排除最近 12 项，并始终排除另一格。难度按 `run.spotlights().owned()` 当前持有项计算。重选成功以新光环替换原光环，`run.spotlights().history()` 仍保留完整选择记录。全部 82 项的动态加成、临时升星与额外重选见 [S2 主角光环](spotlights.md)。

## 各模块负责什么

选择负责确定玩家选中了什么，效果负责改变局面。直接发放奖励可以跳过选择，选择遭遇可以直接改变路线。每项玩法组合所需能力。

| 玩法 | 使用的共同能力 | 玩法自行维护的规则 |
| --- | --- | --- |
| 投资环境 | 三格、解锁后整组替换一次、确认、效果激活 | 赛季池、蓝海转入、特殊阵容、路线变化、开局前校验 |
| 投资策略 | 候选、获取、持有、追加选择、效果激活 | 位面资格、品质、重复获取限制、具体策略定义 |
| 主角光环 | 二格、付费刷新、目标绑定、替换、历史、82 项运营规则、战斗参数与难度 | 战斗适配与暂定规则核对 |
| 补给与遭遇 | 可变格数、整组刷新、确认 | 补给按组发奖和扣库，遭遇按难度排序并改变战斗分支 |
| 装备、特殊单位、羁绊、优势布局 | 按需使用修正、触发、目标、启停与奖励 | 穿戴与卸下、登场与离场、人数阈值、账号解锁条件 |

## 各类环境和投资策略的关系

优先查[开局校验与实际生效的环境](../../../core/run/src/environment.rs)和[路线](../../../core/run/src/route.rs)。113「蓝海」保留玩家原选项，后续按转入的环境判断规则。选定的环境可以与后续获得的投资和光环同时生效。

| 环境 | 与投资策略共同影响的行为 | 由谁维护 |
| --- | --- | --- |
| 110–112、123、124、135 | 限定常规三选一的品质，135 按格指定三种品质，每格独立增加 2 次刷新 | 路线给出当前要求，候选池按策略目录筛选，会话验证展示和替换 |
| 122、147 | 122 在 2-6 插入投资，之后仍可茶歇。147 在常规节点和 3-5 提供三选一，每次获取（含追加选择）按新增后的持有数计奖 | [选择与直接获得](../../../core/run/src/route/investment/selection.rs)共用策略获取逻辑，路线保留追加三选一及原节点 |
| 149、151 | 调整光环选择节点和每轮费用 | 光环菜单和开战检查共用节点判定，常规选择与重选共用计价规则 |
| 106、120、150 | 手动刷新次数、实际支付的金币、返金、折扣与赠送额度 | [商店刷新](../../../core/run/src/effect/refresh.rs)累计进度，候选菜单单独计次 |
| 114、121 | 轮岗费用和二星货架改变购买与升星的输入 | 环境保存回放参数，商店处理发牌、售价和库存 |
| 107、108、117 | 首领前增加补给、更改每组装备数、第三位面的战斗改为遭遇。投资可能追加补给或改变遭遇掉落 | 路线确定实际节点和入场时点，菜单管理刷新，领取和最终战果各结算一次 |
| 101–104、109、118、131、132、138、152、邀请与概念股 | 箱子、晶矿、角色、装备、经验、投影仪及对应的首次或限次奖励 | 环境核对目录与回放，按[事件](../../../core/run/src/effect/events.rs)触发，交给[奖励入口](../../../core/run/src/effect/rewards.rs)和资源模块 |
| 115、116 | 环境的佩佩提供可复制对象。缺少佩佩时，复制策略不能进入试抽池 | 环境管理原单位，投资获取时检查并复制，沿用特殊单位人口及装备规则 |
| 133、136、137、144、145 | 角色目标、离场、换位、累计和战斗输入 | 环境保留专有进度。投资和光环已共用成员加成计算。`battle_input` 将人才储备和进化算法合入 `bonuses`，战力成长的原始属性和身高分别由 `growth` 和 `extra_height` 提供 |
| 105、119、134、146 | 扑满奖励、延迟礼物、敌人词缀会影响战果或后续选择 | 具体时点与隐藏输入由环境保管，按现有奖励和战斗入口处理 |

## 接入一种新玩法

### 选择与刷新

1. 先确定谁持有进度。开局沿用 [EnvironmentSelection](../../../core/run/src/environment/selection.rs) 的选择编号、版本与选项编号。局内用 [DecisionSession](../../../core/run/src/route/session/decision.rs) 的 `DecisionId` 标识当前决策。复制会话后读取副本自己的编号。
2. 在 [Menu](../../../core/run/src/route/session/decision/menus.rs) 里保存已展示的一组。固定格数用数组，变长组可用 `Arc<[T]>`。用 `ChoiceState::new` 设置单格或整组、逐格或共享次数、固定或分段价格。追加投资已由路线持有次数，菜单直接查询。
3. 试抽前调用 `preview`，需要收费时调用报价的 `check_balance`。玩法核对品质、资格、目标和已展示记录。确认时重新检查并调用 `refresh`，通过后才写入本轮历史。资源不足、候选无效或编号过期时可以修正后重交。
4. 在 `DecisionSession::step` 中处理确认、允许的取消和受限备战。向策略提供已揭晓的信息。随机源、后续掉落、预置品质和整局回放数据由模拟器管理。试抽与回放使用同一套资格判断，试抽的排除规则可以比已知回放更严格。

### 奖励与持续效果

1. 先选[已有操作](../../../core/run/src/effect.rs)。金币、经验、招募、物品、升星和追加选择等即时变化交给[发放流程](../../../core/run/src/transaction/grant.rs)。策略候选检查用 `validate_effects`，实际获得用 `apply_effects`。新来源在本模块完成所需的目录和目标校验。
2. 持续规则用 `Effect::On`、`Modify` 或 `Replace` 表达。玩法已完成即时结算时，可直接调用包内的 `bind_effects`。每次登记返回一个 `EffectHandle`，对应本次登记的一批规则。需要分别启停的两批规则分别登记。
3. [Bindings::compile](../../../core/run/src/effect/bind.rs) 按触发时点整理规则。每条规则按固定顺序分配自己的计数。首次安装的动作放在 `on_install`，重建时复用计数，防止重复发奖。下一位面、首次达标和指定次数分别由产生实际事件的入口推进。
4. 绑定角色时使用 [MemberTarget](../../../core/run/src/effect/member.rs)。先核对新选项和目标。重选成功后用 `retire_effect` 永久撤销被替换的绑定。仍持有但被后续加成覆盖的绑定用 `suppress_effect` 暂停，解除覆盖时恢复原登记和进度。历史和已付成本由玩法保留。临时停用时调用 `set_effect_active`，已发出的物品、已排程的独立奖励和到期时间按原规则处理。
5. 角色参战后下节点发放的金币、经验或免费刷新可用 [Trigger::Participated](../../../core/run/src/effect/participation.rs)。以 `MemberTarget` 指定角色或实例，战果确认时检查是否上场。已获得的收益随局面分叉保存，在下一次正式入场发一次。停用来源会暂停后续累计。
6. 已接入的来源包括投资、环境、光环和部分阿哈神迹。装备、羁绊、优势布局已有来源类型，具体穿卸、人数阈值、账号解锁仍由各自模块管理。接入新条目时，先核对生效和移除时点，再决定哪些规则应该共用一个句柄。

## 验收与待核实项

在仓库根目录运行 `cargo test --locked -p run-core`。以下用例使用明确的候选、账号条件和战果，测试覆盖的是运营逻辑。

| 检查范围 | 具体用例 |
| --- | --- |
| 从开局到结局 | [三位面决策回放](../../../core/run/tests/environment/decisions.rs)从 135 开局，核对三轮混合品质投资、补给、遭遇和两次光环。20 次正式入场，光环历史保留两项，战斗名单只有最新一项加成 |
| 资格、试抽、次数 | [投资与补给](../../../core/run/src/route/session/decision/tests/refresh.rs)覆盖无佩佩、池不足、同品质替换、无效重试、旧编号和分叉。按 [147 获取策略](../../../core/run/src/route/session/decision/tests.rs)后可进入额外黄金三选一 |
| 启停、计数与一次性奖励 | [来源用例](../../../core/run/src/effect/source_tests.rs)核对计数恢复、最高贡献退出、延迟奖励和分叉隔离。[位面回放](../../../core/run/tests/environment/entry.rs)核对预置品质隐藏及停用期间跳过发奖 |
| 计价、重选与目标 | [光环用例](../../../core/run/src/route/session/decision/tests/spotlight.rs)覆盖普通及延长折扣的价格边界、去重、换位、取消与替换。其他来源对同一角色的加成保留 |
| 二选一开战 | [遭遇用例](../../../core/run/src/route/session/decision/tests/encounter.rs)覆盖环境 117、四档互补、分支重开、重进和下个节点清除分支 |

后续按证据分别补齐以下规则和接口。

- 投资与环境的实际抽取权重、普通投资整组回放能否遇到历史选项。
- 光环实际抽取权重、[暂定交互](spotlights.md#依据与待核实项)和战斗适配。
- 补给装备池与实际权重、前两位面遭遇刷新范围。回放传入实际可见的补给组。模拟用 `run.effects().supply_group_count(extra_unlocked)` 按账号解锁和投资计算每屏组数。
- 桌面对局服务还需按[接口契约](../match-interface/contract.md)映射候选、合法动作、战斗分支和历史记录，核对策略可见信息。战斗端需要按实际角色和已确认的数值规则消费运营侧提供的加成。
