# 固定规则整局模拟

开局同时揭晓[奇遇伙伴](companions.md)。调用 `RunSession::companion()` 获取本局伙伴与效果。奖励节点先查 `run.companion().treasury()`，宝库可用 `RefreshTreasury` 刷新或用 `ClaimTreasury` 全领。再查 `route.tea_due()`，茶歇通过 `TeaBreak` 或 `TeaOption` 领取，战斗通过[逐怪回执](loot.md)结算。运营与战斗驱动的分工见[从运营进入战斗](battle-handoff.md)。

使用 [RunSession](../../../core/run/src/simulation.rs) 从一个种子开始。运营机制按 TurnBasedGameData 4.8.0 `dde48a738` 核对。标准路线沿用 S2 三个位面，23 个节点的位置和基础攻击与该版本一致。环境、选项刷新和战斗重试规则结合玩家实测。[整局检查](operations-audit.md)区分已核规则、暂定分布和未接入效果。

## 账号开局

```rust
use run_core::simulation::{RunAccount, RunSession};
let account = RunAccount::default();
let fresh = RunSession::with_account(42, account);
assert_eq!(fresh.account(), account);
let unlocked = RunSession::with_account(42, RunAccount::fully_unlocked(true));
assert_eq!(unlocked.fork().unwrap().account(), unlocked.account());
```

