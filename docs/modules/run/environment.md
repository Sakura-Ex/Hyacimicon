# 4.7 S2 开局投资环境

在 `run_core::environment` 中创建 `EnvironmentSelection::new(selection_id, 2, [150, 101, 102])`。调用方为每次开局分配唯一的选择编号，并按显示顺序传入三个真实候选或试算样例。季表只限定关联 ID。候选资格、权重和去重规则待核实，当前接口不生成分布。

1. 从 `options()` 读取候选。每格分别提供 `option_id`、环境身份和 `refresh_available`。此时还没有备战局面。
2. 调用方核对对局和会话版本，用选择编号、当前 `revision()` 及选项编号构造 `EnvironmentAction`。用 `refresh(action, replacement)` 传入单格替换结果，每格限一次。其他两格保留原编号，下一次操作使用更新后的版本。
3. 用 `choose(action, &opening, &inputs, below)` 确认。传入 `StandardOpening`、该环境需要的 `EnvironmentInputs` 和显式随机源。成功后选择关闭，返回已进入 1-1 的局面和路线，可交给 `MatchSession::new`。用 `run.environment()` 读取本局环境。后续节点的投资策略不改变开局环境。
4. 季表范围外的 ID 返回 `OutsideSeason`。季表内尚未实现的选项可展示，确认时返回 `Unsupported`。过期操作、缺少必要输入及无效阵容不会关闭选择或发牌。重复确认返回 `AlreadyConfirmed`。

构造 `EnvironmentInputs` 时，按所选环境填写必要字段，其余用 `..Default::default()` 补齐。使用完整结构体字面量的调用方需补上新增字段。

标准阵容的四张牌按费用排序后应为 1、1、2、2 或 1、1、1、3。输入有误时可用同一待选重试。无环境的对照局沿用 `RunState::start_standard`，仍可使用自定义费用组合。

同一检查点的 `RunState` 和 `RouteProgress` 应成对保存。环境局在路线推进和对局接管时核对确认动作、环境、路线步数与最近一次战斗编号。误用旧路线时，`WrongRouteStage.actual` 返回 `RouteStage::Stale`。战斗结果通过 `MatchSession::finish_battle` 提交，沿用开战时签发的尝试编号。接管备战后继续编号，过期回执返回 `StaleAttempt`。不同开局须使用不同的 `selection_id`。同一局面分叉试算时，调用方仍须隔离各分支的回执。

## 已接入效果

- 101「火药味」开局发两个简易武装箱，102「特权阶级」在 2-1 发一个特权武装箱。将对应类型至少含四件装备的目录传给 `equipment`，缺少候选时返回 `MissingBoxOffers`。武装箱先占备战格，满席时进入溢出格。首次查看才抽取四项，确认后获得所选装备。
- 103「增发货币」在 1-1、2-1 和 3-1 各发一枚晶矿，分别含 6、8、12 金币。通过 `EnvironmentInputs.crystal_qualities` 按位面给出三项品质，缺少时返回 `MissingCrystalQualities`。用 `pending_crystals()` 查看，调用 `MatchSession::open_crystal` 开矿后才入账。金币赐福的白矿仍单独发放。若整枚矿中的直接金币超出余额范围，返回 `None`，保留原矿及全部奖励。消费后可重试。子矿单独开启时再核对余额。
- 106「二手市场」手动刷新 20 次发 30 金币和一个可用的员工投影仪。用 `counted_refreshes` 指定仅付费手刷 `PaidOnly` 或包括零价在内的全部手刷 `AllManual`。缺少口径时返回 `MissingRefreshScope`。
- 120「长线利好」第 30 次付费手刷按原价或已有优惠价扣款，再发 20 金币。第 31 次起手刷最多 1 金币，零价仍免费。
- 131「红钻贵族」和 132「蓝钻贵族」在开局分别给一枚红钻（350601）或蓝钻（350602），另给一个简易武装箱。钻石直接进入部品栏，箱子保留到玩家开箱。两者可按传入的合成配方使用。
- 2101–2105、2107–2119 的 18 种邀请各给一枚对应星徽。当前按进入 1-1 时发一次处理，可从部品栏穿戴。星徽对应的羁绊人数和战斗加成仍待接入。
- 138「成功经验」在商店升至 8 级后的三次正式入场各给 12 经验。例，1-1 结算升到 8 级后，奖励依次在 1-2、1-3 和 1-4 入账。1-3 的投资待选不计次，确认后进入节点才计一次。补给待选和重开战斗均不消耗次数。
- 150「刷刷刷」在 1-1、2-1 和 3-1 各发放 2、3、4 次免费手刷。用 `free_shop_refreshes()` 查看余额。有余额且其他优惠后的价格仍大于零时，手动刷新自动抵扣一次。自动发牌及另有优惠的零价手刷保留余额。跨位面余额和多重优惠顺序待实测。试算须通过 `unused_refreshes` 指定 `Carry` 保留余额或 `Expire` 清零后再发。
- 152「青梅牛马」在 1-1 给两个实习生投影仪。首次同时持有两个三星一费角色时，给一个完美投影仪。卖掉的角色不累计，奖励用完后再次达标也不补发。用 `projector_uses` 查看次数，用 `use_projector` 传入 `ProjectorKind::Intern` 或 `ProjectorKind::Perfect` 和目标实例。

