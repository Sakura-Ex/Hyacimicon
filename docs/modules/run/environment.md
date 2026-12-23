# 4.7 S2 开局投资环境

在 `run_core::environment` 中创建 `EnvironmentSelection::new(selection_id, 2, [150, 101, 102])`。调用方为每次开局分配唯一的选择编号，并按显示顺序传入三个真实候选或试算样例。季表只限定关联 ID。候选资格、权重和去重规则待核实，当前接口不生成分布。

1. 从 `options()` 读取候选。每格分别提供 `option_id`、环境身份和 `refresh_available`。此时还没有备战局面。
2. 调用方核对对局和会话版本，用选择编号、当前 `revision()` 及选项编号构造 `EnvironmentAction`。用 `refresh(action, replacement)` 传入单格替换结果，每格限一次。其他两格保留原编号，下一次操作使用更新后的版本。
3. 用 `choose(action, &opening, &inputs, below)` 确认。传入 `StandardOpening`、该环境需要的 `EnvironmentInputs` 和显式随机源。成功后选择关闭，返回已进入 1-1 的局面和路线，可交给 `MatchSession::new`。用 `run.environment()` 读取本局环境。后续节点的投资策略不改变开局环境。
4. 季表范围外的 ID 返回 `OutsideSeason`。季表内尚未实现的选项可展示，确认时返回 `Unsupported`。过期操作、缺少必要输入及无效阵容不会关闭选择或发牌。重复确认返回 `AlreadyConfirmed`。

构造 `EnvironmentInputs` 时，按所选环境填写必要字段，其余用 `..Default::default()` 补齐。使用完整结构体字面量的调用方需补上新增字段。

标准阵容的四张牌按费用排序后应为 1、1、2、2 或 1、1、1、3。输入有误时可用同一待选重试。无环境的对照局沿用 `RunState::start_standard`，仍可使用自定义费用组合。

同一检查点的 `RunState` 和 `RouteProgress` 应成对保存。环境局在路线推进和对局接管时核对确认动作、所选环境、生效环境、路线步数与最近一次战斗编号。误用旧路线时，`WrongRouteStage.actual` 返回 `RouteStage::Stale`。战斗结果通过 `MatchSession::finish_battle` 提交，沿用开战时签发的尝试编号。每次开战、重开或暂离重进都会签发进程内唯一的尝试编号，过期回执返回 `StaleAttempt`。不同开局须使用不同的 `selection_id`。

## 已接入效果

