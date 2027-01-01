# 整局策略观察

策略每步接收 [`RunSession::observe()`](../../../core/run/src/simulation/observation.rs) 返回的 `Observation`。结果拥有自己的数据，策略可以保存多步观察，或在相同局面上比较多种选择。调用方保管会话和随机流。整局的开局参数、操作和诊断见[固定规则整局模拟](simulation.md)。

## 一步决策

1. 驱动调用 `observe()`，把返回值传给策略。
2. 策略根据 `menu`、`run` 和 `enemies` 从 `actions.operations` 中选择操作。参数化操作见 `actions.parameterized`。开局难度和备战等待时间可由驱动指定。战斗结算由战斗驱动提交。
3. 驱动用同一份 `actions.step` 调用 `submit`。成功后重新读取。失败时保留本步凭证。对同一决策做分叉时，第一次操作可以沿用原凭证，成功后各分支分别取新观察。
4. `Menu::Finished` 时两类操作均为空，仍可读取最后的资源、阵容和已进入的节点数。`Observation::outcome()` 在整局进行中返回 `None`。标准博弈结束后，末关结算仍有生命返回 `RunOutcome::Cleared`，生命归零返回 `RunOutcome::Defeated`。

下面用固定种子选第一项环境，再从新的观察里取一条锁店指令。策略只需要操作表给出的目标和凭证。

```rust
use run_core::simulation::{Operation, RunSession, ShopAction};

let mut game = RunSession::new(42);
let first = game.observe();
game.submit(first.actions.step, Operation::Choose(0)).unwrap();

let now = game.observe();
let lock = now.actions.operations.into_iter()
    .find(|op| matches!(op, Operation::Shop(ShopAction::Lock(true))))
    .expect("首节点备战可锁店");
game.validate_action(now.actions.step, &lock).unwrap();
game.submit(now.actions.step, lock).unwrap();
assert_ne!(game.observe().actions.step, now.actions.step);
```