`RunSession::new(seed)` 等价于使用原有的 `RunAccount::STANDARD`。自选进度时传入[生效账号](../account/playable-configuration.md#为整局模拟绑定账号)的 `operations`。全解锁构造函数的布尔值表示上一局是否通过第一位面。各项记录生效状态，技能树前置关系由账号来源处理。开启 diagnostics 后可以用 `with_account_trace(seed, account, true)` 记录。回放读取轨迹中的运营进度，无需重新加载角色库存。

依据为数据仓库 `hand_write_data/优势布局.md`、4.8 S2 补给配置与玩家确认。这里列出运营侧接入范围。

| 场景 | 账号作用 |
| --- | --- |
| 环境、遭遇、补给 | 全盘刷新各提供一次整组刷新。风险对冲允许难度 4，按四档可选处理。额外补给按 4.8 表增加一组 |
| 投资与光环 | 策略刷新同时控制普通和追加轮次。主角重选、光环优选和大胜表彰分别控制主动重选、低价次数和最近 12 项去重 |
| 入场 | 金币赐福且上一局通过第一位面时，每个位面首节点发一枚 2 金币白矿。长线作战开局发简易装备蓝矿，战后回复 2 点。合金大师在 2-1 发冶金炉和拆装扳手 |
| 首领 | 简易武装在前两位面首领胜利后各发一件简易装备。大胜表彰在最终首领胜利且剩余至少一轮时回复 40 点，一轮暂按 100 行动值，战斗需回传 `remaining_av` |
| 经济与生命 | 理赔业务首次扣至 50 以下给 5 金币，先判断扣血再处理战后回血，零连胜仍给 1 金币。保险机制提供一次致死保护。神奇动物在六连胜及以上给 4 金币连胜奖励，非首领战每节点有 5% 概率[额外出现一只扑满](loot.md#神奇动物) |
| 钻石闪耀 | 玩家确认普通补给前两位面只出基础材料红钻、蓝钻，第三位面可额外出财富宝钻和星辉（星徽）。暂按每个装备位独立 5% 触发，触发后各类别等权，抽中星辉再等权抽一件 S2 星徽。伙伴专属星徽补给沿用原池 |
| 幸运奇遇 | 4032 通过 `RunAccount::lucky_escapade` 开启。对[五类伙伴效果](companions.md#幸运奇遇)试算一次升档 |

纯战斗强化由战斗适配处理。账号数据与角色库存继续分开保存。

## 从开局推进到结算

以下例子在同一份环境候选处分叉。主局选择第一项，副本整组刷新。

```rust
use run_core::simulation::{Operation, RunSession, View};

let mut game = RunSession::new(42);
let stage = run_core::Difficulty::A8.stage(1).unwrap();
game.submit(game.decision().0, Operation::SetDifficulty(stage)).unwrap();
let (step, View::Environments { options, .. }) = game.decision() else { unreachable!() };
let mut other = game.fork().unwrap();
game.submit(step, Operation::Choose(0)).unwrap();
other.submit(step, Operation::Refresh).unwrap();
assert_eq!(game.game().unwrap().run().environment().unwrap().selected.portal_id, options[0].number());
```

`difficulty_stage()` 返回当前难度。切换难度保留候选和刷新次数。用 `decision()` 读取当前序号和可见选择。重复读取保留候选。每次操作成功后重新取序号，过期或来自另一局的序号会被拒绝。分叉保留当前输入凭证、战斗、候选、持有物和随机进度。成功操作后，每个分支独立签发下一份 `StepId`，相同步骤数或相同操作也不能跨分支提交。`number()` 仅用于显示步骤数。终局拒绝继续分叉。

### 备战指令

`simulation::Operation` 与 `route::session::Action` 共享下列四组指令。模拟时从 `run_core::simulation` 导入指令类型，已知输入的回放从 `run_core::route::session` 导入。手动回放把示例中的 `Operation` 换为 `Action`。下文表中省略分组外层。

| 目标 | 示例 | 参数来源 |
| --- | --- | --- |
| 商店 | `Operation::Shop(ShopAction::Buy(i))` | 当前货架下标。手刷用 `ShopAction::Refresh`，候选菜单刷新用 `Operation::Refresh` |
| 阵容 | `Operation::Lineup(LineupAction::Swap(a, b))` | 两个当前可换位的 `Position` |
| 装备与道具 | `Operation::Gear(GearAction::CombineInBag(a, b))` | 部品栏里两个实例号，顺序决定保留哪一件 |
| 阿哈专属 | `Operation::Aha(AhaAction::ViewFurnace { furnace, target })` | 先查看炉内候选，再从新操作表选择 |

### 按决策提交操作

| 当前决策 | [可用操作](../../../core/run/src/simulation/actions.rs) |
| --- | --- |
| 开局 | `Choose(i)` 按零起算的格位确认，`Refresh` 整组替换一次 |
| 投资或补给待展示 | `Reveal` 生成候选。投资用 `RefreshSlot(i)`，补给用 `Refresh`，再用 `Choose(i)` |
| 独家代言 | `Choose(i)` 从已展示的三件进阶装备里选一件，随后继续本节点的投资或发牌 |
| 装备合成与好运令牌 | 用 `GearAction::CombineInBag(a, b)` 合成，用 `GearAction::UseLuckyToken(unit)` 展示四件[推荐装备](preparation.md#道具与奖励)，再用 `Choose(i)` 领取 |
| 备战 | 买卖、换位、购买经验、刷新或锁店、开矿、装备、`GearAction::UseWrench` 卸装、`GearAction::UseFurnace` 重铸、开箱、用 `GearAction::UseProjector { kind, target }` 复制角色。溢出和前排要求由开战检查执行 |
| 阿哈装备 | 用 `ShopAction::BuyAha` 购买，`AhaAction::Equip` 给阿哈穿戴。角色穿戴见[独乐乐不如众乐乐](preparation.md#角色与羁绊)。专属扳手、特权卡和冶金炉分别用 `AhaAction::UseWrench`、`AhaAction::UsePrivilege`、`AhaAction::ViewFurnace` 和 `AhaAction::UseFurnace` |
| [开拓商店](preparation.md#开拓商店) | 用 `ShopAction::OpenTrailblaze`、`ShopAction::BuyTrailblaze(i)`、`ShopAction::CloseTrailblaze` 操作。`i` 取自当前 `offers` 的购买下标。购买 999 刷新全部，单独领取 400 后回到原货架，其他商品买后原格补货 |
| [翡翠黑市](preparation.md#翡翠黑市) | 用 `ShopAction::BuyJade(offer.sku)` 购买一组商品，解锁三星权限后可用 `ShopAction::RefreshJade` 免费重抽轮换区 |
| [奇美拉招聘](preparation.md#奇美拉招聘) | 用 `Choose(i)` 领取、`Refresh` 换一组。`UseGardenItem { item, target }` 给已入住的专属奇美拉使用道具 |
| 饮月和[幻月游戏](preparation.md#幻月游戏) | 备战可选饮月羁绊且 `run.traits.imbibitor_traits` 为空时，用 `LineupAction::ChooseImbibitorTrait(id)` 首选。之后可主动改选。唱名到五人档可用 `OpenSpotlight(SpotlightMode::Moon)` 选额外光环 |
| [茶歇与伙伴](companions.md#操作) | 第一项用 `TeaBreak`，其余用 `TeaOption(option)`。菇菇兔确认变身后重读选项。市场混乱期间按 `run.shop.market` 的计时用 `Wait(ms)` 推进 |
| [商会宝库](preparation.md#千星商会)和[珠珠鱼宝库](companions.md#珠珠鱼宝库) | 用 `RefreshTreasury` 刷新、`ClaimTreasury` 全领。商会宝库最多刷新一次，领取后继续当前节点。珠珠鱼宝库领取后结算茶歇 |
| 主角光环 | `OpenSpotlight(mode)`、`RefreshSlot(i)`、`ChooseSpotlight { index, unit }`。可返回受限备战换位。双数跃迁、领猎人或替罪羊触发额外重选时用 `Reveal` 打开菜单 |
| 遭遇 | 备战时 `Reveal`，`refresh_available` 为真时可整组刷新。`Choose(i)` 直接签发战斗 |
| 普通战斗、奖励或首领 | 先完成必选光环和商店奖励。`can_skip_battle()` 为真时用 `SkipBattle` 进入下一节点，否则用 `Start` 签发战斗。重开用 `Restart` 沿用种子，暂离用 `Pause`，`Reenter` 重新抽种子 |
| 战斗结算 | 战斗驱动按 [`drop_rules` 的触发编号](loot.md#逐怪回执)调用 `finish_with_receipt(attempt, result, progress, report, ids)`，返回的操作交给 `submit`。只有进度估计时可用 `finish_with_loot(attempt, result, progress, report)`。已有具体掉落时可直接提交 `Finish` |
| [战斗统计](battle-handoff.md#回传与联调验收) | 根据 `required_stats` 在 `BattleStats` 填入最终尝试的奖券金币、列车撞击、生命刺客攻击和红烧狮子头成长次数等。每次列车全体攻击计一次撞击。`NodeSettlement.trailblaze_power` 合计羁绊收入和燃料，`garden_refreshes` 给出「看乐子」的免费刷新 |
| 投资晶矿、战利品、矿工判定 | `Reveal` 处理队首请求，再读下一次决策 |

用 `game.battle_input(attempt)` 读取[当前尝试的战斗输入](README.md#按运营场格组装战斗)。`game()` 供战斗端和观测构造器读取。策略输入取可见信息。复现实测候选或记录时沿用[底层接口](environment.md)。

## 查询当前操作

给策略传入 `RunSession::observe()` 的返回值即可同时取得局面、敌方预览和操作表。各字段和可见范围见[整局策略观察](observation.md)。

[`legal_actions()`](../../../core/run/src/simulation/legal.rs) 返回本步凭证、离散操作和一个可选的参数化操作。选择一项后用同一份凭证调用 `submit`。成功后重新查询。终局的两类操作都为空。

```rust
use run_core::simulation::{Operation, RunSession};
let mut game = RunSession::new(42);
let menu = game.legal_actions();
let action = menu.operations.into_iter().find(|op| matches!(op, Operation::Choose(0))).unwrap();
game.validate_action(menu.step, &action).unwrap();
game.submit(menu.step, action).unwrap();
```

- 开局可补充 `SetDifficulty(stage)`，备战可补充 `Wait(ms)`，战斗中按 `Finish(attempt)` 指示的尝试编号提交完整战果。查询保留待选、计时、随机流和诊断记录。
- 列表对互换只列一个方向，省略两个空位互换、维持当前锁店状态等重复操作。合成后保留第一件的实例号，所以两种材料次序分别列出。装备箱、聘用书和阿哈冶金炉在查看后才列出具体选择。
- 光环待选返回备战时只能调整场上和备战席。暂离战斗时只开放场上换位和重新进入。在允许开矿的阶段还须有备战席空位。
- `validate_action(step, &op)` 可以单独检查指定操作，包括自填参数和战果。开战、结算、资源和候选检查复用正式规则，部分复合操作在局部副本上检查，若需抽取则取首项占位并丢弃。查询结果只包含可见操作或拒绝原因。回放另在提交时核对记录。

### 备战操作

普通特权卡用 `GearAction::UsePrivilege { card, instance }` 指定道具和装备实例。符合条件的部品栏和已穿戴装备都可选。升级保留装备实例编号，产物进入部品栏。阿哈专属卡使用 `AhaAction::UsePrivilege`。

白厄上场后，每个正式备战阶段可以使用一次 `LineupAction::SacrificeToPhainon { owner, source }`。操作表提供当前可转化的材料，`board.cards` 提供每张卡的薪火表值。转化后可从 `traits.phainon_flame` 读取累计值。

4.8 S2 的梦境交织用 `LineupAction::ChooseDancePartners` 选两位场上羁绊成员，每对列一次。巡海游侠用 `LineupAction::ChooseRanger` 选不死途以外的前台角色。资格按 GridFightTraitBasicInfo 核对，排除本人沿用玩家确认的规则。选中的角色退到后台时，巡海游侠的指定保留、效果暂停。重新站到前台恢复。角色离开上阵区后清除对该角色的指定。战斗从 `roster.dance_partners` 和 `roster.ranger` 读取有效实例。

### 强制选择

固定模拟在第一次可选择时生成当前候选。操作表只列出可提交的 `Choose(下标)`，每次确认后用新凭证继续。角色同时触发时依次处理银狼、史瓦罗、阿哈。换位触发选择时保留此前的光环或投资菜单及其刷新次数。完成最后一轮后继续原步骤。

| 观察菜单 | 4.8 S2 规则和依据 |
| --- | --- |
| `Menu::SilverWolf` | 根据 GridFightSPSilverWolfChoose 在上场时按星级顺序二选一，同屏不重复。玩家确认三星的手套在左右格各有 1% 概率出现，普通改件等概率。战斗名单按当场星级保留已选改件 |
| `Menu::Svarog` | 玩家确认首次为反击、导弹、响指各一项。之后四选一，已选颜色更容易出现。GridFightClaraEnhance 提供编号、标价和追加次数。保留当前等级前置、去重及金币校验，已展示但买不起的项目保留标价 |
| `Menu::AhaTemplates` | 投资「阿哈大悦」激活且欢愉生效时四选一。按玩家确认的规则拆出实际合入初始件的材料，退回阿哈专属部品栏，三件初始装备统一替换。保留实例编号及独立的第四格 |

史瓦罗的试算规则为同色权重翻倍，后续每轮最右格留给免费的「战备升级」。克拉拉三星后从下一轮四选一开始展示「天命模组」，选取一次后移出并追加五次选择。阿哈的四个候选从简易装备池等概率无放回抽取。特权升级的初始件退回合成材料，已消耗的特权卡按消耗品处理。

## 竞争对手和怪物名单

在选择投资环境前调用 `RunSession::rivals()` 查看三个位面的竞争对手、首领、普通和精英候选，用 `opening_affixes()` 查看当前难度的原始词缀。切换难度按同一组预抽结果筛选词缀和伙伴效果。刷新环境保留敌方名单。备战时调用 `RunSession::enemy_preview()` 或 `DecisionSession::enemy_preview()`。查询保留决策编号和随机进度。

- `EnemyPreview::Current` 返回本场阵营、每个怪物的实例号、配置编号与星级。`bonus_trotter` 指向神奇动物追加的扑满，`hacked_trotters` 列出泡泡狼替换的全部扑满，两者可以同时出现。
- 遭遇先用 `Reveal` 展示选项。`EnemyPreview::Encounters` 按左右顺序返回两份难度与名单。刷新后再次查询。选定后和暂离期间只显示选中的一组。
- 尚未展示的遭遇、开局环境选择、补给、茶歇、宝库和终局返回 `None`。预览不含掉落内容、未来关卡或战斗种子。

正式签发后从 `battle_input(id)?.opponents` 读取本场名单。底层回放未设置敌方计划时返回 `None`。同一局面分叉、重开和暂离重进均保留节点抽取结果。

[静态名单](../../../core/run/src/rival_catalog.rs)采用 TurnBasedGameData 4.8.0 `dde48a738` 的 [GridFightCamp](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/GridFightCamp.json) 中允许随机的 20 个阵营。按 GridFightCampSeason 的 S2 名单和 GridFightMonster 的 MonsterTier 分组。1、2 为普通，3 为精英，5、6 分别用于前两位面和第三位面首领。阵营 15 的第三位面沿用季表 401401501，与前两位面的首领名称不同。剧目的附属单位交给战斗端处理。运营只传数字配置编号，战斗端另行分配实例与装配行为。

[训练用暂定规则](../../../core/run/src/opponents.rs)如下，数量、星级、权重和特殊奖励组合待实测。

- 三个位面等权抽取三个不同阵营。第三位面杰帕德两个配置等权。首领单独出场。A0 敌人均为一星，A1 起基础星级取位面序号。
- 普通战取一名精英、三名不同的普通怪物。时间刺客和小队生命刺客生效时各替换一个普通位。遭遇 1、2 档取一名精英，3、4 档取两名，偶数档精英多一星，另取三名普通怪物。免费升舱只改奖励。
- 奖励战暂用序列扑满，1-1、1-2 各一只、两只，之后三只。105、119 用特殊阵营 21、22 的扑满各加一只巨大扑满。实际发奖沿用最终掉落回执。

## 狂化与弱化

A7、A8 在确认环境后分配[狂化节点](../../../core/run/src/route/fury.rs)。`observe().run` 中的 `plane_fury` 按地图顺序列出当前位面的全部标记，`fury` 是当前节点的 `Normal`、`Furious` 或 `Weakened`。后续位面进入时再公布。两侧遭遇名单、开战参数和战斗输入沿用同一标记。

- 按 4.8 玩家观察，三个位面的基础狂化数固定为 1、1、2。4036「恶意狂化」在开局禁用结算后仍生效时，每个位面再加 1 个，合计 2、2、3。之后禁用保留已分配的全部位置，战斗端据生效词缀取消额外属性。
- 候选按原始路线的普通战、遭遇、首领等权无放回抽取，排除奖励和补给。302301「决议：娱乐星球」把原战斗或遭遇改成奖励关时保留标记。首领前额外补给与首领共用下标，进入首领战再应用标记。周天鸽提前奖励保留首格标记，提前补给暂随换出的战斗[移动到第三格](companions.md#周天鸽提前奖励和补给)。
- 泡泡狼 111002 在确认环境后立即将三个位面的狂化都转为弱化。[开局及改图测试](../../../core/run/src/simulation/opening/tests/fury.rs)核对分配顺序，[整局测试](../../../core/run/tests/simulation/fury.rs)核对公开范围、两侧遭遇、分叉和重试。

## 遭遇分支的敌人难度

2026-12-28 核对 4.8.0 `dde48a738` 的 71 条 S2 `GridFightDivisionStage`。按 `BinaryNodeDiffAddRule` 查 `GridFightBinaryDiffAddRule`，用实际选中的遭遇档位加算本场难度。

| 开局难度 | 遭遇 1 档 | 2 档 | 3 档 | 4 档 |
| --- | ---: | ---: | ---: | ---: |
| A0–A1 | 0 | 0 | 0 | 0 |
| A2–A3 | 0 | 5 | 10 | 20 |
| A4–A8 | 0 | 10 | 20 | 30 |

选择前，`Observation.run.enemy_difficulty` 显示各分支共用的难度，`EncounterPreview.enemy_difficulty` 显示选中对应分支后的最终难度。签发时将分支增量与环境、投资、光环等增减合计，再加到基础难度，最低为 0。免费升舱只提高奖励档位。重开、暂离和重进保留分支，结算后清除本场增量。底层回放未指定分支时增量为 0。

[观测回归](../../../core/run/tests/simulation/observation.rs)用种子 477 的 A5 第一档选「银·金·彩」，在 1-7 核对两份名单及各自的难度。二档遭遇从 32 加到 42，战斗输入和属性倍率按 42 签发。

## 抽取和试算值

- 默认账号解锁整组刷新、普通投资刷新、光环重选、大胜表彰和额外补给。基础生命上限 100，A0–A4 初始满血，A5 起初始 80 点，再应用开局词缀。商店 5 格，备战席 9 格。图鉴 72 项等权去重，刷新排除首屏全部三项。蓝海从另 71 项重新等权抽取。
- 普通开局按 1、1、2、2 和 1、1、1、3 各半抽取，同费等权无放回。人才储备抽三个三费，概念股四人替换普通阵容，礼包金币在初始 3 金币上另加。前三名角色优先上场，需后台的角色放后台。商店和补给排除阿哈升级形态。
- 普通投资一轮统一品质，银金彩暂等权。只有三次常规投资按所选品质累计敌人难度，分档规则见[逐项清单](environment-audit.md)。[泡泡狼](companions.md#开局骇入)可把常规投资改成一彩两金。其余固定品质和追加投资服从对应规则，[菇菇兔](companions.md#菇菇兔)在每个位面首次刷新时按格升档。合法策略等权，单格刷新排除整轮已见。普通每格一次，银·金·彩和指定三次的追加轮每格三次。
- 欢愉商店第五格按角色、简易、进阶、简易箱、扳手、冶金炉、特权卡的顺序抽取。五欢愉权重暂取 6、2、1、1、1、1、0，六欢愉以上取 5、1、2、1、1、1、1。
- 轮岗每次正式入场在五档中等权抽取。刷刷刷余次跨位面保留。人才下沉对可补足二星库存的货位独立判定 8%。粗星佩佩每次正式入场暂按 20% 从余下星徽中等权掉一枚，允许剩余。
- 增发货币按玩家回忆暂取蓝、蓝、金，分别给 6、8、12 金币。劳务派遣合同从星徽对应成员等权抽取一星角色，第一位面最高三费、第二位面最高四费、第三位面不限。命运礼物暂从两份已见整包中等权抽一份，分别为 20 金币和财富宝钻，或两张五费聘用卡、完美投影仪和随便骰子。战力提升和战力飙升从 1-1 起每次等权增加攻击或速度比例 10,000 微单位。以上内容开局预抽，随局面保存，按触发时点揭晓。
- 开局默认 A5 第一档，[各档的开局生命、扳手、星级和进度门槛](operations-audit.md#难度逐档变化)按本局确认的难度生效。可在确认环境前用 `Operation::SetDifficulty` 选择大难度和小难度。按 4.8.0 `GridFightDivisionStage` 的 `AffixChooseNumList`，A0–A1、A2–A3、A4–A5、A6–A7、A8 依次抽 0、1、2、3、4 条，首格按玩家实测约 20% 在 1006–1009 侵蚀强化中等权抽取，其余在 1001–1005 常规强化中等权抽取。后续词缀等权无放回抽取。A7 起用 43 条，A6 及以下跳过 4036「恶意狂化」，从余下 42 条中抽取。4041「吸星魔王」在开局永久禁用其左侧全部词缀，146 再从剩余词缀中等权禁用一条。无词缀时保留环境且不禁用。
- 补给基础 4 组，默认解锁「额外补给」后共 5 组，选中「全都要」后剩 3 组。每屏等权抽取不同角色，前两位面的装备取简易池，第三位面取进阶池。遭遇按账号和投资筛选合法组合，再等权抽取。光环按 82 个定义等权生成，已接入[全部光环的运营规则、战斗参数和难度](spotlights.md)。
- 必选光环暂设一次可选性检查。首屏或刷新后若余额已付不起下一次刷新，而且两项都无法给任何场上角色使用，首屏补抽右格，单格刷新补抽刚刷的那格。补抽从符合条件的条目中等权抽，沿用本轮去重，不再次收费。主动重选可取消，保留普通抽样。
- 策略战利品暂取白、蓝、金等权。[晶矿和战利品](loot.md)按标准节点配置和开矿记录推算掉落，巨大扑满按整场进度近似血量门槛，白、蓝、金共用品质样本，缺少记录的彩矿暂给一件进阶装备和 8 金币。矿工稀有判定暂按 1%，普通判定沿用已登记的策略规则。环境专属奖励和战斗端提供的掉落沿用各自内容。

4.8 S2 的「提前登场」在 1-6 和 2-4 选光环。与「免战牌」同时生效时，先选再跳。拒绝跳过会保留免战次数、决策序号和随机进度。开战、免战、直接领取奖励和茶歇共用必选检查。前排、人口及饮月选路在实际参战时检查。见[免战回归用例](../../../core/run/tests/environment/decisions.rs)。

## 复现与诊断

[`Stream`](../../../core/run/src/simulation/random.rs) 为 ChaCha8 分配 11 个固定编号，分别处理环境、开局、商店、投资、补给、遭遇、光环、结算、战斗、敌方名单和战利品。伙伴在敌方名单生成后从同一条流抽取。整局操作在选中流的副本上抽取，成功后才推进原流。复现时同时记录代码版本、数据版本和生效账号。

[战斗掉落](loot.md)还需区分种子来源。预定敌人的固定掉落按整局种子、原始模板和遭遇难度隔开。「爆晶矿」用战斗种子分别抽取击败触发和矿内物品。重开沿用已签发结果，暂离重进按新战斗种子生成投资矿。

默认构建使用数字 ID 和枚举。路线的位面、节点在编译时转换为数字，原有 `RouteNode.id` 保留用于展示和序列化。通过 `cargo test --locked -p run-core --features diagnostics --test simulation` 验证[诊断接口](../../../core/run/src/simulation/diagnostics.rs)。

启用该特性后，用 `RunSession::with_trace(seed, true)` 记录一局。普通构造器仍关闭记录。环境和光环名按需查表。诊断数据含隐藏抽取，留给调试工具。

[`diagnostics::OperationKind`](../../../core/run/src/simulation/diagnostics/operation.rs) 用相同的四组指令记录动作。序列化时沿用第 33 版的操作名和字段，例如 `ShopAction::Lock(true)` 仍保存为 `{"LockShop":true}`。读取时按当前局面的编号重新绑定目标。

第 33 版按列车进化状态和羁绊档位补货，核对失去专属羁绊后的改件归还。旧版轨迹需用原始操作在新版重新生成。轨迹核对以下内容。

- 开局保存账号、初始种子、难度档、各位面的阵营与首领、敌方独立随机流和四格预抽词缀。
- 路线记录当前位面的狂化或弱化位置，融资危机剩余次数、供不应求的货位和变宝为废的首次判定。
- 伙伴覆盖全部 70 个效果，包括幸运奇遇、整波扑满、伙伴事件、后台特殊单位、黑洞货位、乱流格、奇点增幅、投资升档、变身、强制刷新、委托及茶歇候选。
- 备战记录开拓商店货架、强化和改件价格、列车进化、翡翠黑市、可叠加道具数量、四格宝库、商会、幻月游戏、剧本和菜品。奇美拉招聘按商店行号核对。强制选择同时记录候选、已选改件和改装。
- 每步保存完整操作。回放按局内实例号查找角色和物品，按选择历史下标关联重选光环。战果绑定重新签发的战斗尝试，保留进度原始位、累计计数、生命刺客攻击次数等战斗统计和嵌套掉落。

- `trace()` 返回可用 serde 导出的轨迹。`RunSession::replay_all(trace)` 自动推进到记录末尾，支持中途存档和完整对局。
- `RunSession::replay(trace)` 重建首屏。`replay_next()` 自动执行下一步，也可以用当前输入凭证手动提交操作。`verify_complete()` 检查是否已消费全部事件。
- 每步核对操作参数、随机流和抽取、候选、商店、余额、生命、阵容位置、投资、光环、物品等。失败返回出错步号，局面和随机进度保留在上一步。要从该处试另一条路线，可以先 `fork()`，再在副本上调用 `resume_recording()`，保留已核对的前缀继续记录。

[整局测试](../../../core/run/tests/simulation/campaign.rs)使用模拟胜利回执和自动掉落逐个推进 72 项环境，覆盖三个正式位面。测试验证会话推进、刷新、分叉和回放，游戏内权重与战斗强度仍需实测。