- 101「火药味」开局发两个简易武装箱，102「特权阶级」在 2-1 发一个特权武装箱。将对应类型至少含四件装备的目录传给 `equipment`，缺少候选时返回 `MissingBoxOffers`。武装箱先占备战格，满席时进入溢出格。首次查看才抽取四项，确认后获得所选装备。
- 103「增发货币」在 1-1、2-1 和 3-1 各发一枚晶矿，分别含 6、8、12 金币。通过 `EnvironmentInputs.crystal_qualities` 按位面给出三项品质，缺少时返回 `MissingCrystalQualities`。会话诊断不显示预置的品质清单。用 `pending_crystals()` 查看已发放且尚未开启的晶矿及其品质，调用 `MatchSession::open_crystal` 开矿后才入账。金币赐福的白矿仍单独发放。若整枚矿中的直接金币超出余额范围，返回 `None`，保留原矿及全部奖励。消费后可重试。子矿单独开启时再核对余额。
- [104「深井角斗场」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49743)首次达成五连胜时给一件财富宝钻。奖励关不增加连胜，重开只认最后的有效战果。即使已持有同号装备仍会发放，移除后再达标不补发。按[延迟奖励](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L82-L106)和[物品定义](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json#L3983-L3990)发放 350701。[财富宝钻](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightEquipment.json#L674-L707)在部品栏和穿戴时都加 1 人口，合成所得同样生效。移除最后一件后撤销加成。多件能否叠加待实测，当前按持有计一份。后台满时撤回加成不移除角色，调整容量或站位后可重新开战，见[人口测试](../../../core/run/tests/environment/arena_crown.rs)。穿戴后可单独试算[周期收入](#财富宝钻的周期收入)。
- 106「二手市场」手动刷新 20 次发 30 金币和一个可用的员工投影仪。用 `counted_refreshes` 指定仅付费手刷 `PaidOnly` 或包括零价在内的全部手刷 `AllManual`。缺少口径时返回 `MissingRefreshScope`。
- 107「人身意外险」在 1-9、2-7、3-7 首领前各增加一次补给。试算沿用首领编号，待选时阶段为 `SupplyChoice`、节点为 `Supply`。领取后同编号变为 `Boss`，此时才发牌并计正式入场。全程共六次补给、二十次正式入场，最后一次领取后仍须完成首领战。
- 108「过剩经费」要求每组补给中的角色携带两件装备。装备件数与候选组数相互独立，候选由外层提供。
- 109「人才引进」通过 `recruit` 传入已经抽到的四费角色。试算把一张一星角色牌追加到标准四人阵容，按补给规则放入备战席并扣库，出售时归还。缺少角色或编号不属于本局四费区间时返回 `MissingRecruit` 或 `InvalidRecruit`，补齐后可重试。
- 117「战争边疆」只把第三位面的普通战斗换成遭遇。当前路线改动 3-1、3-2、3-4，保留 3-2 的入场前投资和原有的 3-5 遭遇。沿用遭遇扣血规则，进度低于 25% 时扣血翻倍。难度、敌人和额外战利品由外层决定。
- 120「长线利好」第 30 次付费手刷按原价或已有优惠价扣款，再发 20 金币。第 31 次起手刷最多 1 金币，零价仍免费。
- 122「联席决策」在 2-6 增加一次投资策略三选一。外层处理策略后调用 `complete_investment`，正式进入 2-6 奖励关，此时仍可选择茶歇。原有三次投资不变。
- 131「红钻贵族」和 132「蓝钻贵族」在开局分别给一枚红钻（350601）或蓝钻（350602），另给一个简易武装箱。钻石直接进入部品栏，箱子保留到玩家开箱。将 `EquipmentCatalog::S2_DIAMOND_RECIPES` 传给 `EquipmentCatalog::new` 或与其他配方拼接即可使用[第二赛季](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonCraft.json)的 21 对含钻配方。两枚钻石[不分颜色合成财富宝钻](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightCraftConfig.json#L326-L352)。红钻或蓝钻与八种简易装备分别合成阵营或流派星徽，与垃圾袋均合成欢愉星徽，见[星徽配方](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightCraftConfig.json#L513-L656)。箱内候选仍取自装备目录中的简易装备。
- 2101–2105、2107–2119 的 18 种邀请各给一枚对应星徽。当前按进入 1-1 时发一次处理，可从部品栏穿戴。已登记的星徽按[穿戴与计数](#星徽穿戴与计数)更新人数。
- 138「成功经验」在商店升至 8 级后的三次正式入场各给 12 经验。例，1-1 结算升到 8 级后，奖励依次在 1-2、1-3 和 1-4 入账。1-3 的投资待选不计次，确认后进入节点才计一次。补给待选和重开战斗均不消耗次数。
- 150「刷刷刷」在 1-1、2-1 和 3-1 各发放 2、3、4 次免费手刷。用 `free_shop_refreshes()` 查看余额。有余额且其他优惠后的价格仍大于零时，手动刷新自动抵扣一次。自动发牌及另有优惠的零价手刷保留余额。与神迹或战斗奖励叠加时，试算优先消耗环境次数，再消耗常驻次数。跨位面余额和多重优惠顺序待实测。试算须通过 `unused_refreshes` 指定 `Carry` 保留余额或 `Expire` 清零后再发。
- 152「青梅牛马」在 1-1 给两个实习生投影仪。首次同时持有两个三星一费角色时，给一个完美投影仪。卖掉的角色不累计，奖励用完后再次达标也不补发。用 `projector_uses` 查看次数，用 `use_projector` 传入 `ProjectorKind::Intern` 或 `ProjectorKind::Perfect` 和目标实例。

## 财富宝钻的周期收入

`EnvironmentInputs.count_crown_income` 默认关闭。设为 `true` 时，按[每三次备战一枚金币](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L76439)试算，奖励和合成所得适用同一规则。每次成功结算时查看上阵角色的装备。每件宝钻由同一角色实例连续穿戴三次，第三次把一枚金币计入 `NodeGold.crown_gold`，然后重新计数。预览和结算使用同一口径，金币总额超过上限时不入账也不推进计数。

试算计入首次穿戴当次、奖励关和茶歇，跳过补给和投资待选。重开只看最终结算。只比较相邻两次结算，期间换下再装回同一角色不打断。结算时未上阵、未穿戴或更换角色会中断原进度。多件分别计时。只计实际穿戴，双龙吟复制的装备不再计一次。例如从 2-1 连续穿到 2-7，2-3 补给不计，在 2-4、2-7 各得一枚。计时起点、到账顺序、备战席资格、转手及多件叠加均待实测。

## 星徽穿戴与计数

角色目录用 `bind_s2_roles` 登记本局角色，用 `define_s2_trait` 登记羁绊的赛季编号、类别和门槛，再用 `set_innate_traits` 声明固有成员。把装备目录中对应的物品登记为 `StarEmblem`。例如 118 抽到 355201102 时，对应的赛季羁绊编号为 201102。两份目录按赛季编号配对，调用方无需另传本地羁绊编号。

开局时对已配对的星徽检查本局目录内的全部固有成员。角色身份缺失返回 `MissingS2Roles`。成员不符，或已有配对却缺少合同、邀请发放的那一枚时，返回 `InvalidEmblemBinding`，保留待选。未登记任何配对时仍可只回放物品。

`emblem_trait` 查询本局绑定。按[穿戴教程](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L458844-L458846)，[已上阵](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L461289)的角色穿戴已绑定的星徽后，`trait_status` 增加一名成员。角色的固有、额外和饮月选择已提供该羁绊时只计一人。部品栏、备战席和溢出格不计。换位、升星、出售、卸下或重铸后按装备实例更新，`drain_trait_changes` 只报告净档位变化。未绑定的物品只做装备操作。

玩家调用 `equip_from_bag` 时先核对持有人。已绑定的星徽按[穿戴规则](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightEquipment.json#L9074-L9111)拒绝给已有同羁绊的角色穿戴，也不能给同一人穿[相同星徽](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L474158)。穿戴时合成先检查产物，冲突时原材料不动。普通购买、满席补购和投影仪升星都按保留角色的新星级核对合成后的装备，依原槽位顺序穿戴。饮月的穿戴资格取目标实例的星级，同名备战角色各自判断。冲突的星徽暂按退回部品栏处理，后续可穿戴装备补位，此顺序待实测。

用 `battle_roster(start.id)` 读取当前尝试的羁绊人数和生效门槛。组装时覆盖场景模板的旧值。已接入的战斗机制使用这份名单，不再从星徽重复加人。[运营测试](../../../core/run/tests/environment/emblems.rs)核对穿戴、换位和合成。[组装测试](../../../core/match/tests/character_lineup.rs)从 2108 邀请获得星徽 355100902，核对穿戴、重开和卸下后 100902 的人数依次为 2、2、1。

## 佩佩与星徽回放

[115「三星佩佩」和 116「粗星佩佩」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L318-L359)分别对应[后台 NPC 4 和 7](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNpcConfig.json#L41-L92)。通过 `EnvironmentInputs.peppy` 传入已揭晓的三枚星徽装备编号，逐槽核对 S2 目录及 `StarEmblem` 类别。用 `RunState::peppy()` 查看各槽当前穿戴或已转移的记录。缺少记录时返回 `MissingPeppyReplay`。星徽编号不在赛季表中时返回 `InvalidPeppyEmblem`，装备目录缺项或类别不符时返回 `MissingEquipment`，转移时点不合法时返回 `InvalidPeppyTransfer`。

佩佩单独保留三个槽，暂不占普通格和人口。默认只回放装备。按[星徽穿戴与计数](#星徽穿戴与计数)登记三槽所用的装备与羁绊，再设置 `EnvironmentInputs.count_peppy_emblems = true`，可试算佩佩对每种仍持有的羁绊贡献一人。同种星徽占两槽只计一次，最后一枚转入部品栏才扣除。缺少对应的羁绊时返回 `InvalidEmblemBinding`，保留待选。

[116 的星徽有时落入物品栏](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49775)。用 `transfer_on_entry` 按原槽位预置转移到部品栏的正式入场序号，1 至 20 对应 1-1 至 3-7，`None` 表示保留。115 要求三项均为 `None`。例如 `[Some(3), None, Some(3)]` 在确认投资并进入 1-3 时，依次移走第一个和第三个槽位的星徽，各在部品栏生成一个独立的装备实例。补给待选、锁店跳过发牌和重开战斗都不额外计次。只给策略提供当前局面，转移后可用实例编号在 `equipment()` 查找装备。

试算时先完成本次转移，再按剩余星徽结算入场羁绊。两名奇兽花园角色加上佩佩持有的花园星徽可激活三人档。若星徽在 1-2 进入部品栏，花园只在 1-1 充能，保留已获得的首次招聘。玩家重新穿戴后，按实际持有人是否上阵计数。[回归测试](../../../core/run/tests/environment/peppy.rs)覆盖首次入场和下一次入场转移。

试算允许同次转移多槽，保留移空后的佩佩记录。实际抽取范围、去重、普通格和人口占用、佩佩的羁绊贡献、掉落概率、转移与充能的先后顺序、原件保留和空槽后的去留均待实测。

## 敌人词缀与敌后破坏

对局服务将开局已显示的负面词条按原顺序传给 `EnvironmentInputs.enemy_affixes`。各环境共用这个可选清单，编号使用 [4.7 词缀表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightAffixConfig.json)的 `ID`。未知或重复编号会在发牌前被拒绝，修正后可重试。不同词缀不能按规则参数去重。1001 和 1006 的 `RuleParamList` 相同。[4013](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightAffixConfig.json#L679-L698) 的 `RuleParamList` 为空，`EffectParamList` 仍有两个值 7 和 1。

直选或经 113 转入 [146「敌后破坏」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2273-L2291)时，按[失效一项的文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49805)另传 `disabled_affix`，给出本局已揭晓的失效 ID。缺清单、缺结果、目标不在清单内均保留待选。其他环境忽略这个失效字段。

`run.enemy_affixes()` 按原顺序返回仍生效的 ID。未提供清单返回 `None`，已知没有生效项返回空切片。`run.disabled_enemy_affix()` 返回失效 ID 和从 0 起算的原始格位。例，清单为 3007、2002、1006，失效 2002 后保留 3007、1006，原格位为 1。

当前尝试可调用 `game.battle_affixes(attempt.id)` 读取生效列表。重开、暂离和结算后旧编号失效。[测试](../../../core/run/tests/environment/affix.rs)覆盖输入重试、展示顺序及三个位面的尝试隔离。运营模块不生成词缀或选择失效对象，实际抽取资格、数量限制、敌人难度及战斗效果由外层处理。

## 扑满奖励战

[105「经济过热」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49744)把全部奖励战换成次元扑满主题（`Normal`），掉落更多战利品。[119「经济严重过热」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49778)换成超级次元扑满（`Super`），文案提示掉落更多、逃离更快。

1. 组装本场战斗时，调用 `game.route().trotter_encounter()` 读取 `theme` 和 `parameter`。当前固定路线的 1-1、1-2、1-8、2-6、3-6 分别对应[原节点模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNodeTemplate.json#L2-L218)参数 900–904。五处都保留 `Reward` 节点结算。其他节点或其他生效环境返回 `None`。
2. 直接重开和暂离再入沿用本关主题，尝试编号会变。只把最终一次尝试的实际胜负、进度和完整晶矿掉落列表交给 `MatchSession::finish_battle`。已知零掉落传空列表，缺少记录时等外层补齐。成功后列表清空，用 `open_crystal` 逐枚领取。迟到或重复的战果保留原列表。
3. 若以茶歇替代奖励战，在备战时将茶歇的实际掉落交给 `claim_tea_break`。1-8、2-6、3-6 每局合计最多一次，经验为零。

扑满逃离也可判胜。同为 60% 进度的胜局可以收到不同的晶矿。[回放测试](../../../core/run/tests/environment/trotter.rs)用显式掉落核对领取、愿力与过期回执。战斗端负责敌人和逃离行为，掉落来源负责确定本场实得内容。运营模块不按主题、胜负或进度生成掉落，也不追加普通奖励矿。扑满数量、逃离时点与掉落规则仍待实测。

## 轮岗费用回放

[114「轮岗」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L299-L317)在[每个备战阶段开始时重新选定一个费用档并将其刷新概率翻倍](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49773)。直选或 113 转入时，回放方用 `EnvironmentInputs.rotation_trial_costs` 按 1-1 至 3-7 的 20 次正式入场传入费用档，每项为 1 至 5，可重复。缺失返回 `MissingRotationCosts`，超出范围返回 `InvalidRotationCost`，其中 `entry` 从 1 起算。确认前检查全部记录，出错后可更正重试。

只向策略提供 `rotation_cost()` 的当前目标和 `shop_cost_odds()` 的当前分布。自动发牌前更新目标，锁店保留货架。投资或补给待选、重开和手刷都不消耗下一项。升级后按新等级和原目标计算后续发牌，已上架的角色不变。

本次[试算](../../../core/run/tests/environment/rotation.rs)沿用[基础概率表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRarityWeight.json#L2-L73)。目标翻倍封顶 100%，其余档按原权重分配余量，累计到每档向下取整再作差。五级二费的示例从 45/33/20/2/0 变为 22/66/10/2/0。目标原权重为零时表不变，所有有权重的费用档均无可抽库存时发空格。程序不代抽目标。实际选档范围、概率、取整、封顶和缺货处理仍待实测。

## 人才下沉的二星货架

121「人才下沉」的[说明](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49782)确认商店可能出现二星角色。[效果参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L453-L478)中的 0.08 和 0.01 如何参与抽取仍待核实。当前只回放外层指定的二星机会。

1. 在 `EnvironmentInputs.two_star_trials` 传入 `Some(TwoStarTrials::new([TwoStarTrial { deal: 1, slot: 0 }]))`，表示开局首格有一次二星机会。实际发牌从 1 计，货位从 0 计。多条记录按发牌号、货位严格递增。未列出的货位按一星发牌，显式空表表示全程一星。缺少输入时返回 `MissingTwoStarTrials`。发牌号为零、货位越界、重复或乱序时返回 `InvalidTwoStarTrial`。两种情况均保留开局待选。
2. 试算先预留一份，再于下一格抽牌前补扣同名两份。若余量不足或星级上限为一星，本格保留一星。空格不顺延机会。锁店跳过的自动刷新和付款失败不计次。用 `two_star_deals()` 读取已发牌次数。
3. 组合效果暂按以下顺序试算，待实测。普通发牌逐格补星，保底格和阿哈商品跳过。指定费用的神迹先发完整排，再从余牌补星。商店变绿时已有二星的格子保持原库存，月主换牌退回原商品全部份数并放入一星新牌。
4. 用 `shop_unit(i)` 读取本格角色与星级，`shop_unit_price(i)` 读取单格价格，原 `offers()` 只列角色编号。[通用价格表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightShopPrice.json#L2-L56)中一至五费的二星买价依次为 3、6、9、12、15，售价为 3、5、8、11、14。试算按同名同星升星，满席需补购时先核对两格总价。刷新或清空未买的二星货位退回三份，`set_offer` 写入角色统一按一星预留，同名二星改写时退回两份。

回放输入只交给模拟器。决策模型只接收当前可见货架，不能取得预置记录或可自行推进的完整局面副本。诊断输出不展开未来记录。[货架测试](../../../core/run/tests/environment/two_star.rs)覆盖锁店、接管、失败重试、库存不足、升星与退库。实际预留时点、缺货处理和满席补购规则仍待实测。

## 刷新与计次

用 `shop_refresh_price()` 查询普通手刷价格，`refreshes_until_reward()` 查询 106 或 120 距离领奖的次数。手刷调用 `buy_shop_refresh`，另有优惠时把优惠价传给 `buy_shop_refresh_at`。自动发牌和只换货架的 `refresh_shop` 不计次。

奖励只发一次。例，120 剩 1 次，余额 2 金币，按普通价格刷新后余额为 20。再次刷新后余额为 19。付款不足或奖励超出可存范围时，货架、锁店、计次、余额和道具均保留。穷举匹配 `PurchaseError` 的调用方需处理新增的 `RewardOverflow`。

## 补给与路线

用 `MatchSession::take_supply` 传入可见补给组和所选下标。选项下标越界返回 `InvalidChoice`，所选角色编号超出本局目录返回 `UnknownCharacter`。两者均保留待选，修正后可以重试。调用方要保证角色目录的排列一致。108 用 `required_supply_equipment()` 查询每组装备件数。任一组不符合时返回 `InvalidEquipmentCount`，指出该组下标，整次领取无效。若已在外层校验整组候选并发放一组补给，改用 `RouteProgress::complete_supply` 仅推进路线。补给待选期间不能开战。

[过剩经费](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49747)只限定装备件数，[联席决策](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49783)限定额外投资的时点和选项数量。外层负责实际候选、装备资格及策略效果。[路线测试](../../../core/run/tests/environment/routes.rs)覆盖错误候选重试、待选暂停及额外投资后领取茶歇。

[人身意外险](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49746)和[战争边疆](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49776)分别指定首领前追加补给和第三位面替换战斗。[节点名称](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L473796-L473800)区分奖励、战斗、遭遇和首领。[路线测试](../../../core/run/tests/environment/routes.rs)按当前[第三位面模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNodeTemplate.json#L1294-L1362)核对节点、待选通知和结算。额外补给的实际编号、候选生成和刷新时机待实测。

## 英雄登场

[133「英雄登场」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49793)用 `hero` 指定已抽出的五费角色。按[配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1969-L1991)给一名二星角色，等待 19 个节点。用 `hero_wait()` 读取实例和剩余步数。等待期间尝试把该实例放上场或与场上角色交换会返回 `WaitingForDebut`。归零后可自行上场。

用 `MatchSession::finish_battle` 或 `RouteProgress::finish_node` 结算。每次有效结束一个正式节点减 1，战斗胜利且进度为 100% 时再减 1。直接领取奖励和茶歇只计基础步数。补给、投资、预览、重开和过期回执均不计。`complete_node` 只推进外部已结算的进度，缺少战斗结果，不能更新倒计时。

[试算](../../../core/run/tests/environment/countdown.rs)从 1-1 结束开始计数。按三张库存入席，仅限制原实例，该实例离局后不限制同名副本。奖励战能否加速、能否卖出和合成后的限制是否转移仍待实测。

## 命运礼物

[134「命运礼物」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49794)在开局获得一个惊喜盒。按[环境配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1992-L2014)从 12 步开始，沿用英雄登场的有效节点和完胜计数。`gift_wait()` 返回剩余步数，归零后自动发放一次。即使备战席已满也会开盒，子矿仍需另行开启。局面和会话诊断只显示待开晶矿的编号及品质，开矿后才返回奖励内容。

复盘时由调用方用 `gift_contents` 提供已核实的非空内容。该输入仅供模拟器结算，策略不得提前读取。每层须有可用的角色、装备或装备箱目录，直接金币必须为正且合计不超过余额上限。没有证据能从同名礼盒确定本环境的奖池，当前不代抽。

礼物最快在 1-7 到期，届时至少收入 5 金币。确认环境时，若礼物中的直接金币连这 5 金币都容纳不下，返回 `InvalidGift`。独立开启的子矿单独校验。开战时不检查隐藏的礼物内容，避免提前透露奖励。

路线结算先合计本关收入、到期礼物和本次自动入场的角色折现。常驻招募先于首领合同发放。若下一步需选择投资或补给，等确认选择时再检查对应招募。战败出局或路线结束时不预留下一关奖励。独立开启晶矿只检查该矿的内容。已启用月主规则时，重复获得五费阿哈的金币与直接金币分别入账，合计超限时整批保留。余额溢出时，礼物到期节点返回 `FinishNodeError::GiftBalanceOverflow`，其他节点返回 `FinishNodeError::BalanceOverflow`。两种情况均保留原血量、进度、战斗尝试和待发掉落。

手动设置回放余额时，调用方需为本次收入预留空间，并在备战时保存 `MatchSession` 副本。礼物只剩一步时，任何有效战果都会触发发放。重开或暂离再入都沿用原余额。若结算溢出，回到备战副本修正余额，重新开战并提交原战果。重新开战会签发新编号，旧回执会被拒绝。若零余额也无法容纳该战果的连胜金币和礼物，需核对回放奖励输入并重新开局。[回放测试](../../../core/run/tests/environment/countdown.rs)覆盖溢出恢复、嵌套奖励、完胜、茶歇和满席发放。

## 人才储备

[144「人才储备」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49803)用 `StandardOpening<3>` 传入已经抽到的三名三费角色及位置，替换普通的四人阵容。按一星入场，先占牌库再首刷。其他开局仍用默认的 `StandardOpening`。人数错误或含非三费角色时返回 `WrongLineupSize` 或 `InvalidReserveMember`，修正后可重试。

按[环境参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2215-L2246)用 `reserve_boost(unit)` 查询当前持有的三费角色。二星返回速度和伤害增幅 11% 与 22%，三星返回 33% 与 66%。[开局测试](../../../core/run/tests/environment/reserve.rs)按三星覆盖二星试算。抽取范围、能否同名、后续获得的三费角色和叠加方式待实测，尚未用于战斗。

## 战力提升与战力飙升

[136 和 137](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2038-L2083)开局分别获得[二星一费输出角色和二星二费角色](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49796-L49797)。用 `growth_replay` 传入实际角色、首次触发口径和每次入场的永久属性增量。两者均按额外发放一名二星角色、扣三张库存试算。136 需要 `bind_s2_roles`，试算只接受一费角色中[前后台技能展示](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRoleSkillDisplay.json)均带 `DPS` 的十名。137 不限输出标签。

- `GrowthStart::Opening` 从 1-1 开始传 20 条，`AfterOpening` 从 1-2 开始传 19 条。每条 `GrowthGain` 填[属性类型](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRolePropertyConfig.json)和增量。`micros` 是正数，按原始量的百万分之一记录，例如 1% 填 10000。目录列出 57 种属性，实际抽取范围和分布待实测。
- `growth_triggers()` 给出持有者和生效次数，`growth_gains(unit)` 只返回已生效部分，`growth_bonus_micros(unit, property)` 汇总同一属性。完整输入仅用于回放，不能交给策略提前试探。补给、策略待选和重开不会重复触发。原实例被卖出或消耗后，同名角色不继承。

[回放用例](../../../core/run/tests/environment/growth.rs)覆盖蓝海转入、错误重试、跨位面和同名替换。输出资格、首次触发、合并继承与战斗属性换算尚未实测。

## 进化算法

[145](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2247-L2272) 在进入新节点时给场上角色[叠加前后台强度和伤害减免](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49804)。`run.evolution_boost(unit)` 按当前实例给出层数和整数百分点。例如同一名角色在前台、后台各经历一次入场，累计 2 层，强度提高 8 个百分点，伤害减免提高 4 个百分点。战斗模块另行结算。

[回放试算](../../../core/run/tests/environment/evolution.rs)将 1-1 记为第一次入场。备战席和溢出格不加层，离场保留层数，卖出后同名重购从零开始。合并时保留者只延续自身层数。首次计层、离场和合并时的继承、叠加上限均待实测。

## 投资策略品质

当前固定路线在 1-3、2-2、3-2 进入投资待选。按三次常规投资试算，其他途径获取策略是否影响次序仍待核实。

| 环境 | 对三格的要求 |
| --- | --- |
| [110 彩虹时代、111 黄金时代、112 白银时代](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L219-L275) | 三轮都固定为同一品质，依次对应棱彩、黄金、白银 |
| [123 头彩、124 尾彩](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L497-L534) | 头彩固定第一轮三格为棱彩，尾彩固定第三轮三格为棱彩。其他轮沿用原流程 |
| [135 银·金·彩](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2015-L2037) | 三轮均按从左到右白银、黄金、棱彩排列。`extra_refreshes` 返回文案中的增量 2，按格还是共享待实测 |

遇到 `QualityInvestmentChoice`，策略服务用 `route().investment_requirements()` 读取三格品质，按要求给出真实候选。刷新仍须保留该格品质。服务核对选择编号和版本、处理策略生效后，将当前三格实际品质和所选下标交给 `complete_quality_investment`。运营模块只核对格位和品质。错位、越界或误用普通 `complete_investment` 均保留待选，成功后才进入原节点。

候选资格、抽取、刷新次数分配与扣减、策略本身和敌人难度由外层处理。[品质测试](../../../core/run/tests/environment/quality.rs)覆盖指定和普通轮次、刷新后品质不符、开矿、重试与旧进度。

## 策略大师计奖

[147「策略大师」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2292-L2314)在[获得策略时给出持有数两倍的金币，3-5 额外获得一项策略](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49806)。当前回放覆盖三次常规投资和 3-5 额外发放。四个节点入场前都等待 `InvestmentGrant`，3-5 仍为遭遇，不预设额外策略来自三选一。

策略服务完成本次发放后，用 `complete_counted_investment(owned_count, below)` 传入实际计奖的持有数。计奖持有数为 3 时获得 6 金币。持有数不能按路线轮次推算。乘法或入账超过余额上限时返回 `BalanceOverflow`，保留待确认状态和原余额。普通的 `complete_investment` 不能跳过这次计奖。

[路线测试](../../../core/run/tests/environment/routes.rs)检查非递增的持有数、重试和旧进度。计奖是否含本次新增、3-5 发放时点仍待实测，其他来源的策略获取尚未接入。

## 主角光环回放

149「提前登场」在 1-6、2-4 正式入场后提供选择，原来的两次首领战前不再提供。两格共用本轮刷新次数，每轮前 6 次各 1 金币，之后各 2 金币。已解锁延长优惠时传入 `extended_spotlight_discount: true`，前 8 次享受优惠。第二轮重新计次。

151「光环采购」保留 1-9、2-7 两次选择。通过 `route().free_spotlight_refreshes()` 查看剩余免费次数。按[环境参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2383-L2408)试算，整局有 6 次免费刷新，用完后每次 1 金币。商店手刷另行计费。如果第一轮用掉 2 次，第二轮前 4 次免费，第 5 次起各付 1 金币。未用次数跨轮保留仍待实测。

1. 在备战时查 `route().spotlight_available()`。至少一名角色在场时，用 `open_spotlight([100000, 100003])` 传入已揭晓的两个光环编号。回放允许直接开战跳过该轮，打开后必须先确认。
2. 从 `route().spotlight_selection()` 读取当前候选、本轮已刷新次数、剩余免费次数和下次价格。用 `refresh_spotlight(&shown, 0, 100105)` 替换第一格，第二格保持不变。替换成功才扣费，每次操作后重新读取选择。旧快照、未知编号和金币不足均不消耗次数。
3. 用 `return_to_spotlight_preparation` 返回备战，按[对局契约](../match-interface/contract.md)只开放换位、开矿和返回选择。此时可交换场上角色和备战席角色。开战后暂离时只允许场内换位。调用 `return_to_spotlight_selection` 回到原候选。两次切换都传入当前快照。成功换位或开矿后也要重读快照。
4. 用 `choose_spotlight(&shown, 0, unit)` 给当前场上实例选择第一格。确认后回到同一节点备战，商店保持原状。用 `active_spotlight(unit)` 查仍持有的实例最后一次选择。实例被卖出或消耗后绑定失效，`route().spotlight_history()` 仍保留历次选择及难度增量。

待选中途用 `MatchSession` 副本保存进度。分叉后即使两个分支刷新出同一候选，也要使用各分支自己的快照。确认后若用 `MatchSession::new` 恢复备战，局面和路线须来自同一检查点。开战后用 `game.battle_spotlights(start.id)` 读取确认历史。重开或暂离后旧回执返回 `StaleAttempt`。`BattleStart.enemy_difficulty_delta` 仍只含既有难度修正，光环的难度增量另存于选择历史。

时点见[环境参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2336-L2353)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49808-L49810)，计价见[运营计划第 6 节](development-plan.md)。按[光环表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSpotLight.json)校验编号，缺少 `EnemyDiffLvAdd` 时按 0 记录。[回放测试](../../../core/run/tests/environment/spotlight.rs)使用显式候选。跳过、返回权限和离场后的继承规则待实测。抽取、解锁资格、主角重选及战斗效果尚未接入。

## 蓝海转入

选择 113「蓝海」时，用 `blue_ocean_result` 给出已揭晓的同赛季目标编号。目标所需的阵容和参数沿用直接选择的规则。`selected_environment()` 保留 113，`environment()` 返回实际生效的环境。缺少结果、转入自身、目标不属于本赛季或尚未接入时，原选择仍可重试。

[参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L276-L298)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49772)给出一次随机环境和额外 6 金币。当前先设目标开局余额，再加 6，目标效果只执行一次。例，转入 2201 并选择礼包余额时，开局有 11 金币。实际目标池、概率与结算顺序待核实，程序不代抽。[转入测试](../../../core/run/tests/environment/blue.rs)核对奖励和回执隔离。

## 概念股开局礼包

2201–2214 可回放已揭晓的四名一星角色和一件初始简易装备。1015 与 2208 同名，但奖励组合不同。1015 仍返回 `Unsupported`。

1. 由目录提供方在共享 `CharacterCatalog` 前调用 `bind_s2_roles(&roles)`。按本地角色下标顺序给每一行绑定一个 4.7 S2 入池角色定义编号。允许使用部分角色。数量、唯一性、赛季入池范围或费用不符时可更正后重试，成功后不能改绑。目录提供方须保证同费角色的排列正确。
2. 用 `EnvironmentId::concept_pack()` 查询指定的两名角色、装备和礼包余额。将 `roles` 依次通过 `s2_character` 转为局内 ID，放在 `StandardOpening.lineup` 前两项。后两项填已抽到的两名一费角色。站位分别用 `Position` 指定。四名角色沿用标准入场和首刷扣库流程。标准阵容的费用组合限制只对其他环境生效。
3. 在 `EnvironmentInputs.equipment` 中把礼包装备登记为 `Basic`。进入 1-1 时直接获得这一件装备。`concept_balance` 必填，`ConceptBalance::Standard` 沿用 3 金币，`ConceptBalance::FromPack` 用组合首项数量除以 10000 作为开局余额。例如 2201 的两名指定角色为云璃（122102）和灵砂（122202），获得折叠小刀（350202），按礼包口径开局有 5 金币。

[组合奖励](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightCombinationBonus.json#L4076-L4313)中的指定角色按[基础奖励表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json)的 `BonusTypeParamList` 和[赛季角色表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRoleBasicInfo.json)核对。末项按两份一费角色处理。[礼包测试](../../../core/run/tests/environment/concept.rs)覆盖两种目录排列和余额。四人替代普通阵容、库存扣除和余额结算仍待实测。[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49830-L49843)提到的羁绊角色刷新概率提升尚未接入。

## 劳务派遣合同

118 按[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49777)回放一枚星徽和每次进入首领节点获得的一名同羁绊角色。先用 `bind_s2_roles` 绑定本局目录，将星徽在装备目录中登记为 `StarEmblem`。把已揭晓的物品编号 `emblem` 和三个局内角色编号 `boss_recruits` 填入 `EnvironmentInputs.contract` 的 `ContractDraws`。角色按位面顺序通过 `s2_character` 查询。

例如，[星徽 355201102](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightEquipment.json#L9074-L9111)对应羁绊 201102，可依次传入角色定义 120802、130402、150302 对应的局内编号。三人都在开局发牌前核对。未绑定、越界、星徽未收录、装备类别不符或角色不属于该羁绊时保留待选。即使本地羁绊相同，也不能用一费的 100402 替代一费的 150302。

试算在 1-1 把星徽放入部品栏，在 1-9、2-7、3-7 正式进入首领节点时各给一张一星角色牌，先按奖励流程扣库、放置与升星，再自动发牌。满席时允许溢出。重开和离场再入不重发。[合同测试](../../../core/run/tests/environment/contract.rs)覆盖直接选择、蓝海转入、错误重试和连升。

按[赛季物品](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonItem.json)对应的装备参数与[角色固有羁绊](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRoleBasicInfo.json)核对 21 枚星徽的成员。实际抽取范围、概率、重复限制、星级、扣库和发牌顺序仍待实测。[效果参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L379-L407)中的 6、8、25 含义未明。程序不代抽。合同发放的星徽沿用[星徽穿戴与计数](#星徽穿戴与计数)规则，已登记的羁绊由上阵穿戴者贡献人数。合同本身不另加战斗效果。

## 传入装备目录

用 `EnvironmentInputs.equipment` 传入本局的 `EquipmentCatalog`。例如选择 2110「黄金大饭店邀请」时，目录应把 355101202 登记为 `StarEmblem`。钻石须登记为 `Diamond`，配套简易武装箱还需四件不同的简易装备。物品缺失或种类不符返回 `MissingEquipment`，箱子候选不足返回 `MissingBoxOffers`。两种情况都可补齐目录后沿用原选择重试。

## 依据与验证

4.7 S2 的[赛季关联表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonPortal.json)关联 73 个环境。[环境效果表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json)提供环境定义，本入口执行上面列出的效果。逐格刷新次数、奖励与首刷的先后顺序、优惠叠加及余额处理是当前试算口径，尚待同版本实战核对。

按[两种贵族](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1925-L1968)和[各项邀请](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2442-L2981)的 `ShowBonusIDList` 逐项核对[奖励表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json#L621-L629)和[赛季物品表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonItem.json)。邀请的效果参数与物品编号不同。两种贵族的奖励 207 对应物品 99999，按简易武装箱发放。[4.7 文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49791-L49829)明确了钻石和箱子的开局发放时点，邀请的准确发放时点待实测。[赠品测试](../../../core/run/tests/environment/gifts.rs)使用合成装备目录验证发放、开箱、穿戴和合成。

[增发货币](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L53-L81)和[成功经验](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2084-L2112)的发放条件见[晶矿文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49742)和[经验文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49798)。试算先列赐福矿再列环境矿，先结算入场经验再自动发牌。晶矿品质、同阶段先后和补给是否计次待实测。[入场测试](../../../core/run/tests/environment/entry.rs)覆盖跨位面、重开、接管和待选。

[二手市场](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L126-L153)和[长线利好](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L427-L452)分别写作[商店刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49745)和[花费金币刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49779)。两者均先按手刷试算，106 是否包括自动发牌、零价手刷仍待实测。[手刷测试](../../../core/run/tests/environment/refresh.rs)核对计次、扣费、发奖和失败后重试。

[青梅牛马的参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2409-L2441)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49811)给出数量和同时持有条件。试算按场上、备战席和溢出格的实例计数，同名也可成对。每获得一张角色牌，等该牌引发的连升结束后再判断，直接连升到四星不计。这些细节待实测。[升星测试](../../../core/run/tests/environment/promotions.rs)覆盖买牌、补给、开矿、使用投影仪和重开。

[人才引进](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L196-L218)的[开局说明](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49748)明确获得一名随机四费角色，未明确是否替换初始成员。随机池、位置、星级和扣库仍待核对。调用方须使用同一份角色目录，局内编号本身无法区分下标相同的不同目录。

在仓库根目录运行 `cargo test --locked -p run-core --test environment`。[公开用例](../../../core/run/tests/environment.rs)使用合成目录和显式候选，验证选择、正式入场与资源变化。[三位面回放](../../../core/run/tests/environment/replay.rs)固定传入每场胜利，比较种子 42 的两次回放和种子 41 的首刷。验证范围限于运营流程，未接入桌面服务或实战结算。
