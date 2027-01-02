# S2 开局投资环境

从种子生成整局请使用[固定规则整局模拟](simulation.md)。按环境查阅[实现状态与试算值](environment-audit.md)。下文说明按已知输入回放的底层接口。

在 `run_core::environment` 中创建 `EnvironmentSelection::new(selection_id, 2, [150, 101, 102])`。调用方为每次开局分配唯一的选择编号，并按显示顺序传入三个真实候选或试算样例。季表只限定关联 ID。2026-12-27 玩家确认刷新时排除首屏全部环境，新组按三项互异校验。候选资格和权重待核实，当前接口不生成分布。

1. 从 `options()` 读取候选。每格分别提供 `option_id`、环境身份和 `refresh_available`。此时还没有备战局面。
2. 调用方核对对局和会话版本，用选择编号、当前 `revision()` 及选项编号构造 `EnvironmentAction`。2026-12-27 玩家确认，`new` 默认锁定刷新，解锁全盘刷新时用 `with_full_refresh(id, season, portals, true)`。`refresh(action, [a, b, c])` 同时替换三项并更新所有编号，每局一次。
3. 用 `choose(action, &opening, &inputs, below)` 确认。传入 `StandardOpening`、该环境需要的 `EnvironmentInputs` 和显式随机源。成功后选择关闭，返回已进入 1-1 的局面和路线，可交给 `MatchSession::new`。`run.environment()` 返回 `Option<&ActiveEnvironment>`。下文用 `env` 表示其中的当前环境。后续节点的投资策略不改变开局环境。
4. 失败时先按 [`EnvironmentError`](../../../core/run/src/environment/error.rs) 分类。原菜单仍处于待选时，修正输入后可用当前版本重试。成功确认后再次选择会得到 `Selection(SelectionError::AlreadyConfirmed)`。

## 开局错误与重试

[选择流程](../../../core/run/src/environment/selection.rs)先核对选择编号、版本和候选，再[解析环境](../../../core/run/src/environment/resolve.rs)并核对开局阵容。下表列出 `EnvironmentError` 的六个分支。下文用内层类型指明具体原因。

| 分支 | 下一步 |
| --- | --- |
| `Selection(SelectionError)` | `OutsideSeason` 时核对赛季。`StaleRevision` 时重新读取候选和版本。`RefreshSpent` 时从当前候选中选择 |
| `Missing(RequiredInput)` | 按缺项补齐目录、已揭晓的候选或回放记录。例如 `RequiredInput::BoxOffers(kind)` 指明缺少哪种武装箱的候选 |
| `Replay(ReplayError)` | 根据错误附带的角色、槽位或入场序号更正记录，再提交同一候选 |
| `Affix(AffixError)` | 核对词缀编号、重复项和禁用目标是否仍在生成的列表中 |
| `Opening(OpeningError)` | 核对初始角色、费用、库存和站位 |
| `Unsupported(EnvironmentId)` | 该 ID 在季表内缺少可用规则，可改选其他候选 |

构造 `EnvironmentInputs` 时，按所选环境填写必要字段，其余用 `..Default::default()` 补齐。使用完整结构体字面量的调用方需补上新增字段。

标准阵容的四张牌按费用排序后应为 1、1、2、2 或 1、1、1、3。输入有误时可用同一待选重试。无环境的对照局沿用 `RunState::start_standard`，仍可使用自定义费用组合。

同一检查点的 `RunState` 和 `RouteProgress` 应成对保存。所有对局在路线推进和对局接管时核对路线步数与最近一次战斗编号。环境局还核对确认动作、所选环境和生效环境。误用旧路线时，`WrongRouteStage.actual` 返回 `RouteStage::Stale`。战斗结果通过 `MatchSession::finish_battle` 提交，沿用开战时签发的尝试编号。接管备战后继续编号，过期回执返回 `StaleAttempt`。不同开局须使用不同的 `selection_id`。同一局面分叉试算时，调用方仍须隔离各分支的回执。

## 4.8 S2 逐项检查

2026-12-27 按本地 TurnBasedGameData `dde48a738` 的 [GridFightSeasonPortal](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a738/ExcelOutput/GridFightSeasonPortal.json) 与 [GridFightPortalBuff](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a738/ExcelOutput/GridFightPortalBuff.json) 核对。73 个关联编号中，72 个带有 `IfInBook`，均有运营入口。1015 未标记入册，其参数指向 40015、展示奖励指向 40016，与 2208 的 42008 不同，保留 `Unsupported`。玩家确认当前版本没有「歇一歇」，未将它映射到 1015。

[赛季回归](../../../core/run/tests/environment/season.rs)逐项对照直接确认与蓝海转入。使用标准阵容和基础道具目录时，校验能开局的环境、需要补充回放输入的环境和唯一未接入的编号。下表按专题合并列出每个编号的验证位置。用例验证运营模拟流程，随机输入和战斗结算的实测状态见各节。

