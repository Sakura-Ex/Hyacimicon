# 备战与商店

通过 [`MatchSession::preparation()`](../../../core/run/src/route/session.rs) 取得可操作的局面。使用[决策会话](README.md#按当前决策推进)时，向 `step` 提交当前阶段允许的动作。

## 上阵与人口

`CharacterId` 标识角色定义，`UnitId` 标识本局实例。用 [`swap_positions`](../../../core/run/src/board.rs) 换位，满人口时也可以用备战席的同名角色换下场上角色。

「终身雇佣」锁定的参战实例只能在场内换位。用 `is_retained(id)` 查看锁定状态，用 `can_sell_unit(id)` 判断能否出售。

- 标准布局有 4 个前台格和 6 个后台格。商店等级决定基础人口。普通角色最多占 13 格，其中后台最多 9 格。
- 佩佩和叽米登场时各增加并占用一个普通后台格，初始站在末格。用 `field_slots()` 查看全部角色与特殊单位。特殊单位可在后台换位，装备锁定，不能出售。
- 降级或失去人口加成时，后台先回收空格，后面的成员按原顺序前移。放不下的成员连同装备留在场上。用 `population_limit()` 查看人口上限，用 `field_overflow()` 查看超限数量。
- 开战前让前台至少保留一名角色。若 `has_overflow_occupants()` 为真，先调整阵容、清空备战溢出格或恢复容量。

## 买卖与刷新

4.8 的「供不应求」按玩家确认在每次实际发牌前逐格独立判定 10%，一屏可有多个 `ShopOffer::SoldOut`。原下标不变，该格跳过角色、保底、二星及阿哈商品抽取。刷新收回旧商品库存，锁店保留原来的占位，禁用后从下次发牌起恢复。开拓商店使用自己的货架。

[角色形态与费用](../../../core/run/src/board/character/form.rs)按 4.8 S2 的图鉴编号和已确认的采购专员规则处理。用 `run.character_form(id)` 一次读取角色、当前 `S2RoleId` 和 `CharacterCost`。`id.pool_entry()` 取得稳定的库存条目。升费时牌库仍按原条目扣还张数，光环仍跟随角色。

| 阿哈图鉴形态 | 实际费用 | 商店概率档 |
| --- | --- | --- |
| 151112 | 4 | 4 |
| 151122 | 5 | 5 |
| 151132 | 7 | 5 |

买卖、闭关和指定费用的招募读取 `actual_cost(id)`。普通发牌和采购专员统一使用 `cost.shop_tier()`。指定五费时会排除七费阿哈，采购专员的第五档货架包含七费阿哈，买入按七费计算。社交达人和社交大师的手刷保底也按概率档筛选，第五档概率为零时不会补入七费阿哈。见[升费和库存回归](../../../core/run/src/traits/moon_lord/tests.rs)。

| 操作 | 接口与结果 |
| --- | --- |
| 查看货架 | [`shop_offer(index)`](../../../core/run/src/shop/aha.rs) 包含角色和阿哈商品。用 `shop_unit_price(index)` 查角色价格，`aha_offer_price()` 查阿哈商品价格 |
| 买角色 | [`buy_shop_offer_with(index, below)`](../../../core/run/src/shop/investment.rs) 自动结清奖励。需要取得连续升星后保留的实例时，用 `buy_shop_offer(index)` |
| 卖角色 | [`sale_price(id)`](../../../core/run/src/board/unit.rs) 按当前费用和星级查售价。`sell_unit(id)` 结算金币，装备回部品栏，等价卡牌回库 |
| 手动刷新 | 用 `preview_shop_refresh(price)` 看实付、返还、余额和利息，再用 `buy_shop_refresh_at(price, below)` 按同一标价刷新 |
| 锁店 | `set_shop_locked(true)` 让下次节点自动刷新保留货架并解锁。手动刷新成功也会解锁 |

满席时只能购买可立即升星的角色。如果手上只有一张材料，还要从另一格补购一张同名同星的角色。此时需备足两格的总价，返还在付款后到账。

[手动刷新](../../../core/run/src/environment/refresh.rs)需要本局牌库。普通标价为 2 金币，融资危机生效时按 3 金币报价。第 30 次手刷完成或升到 9 级后恢复原价。免费手刷计次，锁店、自动发牌和拒绝的操作保留进度。`financing_refreshes_left()` 可查剩余次数。零价时直接刷新。正价或折扣刷新优先使用环境免费次数，其次使用商店免费次数，最后才扣金币。用 `interest_for(coins)` 试算利息，用 `interest_cap()` 查看本局上限。

## 商店经验

[`shop_xp_price()`](../../../core/run/src/transaction.rs) 返回本次购买的支付方式和价格。`buy_shop_xp_with(below)` 购买经验并结清升级奖励。基础价格为 4 金币换 4 点经验。「成长的快乐」立即给 4 点经验，8 级起每次少付 1 金币。「奋斗协议」改为支付 6 点生命，当前生命至少为 7 才能买。「成长的烦恼」从 8 级起在付款后另外扣 1 金币。`shop_xp_coin_loss()` 给出本次购买后可扣的金额。余额刚好够标价或以生命支付且没有金币时，额外损失为 0。

| 难度 | 3 → 4 | 4 → 5 | 5 → 6 | 6 → 7 | 7 → 8 | 8 → 9 | 9 → 10 |
| --- | --- | --- | --- | --- | --- | --- | --- |
| A0–A4 | 4 | 6 | 16 | 36 | 48 | 60 | 72 |
| A5–A8 | 4 | 6 | 20 | 40 | 52 | 72 | 84 |

恢复局面时先用 `set_difficulty_stage` 设置大难度与小难度，再用 `set_shop_progress` 写入等级和经验。用 `shop_level_cap()` 和 `shop_xp_to_next()` 查询本局上限和当前等级升级所需的总经验。普通升级上限为 10 级。一次跨多级时，逐级结算奖励。

A8 的小难度可以继续向上模拟。战斗使用的敌人难度由基础值加上本场修正得到。0 至 300 级的属性倍率查生成表，超过 300 级按[公式外推](../../../core/run/src/route/enemy_difficulty.rs)。

[节点结算](../../../core/run/src/route/economy.rs)按开战时的金币计算利息。普通节点给 2 点经验，首领另给 10 点，合计 12 点。补给和幕后茶歇不给经验。调用底层接口后若仍有待发的商店奖励，先用 `resolve_shop_rewards(below)` 结清。由 [`MatchSession::into_decisions`](../../../core/run/src/route/session/decision.rs) 接管备战时，无论调用方是否已发牌，都会按当前阵容核对幻月、剧本与今日菜单、商会和委托。招募合成若带来新的升级奖励，在下次决策前结清。

## 装备与星徽

默认开局使用 S2 配方，材料顺序任意。[`EquipmentCatalog::s2`](../../../core/run/src/items/catalog.rs) 可另外配置重铸池和特权升级表。使用 `EquipmentCatalog::new` 时，合成按传入的配方表执行。

[`combine_in_bag(first, second)`](../../../core/run/src/items.rs) 用部品栏内两件装备合成，成品沿用第一件的实例编号。穿戴时用 `equip_from_bag(instance_id, unit)`，从左到右找第一件能配对的装备。满槽也能合成。决策会话用 `CombineInBag(first, second)` 直接合成。

- **垃圾袋**　用 `BattleMember::trash_bonuses()` 读取穿戴者的前后台强度、速度、伤害、幸运一击率和幸运一击伤害。每件普通垃圾袋各加 3%，金垃圾袋各加 30%。每获得一件金垃圾袋给 15 金币，整局累计获得第 3 件时额外给 333 金币。
- **装备变现**　用 `equipment_sale_price(instance)` 查询部品栏报价，`SellEquipment(instance)` 出售。简易装备 7 金币，进阶装备和星徽 14 金币，特权装备和财富宝钻 28 金币。其他物品不可出售。售出宝钻同步收回人口。
- **直接穿戴**　已有对应羁绊的角色不能再穿同款星徽，可以穿其他羁绊的星徽。同款限穿的装备按物品编号判重，独占装备栏的装备需要所有槽位为空。
- **身上合成**　消耗两件材料，成品沿用身上材料的实例编号。角色无法穿戴时，成品退回部品栏。
- **角色升星**　依次处理前台、后台、备战席、溢出格的角色。每个区域从左到右，每名角色按装备槽顺序合装。按顺序穿回能用的装备，重复星徽和多余装备退回部品栏。
- **好运来**　部品栏合成、穿戴合成和升星合装中，每两件简易装备改为合出一枚好运令牌。直接领取的进阶装备和钻石配方照常发放。
- **变宝为废**　每个位面首次用两件简易装备合成进阶装备时，部品栏、穿戴和升星合装共用一次 50% 变废判定。好运来先把材料换成令牌，保留判定机会。欢愉召唤的阿哈使用独立装备栏，在专属栏合成也保留机会。其余合成按实际产物检查穿戴冲突。变废后暂按玩家估计以 0.1% 概率获得金垃圾袋，按获得装备结算金币。
- **后天获得羁绊**　对应星徽自动退回部品栏，原有的羁绊人数保持不变。同名角色共享的额外羁绊也会退回备战席副本身上的对应星徽。

两枚红钻、两枚蓝钻或红蓝各一枚都能合成[财富宝钻](investments.md#常见组合)。合成后立即增加 1 人口和 1 个后台格，受场格上限限制。

[星徽](../../../core/run/src/traits/emblem.rs)跟随穿戴实例。每只佩佩单独计一人，转走星徽后移除这只佩佩的贡献。用 `trait_status(id)` 读当前人数和档位，用 `drain_trait_changes()` 取出累计的档位净变化。

## 道具与奖励

- 用 [`pending_crystals()`](../../../core/run/src/items/crystal.rs) 查看可开的晶矿，`open_crystal(id)` 领取内容。可暂存晶矿，开矿时才结算内部奖励。
- 用 `lucky_tokens()` 查余量，`UseLuckyToken(unit)` 从推荐装备中随机展示四件，`Choose(i)` 消耗一枚令牌并把所选装备放进部品栏。在场取实际站位，备战席和溢出格按角色位置取，双位置取前台。
- 用 `view_equipment_box(position, below)` 查看武装箱或星徽秘典。候选随箱子保留。`open_equipment_box(position, choice)` 领取所选装备并腾空原格。
- [投影仪](../../../core/run/src/items/projector.rs)用 `can_use_projector` 检查目标和席位。用 [`use_removal_wrench`](../../../core/run/src/items.rs) 卸装，用 [`use_furnace`](../../../core/run/src/items/reforge.rs) 重铸。

## 角色与羁绊

建角色目录时用 `bind_s2_roles` 绑定赛季角色，用 `define_s2_trait` 登记羁绊编号、类别和门槛。战斗名单的 `trait_ids` 按固有、额外、个人选择和星徽的顺序列出成员的羁绊编号，同一编号只出现一次。

2026-12-28 核对 4.8.0 `dde48a738` 的 `GridFightTraitBasicInfo.ActivationType` 和 `GridFightTraitLayer`。少女乐队（101102）按实际人数精确匹配，1 人和 4 人分别激活对应档位，2 人和 3 人保留成员身份且羁绊未激活。其他羁绊按人数和档位上限取可用的最高档。光环、投资和伙伴委托统计激活数时都读取同一份 [TraitStatus](../../../core/run/src/traits.rs)。

开战从[战斗输入](README.md#按运营场格组装战斗)的 `roster.members` 按场格读取角色。`bonuses` 已合并全队、个人、场格生命与可合并的环境加成。羁绊取实际激活档位，借用和自身拥有同一羁绊时只算一次。排查单独来源时用 `battle_roster` 的 `BattleMember.trait_bonuses` 查看羁绊部分，`members_with_bonuses()` 查看合并环境和全队投资前的成员小计。

| 机制 | 操作 |
| --- | --- |
| [连击地格](../../../core/run/src/traits/combo.rs) | `run.combo_tiles()`、观测的 `board.combo_tiles` 和战斗的 `roster.combo_tiles` 共享场格下标。2 人档点亮前台第 1 格，4 人起再点亮后台第 1 格。空格保留，暂离换位后重算站格加成 |
| 召唤、能量、反击 | 取 `rules = start.investment.traits`。`roster.summon_power(&rules, n)` 只需补战斗内新增成员数。每次终结技后用 `energy.activation_after(累计次数, &rules)` 取目标范围，再用 `select` 从可行动成员里选人。`counter_king` 给出反击王，`reflection_multiplier` 传入含本次在内的受击次数 |
| [饮月](../../../core/run/src/traits/imbibitor.rs)与[腾荒](../../../core/run/src/board/twin_dragons.rs) | 用 `enable_imbibitor` 登记四项羁绊。一星和二星用 `choose_imbibitor_trait` 选择一项，三星获得全部四项。用 `twin_dragons()` 读取两名角色的实例 |
| [舞伴、巡海游侠和从师](../../../core/run/src/traits/targets.rs) | 整局分别用 `ChooseDancePartners`、`ChooseRanger`、`ChooseMentor`。场上的同名实例换卡保留指定，舞伴与巡海游侠的本场实例从 `BattleRoster` 读取 |
| [白厄](../../../core/run/src/traits/phainon.rs) | 从 `Observation` 的角色卡上查看可转化的薪火，按操作表提交 `SacrificeToPhainon { owner, source }`。底层用 `phainon_sacrifices` 预览，`sacrifice_to_phainon` 执行 |
| [银狼 LV.999](../../../core/run/src/traits/silver_wolf.rs) | 整局遇到 `Menu::SilverWolf` 后依次用 `Choose` 确认。逐项回放可按 `pending_silver_wolf_star()` 调用 `choose_silver_wolf_console` |
| [机心巧匠](../../../core/run/src/traits/svarog.rs) | 用 `offer_svarog_enhancements` 提交可见选项，`svarog_choice_cost` 预览费用，`select_svarog_choice` 选定改造 |
| [欢愉](../../../core/run/src/traits/aha.rs)与[幻乐之主](../../../core/run/src/traits/moon_lord.rs) | 用 `aha_bag()`、`equip_aha` 管理装备，`BattleRoster.aha_slots` 保留生效栏与空位。用 `shop_offer(4)` 查看第五格，用 `buy_aha_offer` 购买道具或[神迹](../../../core/run/src/shop/aha/miracle.rs) |
| 阿哈升费 | 固定模拟开局启用。四费和五费保留一星本体，重复获得时分别积攒力量、返还 5 金币。购买晋升留给同费的可晋升角色，同费重抽保留原星级。升到七费后按普通规则合成 |
| 独乐乐不如众乐乐 | 从六名欢愉角色中随机招募三名。用 `EquipAhaOnCharacter` 穿给角色，合装沿用普通规则。卸下未加工的原件时退回阿哈栏。简易、进阶装备的购入价按 6、8 金币试算 |
| 仙舟舰队 | 2 人转一件简易装备，4 人转三件，6 人转全部，4 人起优先使用位置推荐。9 人必转特权，其他档的「舰装焕新」每件独立判定 |
| [开拓银轨](../../../core/run/src/traits/trailblaze.rs) | 整局用 `OpenTrailblaze` 展示当前货位。按 `offers()` 给出的下标提交 `BuyTrailblaze(i)`，`CloseTrailblaze` 关店。购买后[原格补货或整组刷新](#开拓商店)，重新打开保留余货。属性商品只加给当前开拓银轨成员，转移星徽或换人后按新阵容计算。列车按前置顺序升级，`BattleRoster.train` 提供速度、累计消费、光轨和燃料参数，`input.rules.traits.train_multiplier(&train)` 给出包含全速开拓的撞击倍率。`member.implant_trigger` 给出改件的触发条件，改件常驻属性已计入成员，光轨上限已计入列车 |
| [奇兽花园](../../../core/run/src/traits/garden.rs) | 待招聘时按 `Chimeras` 的候选提交 `Choose(i)`，允许时可用 `Refresh`。用 `UseGardenItem` 给专属奇美拉使用投影仪或零食。`BattleRoster.garden` 给出当前小队的攻击、速度和逐星加成，`promised_gold()` 查看画饼王的剩余节点和金币 |
| [幻月游戏](../../../core/run/src/traits/wish.rs) | 整局自动决定[愿力、经验或唱名](#幻月游戏)，`observe().run.traits.moon_game` 给出路线、档位、商店等级和专属进度。底层回放可用 `enable_wish` 绑定 3/5/7/9 档与十份矿内奖励 |

### 阿哈神迹

[固定模拟](../../../core/run/src/simulation/opening.rs)使用 `MoonLordRules::new`，神迹概率默认为 0。满足角色上场等条件后，仍需在自定义规则中设置 `miracle_chance` 才可能上架。实际概率待核实。

[商品目录](../../../core/run/src/shop/aha/miracle.rs)列出 57 个普通和 65 个升格神迹的编号与价格，其中 42 个普通、49 个升格商品有对应处理分支。其余 31 个商品在余额充足时返回 `UnsupportedMiracle`，保留原货架和余额，见[购买回归](../../../core/run/src/shop/aha/miracle/tests.rs)。已接入的商品仍受各自的角色、库存和材料条件限制。

## 奇美拉招聘

[花园](../../../core/run/src/traits/garden.rs)在首次达到 3、5、7、10 人时各送一次招聘，入场时能量达到当前门槛也可招聘。按 `Menu::Chimeras` 的 `RecruitmentChoice` 读取三格候选，`Choose(i)` 领取其中一格。只有居民会出现在 `visible_ids` 中。选择道具后再用 `UseGardenItem` 指定场内的专属奇美拉，投影仪复制一星，零食升一星。3 金币直接入账。

4.8.0 `dde48a738` 的 `GridFightChimeraShopPool` 有七种专属、七种普通奇美拉和第 17–19 行的投影仪、奇巧零食、3 金币。`GridFightTraitEffectLayerPa` 1002021 和图鉴标明五人档扩池、每轮可刷新一次。暂按三人档只出专属，五人起 17 项等权，同屏不重复，刷新可遇见上一屏候选。首次达十人仍按全体集结直接入住，保留当次招聘。[玩家十人档实战说明](https://www.bilibili.com/video/BV13hyZzVEwx/)提示此时两件道具的价值下降，十人档居民星级和道具限制仍待核实。

## 翡翠黑市

翡翠 131402 上场后读取 `observe().run.shop.jade`，用 `BuyJade(offer.sku)` 购买当前一整组。价格、份数和售出状态随决策一同更新。金币计入消费。支付生命须保留至少 1 点，实际失血触发理赔、投资和光环累计。下场隐藏黑市，同节点重新上场保留售出记录。

- 4.8.0 `dde48a738` 的 `GridFightJadeUniqueTrait` 和 `GridFightBasicBonusPoolV2` 给出[40 项商品](../../../core/run/src/traits/jade.rs)的编号、价格和奖励种类。10001–10014 每局抽一项，可不限次购买。20001–30003 按本局已上场翡翠的最高星级显示一至三格，购买后空格，正式进入下一节点或首次达到更高星级整组补货。招牌简易装备按 4.8 的 8 金币，轮换按 6 金币。
- [4.7 实战记录](https://note.com/dowaoshark/n/n3eceb2afffde)给出招牌、节点轮换、升星补货、30 金币两枚梦境星徽与 5 金币三颗星星。[三星实机玩法](https://game-tier.com/starrail/starrail15147/)支持三星后用 `RefreshJade` 无限重抽轮换区和 9 金币买三个完美投影仪。刷新与普通商店分别计数。[卖掉后再买回的玩家记录](https://jingxuan.douyin.com/m/video/7708271803973504298)用于三星权限保留。[冶金炉记录](https://www.reddit.com/r/CurrencyWarsHSR/comments/1y9vay3/psa_if_you_want_to_avoid_a_billion_playthroughs/)用于 20201 每组 20 个。
- 本地图鉴 `8f992be` 的 `data/encyclopedia/shops.json` 记录了 37 项。10001、10002 分别给两次手刷和 4 经验，20105、20106 各给三个对应投影仪，20201 的份数也与玩家记录一致。其余三项按 4.8 商品编号 30001–30003 对应。试算时两个池内均等权，同屏轮换互异。30002 的单值和列表分别指向特权与进阶武器大师，暂取列表 35030203 三件。二星降为一星暂沿用已解锁格数。上述份数、权重及保留规则待 4.8 复核。

## 千星商会

4.8.0 `dde48a738` 的 `GridFightTraitLayer` 100602 在两人时激活，[特权](../../../core/run/src/traits/chamber.rs)另按场上至少三星的实际商会成员数量计算，最高六档。成员每人按一至四星分别给羁绊内的全员 2%、4%、8%、16% 幸运一击率及幸运一击伤害，三档起翻倍。战斗成员的 `trait_bonuses` 已计入这两项。规则来源为 `GridFightTraitEffectLayerPa` 1006021、`GridFightTraitAstropolis` 和[图鉴](https://wiki.biligame.com/sr/货币战争/羁绊/千星商会)。

| 三星人数 | 运营效果 |
| --- | --- |
| 1 | 实际支付金币刷新时，额外给 1 经验，预览和扣费共用一次结算。|
| 2 | 每次正式入场给 1 次免费刷新。|
| 3 | 节点普通发牌提供一名商会角色，锁店、供不应求、定费货架和已耗尽的库存优先。手动和计时刷新不补这张牌。|
| 4 | 首次达标展示千星城宝库 1001，`RefreshTreasury` 最多花 1 金币刷新一次，`ClaimTreasury` 直接领走当前四格的全部实物。领取后仍在同一节点，可继续处理珠珠鱼宝库。|
| 5 | 首次取得 350110 千星特权卡。初始 1 次，另按本局每 15 次手动刷新加 1 次，免费手刷计入。用 `UsePrivilege` 选择具体装备，充能用完保留卡片。|
| 6 | 本局共 12 次专用手刷，按 `RefreshShop` 优先扣除，自动刷新和其他刷新不占次数。专用手刷的角色有机会为二至四星，角色货位按一星标价，退回和出售按实际星级折算库存。四星范围取 `GridFightRoleStar` 中的一二费角色和白厄，保留常规合成上限。|

`observe().run.traits.chamber` 给出当前档位、手刷累计、充能和宝库状态。商会角色概率保护暂以每个费用在已达等级的历史最高概率为基础，乘档内可抽库存权重，剩余区间按当前商店概率分给普通角色。只保护自带羁绊的角色，概念股、闭关和阿哈升费先影响相应库存。商店费用栏显示保护前的基础概率。降档后已展示价格、宝库与卡片保留，重新达标不重复发放。

[玩家记录一](https://www.douyin.com/video/7708287707168312930)及[记录二](https://www.douyin.com/video/7706759764030965995)均提到只有 12 次赠送的刷新能刷高星。暂按六档生效期间优先使用，未用完时降档暂停，重新上阵继续扣剩余次数。

**千星城宝库** 依据数据仓库 `work/vault-study/千星城宝库实录统计.md` 的 15 条视频、21 次开奖与本地图鉴 `shops-vault`。例如[同一局初开与刷新](https://www.bilibili.com/video/BV1B1Wy6XECy/?t=48)先是星徽秘典两本、两格各 8 金币、4 次刷新，花 1 金币后变成 30 金币、8 金币、4 次刷新和一把和平手枪。领取时按 `ChamberVault.offers` 的顺序直接发放，重复格分别入账。装备和箱子沿用现有的替换、背包和溢出规则。珠珠鱼的宝库沿用独立的七矿试算。

[试算抽取](../../../core/run/src/traits/chamber/vault.rs)的第一格按样本中 30 金币、15 次刷新、特权武装箱、财富宝钻、两本星徽秘典的出现次数 6、6、4、3、2 加权。其余三格暂按图鉴假设从 8 金币、4 次刷新、简易装备按 2∶3∶3 抽取，金币到两格、刷新到一格时移除该类。按上述顺序展示，装备在实录七种里等权，可重复。上述权重、未见的幸运星和全部可能组合待复核。

**待实测** 充能按手刷回算。六档的六项参数暂解释为一费的二、三、四星概率分别为 30%、10%、5%，每多一费分别降低 5、2、1 个百分点。缺少四星定义时降为三星，阿哈沿用单星规则。概率保护的具体算法、四星是否计入三星人数和降档后的保留规则也需实机核对。

## 幻月游戏

[整局开局](../../../core/run/src/simulation/opening.rs)按 4.8.0 `dde48a738` 的 `GridFightTraitConstValueS2` 暂等权抽取 1003021–1003023，选环境后公开。愿力使用独立的九人档目录，其他两条使用十人档。按 `GridFightTraitLayer`、`GridFightTraitEffectLayerPa` 和 [4.8 图鉴](https://wiki.biligame.com/sr/货币战争/羁绊/幻月游戏)将强度和速度计入战斗成员的 `trait_bonuses`，战斗可从 `roster.moon_game` 继续读取绯英的技能条件和十人唱名参数。

| 路线 | 实际操作与结算 |
| --- | --- |
| 愿力 | 3、5、7、9 人每次最终战果给 3、10、20、60 点，完胜翻倍。羁绊成员强度加 20%、40%、100%、300%。绯英上阵时按一至四星另加 1、2、4、6 点，暂按个人部分独立于档位和翻倍。补给和茶歇不计。|
| 经验 | 从 1-1 首次入场开始，3、5、7、10 人每次正式进入节点加 1、2、4、12 经验。成员强度增加 10%、20%、60%、200%，再按商店每级增加 2%、4%、8%、16%。首次十人升至 11 级并发 99 金币，费用概率沿用[稀有度表](operations-audit.md#商店概率的三处差异)，暂按保留投资的等级上限，降档再达标不重发。|
| 唱名 | 3 人给当前最强者 30% 强度。5 人时可用 `OpenSpotlight(SpotlightMode::Moon)` 打开 350111 的额外光环，按常规二选一选定场上目标。7 人给持有效光环的成员另加 100% 强度和 50% 速度。10 人通过 `astral_parameters()` 给出 1100302304 的额外战斗参数，星神行为由战斗端执行。|

**愿力结算**暂按战果确认时的参战阵容计点。绯英触发替罪羊时，先计入羁绊和个人愿力，再出售原卡。出售后的阵容用于下一次入场。实际先后顺序待核。

愿力按 `GridFightTraitBonus` 的 18、48、80、120、160、210、270、420、660、900 累计过档。旧模拟逐级扣整列需 2,886 点，超过 23 个节点全按九人完胜算的 2,760 点，与[实战能领最高档](https://www.miyoushe.com/zzz/article/79618987)有出入。暂取累计门槛，`WishProgress` 展示当前级内的余量和所需增量。以零起点九人完胜一次，升至五级并取得一白三蓝，额外溢出继续累计。

奖励沿 23161–23170 → 123151–123160 → 23151–23160 发放，开矿时分别入账。六级引用的 21060 按[整局记录](../../game-data/match.md#愿力等级与奖励)发两本五费聘用书。七级按 4.8 的 233、247、212 发 1 次光环重选、8 次免费光环刷新和一枚随机星徽，手写表仅记星徽。资料仓库 `203d7c8` 的 `currency-wars-crystal-rewards.md` 同样记录 123156 为三项组合，客户端 `GridFightCombinationBonus` 分别列 10000、80000、10000，到账情况待实测。随机角色和星徽先按开局池抽定，阿哈统一用本局同一角色编号。最终门槛和奖励内容待逐档实测。

**唱名额外光环**据[玩家实战记录](https://note.com/dowaoshark/n/n3902e4497501)，允许选择其他羁绊成员，低于五人暂时停用，回到五人自动恢复。保留绑定角色、进度和重选后的槽位，停用期间暂不计难度。同名覆盖按实际选择顺序计算。

五人资格暂按移除额外槽后的人数判断。先恢复在场原卡被覆盖的贡献，再按各羁绊的试算人数重算三月兔的星徽。同名召唤物不继承原卡的光环。这样「救世主」不会反复暂停自己，「命定主角」也不能靠自己的双倍贡献维持额外槽。实际战斗档位仍按当前生效的羁绊计算。

- 「闭关」到期后仍占位，继续覆盖早先选中的光环。试算撤去该槽时，才计入原光环能恢复的贡献。
- 原光环为「共生战衣」时，恢复战衣会退回实装。试算时排除仅由这些星徽提供的人数，保留其他来源。若额外槽本身是战衣，恢复后退徽导致不足五人，就在同一步暂停，已退装备保留在部品栏。
- 进入下一节点前先核对资格，暂停的「自我拷贝」不会发牌。上述组合的实战时点待核。

最强者暂按星级、费用、普通装备及光环权重选取，同分按场格顺序。最强者同时持有光环时暂叠加两项加成。上述估值见[计算与测试](../../../core/run/src/traits/moon_game.rs)。

## 剧本与今日菜单

4.8.0 `dde48a738` 的 `GridFightTraitEquipTemplate` 为星核猎手和黄金大饭店各提供 20 套模板。[整局入口](../../../core/run/src/items/templates.rs)确认环境后各抽一套，按表内顺序和权重 2800、1375 分别抽取总区间。备战从 `observe().run.traits.equipment` 读出两张清单、对应实例号、档位和菜品进度，战斗读 `roster.trait_equipment`。分叉、重选主角和重开战斗保留同一套模板。

- [星核猎手各档](https://wiki.biligame.com/sr/货币战争/羁绊/星核猎手)与 `GridFightTraitEffectLayerPa` 一致。二、三、五人档分别开放前 1、2、3 件，七人档把发放的三件升为对应特权版。只对已经解锁的名称检查同名件，其他来源的同名进阶件和特权件也计入。按 `GridFight_EquipType_Attack` 和 `GridFightTraitEquipEffect`，二、三人档攻击型给穿戴者 20% 增伤，辅助型给全队 8%。五人档变为 30% 和 12%，七人档为 60% 和 24%。猎手本人穿戴时贡献翻倍。战斗名单已合并这些常驻数值，银狼等按件计数的效果可调用 `is_script`。
- 饭店二、三人档依次发第一、二件改件，四人档强化菜品。星级取当前场上成员的实际星级之和。红薯正常有三口，入奖励节点先重置。装备时每次正式入场给 2 经验、回复 2 生命，四人档改为各 4 且不消耗次数。苏乐达的携带者为一、二费时，每次正式入场有 50% 概率给一张本人一星卡。红烧狮子头的持久生命基于最后一次有效战报，每次加 5，四人档连同已有积累一起翻倍。其余战斗内菜品效果按改件编号和饭店星级解析。
- `GridFightTraitEffect` 的发放类型为 `TempEquipFromTemplate`。暂按整次换位结束后的档位增减临时件，七人掉档时还原原件。临时件允许穿脱，禁止出售、永久赋权、拆料和融合，有临时剧本件的目标暂不接受冶金炉。自己的同名件保留。红薯次数和狮子头成长按本局菜单保存，换人不重置。掉档、临时件限制和菜品具体顺序待实测。[回归用例](../../../core/run/src/items/templates/tests.rs)覆盖所有 40 套模板。

## 连击地格

4.8.0 `GridFightTraitSPBattleArea` 的 200402 使用场格号 1 和 5，对应 `Position::Field(0)` 和 `Position::Field(4)`。按 `GridFightTraitRemark` 和 `GridFightTraitMazebuff` 120040201–120040204 取下表。与[连击图鉴](https://wiki.biligame.com/sr/货币战争/羁绊/连击)的前后台效果一致。

| 人数 | 站格角色普攻和战技增伤 | 施放后增加的连击率 | 消耗连击率取得的额外回合追加真实伤害 |
| --- | --- | --- | --- |
| 2 | 15% | 10% | 0% |
| 4 | 30% | 20% | 30% |
| 6 | 45% | 30% | 60% |
| 8 | 60% | 40% | 90% |

连击成员站格时，第一项增伤翻倍。成员的幸运一击率来自羁绊本身，与站位无关。4 人起每名站格角色首次普攻或战技必定连击。额外回合不增加连击率。战斗端按[交接说明](battle-handoff.md)执行场内触发。

## 开拓商店

2026-12-29 按 4.8.0 `dde48a738` 与 S2 玩家实战资料核对。[货架](../../../core/run/src/traits/trailblaze/shelf.rs)只在开店时公开。使用 `observe().run.shop.train` 的 `offers` 按展示顺序查看价格，向 `BuyTrailblaze(i)` 传对应条目的第一个值。成交后用下一步观测选择商品。关店和进入新节点都保留未售商品。重新开店会替换缺货角色。羁绊降档时暂时隐藏高档商品，回到原档后恢复，防止换人免费重抽。

| 规则 | 依据与实现 |
| --- | --- |
| 开店和收入 | [开拓银轨图鉴](https://wiki.biligame.com/sr/货币战争/羁绊/开拓银轨)与 `GridFightTraitEffectLayerPa` 一致。2、4、6、8、10 人档每场战斗后依次给 20、45、75、125、225 开拓力。6 人起有改件，10 人开放列车进化 |
| 启动与升级 | 初始列车 101 随羁绊启动，201 和 301 依次在普通货架以 10 开拓力出售。按 4.8 的 `FatherGoodID`，十人档且列车为 301 时，`offers` 单独显示 400，提交 `BuyTrailblaze(i)` 花 0 进化，恢复原货架。暂按领取前降档暂停供应，领取后永久保留。十人档跳过前置升级的情况待验证 |
| 列车强化 | 光轨 203、燃料 204、加速 205 任意顺序共用 40、80、120 三档价格。与改件、列车等级分别计价。`enhancement_price` 显示下一次价格，售罄后为 `None` |
| 货架和补货 | `GridFightTraitConstValueS2` 给出 4 格与初始列车 101。`GridFightTrailblazeGoods` 的 999「全部刷新」售价 1。参照 [dowao 的 4.7 实战记录](https://note.com/dowaoshark/n/n3902e4497501)，它占一格，购买后四格重抽。普通商品成交后按当前羁绊补同一格。角色、属性和改件可再次出现。两人档可买开拓者，四人档可买姬子·启行 |
| 价格和库存 | 一至五费角色依次花 15、35、50、75、100 开拓力。看货不消耗角色库存，购买后扣库并自动合成。改件起价 100，每买一件全类涨 60，已上架的其他改件同步涨价。刷新、买人和升级均计入累计消费，独立于金币商店刷新次数 |
| 专属改件 | 353201、353202 限帕姆王，353203–353206 要求开拓银轨成员。通过星徽加入后可以安装。失去成员资格时暂按[原件退回部品栏](../../../core/run/src/items/implant.rs)处理。若还有其他来源提供开拓银轨，角色保留改件。上场成员少于两人时仍按个人资格判断 |
| 帕姆王 | `GridFightRoleGlobalModifier` 的 604202 和 4.8 中文成就均指向累计消费 500。首次达到或越过门槛发一张一星，普通商店解锁，开拓商店可在六人档起刷出。卖掉、下场和再次点亮羁绊保留解锁。杨叔等直接授予角色的奖励沿用各自选池 |
| 投影仪 | `GridFightConsumables` 的 350112、350113、350114 分别限一费、至多三费、任意费用的开拓银轨角色。已支持三种道具。商品表只列后两种，一费版仅在明确授予时可用 |

帕姆王的 353202 在战前临时升级首件进阶装备。按 4.8 `GridFightEquipment` 的说明，骰子在每个节点填充装备。当前实现先保留本节点掷出的两件装备，再把首件骰子 35030404 临时升级为 35040404，直接重开沿用这组装备。光环「纳米改件」100201 则在填充战斗装备前升档，按升档后的骰子另抽本场装备，保留原骰子的节点结果。两种升档与骰子叠加时的实际抽取顺序待实测。

本地图鉴 `8f992be` 的 44 项清单写着无法刷新。4.8 的 999 和玩家记录均指向一种随机出现的商品。整局只在刷出该商品时提供整组刷新操作。暂定每次补位时，同屏商品互异，刷新商品与其余可选商品合计权重约 1 比 4，其余商品等权。两种开拓力包和各列车升级每局各限一次。

**新货按当前档位试算。** 两人档补 I 级属性，四人档补 I、II 级，六人及以上补 II、III 级。六人及以上且已领列车 IV 时，新货中的属性限 IV 级、角色限四至五费、投影仪限完美、开拓力包限 60。幸运一击率 IV、幸运一击伤害 IV 仍按配置卖 50。以上条件只约束补货，原来屏上的低级商品仍可购买。录像可确认部分组合，完整候选、降档保留、权重、限购和涨价上限待 4.8 实机复核。

S2 录像中可复核的购买过程如下。

- [1-3 首次采购](https://www.bilibili.com/video/BV1XPyszQEuA/?t=156)直接展示四格，买下星期日后第三格补入列车 II，购买时余额从 15 减至 5。后续[买光轨](https://www.bilibili.com/video/BV1XPyszQEuA/?t=284)花 40，[再买强化](https://www.bilibili.com/video/BV1XPyszQEuA/?t=473)花 80，累计消费从 100 增至 180。[2-4 的第三件强化](https://www.bilibili.com/video/BV1XPyszQEuA/?t=1090)标价 120。
- [十人档领取列车 IV](https://www.bilibili.com/video/BV1N21Rz8EwT/?t=15)时单独出现 0 开拓力商品，余额保持 2273，领取后原四格含全部刷新、瓦尔特和两件 II 级属性。
- [2-1 最后一屏](https://www.bilibili.com/video/BV1XPyszQEuA/?t=808)与 [2-2 首屏](https://www.bilibili.com/video/BV1XPyszQEuA/?t=919)均为后台强度 I、后台强度 II、开拓者、速度增幅 II，累计消费 379。花 50 购买开拓者后，第三格补入售价 1 的开拓力包，购买后余额从 26 增至 55，累计从 429 增至 430。
- [2-4 购买幸运一击率 II](https://www.bilibili.com/video/BV1XPyszQEuA/?t=1086) 花 30，余额从 65 降至 35，累计消费从 475 跨过 500。帕姆王进入备战席，货架只替换第三格。
- [连续采购录像](https://www.bilibili.com/video/BV1N21Rz8EwT/?t=36)中两件改件同价 160。买下第一格后，余额从 2072 变为 1912，第二格改件原位涨至 220。[另一局同屏改件](https://www.bilibili.com/video/BV1MHs56QEPn/?t=6)也同价 220。[四件同价 220](https://www.bilibili.com/video/BV1XPyszQEuA/?t=3486)的画面中，买走第三格后，[其余三件都变为 280](https://www.bilibili.com/video/BV1XPyszQEuA/?t=3499)。
- [四人档刷新](https://www.bilibili.com/video/BV1XPyszQEuA/?t=477)后有 I、II 级属性。[六人档](https://www.bilibili.com/video/BV1XPyszQEuA/?t=1422)已有 III 级和改件。[八人档买下改件](https://www.bilibili.com/video/BV1XPyszQEuA/?t=2474)补入速度增幅 III，[随后刷新](https://www.bilibili.com/video/BV1XPyszQEuA/?t=2684)能见到两件 II 级和星期日。[进化后连续刷新](https://www.bilibili.com/video/BV1N21Rz8EwT/?t=29)的样本只见 IV 级属性。

[单元测试](../../../core/run/src/traits/trailblaze/tests.rs)覆盖相同角色连续补货、改件涨价、解锁门槛、库存，以及卸下开拓星徽前后签发的速度与光轨上限。[逐件购买测试](../../../core/run/src/traits/trailblaze/tests/catalog.rs)枚举首格，核对 7 名角色、22 项属性、6 件改件、2 种投影仪、2 次列车升级、3 种强化、2 种开拓力包和全部刷新各自的价格、支付失败与成交补货，另测免费进化与降档。[整局操作测试](../../../core/run/tests/simulation/preparation.rs)覆盖开关、购买、投影仪、分叉与回放。
