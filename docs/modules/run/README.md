# 整局运营

[`run-core`](../../../core/run/src/lib.rs) 负责货币战争 S2 的开局、备战、路线推进和节点结算。开战时导出阵容和敌人参数，战斗结束后由调用方传回战果。

从种子开始一局，见[整局模拟](simulation.md)。回放已知开局和候选，按下文的决策顺序操作。接入新规则先读[架构与单局生命周期](architecture.md)，再查[4.8 整局运营检查](operations-audit.md)中的验证状态和待联调项。

`run_core` 根路径提供 `RunState`、`Layout`、`Health`、`Position`、`Unit`、`UnitId`、`CharacterId`、`Difficulty` 和 `MatchSession`。其他类型从所属模块导入。例如 `route::session::{DecisionSession, Action, BattleStart, BattleInput}` 用于已知输入，`simulation::{RunSession, Operation, Observation}` 用于整局模拟。

## 按当前决策推进

1. 在角色目录里[绑定赛季编号](preparation.md#角色与羁绊)。用 [`RunState::start_standard`](../../../core/run/src/route/opening.rs) 传入布局、角色目录、初始生命、四名角色的站位和随机源，取得 `run` 与 `route`。需要选择开局环境时，走[投资环境](environment.md)入口。
2. 用 `MatchSession::new(run, route)` 创建会话。调用 `session.into_decisions(below)` 得到 `game`。随机源 `below(n)` 返回 `0..n` 中的下标。
3. 调用 [`game.decision()`](../../../core/run/src/route/session/decision.rs) 读取当前编号与所需输入，用 `game.step(id, action, below)` 提交一个动作。成功后读取下一项，失败时用原编号重试。到 `Finished` 时读取最终局面。

[三位面回放示例](../../../core/run/tests/environment/decisions.rs) 展示了从选环境到结算的完整流程。模拟器持有全局信息，策略只接收当前可见的局面与选项。

## 运营事件顺序

[RunEvent](../../../core/run/src/event.rs) 在操作通过校验后同步处理跨模块规则。事件使用触发操作的随机源，局面分叉时沿用已经结清的状态。

| 时点 | 结算规则 |
| --- | --- |
| 正式入场 | 先发位面资源和上场参战收益，再更新光环、合约、投资和环境。额外补给独立结算，补给本身不推进倒计时 |
| 手刷和发牌 | 付款成功后推进手刷目标和光环计数，再生成货架。发牌返还和重复商品奖励在货架形成后结算。锁店保留货架时跳过发牌 |
| 获得、合成、出售 | 取得时登记控制台和光环计数。每次升星先触发三星奖励，再检查持有与上阵效果。连升结束后检查成对奖励。出售与献祭分别处理装备 |
| 换位和装备 | 离场归还普通改件，进场恢复共生战衣，再更新羁绊与召唤物。移动星徽和完成合成分别触发对应规则 |
| 参战与结算 | 首次开战和暂离重进抽取临时装备、星级和前后台强度。重开沿用本场结果。战斗结算后按最终统计触发奖励，跳过节点只推进到期规则 |

## 奖励发放

奖励来源决定抽取次数。[发放入口](../../../core/run/src/reward.rs) 按顺序处理已确定的角色、金币、装备、道具、装备箱和晶矿。抽取一件装备并发三份只抽一次，随机三件则逐件抽取。每件物品分别执行替换规则，开矿回执返回实际获得的内容。例如先得到精密扳手，再领普通扳手时，回执会记录 1 金币。

遭遇结算使用结算前的投资与生效光环计算倍率。遭遇翻倍与「苦战寻宝」同时生效时，每枚原矿发四份，保留颜色和嵌套奖励。每一份都使用独立的晶矿编号，开矿时才签发子矿编号。待选晶矿和需要再次选择的奖励仍由对应决策逐步揭示。

## 按运营场格组装战斗

开战前先[清理溢出](preparation.md#上阵与人口)，前台至少留一人。每次开战、重开或重进前，可用 `Action::EnemyDifficulty(Some(level))` 调整基础敌人难度。传 `None` 恢复关卡值。

提交 `Action::Start { seed }` 后，从 `ActionResult::Battle(start)` 取得尝试编号。调用 [`game.session().battle_input(start.id)`](../../../core/run/src/route/session/input.rs) 可一次读取敌人参数、词缀、成员名单、全队规则和结算需要的统计。持有 `RunSession` 时直接调用 [`simulation.battle_input(start.id)`](../../../core/run/src/simulation.rs)。当前战斗沿用签发时的难度，重开使用新设定的基础难度。重开和暂离重进都会换编号，暂离期间和结算后旧编号失效。

| 战斗输入 | 已处理的内容与使用方法 |
| --- | --- |
| `opponents`、`affixes`、`absorbed_affixes` | [敌方名单](simulation.md#竞争对手和怪物名单)给出本场阵营、怪物配置编号和星级。词缀按生效顺序列出。吸星魔王仍有效时可用被吸收数量计算首领强化 |
| `fury` | [本场节点状态](simulation.md#狂化与弱化)沿用地图标记，结合生效词缀在战斗端处理狂化、弱化与额外属性 |
| `silver_wolf` | 按节点编号取已生效的削弱百分比和扑满替换概率。首领与补给的替换概率为零。神奇动物额外追加的扑满在 `opponents.bonus_trotter` 中标识 |
| `roster.members` | 按实际场格排列。角色形态与费用、临时星级、装备、改件和光环均取自本次尝试。空格不会让后一人继承一号位的收益 |
| `member.bonuses` | 合并全队与个人常驻投资、光环、羁绊、开拓商店、花园、垃圾袋、开拓改件、人才储备、进化算法和一号位生命。强度保留基点余数，独立减伤按受伤倍率相乘 |
| `member.damage_multiplier`、`growth`、`extra_height` | 场格造成和受到伤害倍率单独应用。战力成长按属性保留原始百万分值，身高单独计入 |
| `rules` | 处理入战事件、实时强度、延迟增伤、命中、阿哈和羁绊规则。全队常驻部分已移至每名成员，相关字段清零 |
| `spotlight`、`implant_trigger` | 只处理战斗触发。光环带来源编号和携带者。列车已包含光轨上限，改件触发时可追加撞击 |
| `required_stats` | 战斗端据此填写最终尝试的战报，结算时回传 `input.id` |

排查来源时仍可用 [`battle_roster`](../../../core/run/src/route/session/roster.rs) 查看各项明细。用完整输入组装战斗时，重复添加原始投资、羁绊或花园数值会造成重复计入。账号绑定、战斗组装和逐怪回执的接入顺序见[从运营进入战斗](battle-handoff.md)。

## 战果与生命预览

用 `route::health::preview_ordinary_timed_node_hp` 预览普通计时节点的生命变化。只有战斗扣血会使生命归零。

用 `Action::Finish` 提交本次尝试编号、胜负、实际进度、战斗统计和掉落。进度保留原始精度，统计项按 `start.required_stats` 填写。

## 常用入口

| 要做的事 | 阅读 |
| --- | --- |
| 定位状态、事件和规则入口 | [架构与单局生命周期](architecture.md) · [4.8 整局运营检查](operations-audit.md) |
| 按种子开局、分叉或给策略提供可见动作 | [整局模拟](simulation.md) · [整局策略观察](observation.md) |
| 确认开局候选、准备回放或排查错误 | [投资环境](environment.md) · [72 项环境核对清单](environment-audit.md) |
| 买牌、刷新、穿装备或调整阵容 | [备战与商店](preparation.md) |
| 选择投资、处理奖励或回放菜单 | [投资策略](investments.md) · [候选选择与运营效果](choices-and-effects.md) |
| 确认伙伴、处理茶歇、选择或更换光环 | [奇遇伙伴](companions.md) · [S2 主角光环](spotlights.md) |
| 绑定账号与成员，创建战斗或结算掉落 | [角色编号](role-ids.md) · [从运营进入战斗](battle-handoff.md) · [晶矿和战利品](loot.md) |
| 核对跨模块接口和赛季规则 | [对局接口](../match-interface/contract.md#与运营模拟的关系) · [共用规则](../rules/README.md) |
| 对照最初的机制设想 | [4.7 标准博弈审阅稿](development-plan.md) |