| 环境编号 | 核对内容 | 测试 |
| --- | --- | --- |
| 101、102 | 开局与第二位面武装箱，发放时点、背包溢出 | [boxes](../../../core/run/tests/environment/boxes.rs) |
| 103、138 | 三个阶段的晶矿、升至 8 级后的三次经验 | [entry](../../../core/run/tests/environment/entry.rs) |
| 104、109、131、132 | 五连胜奖励、额外四费角色、红蓝钻与箱子 | [gifts](../../../core/run/tests/environment/gifts.rs) |
| 105、119 | 普通和超级扑满，掉落按最终战果回放 | [trotter](../../../core/run/tests/environment/trotter.rs) |
| 106、120 | 全部手刷与付费手刷分别计次 | [refresh](../../../core/run/tests/environment/refresh.rs) |
| 107、108、117、122、147 | 额外补给、装备数量、遭遇替换、追加投资和持有数奖励 | [routes](../../../core/run/tests/environment/routes.rs) |
| 110–112、123、124、135 | 固定品质、指定轮次、三格不同品质 | [quality](../../../core/run/tests/environment/quality.rs) |
| 113 | 转入目标、额外金币与递归拒绝 | [blue](../../../core/run/tests/environment/blue.rs) |
| 114 | 按入场序列指定费用档并调整概率 | [rotation](../../../core/run/tests/environment/rotation.rs) |
| 115、116 | 佩佩星徽、掉落与复制 | [peppy](../../../core/run/tests/environment/peppy.rs) |
| 118 | 星徽和三个首领节点对应的角色 | [contract](../../../core/run/tests/environment/contract.rs) |
| 121 | 二星货架、刷新、升星和扣库 | [two_star](../../../core/run/tests/environment/two_star.rs) |
| 133、134 | 角色登场与礼物倒计时，重开保护 | [countdown](../../../core/run/tests/environment/countdown.rs) |
| 136、137 | 原实例已生效的成长增量，排除未来记录 | [growth](../../../core/run/tests/environment/growth.rs) |
| 144 | 三人开局、三费角色升星加成 | [reserve](../../../core/run/tests/environment/reserve.rs) |
| 145 | 按在场实例累计层数、换位与售出 | [evolution](../../../core/run/tests/environment/evolution.rs) |
| 146 | 指定失效词缀、原顺序和有效列表 | [affix](../../../core/run/tests/environment/affix.rs) |
| 149、151 | 提前选择、重选及每轮独立定价 | [decisions](../../../core/run/tests/environment/decisions.rs) |
| 150 | 跨位面赠送额度、锁店与重试 | [choice](../../../core/run/tests/environment/choice.rs) |
| 152 | 两个实习生投影仪与首次同时持有两名合格角色 | [promotions](../../../core/run/tests/environment/promotions.rs) |
| 2101–2105、2107–2119 | 18 个邀请逐项核对星徽物品编号和实际发放 | [gifts](../../../core/run/tests/environment/gifts.rs) |
| 2201–2214 | 14 个礼包逐项核对指定角色、装备、余额和商店权重 | [concept](../../../core/run/tests/environment/concept.rs) |
| 1015 | 非图鉴的同名群攻概念股，拒绝确认且允许改选 | [season](../../../core/run/tests/environment/season.rs) |

## 已接入效果