从操作表解读 `Shop`、`Lineup`、`Gear` 和 `Aha` 时，使用[备战指令](simulation.md#备战指令)中的组内类型。保留原指令的整组参数，避免按角色定义号重建实例目标。

## 可见范围

| 字段 | 策略可读信息 |
| --- | --- |
| `account`、`difficulty`、`companion`、`rivals`、`opening_affixes` | 已确认的玩法解锁、难度、奇遇伙伴、三位竞争对手和开局公布的词缀 |
| [`menu`](../../../core/run/src/simulation/observation/menu.rs) | 当前决策和按界面顺序排列的候选。补给展示实际发放的角色或武装箱。待生成的投资矿保留品质。银狼、史瓦罗、阿哈的[强制选择](simulation.md#强制选择)只显示当前一轮 |
| `enemies` | 当前名单或遭遇左右两组名单。每组的 `difficulty` 是遭遇档位，`enemy_difficulty` 是[选择该分支后的敌人难度](simulation.md#遭遇分支的敌人难度)。`bonus_trotter` 标出神奇动物追加的扑满，`hacked_trotters` 列出骇入替换的扑满，均按出场实例区分。刷新和确定选择后重新读取 |
| `run` | 选环境后可读。含节点、资源、有效词缀和难度、银狼对本关的削弱和扑满替换概率、所选和实际环境、投资、光环、伙伴进度。节点使用从 1 开始的位面和关号 |
| [`run.fury`、`run.plane_fury`](simulation.md#狂化与弱化) | 当前节点状态和本位面的全部狂化、弱化位置。列表包含已经经过的节点，进入下一位面时更新。遭遇两侧的 `lineup.fury` 相同 |
| [`run.board`、`run.inventory`](../../../core/run/src/simulation/observation/board.rs) | 场上、备战席、溢出、角色卡和特殊单位，`combo_tiles` 标出固定的[连击地格](preparation.md#连击地格)。物品包括普通装备、独立改件、消耗品实例、普通扳手和熔炉次数、六类投影仪、好运令牌、免战牌、阿哈装备。`craft_waste_pending` 表示本位面仍有变废判定，合成时揭示结果。晶矿显示实例和品质。聘用书、武装箱、熔炉查看后显示候选 |
| [`run.shop`](../../../core/run/src/simulation/observation/shop.rs) | 保留货位、星级、单价、锁定、刷新资源和经验。`Some(Goods::SoldOut)` 表示「供不应求」的卖掉标记，买走商品后的空格为 `None`。两者均无购买动作。`financing_refreshes_left` 显示融资危机的剩余手刷次数，`xp_price` 和 `xp_coin_loss` 分别给出标价和付款后损失的金币 |
| [`run.shop.train`](preparation.md#开拓商店) | 开拓力余额、累计消费、距解锁帕姆王的差额、改件与强化的下次价格、已购升级。开店后从 `offers` 读取每件商品的购买下标。下标可能不连续，关店后隐藏商品 |
| [`run.shop.jade`](preparation.md#翡翠黑市)、[`run.shop.market`](companions.md#菇菇兔) | 翡翠上场时显示黑市招牌和轮换商品的编号、价格、份数及支付资源。市场混乱计时器显示剩余自动刷新次数和距下次刷新的毫秒数 |
| [`run.traits`](../../../core/run/src/simulation/observation/traits.rs) | 羁绊人数、档位、指定对象、已选强化和角色进度。`equipment` 显示剧本与菜单，`moon_game` 和 `chamber` 显示幻月游戏与商会进度。`garden` 显示已入住的奇美拉，招聘候选在 `Menu::Chimeras` 出现时可见 |
| [`run.traits.growth`](../../../core/run/src/route/session/counters.rs) | 上次结算后保留的波提欧优势口袋、巡猎三月七强度增量、海瑟音终结技次数、那刻夏魔术技巧和绯英增伤层数。飞霄战勋与赛飞儿充能沿用 `run.traits.feixiao_merit` 和 `run.traits.cipher_coins` |
| [`run.tea`、`run.tea_mimic`、`run.chosen_tea_event`、`run.contract`](companions.md) | 当前茶歇选项、菇菇兔已揭示的事件、已选事件和委托进度。`investment_refresh_upgrade` 标明本位面剩余的投资刷新升档机会 |
| [`run.treasury`](companions.md#珠珠鱼宝库)、[`Menu::ChamberTreasury`](preparation.md#千星商会) | 珠珠鱼宝库展示七枚矿的品质，商会宝库展示四格实物。两者同节点出现时先处理当前菜单 |
| [`run.black_hole_slot`、`run.turbulent_bench`、`run.singularity`](companions.md#杨叔的机械支援) | 黑洞货位、备战席乱流格与坍缩奇点的实例和增幅 |

`CharacterId` 标识同名角色，用 `board.characters[id.index()].form` 读取当前角色编号和实际费用。`UnitId` 标识具体一张卡，按 `board.cards` 中的 `id` 匹配。阿哈升费时沿用同一角色定义。羁绊以 `TraitId` 为局内索引，`s2_id` 对应游戏配置。光环保留当前各枚的持有状态和计数，同名角色上被覆盖的光环仍可追踪。

把 `StepId`、`AttemptId` 和效果句柄当作操作关联凭证，训练编码使用其关联的可见属性。随机种子、牌库剩余量、晶矿内容、战斗掉落计划和诊断记录留在驱动端。搜索和回放也通过同一个观察入口读取局面。

[操作一致性用例](../../../core/run/tests/simulation/audit.rs)从货位、场格、卡牌和物品实例构造操作，逐项比较菜单、预检和分叉后的真实提交。[观察用例](../../../core/run/tests/simulation/observation.rs)覆盖同色矿隐藏内容、左右遭遇选择和整局推进。
