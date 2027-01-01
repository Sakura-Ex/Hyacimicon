# 投资策略

S2 的 298 项策略按 4.8.0 赛季表顺序注册。[投资环境](environment.md)决定开局条件。每个节点先结算已有的入场效果，再选择投资，最后自动刷新商店。追加选择共用本次入场。用 [`run.investments()`](../../../core/run/src/route/investment.rs) 按获得顺序查看已选策略。

[战斗输入](README.md#按运营场格组装战斗)把投资提供的全队和个人常驻效果合入每名角色的 `bonuses`。入战、进度、命中和羁绊触发使用 `input.rules`。临时星级与装备直接读取本场成员的 `stars`、`equipment`，战斗结束后原卡和原装备仍保留。

## 品质与敌人难度

1-3、2-2、3-2 的常规选择按所选品质累计敌人难度。白银为零，黄金和棱彩在 A1–A6 分别加 1、2，在 A7–A8 分别加 3、6。A0 保持原难度。追加三选一、联席决策和策略大师的额外轮次不增加这项难度。回放时传入实际策略或所选品质，单独调用 `complete_investment` 跳过选择时没有品质记录。

「远见」立即给一项随机黄金投资和 15 金币。之后每个投资节点直接发一项随机棱彩投资，含环境新增的节点，均不增加品质难度。其他策略追加的选择仍按原品质和次数展示。

## 选择与刷新

1. 用 `Decision::NeedInvestments` 读取位面、品质要求和固定刷新次数。回放时用 `InvestmentId::from_id` 解析已揭晓的编号。模拟抽取时用 `run.investment_candidates(plane, quality)` 列出可领取项，再按[候选池权重](choices-and-effects.md#候选池试抽)抽取。
2. 按实际刷新方式提交三格选项。表中的 `Offer` 和 `Reroll` 分别放入 `Action::Offer` 和 `Action::Reroll`，均从 `run_core::route::session` 导入。替换成功后才扣次数。
3. 用 `Action::Choose(index)` 选择一格，下标从 0 开始。需要先整理局面时，用 `ReturnToPreparation` 暂存选择，用 `ReturnToSelection` 返回原候选。

| 刷新方式 | 提交候选 | 替换候选 |
| --- | --- | --- |
| 整组 | `Offer::Investments` 传三格和可用次数 | `Reroll::Investments` 一次换三格 |
| 逐格 | `Offer::InvestmentSlots` 传三格和每格基础次数 | `Reroll::InvestmentSlot { index, replacement }` 只换指定格，按当前品质和伙伴升档规则校验 |

追加选择及「银·金·彩」使用逐格入口。已知最终候选和所选格时，也可直接调用 [`MatchSession::take_investment(options, choice, below)`](../../../core/run/src/route/session.rs)。

「投资升级」在下一轮逐格提升品质，棱彩封顶。固定品质从 `investment_requirements()` 读取，普通轮给 `draw_investments` 传入原始品质。刷新沿用本轮结果，选定后消耗一次提升。

「片场解散」撤下全部当前光环和对应难度，保留历史。每撤下一枚就获得一次通用重选，和「换角开演」共用 `run.spotlights().extra_changes()`。第二位面优先用账号解锁的重选。

用 `run.spotlights().vacancies()` 查询已解锁的空位。`SpotlightMode::Recast` 补空位，`SpotlightMode::Reselect(handle)` 更换指定光环。两种操作都在成功打开时消耗一次重选，放弃时保留原光环或空位。

「独家代言」会接着显示 `Decision::Endorsement`。用 `Action::Choose(index)` 领取一件进阶装备，之后获得它的任一简易材料时改发该成品。回放可用 `route.endorsement_options()` 和 `MatchSession::take_endorsement`。

「刷新连锁」在成功刷新光环后增加商店免费刷新次数。光环本轮自带的免费次数用完后，才消耗跨轮保留的 `run.spotlights().free_refreshes()`。

## 读取效果

- [即时奖励](../../../core/run/src/transaction/grant.rs)在选择成功时结算。角色按普通招募规则入队和升星。收到 `InvestmentCrystal` 或 `Loot` 时，用 `Action::Drop` 补充晶矿内容，开矿后领取。
- [持续效果](../../../core/run/src/effect/source.rs)通过 `run.effects().records()` 查看来源和启用状态。用 `run.effects().status(handle)` 区分生效、手动暂停、同目标覆盖、到期和撤销。用 `set_effect_active(handle, active)` 暂停或恢复指定来源。覆盖解除后恢复覆盖前的状态，暂停中的计数仍保留。到期或撤销后无法手动重新启用。已发放的资源和单独排程的奖励按原规则结算。
- 开战时从 `BattleStart.investment` 读取队伍加成，从 `BattleMember.investment` 读取含临时星级的个人加成。备战时用 [`member_investment_bonuses(unit)`](../../../core/run/src/effect/member.rs) 查看在场成员的个人加成。

[战斗规则](../../../core/rules/src/investment.rs)提供入战幸运一击伤害 `lucky_damage_on_entry`、消灭敌人回能 `energy_on_kill`、榜首追加真伤 `leader_true_damage` 和逐箭选敌 `wind_volley`。战斗端按事件传入当前数值。用 `next_speed_boost` 选取下一名获得速度与幸运一击率的角色，`damage_with_reduction` 和 `damage_after_lucky_dodge` 分别计算伤害增幅和闪避结算后的伤害。

波次开始用 `hammer_strike` 按当前生命选取「定点爆破」的目标。小队成员攻击后用 `should_execute` 检查「爆仓」，目标生命须低于 16%。[收割者](spotlights.md)仅在携带者攻击后用 `BattleSpotlight::executes` 检查 12% 门槛。两者都要求目标仍存活且严格低于门槛。

用 `effective_reduction` 合并全队、个人和其他减伤，各来源的受伤倍率相乘。两件各减伤 4% 的装备合计减伤 7.84%。

## 常见组合

| 策略 | 运营效果 |
| --- | --- |
| 终身雇佣 | 按参战实例锁定，仍可场内换位和升星。每次进入新节点，小队生命增幅和前后台强度各增加 5% |
| 再议一次 | 拿到简易武装箱后，黄金版等 5 个新节点，棱彩版等 4 个。到期追加一次同品质选择，三格均无法刷新 |
| 分批扩招 | 立即招募三名四费角色。两次入场后、每次进入首领节点时各再招募三名。两批可以同时到账 |
| 超额幸运 | 全队幸运一击率增加 12%。战斗中用 `excess_lucky_damage` 传入当前总幸运一击率，结果与入战加成相加 |
| 扩张的代价 | 增加两个人口和两个后台格。战斗内独立减伤 4%，战败扣血翻倍 |
| 人脉进阶 | `network_progress()` 显示当前阵营与流派羁绊数和下档门槛。首档要求两个，每场最多进一档，下一档多要求一个 |
| 奇美成长记、全速开拓 | 每次升级先存奇美能量和金币，进入新节点再结算招聘。开拓力在选择时和后续位面开始时发放，未激活羁绊时保留 |
| 幻月集结 | 从七名成员中先给三名，进入三个新节点后给余下四名和简易武装箱 |
| 舰装焕新、终结加演、伙伴总动员、愈挫愈烈 | 舰队在战前抽取临时装备，重开保留。能量、召唤、反击王和列车的投资加成从 `InvestmentBonuses.traits` 读取 |
| 人才大礼包 | 按位面从总价 12、18、26 金币的礼包中抽一套。二星按三张、三星按九张计算，每档至少有一个对应的三、四、五费角色 |
| 新人报到、中坚接力 | 新人报到每次战斗结算后先以各 50% 的概率选一费或二费，再从对应费用的角色中等权招募一名。中坚接力立即给一个三费角色，之后每次进入节点再给一个 |
| 乱成一锅粥、公司人才流动 | 入场时分别变换备战席左六格、右三格的角色，保留费用和星级。空位、箱子和闭关角色保留原位。每次变换后统一升星 |
| 星星相印 | 每次合成三星给 5 金币，连续升到四星时也会结算途中的三星 |
| 星徽套组 | 黄金套组发放说明里的星徽和对应羁绊成员。棱彩套组再给指定的进阶装备 |
| 孪生姵姵 | 有佩佩时才进入候选。复制位置最靠前的佩佩及其当前装备，之后两只佩佩独立计算[星徽](preparation.md#装备与星徽) |
| 星变、超光速提拔 | 优先抽不同的一费角色。与[主角光环](spotlights.md)的提拔取较高星级，额外强度相加。用 `BattleStart.temporary_stars` 查看本场名单。重开沿用名单，结算后原卡保持原星级 |
| 万箭齐发、后勤超响应、三五成群 | 按战斗名单的实际星数和人数计算，排除佩佩和叽米。后台达 5 人时「三五成群」取 30% 速度和 65% 前后台强度 |
| 星魂升华 | 前台角色星魂提高 1 阶，用 `BattleMember.investment.effective_eidolon(owned)` 计算本场星魂，最高 6 阶 |
| 野蛮成长 | 开战时前后台各随机选两人，人数不足时全选。个人加成按前后台分别记录 |
| 佩佩驾到 | 佩佩带 3 枚不同的随机星徽登场，另获 8 金币 |
| 佩佩客串 | 每次完美通关战斗，随机给一只有空栏的佩佩穿一件进阶装备。再进入 5 个节点后，全部佩佩离场，装备回部品栏 |
| 多元化团队 | 保留实际羁绊人数，最高激活 4 人档。需要 5 人起步的羁绊无法激活 |
| 客制化服务、入职礼包 | 按角色当前前后台位置取推荐装备。礼包给已穿两件装备的角色补一件，全队最多补四件，战后撤回 |
| 全都要、打捞人才库 | 「全都要」整局少两组补给，银领齐下一屏，金领齐下两屏，彩领齐后续每一屏。用 `run.effects().remaining_full_supplies()` 查看剩余次数。同时有「打捞人才库」时每组仍只领一次 |
| 分解万物 | 已有和新获得的进阶、特权装备分别变成对应分解液。每件穿戴的分解液独立提供减伤。用 `BattleRoster.dissolution` 的 `extra_damage` 查询额外段数及每段伤害 |
| 融合召唤、脱颖而出 | 穿戴两件同款进阶装备会永久合成一件特权装备，保留同款限穿规则。脱颖而出在入职礼包补装后抽取，三件装满才临时升级一件，重开沿用结果 |
| 二极管、免费升舱 | 用 `EncounterPool::pairs_for` 查询本局候选。二极管固定展示 1 和 3，解锁风险对冲后展示 1 和 4。战斗读取 `encounter_difficulty`，掉落按 `encounter_reward_level` 取档，最高 5 档 |
| 被动收入 | 正式入场时按备战席最左侧角色的实际费用给经验。4.8 S2 阿哈三种形态依次给 4、5、7 经验，沿用玩家确认的实际费用规则。见[三形态回归用例](../../../core/run/src/route/investment/tests/economy.rs) |
| 免战牌 | 立即给 30 经验，下两次普通战斗在备战后用 `SkipBattle` 跳过。入场效果与节点倒计时照常推进，连胜保持，跳过的战斗没有收益 |
| 着眼当下 | 一至五费各有一次机会。首次买到该费用的角色时升至至少二星，之后商店不再刷出该角色 |
| 武器批发商、搜打撤 | 下一个首领节点结束时，前者给每种简易装备一件。后者在通关时按场上和备战席实际售价之和给金币，角色继续保留 |
| 不等价交换 | 金币变成交换前的生命，生命按原金币数计算，最低 1 点，最高为当前生命上限 |
| 环保大使叽米 | 叽米带 3 件金垃圾袋登场，部品栏再获得 6 件。首次获得时共计 468 金币 |
| 金币大使叽米 | 叽米空装登场。选中时获得 200 金币，以后每次正式入场再获 200 金币 |
| 星徽大使叽米 | 随机选一种星徽，发放同款 9 枚。叽米带 3 件固定的财富宝钻登场 |
| 财富就是力量 | 每件穿戴的财富宝钻增加 30% 前后台强度和 20% 速度增幅。所有来源按件线性相加，两件合计为 60% 和 40%。卸下后，部品栏里的宝钻仍提供人口 |
| 控制规模 | 获得 1 件财富宝钻和 32 金币。等级上限变为 7，超出时立即降级。开战前处理[超员](preparation.md#上阵与人口) |
| 藏一手 | 每局可触发一次，在普通战斗保险之前结算 |

## 添加策略

按品质在[白银](../../../core/run/src/route/investment/silver.rs)、[黄金](../../../core/run/src/route/investment/gold.rs)或[棱彩](../../../core/run/src/route/investment/prismatic.rs)中声明效果。不同品质复用的组合放在[共用定义](../../../core/run/src/route/investment/shared.rs)。编号、品质、位面限制和参数由 [codegen 生成](../../../core/run/src/route/investment/generated_investment.rs)。生成时逐行核对赛季表与注册表，缺项或顺序不符会报错。

[选择入口](../../../core/run/src/route/investment/selection.rs)按编号读取声明。[效果绑定](../../../core/run/src/effect/bind.rs)分别登记修正、替换和触发条件。需要跨节点计数时，在[变量表](../../../core/run/src/effect/variables.rs)中按来源声明初值。只在本次备战或指定节点生效的规则使用[期限](../../../core/run/src/effect/timed.rs)。