- 101「火药味」开局发两个简易武装箱，102「特权阶级」在 2-1 发一个特权武装箱。将对应类型至少含四件装备的目录传给 `equipment`，缺少候选时返回 `RequiredInput::BoxOffers`。武装箱先占备战格，满席时进入溢出格。首次查看才抽取四项，确认后获得所选装备。
- 103「增发货币」在 1-1、2-1 和 3-1 各发一枚晶矿，分别含 6、8、12 金币。2026-12-27 玩家确认第三位面为 12，与 4.8 配置一致。固定模拟按玩家回忆暂用蓝、蓝、金。回放通过 `EnvironmentInputs.crystal_qualities` 按位面给出三项品质，缺少时返回 `RequiredInput::CrystalQualities`。会话诊断不显示预置的品质清单。用 `run.crystals().pending()` 查看已发放且尚未开启的晶矿及其品质，调用 `MatchSession::open_crystal` 开矿后才入账。金币赐福的白矿仍单独发放。金币达到上限后仍可开矿，子矿单独开启。
- [104「深井角斗场」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49743)首次达成五连胜时给一件财富宝钻。奖励关不增加连胜，重开只认最后的有效战果。即使已持有同号装备仍会发放，移除后再达标不补发。按[延迟奖励](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L82-L106)和[物品定义](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json#L3983-L3990)发放 350701。[人口和周期收入](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightEquipment.json#L674-L707)已按[装备实例](../../../core/run/src/items/diamond.rs)结算。每件持有的宝钻增加一个上场名额，穿戴期间每累计三次正式入场获得一枚金币。
- 106「二手市场」手动刷新 20 次发 30 金币和一个可用的员工投影仪。免费次数和零价手刷都计入，节点自动发牌除外。
- 107「人身意外险」在 1-9、2-7、3-7 首领前各增加一次补给。试算沿用首领编号，待选时阶段为 `SupplyChoice`、节点为 `Supply`。领取后同编号变为 `Boss`，此时才发牌并计正式入场。全程共六次补给、二十次正式入场，最后一次领取后仍须完成首领战。
- 108「过剩经费」要求每组补给中的角色携带两件装备。装备件数与候选组数相互独立，候选由外层提供。
- 109「人才引进」通过 `recruit` 传入已经抽到的四费角色。试算把一张一星角色牌追加到标准四人阵容，按补给规则放入备战席并扣库，出售时归还。缺少角色或编号不属于本局四费区间时返回 `RequiredInput::Recruit` 或 `ReplayError::Recruit`，补齐后可重试。
- 117「战争边疆」只把第三位面的普通战斗换成遭遇。当前路线改动 3-1、3-2、3-4，保留 3-2 的入场后投资和原有的 3-5 遭遇。沿用遭遇扣血规则，A4 起进度低于 25% 时扣血翻倍。可通过[遭遇二选一](choices-and-effects.md#遭遇二选一)选择难度分支，敌人和额外战利品由外层决定。
- 120「长线利好」第 30 次付费手刷按原价或已有优惠价扣款，再发 20 金币。第 31 次起手刷最多 1 金币，零价仍免费。
- 122「联席决策」在 2-6 增加一次投资策略三选一。可在决策会话提交候选并选取策略。外层已完成发放时调用 `complete_investment`。投资选完仍可选择茶歇。原有三次投资不变。
- 131「红钻贵族」和 132「蓝钻贵族」在开局分别给一枚红钻（350601）或蓝钻（350602），另给一个简易武装箱。钻石直接进入部品栏，箱子保留到玩家开箱。两者均可按[装备目录](preparation.md#装备与星徽)中的配方合成。
- 2101–2105、2107–2119 的 18 种邀请各给一枚对应星徽。4.8.0 的 `GridFightSeasonPortal` 和 `GridFightPortalBuff` 提供赛季与展示奖励。按 `ShowBonusIDList` 生成实际物品编号，并用 `PortalGameRefTrait` 校验归属。当前按进入 1-1 时发一次处理，可从部品栏穿戴。佩戴者上阵时计入对应羁绊，战斗技能待核对。
- 138「成功经验」在商店升至 8 级后的三次正式入场各给 12 经验。例，1-1 结算升到 8 级后，奖励依次在 1-2、1-3 和 1-4 入账。1-3 展示投资时已记入本次经验。补给待选和重开战斗均不消耗次数。
- 149「提前登场」将两次光环选择移至 1-6 和 2-4，原首领节点不再给。151「光环采购」的每轮光环选择各有 6 次免费刷新，用完后每次 1 金币，主动重选同样适用。2026-12-27 玩家确认，见[两位面回放](../../../core/run/tests/environment/decisions.rs)。两种环境默认开启光环，可在首次展示前用 `enable_spotlights` 配置账号解锁。
- 150「刷刷刷」在 1-1、2-1 和 3-1 各发放 2、3、4 次免费手刷。用 `free_shop_refreshes()` 查看余额。有余额且其他优惠后的价格仍大于零时，手动刷新自动抵扣一次。自动发牌及另有优惠的零价手刷保留余额。与神迹或战斗奖励叠加时，试算优先消耗环境次数，再消耗常驻次数。玩家确认余额跨位面保留，多重优惠顺序待实测。回放通过 `unused_refreshes` 指定 `Carry` 保留余额或 `Expire` 清零后再发。
- 152「青梅牛马」在 1-1 给两个实习生投影仪。首次同时持有两个三星一费角色时，给一个完美投影仪。卖掉的角色不累计，奖励用完后再次达标也不补发。用 `run.items().projector_uses(kind)` 查看次数，用 `use_projector` 传入 `ProjectorKind::Intern` 或 `ProjectorKind::Perfect` 和目标实例。

## 佩佩与星徽回放

[115「三星佩佩」和 116「粗星佩佩」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L318-L359)分别对应[后台 NPC 4 和 7](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNpcConfig.json#L41-L92)。通过 `EnvironmentInputs.peppy` 传入已揭晓的三枚星徽装备编号，逐槽核对 S2 目录及 `StarEmblem` 类别。用 `RunState::peppy()` 查看各槽当前穿戴或已转移的记录。缺少记录时返回 `RequiredInput::PeppyReplay`。星徽编号不在赛季表中时返回 `ReplayError::PeppyEmblem`，装备目录缺项或类别不符时返回 `RequiredInput::Equipment`，转移时点不合法时返回 `ReplayError::PeppyTransfer`。

2026-12-27 玩家确认，特殊单位登场时额外开放一个普通后台格，初始站在末格。可以与其他后台单位换位，装备锁定且禁止出售。模拟给每个特殊单位增加并占用 1 人口，正常角色可用人数保持不变。`run.board().field_slots()` 同时显示角色和特殊单位，`run.board().npcs()` 按获得顺序提供当前站位和已穿戴的装备。每只佩佩按自己穿戴的星徽贡献羁绊人数，孪生副本单独计算。转走星徽后，原件失去该项贡献。

[116 的星徽有时落入物品栏](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49775)。用 `transfer_on_entry` 按原槽位预置转移到部品栏的正式入场序号，1 至 20 对应 1-1 至 3-7，`None` 表示保留。115 要求三项均为 `None`。例如 `[Some(3), None, Some(3)]` 在进入 1-3 后、选择投资前，依次移走第一个和第三个槽位的星徽，各在部品栏生成一个独立的装备实例。补给待选、锁店跳过发牌和重开战斗都不额外计次。只给策略提供当前局面，转移后可用实例编号在 `run.items().equipment()` 查找装备。

转入部品栏后沿用[普通穿戴规则](../../../core/run/src/items/wear.rs)。4.8.0 的 21 种星徽都用 `DressRuleUniqueAndExclusiveTrait` 指定穿戴限制，玩家确认已有对应羁绊的角色不能再穿该星徽。回放支持同次多槽转移。对同一只佩佩身上有重复编号的输入，每项羁绊只计一人，转走最后一枚时扣除。玩家确认两种佩佩开局均为三枚不同星徽。粗星佩佩全部转移后仍占场格。固定模拟对正式节点逐次判定，实际掉率待核。

## 敌人词缀与敌后破坏

对局服务将开局已显示的负面词缀按原顺序传给 `EnvironmentInputs.enemy_affixes`。各环境共用这个可选清单，编号使用 4.8.0 `dde48a738` 的 `GridFightAffixConfig.ID`。整局按难度从 52 项中筛选，回放还接受旧编号 2004。未知或重复编号会在发牌前被拒绝，修正后可重试。1001 和 1006 的 `RuleParamList` 相同，4013 的该字段为空，均按编号区分。具体生效情况见[运营检查](operations-audit.md#难度与词缀)。

直选或经 113 转入 [146「敌后破坏」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2273-L2291)时，按[失效一项的文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49805)另传 `disabled_affix`，给出本局已揭晓的失效 ID。缺清单、缺结果、目标不在清单内均保留待选。其他环境忽略这个失效字段。

`run.enemy_affixes()` 按原顺序返回仍生效的 ID。未提供清单返回 `None`，已知没有生效项返回空切片。`env.disabled_enemy_affix()` 返回失效 ID 和从 0 起算的原始格位。例，清单为 3007、2002、1006，失效 2002 后保留 3007、1006，原格位为 1。

当前尝试可调用 `game.battle_affixes(attempt.id)` 读取生效列表。重开、暂离和结算后旧编号失效。[测试](../../../core/run/tests/environment/affix.rs)覆盖输入重试、展示顺序及三个位面的尝试隔离。回放沿用给定的词缀顺序和失效编号。固定模拟的难度、数量与权重见[抽取规则](simulation.md#抽取和试算值)。

2026-12-28 玩家确认禁用顺序。用 `RunSession::opening_affixes()` 读取开局原始顺序，`env.absorbed_enemy_affixes()` 返回被吸走的前缀。例如四格中第 3 格为吸星魔王，若敌后破坏移除它，则只剩第 4 格。若它在第 4 格且被移除，则无生效项。「退化」继续按生效名单最右侧处理。开局不利在敌后破坏之前扣血，恶意狂化在敌后破坏之后分配[额外位置](simulation.md#狂化与弱化)。局中禁用保留已有位置。

## 扑满奖励战

[105「经济过热」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49744)把全部奖励战换成次元扑满主题（`Normal`），掉落更多战利品。[119「经济严重过热」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49778)换成超级次元扑满（`Super`），文案提示掉落更多、逃离更快。

1. 组装本场战斗时，调用 `game.route().trotter_encounter()` 读取 `theme` 和 `parameter`。当前固定路线的 1-1、1-2、1-8、2-6、3-6 分别对应[原节点模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNodeTemplate.json#L2-L218)参数 900–904。五处都保留 `Reward` 节点结算。其他节点或其他生效环境返回 `None`。
2. 直接重开和暂离再入沿用本关主题，尝试编号会变。只把最终一次尝试的实际胜负、进度和完整晶矿掉落列表交给 `MatchSession::finish_battle`。已知零掉落传空列表，缺少记录时等外层补齐。成功后列表清空，用 `open_crystal` 逐枚领取。迟到或重复的战果保留原列表。
3. 若以茶歇替代奖励战，在备战时将茶歇的实际掉落交给 `claim_tea_break`。无伙伴的底层回放在 1-8、2-6、3-6 每局合计最多一次，整局模拟按[奇遇伙伴](companions.md)决定，经验为零。

扑满逃离也可判胜。同为 60% 进度的胜局可以收到不同的晶矿。[回放测试](../../../core/run/tests/environment/trotter.rs)用显式掉落核对领取、愿力与过期回执。战斗端负责敌人和逃离行为，掉落来源负责确定本场实得内容。运营模块不按主题、胜负或进度生成掉落，也不追加普通奖励矿。扑满数量、逃离时点与掉落规则仍待实测。

## 轮岗费用回放

[114「轮岗」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L299-L317)在[每个备战阶段开始时重新选定一个费用档并将其刷新概率翻倍](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49773)。直选或 113 转入时，回放方用 `EnvironmentInputs.rotation_trial_costs` 按 1-1 至 3-7 的 20 次正式入场传入费用档，每项为 1 至 5，可重复。缺失返回 `RequiredInput::RotationCosts`，超出范围返回 `ReplayError::RotationCost`，其中 `entry` 从 1 起算。确认前检查全部记录，出错后可更正重试。

只向策略提供 `env.rotation_cost()` 的当前目标和 `shop_cost_odds()` 的当前分布。入场时更新目标，选投资时可见。锁店保留货架。补给、重开和手刷都不消耗下一项。升级后按新等级和原目标计算后续发牌，已上架的角色不变。

本次[试算](../../../core/run/tests/environment/rotation.rs)沿用[基础概率表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRarityWeight.json#L2-L73)。目标翻倍封顶 100%，其余档按原权重分配余量，累计到每档向下取整再作差。五级二费的示例从 45/33/20/2/0 变为 22/66/10/2/0。目标原权重为零时表不变，所有有权重的费用档均无可抽库存时发空格。固定模拟按玩家指定的五档等权抽取，含当前概率为零的费用档。取整、封顶和缺货处理仍待实测。

## 人才下沉的二星货架

121「人才下沉」的[说明](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49782)确认商店可能出现二星角色。[效果参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L453-L478)中的 0.08 和 0.01 如何参与抽取仍待核实。回放时使用外层指定的二星机会。固定模拟对符合库存条件的货位独立试算 8%。

1. 在 `EnvironmentInputs.two_star_trials` 传入 `Some(TwoStarTrials::new([TwoStarTrial { deal: 1, slot: 0 }]))`，表示开局首格有一次二星机会。实际发牌从 1 计，货位从 0 计。多条记录按发牌号、货位严格递增。未列出的货位按一星发牌，显式空表表示全程一星。缺少输入时返回 `RequiredInput::TwoStarTrials`。发牌号为零、货位越界、重复或乱序时返回 `ReplayError::TwoStarTrial`。两种情况均保留开局待选。
2. 试算先预留一份，再于下一格抽牌前补扣同名两份。若余量不足或星级上限为一星，本格保留一星。空格不顺延机会。锁店跳过的自动刷新和付款失败不计次。用 `env.two_star_deals()` 读取已发牌次数。
3. 组合效果暂按以下顺序试算，待实测。普通发牌逐格补星，保底格和阿哈商品跳过。指定费用的神迹先发完整排，再从余牌补星。商店变绿时已有二星的格子保持原库存，月主换牌退回原商品全部份数并放入一星新牌。
4. 用 `run.shop().unit(i)` 读取本格角色与星级，`shop_unit_price(i)` 读取单格价格，`run.shop().offers()` 只列角色编号。[通用价格表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightShopPrice.json#L2-L56)中一至五费的二星买价依次为 3、6、9、12、15，售价为 3、5、8、11、14。试算按同名同星升星，满席需补购时先核对两格总价。刷新或清空未买的二星货位退回三份，`set_offer` 写入角色统一按一星预留，同名二星改写时退回两份。

回放输入只交给模拟器。决策模型只接收当前可见货架，不能取得预置记录或可自行推进的完整局面副本。诊断输出不展开未来记录。[货架测试](../../../core/run/tests/environment/two_star.rs)覆盖锁店、接管、失败重试、库存不足、升星与退库。实际预留时点、缺货处理和满席补购规则仍待实测。

## 刷新与计次

用 `shop_refresh_price()` 查询普通手刷价格，`run.effects().refreshes_until_reward()` 查询 106 或 120 距离领奖的次数。手刷调用 `buy_shop_refresh`，另有优惠时把优惠价传给 `buy_shop_refresh_at`。自动发牌和只换货架的 `refresh_shop` 不计次。

奖励只发一次。例，120 剩 1 次，余额 2 金币，按普通价格刷新后余额为 20。再次刷新后余额为 19。付款不足时保留货架、锁店、计次和道具。奖励金币和道具次数按饱和运算入账。

## 补给与路线

用 `MatchSession::take_supply` 传入可见补给组和所选下标。选项下标越界返回 `InvalidChoice`，所选角色编号超出本局目录返回 `UnknownCharacter`。两者均保留待选，修正后可以重试。调用方要保证角色目录的排列一致。108 用 `required_supply_equipment()` 查询每组装备件数。任一组不符合时返回 `InvalidEquipmentCount`，指出该组下标，整次领取无效。若已在外层校验整组候选并发放一组补给，改用 `RouteProgress::complete_supply` 仅推进路线。补给待选期间不能开战。

[过剩经费](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49747)只限定装备件数，[联席决策](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49783)限定额外投资的时点和选项数量。外层负责实际候选、装备资格及策略效果。[路线测试](../../../core/run/tests/environment/routes.rs)覆盖错误候选重试、待选暂停及额外投资后领取茶歇。

[人身意外险](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49746)和[战争边疆](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49776)分别指定首领前追加补给和第三位面替换战斗。[节点名称](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L473796-L473800)区分奖励、战斗、遭遇和首领。[路线测试](../../../core/run/tests/environment/routes.rs)按当前[第三位面模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightNodeTemplate.json#L1294-L1362)核对节点、待选通知和结算。额外补给的实际编号、候选生成和刷新时机待实测。

## 英雄登场

[133「英雄登场」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49793)用 `hero` 指定已抽出的五费角色。按[配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1969-L1991)给一名二星角色，等待 19 个节点。用 `hero_wait()` 读取实例和剩余步数。等待期间尝试把该实例放上场或与场上角色交换会返回 `WaitingForDebut`。归零后可自行上场。

用 `MatchSession::finish_battle` 或 `RouteProgress::finish_node` 结算。每次有效结束一个正式节点减 1，战斗胜利且进度为 100% 时再减 1。直接领取奖励和茶歇只计基础步数。补给、投资、预览、重开和过期回执均不计。`complete_node` 只推进外部已结算的进度，缺少战斗结果，不能更新倒计时。

[试算](../../../core/run/tests/environment/countdown.rs)从 1-1 结束开始计数。按三张库存入席，仅限制原实例，该实例离局后不限制同名副本。玩家确认英雄登场、命运礼物都计奖励战完胜加速，英雄在等待期间可以卖出。合成后的限制是否转移仍待实测。

## 命运礼物

[134「命运礼物」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49794)在开局获得一个惊喜盒。按[环境配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1992-L2014)从 12 步开始，沿用英雄登场的有效节点和完胜计数。`env.gift_wait()` 返回剩余步数，归零后自动发放一次。即使备战席已满也会开盒，子矿仍需另行开启。

复盘时由调用方用 `gift_contents` 提供已核实的非空内容。该输入仅供模拟器结算，策略不得提前读取。每层须有可用的角色、装备或装备箱目录，直接金币必须为正。子矿单独开启。固定模拟从玩家见过的两个整包中等权抽一包。第一包为 20 金币和财富宝钻，第二包为两张五费聘用卡、一个完美投影仪和一件随便骰子。其他包和实际权重待查。

礼物到期时按清单发放，金币封顶仍结算其他奖励。重开或暂离再入保留剩余节点数。[回放测试](../../../core/run/tests/environment/countdown.rs)覆盖金币封顶、嵌套奖励、完胜、茶歇和满席发放。

## 人才储备

[144「人才储备」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49803)用 `StandardOpening<3>` 传入已经抽到的三名三费角色及位置，替换普通的四人阵容。按一星入场，先占牌库再首刷。其他开局仍用默认的 `StandardOpening`。人数错误或含非三费角色时返回 `WrongLineupSize` 或 `InvalidReserveMember`，修正后可重试。

按[环境参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2215-L2246)用 `reserve_boost(unit)` 查询当前持有的三费角色。二星返回速度和伤害增幅 11% 与 22%，三星返回 33% 与 66%。[开局测试](../../../core/run/tests/environment/reserve.rs)按三星覆盖二星试算。玩家确认所有三费角色都适用，包含后续购买的角色。开局能否同名待实测。[战斗输入](README.md#按运营场格组装战斗)按持有星级把两项加成合入 `member.bonuses`。来源明细保留在 `BattleMember.environment`。

## 战力提升与战力飙升

[136 和 137](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2038-L2083)开局分别获得[二星一费输出角色和二星二费角色](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49796-L49797)。用 `growth_replay` 传入实际角色、首次触发口径和每次入场的永久属性增量。两者均按额外发放一名二星角色、扣三张库存试算。136 需要 `bind_s2_roles`，试算只接受一费角色中[前后台技能展示](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRoleSkillDisplay.json)均带 `DPS` 的十名。137 不限输出标签。

- `GrowthStart::Opening` 从 1-1 开始传 20 条，`AfterOpening` 从 1-2 开始传 19 条。每条 `GrowthGain` 填[属性类型](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRolePropertyConfig.json)和增量。`micros` 是正数，按原始量的百万分之一记录，例如 1% 填 10000。目录列出 57 种属性，实际抽取范围和分布待实测。
- `growth_triggers()` 给出持有者和生效次数，`growth_gains(unit)` 只返回已生效部分，`growth_bonus_micros(unit, property)` 汇总同一属性。完整输入仅用于回放，不能交给策略提前试探。战斗名单仅导出已生效的增量，身高通过 `extra_height` 提供，其余保留原单位放入 `EnvironmentBonus::Growth`。补给、策略待选和重开不会重复触发。原实例被卖出或消耗后，同名角色不继承。

[回放用例](../../../core/run/tests/environment/growth.rs)覆盖蓝海转入、错误重试、跨位面和同名替换。玩家确认从 1-1 触发。输出资格、合并继承与战斗属性换算待核。

## 进化算法

[145](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2247-L2272) 在进入新节点时给场上角色[叠加前后台强度和伤害减免](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49804)。`run.evolution_boost(unit)` 按当前实例给出层数和整数百分点。例如同一名角色在前台、后台各经历一次入场，累计 2 层，强度提高 8 个百分点，伤害减免提高 4 个百分点。战斗名单通过 `EnvironmentBonus::Evolution` 提供层数和累计值，战斗模块另行结算。

[回放试算](../../../core/run/tests/environment/evolution.rs)将 1-1 记为第一次入场。备战席和溢出格不加层，离场保留层数，卖出后同名重购从零开始。合并时保留者只延续自身层数。玩家确认 1-1 计层，换到备战席保留层数且暂停累加。合并继承与上限待核。

## 投资策略品质

当前固定路线在 1-3、2-2、3-2 进入投资待选。按三次常规投资试算，其他途径获取策略是否影响次序仍待核实。

| 环境 | 对三格的要求 |
| --- | --- |
| [110 彩虹时代、111 黄金时代、112 白银时代](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L219-L275) | 三轮都固定为同一品质，依次对应棱彩、黄金、白银 |
| [123 头彩、124 尾彩](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L497-L534) | 头彩固定第一轮三格为棱彩，尾彩固定第三轮三格为棱彩。其他轮沿用原流程 |
| [135 银·金·彩](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2015-L2037) | 三轮均按从左到右白银、黄金、棱彩排列。2026-12-27 玩家确认，每格独立增加 2 次。未解锁刷新时三格均为 0 次。基础每格 1 次时，三格各可刷新 3 次 |

外部服务自行应用策略效果时，在 `QualityInvestmentChoice` 通过 `route().investment_requirements()` 读取三格品质。刷新应保留该格品质。服务核对选择编号和版本、处理策略生效后，将当前三格实际品质和所选下标交给 `complete_quality_investment`。这个回放入口核对格位和品质。错位、越界或误用普通 `complete_investment` 均保留待选，成功后继续本节点的选择或发牌。

使用[决策会话](README.md#按当前决策推进)时，外层提交当前三格和实际可用刷新次数。候选可从回放读取，也可按[指定权重试抽](choices-and-effects.md#候选池试抽)。会话核对全部候选，按格刷新保留原品质，整组刷新重新核对三格要求，刷新成功后扣一次，选择后应用已注册效果。环境 135 使用 `Action::Offer(Offer::InvestmentSlots { options, base_refreshes_per_slot })`，`base_refreshes_per_slot` 填基础次数，解锁后会话自动加上 `extra_refreshes`。[品质测试](../../../core/run/tests/environment/quality.rs)覆盖指定和普通轮次、刷新后品质不符、开矿、重试与旧进度。

## 策略大师计奖

[147「策略大师」](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2292-L2314)在[获得策略时给出持有数两倍的金币，3-5 额外获得一项策略](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49806)。2026-12-27 玩家确认，1-3、2-2、3-2 和 3-5 入场后均三选一。决策会话四次都返回 `NeedInvestments`，3-5 选择后仍为遭遇。每次获得策略都按含本次新增的持有数发两倍金币，包括「黄金投资」等追加选择。第一项得 2，第二项得 4。

旧回放仅有选中结果时，使用 `take_counted_investment(id, owned_count, below)` 登记已揭晓的策略并计奖。策略触发额外三选一时，先完成额外选择再发牌。策略服务已在外部完成发放时，用 `complete_counted_investment(owned_count, below)` 传入实际计奖的持有数。计奖持有数为 3 时获得 6 金币。持有数不能按路线轮次推算。计奖和入账采用饱和运算。普通的 `complete_investment` 不能跳过这次计奖。

[路线测试](../../../core/run/tests/environment/routes.rs)覆盖第四次三选一、外部持有数、重试和旧进度。

## 蓝海转入

选择 113「蓝海」时，用 `blue_ocean_result` 给出已揭晓的同赛季目标编号。目标所需的阵容和参数沿用直接选择的规则。`env.selected` 保留 113，`env.id` 给出实际生效的环境。缺少结果、转入自身、目标不属于本赛季或尚未接入时，原选择仍可重试。

[参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L276-L298)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49772)给出一次随机环境和额外 6 金币。当前先设目标开局余额，再加 6，目标效果只执行一次。例，转入 2201 时，固定模拟开局有 3 + 5 + 6 = 14 金币。固定模拟按玩家指定的范围等权抽取其他 71 个图鉴环境，结算顺序待核实。[转入测试](../../../core/run/tests/environment/blue.rs)核对奖励和回执隔离。

## 概念股开局礼包

2201–2214 可回放已揭晓的四名一星角色和一件初始简易装备。4.8.0 的 14 个礼包已从环境、组合奖励和基础奖励表[生成](../../../core/run/src/generated_run_catalog.rs)，与 4.7 的回放逐项核对一致。1015 与 2208 同名，但奖励组合不同。1015 仍返回 `Unsupported`。

1. 由目录提供方在共享 `CharacterCatalog` 前调用 `bind_s2_roles(&roles)`。按本地角色下标顺序给每一行绑定一个 4.8 S2 入池角色定义编号。允许使用部分角色。数量、唯一性、赛季入池范围或费用不符时可更正后重试，成功后不能改绑。目录提供方须保证同费角色的排列正确。
2. 用 `EnvironmentId::concept_pack()` 查询指定的两名角色、装备和礼包余额。将 `roles` 依次通过 `s2_character` 转为局内 ID，放在 `StandardOpening.lineup` 前两项。后两项填已抽到的两名一费角色。站位分别用 `Position` 指定。四名角色沿用标准入场和首刷扣库流程。标准阵容的费用组合限制只对其他环境生效。
3. 在 `EnvironmentInputs.equipment` 中把礼包装备登记为 `Basic`。进入 1-1 时直接获得这一件装备。`concept_balance` 必填。玩家确认角色替换、金币另加，固定模拟用 `ConceptBalance::AddToStandard`。回放旧记录可选 `ConceptBalance::Standard` 沿用 3 金币，`ConceptBalance::FromPack` 用组合首项数量除以 10000 作为开局余额。例如 2201 的两名指定角色为云璃（122102）和灵砂（122202），获得折叠小刀（350202），固定模拟在基础 3 金币上另加 5，共 8 金币。

[组合奖励](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightCombinationBonus.json#L4076-L4313)中的指定角色按[基础奖励表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json)的 `BonusTypeParamList` 和[赛季角色表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightRoleBasicInfo.json)核对。末项按两份一费角色处理。[礼包测试](../../../core/run/tests/environment/concept.rs)覆盖两种目录排列和余额。库存扣除顺序仍待实测。[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49830-L49843)提到的羁绊角色刷新概率提升按 2026-12-27 玩家指定的翻倍口径试算。用 4.8 S2 的固有羁绊成员表，先按原概率选费用档，再将该档目标角色每张可抽牌的权重从 1 提到 2。抽中只扣一张，售罄时权重为零。适用于首刷、后续商店发牌、定费刷新和阿哈升费替换。保证出现的货位直接放入。4.8.0 中第三个参数均为 40，具体概率公式待实测。

## 劳务派遣合同

118 按[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49777)回放一枚星徽和每次进入首领节点获得的一名同羁绊角色。先用 `bind_s2_roles` 绑定本局目录，将星徽在装备目录中登记为 `StarEmblem`。把已揭晓的物品编号 `emblem` 和三个局内角色编号 `boss_recruits` 填入 `EnvironmentInputs.contract` 的 `ContractDraws`。角色按位面顺序通过 `s2_character` 查询。

例如，[星徽 355201102](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightEquipment.json#L9074-L9111)对应羁绊 201102，可依次传入角色定义 120802、130402、150302 对应的局内编号。三人都在开局发牌前核对。未绑定、越界、星徽未收录、装备类别不符或角色不属于该羁绊时保留待选。即使本地羁绊相同，也不能用一费的 100402 替代一费的 150302。

试算在 1-1 把星徽放入部品栏，在 1-9、2-7、3-7 正式进入首领节点时各给一张一星角色牌，先按奖励流程扣库、放置与升星，再自动发牌。满席时允许溢出。重开和离场再入不重发。[合同测试](../../../core/run/tests/environment/contract.rs)覆盖直接选择、蓝海转入、错误重试和连升。

4.8.0 生成器按[赛季物品](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/GridFightSeasonItem.json)对应的装备参数与[角色固有羁绊](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/GridFightRoleBasicInfo.json)核对 21 枚星徽的成员，劳务派遣合同和星徽套组共用这份目录。按玩家指定的试算口径，三个位面依次限三费及以下、四费及以下、全费用，均发一星。实际权重、重复限制、扣库和发牌顺序仍待核。[效果参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L379-L407)中的 6、8、25 含义未明。回放传入合同抽取结果，固定模拟从星徽池和对应成员中等权抽取。羁绊计数沿用通用星徽规则，战斗加成待核对。

## 传入装备目录

用 `EnvironmentInputs.equipment` 传入本局的 `EquipmentCatalog`。例如选择 2110「黄金大饭店邀请」时，目录应把 355101202 登记为 `StarEmblem`。钻石须登记为 `Diamond`，配套简易武装箱还需四件不同的简易装备。物品缺失或种类不符返回 `RequiredInput::Equipment`，箱子候选不足返回 `RequiredInput::BoxOffers`。两种情况都可补齐目录后沿用原选择重试。

## 依据与验证

4.7 S2 的[赛季关联表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonPortal.json)关联 73 个环境。[环境效果表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json)提供环境定义，本入口执行上面列出的效果。奖励与首刷的先后顺序、优惠叠加及余额处理是当前试算口径，尚待同版本实战核对。

按[两种贵族](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L1925-L1968)和[各项邀请](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2442-L2981)的 `ShowBonusIDList` 逐项核对[奖励表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightBasicBonusPoolV2.json#L621-L629)和[赛季物品表](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightSeasonItem.json)。邀请的效果参数与物品编号不同。两种贵族的奖励 207 对应物品 99999，按简易武装箱发放。[4.7 文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49791-L49829)明确了钻石和箱子的开局发放时点，邀请的准确发放时点待实测。[赠品测试](../../../core/run/tests/environment/gifts.rs)使用合成装备目录验证发放、开箱、穿戴和合成。

[增发货币](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L53-L81)和[成功经验](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2084-L2112)的发放条件见[晶矿文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49742)和[经验文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49798)。试算先列赐福矿再列环境矿，先结算入场经验再自动发牌。晶矿品质、同阶段先后和补给是否计次待实测。[入场测试](../../../core/run/tests/environment/entry.rs)覆盖跨位面、重开、接管和待选。

[二手市场](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L126-L153)和[长线利好](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L427-L452)分别写作[商店刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49745)和[花费金币刷新](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49779)。2026-12-27 玩家确认 106 统计全部手刷。120 按付费手刷计次。[手刷测试](../../../core/run/tests/environment/refresh.rs)核对计次、扣费、发奖和失败后重试。

[青梅牛马的参数](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L2409-L2441)和[文案](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49811)给出数量和同时持有条件。试算按场上、备战席和溢出格的实例计数，同名也可成对。每获得一张角色牌，等该牌引发的连升结束后再判断，直接连升到四星不计。这些细节待实测。[升星测试](../../../core/run/tests/environment/promotions.rs)覆盖买牌、补给、开矿、使用投影仪和重开。

[人才引进](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPortalBuff.json#L196-L218)的[开局说明](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/TextMap/TextMapCHS.json#L49748)明确获得一名随机四费角色，未明确是否替换初始成员。随机池、位置、星级和扣库仍待核对。调用方须使用同一份角色目录，局内编号本身无法区分下标相同的不同目录。

在仓库根目录运行 `cargo test --locked -p run-core --test environment`。[公开用例](../../../core/run/tests/environment/main.rs)使用合成目录和显式候选，验证选择、正式入场与资源变化。[三位面回放](../../../core/run/tests/environment/replay.rs)固定传入每场胜利，比较种子 42 的两次回放和种子 41 的首刷。验证范围限于运营流程，未接入桌面服务或实战结算。