## 刷新与计次

用 `shop_refresh_price()` 查询普通手刷价格，`refreshes_until_reward()` 查询 106 或 120 距离领奖的次数。手刷调用 `buy_shop_refresh`，另有优惠时把优惠价传给 `buy_shop_refresh_at`。自动发牌和只换货架的 `refresh_shop` 不计次。

奖励只发一次。例，120 剩 1 次，余额 2 金币，按普通价格刷新后余额为 20。再次刷新后余额为 19。付款不足或奖励超出可存范围时，货架、锁店、计次、余额和道具均保留。穷举匹配 `PurchaseError` 的调用方需处理新增的 `RewardOverflow`。

## 传入装备目录

用 `EnvironmentInputs.equipment` 传入本局的 `EquipmentCatalog`。例如选择 2110「黄金大饭店邀请」时，目录应把 355101202 登记为 `StarEmblem`。钻石须登记为 `Diamond`，配套简易武装箱还需四件不同的简易装备。物品缺失或种类不符返回 `MissingEquipment`，箱子候选不足返回 `MissingBoxOffers`。两种情况都可补齐目录后沿用原选择重试。

## 依据与验证

4.7 S2 的[赛季关联表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonPortal.json)关联 73 个环境。[环境效果表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json)提供环境定义，本入口执行上面列出的效果。逐格刷新次数、奖励与首刷的先后顺序、优惠叠加及余额处理是当前试算口径，尚待同版本实战核对。

按[两种贵族](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1925-L1968)和[各项邀请](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2442-L2981)的 `ShowBonusIDList` 逐项核对[奖励表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json#L621-L629)和[赛季物品表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonItem.json)。邀请的效果参数与物品编号不同。两种贵族的奖励 207 对应物品 99999，按简易武装箱发放。[4.7 文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49791-L49829)明确了钻石和箱子的开局发放时点，邀请的准确发放时点待实测。[赠品测试](../../../core/run/tests/environment/gifts.rs)使用合成装备目录验证发放、开箱、穿戴和合成。

[增发货币](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L53-L81)和[成功经验](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2084-L2112)的发放条件见[晶矿文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49742)和[经验文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49798)。试算先列赐福矿再列环境矿，先结算入场经验再自动发牌。晶矿品质、同阶段先后和补给是否计次待实测。[入场测试](../../../core/run/tests/environment/entry.rs)覆盖跨位面、重开、接管和待选。

[二手市场](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L126-L153)和[长线利好](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L427-L452)分别写作[商店刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49745)和[花费金币刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49779)。两者均先按手刷试算，106 是否包括自动发牌、零价手刷仍待实测。[手刷测试](../../../core/run/tests/environment/refresh.rs)核对计次、扣费、发奖和失败后重试。

[青梅牛马的参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2409-L2441)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49811)给出数量和同时持有条件。试算按场上、备战席和溢出格的实例计数，同名也可成对。每获得一张角色牌，等该牌引发的连升结束后再判断，直接连升到四星不计。这些细节待实测。[升星测试](../../../core/run/tests/environment/promotions.rs)覆盖买牌、补给、开矿、使用投影仪和重开。

在仓库根目录运行 `cargo test --locked -p run-core --test environment`。[公开用例](../../../core/run/tests/environment.rs)使用合成目录和显式候选，验证选择、正式入场与资源变化。[三位面回放](../../../core/run/tests/environment/replay.rs)固定传入每场胜利，比较种子 42 的两次回放和种子 41 的首刷。验证范围限于运营流程，未接入桌面服务或实战结算。
