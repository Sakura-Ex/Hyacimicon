# 角色开发与进度

[单场战斗](README.md)支持直接编写动作和效果，也支持按角色定义组装阵容。从空阵容开始时，用 [`UnitDefinition`](../../../core/battle/src/content/assembly/units.rs) 提供每位队员的面板、角色配置、光锥和遗器套装，调用 `scene.install_units(&units, team, catalog)?`。下文的 `CharacterBuild` 流程适用于已有手写队员的场景。用 `CharacterBuild::new(UnitId(i), character_id)` 绑定第 i 位队员。角色回调从 `setup.owner()` 获取实例号，动作与修饰器仍按名称声明。

## 选择角色和站位

1. 用 `character_registration(id)` 查询实际形态。用 `character_forms(base_id)` 列出同一角色的可用形态。飞霄的本体编号是 `1220`，货币战争形态是 `122002`。丹恒·腾荒和帕姆王当前只有玩法入口。
2. 给每位队员提供唯一的实例 ID 和一份角色配置。传入星魂加级前的技能等级。省略初始能量时沿用已有面板或试用值，`Some(0.)` 表示明确从零开始。飞霄和黄泉把选定的初值分别用于飞黄和残梦，随后关闭普通能量回复。
3. 调用 `scene.install_lineup(&builds, team)?`。按阵容下标安装装备时用 `install_lineup_with_equipment`，回调接收场景副本和队员下标。合成场景中保留陪练现有动作时用 `install_lineup_with_fixed_allies`。组装失败会保留原场景，比较不同阵容时从未组装的模板分别开始。
4. 将组装出的场景和种子交给 `battle_core::engine::simulate` 或 `BattleSession`。胜负、资源和触发顺序可参考[混编测试](../../../core/battle/tests/currency_wars/lineup.rs)和[安装冲突测试](../../../core/battle/tests/currency_wars/installation.rs)。

苏乐达升星与整队安装都优先采用显式场格，其次采用已有玩法面板，缺省时取角色注册表的默认排。只有前台技能的玩法角色在后台保留身份和面板，用于羁绊计数，战果中标记为 `absent`。翡翠、不死途和寒鸦的后台形态放到前台时使用本体技能。运营上阵时，同一角色定义在前后台合计最多一人。前台白厄按其他前台队员的角色编号与星级获得临时薪火。队友保留原位、行动、装备与联动，白厄施放终结技时才按变身规则暂离。手写场景出现两名前台白厄，或多名角色争用盗火行者的挑战进度时，组装失败。组装器按参战队员的阵容下标取装备。双龙吟的腾荒由调用方安排上阵，龙灵在战斗中召唤。

整队安装阿格莱雅时，启用玩法面板会为本体衣匠补齐面板。已有独立面板的忆灵保留原配置。

衣匠的入场速度取阿格莱雅入场面板的 35%。主人有速度白值时，衣匠按同一比例继承白值，显式指定的衣匠白值优先。召唤沿用这份面板，队伍加速按各自白值生效一次。[阿格莱雅攻略](https://www.miyoushe.com/sr/article/61763042)和[日文机制分析](https://mazimenigame.com/hsr-aglaea/)提供本体取值依据。[后台爻光二魂](https://wiki.biligame.com/sr/货币战争/爻光)的 12% 加速用于[混编回归](../../../core/battle/tests/currency_wars/aglaea.rs)，4.7 实机混编时的具体数值仍待核对。

团队百分比加速优先使用调用方提供的 `base_speed`。角色安装完成后，缺少白值的参战队员沿用自身正数速度。停用自然回合的零速队员可以省略白值。显式白值须为正数。

后台寒鸦在开场时按基本区速度记录后台倍率。组装时让速度快照等到同一事件的队伍加速都生效，寒鸦的三魂、五魂增伤仍按原顺序生效。复活沿用已有的 `hanya.back.stage` 快照，仅在状态缺失时补建，避免将二魂的临时加速计入常驻倍率。寒鸦二魂缺省时按角色白值 110 计算，星级和后台倍率各应用一次。计算依据见[速度增幅说明](https://wiki.biligame.com/sr/货币战争/伤害乘区)与[4.7 寒鸦攻略](https://www.miyoushe.com/planet/article/79522204)。[混编与二魂测试](../../../core/battle/tests/currency_wars/hanya.rs)使用合成面板，寒鸦与风堇的组合仍待实机核对。

## 本体与货币战争形态

同一角色的本体和货币战争形态分别注册，沿用同一个 `battle-core`。本体技能按命途放进 [`characters`](../../../core/battle/src/content/characters.rs)。玩法替换与专属形态放进 [`currency_wars/characters`](../../../core/battle/src/content/currency_wars/characters.rs)，有对应命途的角色沿用本体的目录名。注册表用 `id` 选择入口，用 `base_id` 关联同一角色。

| 变化 | 写法 | 例子 |
| --- | --- | --- |
| 技能完全相同 | 玩法入口处理面板和羁绊后调用本体安装函数 | [风堇前台](../../../core/battle/src/content/currency_wars/characters/remembrance/hyacine.rs) |
| 范围、数值或时机改变 | 在玩法入口指定具体参数或触发条件 | [爻光](../../../core/battle/src/content/currency_wars/characters/elation/yao_guang.rs)和[砂金](../../../core/battle/src/content/currency_wars/characters/preservation/aventurine.rs) |
| 部分动作增加效果 | 先构造本体动作，补上玩法效果后统一安装一次 | [飞霄](../../../core/battle/src/content/currency_wars/characters/hunt/feixiao.rs)按施放时的战勋计算段数、扩散和倍率 |
| 整招替换 | 玩法侧构造独立动作，复用本体提供的治疗、驱散等效果 | [罗刹后台](../../../core/battle/src/content/currency_wars/characters/abundance/luocha.rs) |

本体用 `CharacterSetup` 登记动作、资源与监听。队友技能和忆灵全部登记后，`after_install` 按登记顺序完成联动。开场或复活时，队伍加速用 `add_speed_aura` 登记，依赖这些加速的速度快照用 `add_speed_snapshot` 单独登记。其他监听保持声明顺序。战斗运行时从场景读取动作和规则，技能生效条件按当时的状态求值。

角色声明动作的解锁条件和自动施放偏好。[内置自动战斗](../../../core/battle/src/engine/automatic.rs)从合法操作中选招。以飞霄为例，[玩法技能表](https://wiki.biligame.com/sr/货币战争/飞霄)与[日文技能说明](https://wikiwiki.jp/star-rail/飛霄)列出了破韧前后的倍率差异。模拟器沿用原有偏好，在每段开始前根据当前韧性选择动作。实机自动战斗在特殊状态下的选择仍待核对。

爻光二魂的结界加速需要本人存活。[复活回归](../../../core/battle/tests/currency_wars/yao_guang.rs)检查她即时复活后，队友按恢复的速度走完剩余行动距离。

[形态注册测试](../../../core/battle/tests/characters/registration.rs)检查编号、角色关联和技能复用。飞霄的[本体回归](../../../core/battle/tests/characters/hunt/feixiao.rs)验证飞黄、天赋、连击和分段选择，[玩法回归](../../../core/battle/tests/currency_wars/feixiao.rs)验证战勋、星级赠送、扩散及连续施放。两组通过[同一套场景工具](../../../core/battle/tests/support/lineup.rs)选招和核对战果。

### 按图鉴核对自动战斗

按图鉴编号分别核对本体、前台和后台。先查 [4.8 角色星级表](https://github.com/DimbreathBot/TurnBasedGameData/blob/1d1c113d09a6087123687227eb37ebff699fff5f/ExcelOutput/GridFightRoleStar.json) 的 `AIPath` 和 `BEID`。前台结合本体的 `SkillMap` 核对赛季覆盖，后台按 [战斗事件表](https://github.com/DimbreathBot/TurnBasedGameData/blob/1d1c113d09a6087123687227eb37ebff699fff5f/ExcelOutput/GridFightBackBEData.json) 找到 `SkillList`。逐招分开检查预检、正式评分、主目标和终结技顺序。角色组装时登记已有评分规则，模拟时按当前战况求值。

图鉴 001 至 055 使用自动战斗分支的选招和评分。056 至 061 按 4.8.0 的技能配置手写登记到相同入口。下表以最初三位角色为例。[自动战斗核对记录](automatic.md)列出 4.8 配置出处、首次决策差异、输入要求和实机待确认项。

| 图鉴与配置 | 已接入 | 回归场景 |
| --- | --- | --- |
| [001 星神★阿哈](https://github.com/DimbreathBot/TurnBasedGameData/blob/1d1c113d09a6087123687227eb37ebff699fff5f/Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Nihilux_10_ComplexSkillAI.json) | 本体和三个费阶共用普攻评分、首次指定、刷新留点、令使加权抽选与开场终结技等待 | [选敌、选人、战技点边界、严格回放和手动指定](../../../core/battle/tests/currency_wars/aha.rs) |
| [002 翡翠](https://github.com/DimbreathBot/TurnBasedGameData/blob/1d1c113d09a6087123687227eb37ebff699fff5f/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Jade_00_Config.json) | 前台按契约与战技点选招，前后台共用收债人评分和随机加分，终结技按 `DamageBeforeHeal` 插入 | [近分、改签、留点、手动指定和终结技排序](../../../core/battle/tests/currency_wars/jade.rs) |
| [003 阿格莱雅](https://github.com/DimbreathBot/TurnBasedGameData/blob/1d1c113d09a6087123687227eb37ebff699fff5f/Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Aglaea_00_ComplexSkillAI.json) | 本体和前台按衣匠状态比较召唤、治疗与普攻，强化普攻和衣匠分别计算金线标记，终结技按 `DamageAfterHeal` 插入 | [治疗临界值、标记和空位重选、手动分支](../../../core/battle/tests/currency_wars/aglaea.rs) |

终结技排序方向沿用场景配置。同档跨角色的先后顺序见[待实机确认](automatic.md#同档终结技实测)。

## 开场与插入能力

[优先级接入清单](priority-checklist.md)按图鉴列出角色的登记位置和待核对项。每波开场沿用已登记的档位。实际执行者决定回合计时，敌方行动和轮次分别暂停。罗刹按事件记录急救候选，符玄按排名绑定患者。角色技能通过专用插入效果完成结界和救援。

## 光锥输入

通过 `UnitDefinition.light_cone` 传入可选的 [LightConeBuild](../../../core/battle/src/content/assembly/light_cone.rs)。编号使用非零的 `LightConeId`，叠影等级范围为 1 至 5。调用方提供静态面板，并在 [`UnitCatalog.light_cones`](../../../core/battle/src/content/assembly/units.rs) 中为每个使用的光锥编号提供一条 `LightConeRule`。前台按实际命途匹配，后台匹配 `LightConeTarget::Back`。匹配成功后，安装函数通过 [`UnitSetup`](../../../core/battle/src/content/assembly/unit_setup.rs) 登记被动效果。参见[装配回归用例](../../../core/battle/tests/units.rs)。

## 运行时身份与性能

新增角色、迁移旧角色和定期清理时，沿安装入口、事件回调、逐段逐目标结算和自动选招检查以下约定。

- 安装时用可读名称声明技能和修饰器。提前登记已知的效果、条件、动作请求与修饰器引用，由[引擎统一绑定](../../../core/battle/src/engine/declarations.rs)。运行时按当前状态求值、选人和抽取随机数。固定的嵌套效果和列表尽量复用，简单的栈上单项效果可就地构造。
- 战斗实例使用 `UnitId`。图鉴编号、展示名、阵容下标和硬编码动作下标都不能代替实例身份。技能类别用 `ActionKind`，具体技能优先用已有类型化接口。每次回调对同一名称最多转换一次，内部传递转换结果。
- 运行时避免用 `format!`、`to_string()`、`to_owned()` 或拼接生成身份。公共接口仍接收名称时沿用约定，在角色待办中记下可预绑定的调用点。角色通过公开的安装和回调接口操作战斗，禁止直接读取引擎动作表、单位数组或修饰器实例数组。沿用引擎的身份管理，禁止自行引入字符串驻留、全局注册表、独立动作映射或角色专属运行时索引。
- 区分修饰器定义、持有者上的状态实例和施加者。按来源叠层或撤销时复用引擎机制。光环结束时用 `Effect::RevokeModifier` 撤销该来源在所有持有者上的状态，测试受限或倒下的队友。仅移除指定目标的状态时使用 `RemoveModifier`。层数、期限和来源直接查询已有状态，变量仅保存独立的机制信息。
- 优化前后用相同场景、输入与种子对照手动和自动战斗，逐项核对行动顺序、目标、效果触发顺序、随机抽取次数、伤害和资源变化。涉及形态变化、换表或重召时，覆盖变化前后的实例与动作引用。

## 新增角色

1. 在[注册表](../../../core/battle/src/content/assembly/registry.rs)分别登记本体与实际支持的玩法形态。按配置指定试用等级、星级上限、可重复使用秘技的阵位和安装入口。
2. 在对应命途实现技能。优先使用[已有的登记方法](../../../core/battle/src/content/assembly/setup/common.rs)。跨队员的效果用[整队联动接口](../../../core/battle/src/content/assembly/setup/links.rs)。需要扩展引擎时，先用最小场景写出能复现差异的测试。
3. 先测本体，再测玩法差异、临界值和混编顺序。组装时写入角色规则、开场监听和速度白值。场景格式变化后重新导出。新增状态时一起验证保存、读取和分支试算。

```powershell
cargo test --locked -p battle-core --all-features characters::
cargo test --locked -p battle-core --all-features currency_wars::feixiao
cargo test --locked -p battle-core --all-features currency_wars::lineup
```

## 已接入角色

按图鉴列出 001 至 061，点击角色名可查看专项回归。表中记录模拟器已实现的范围。实战仍需校准的例子包括阿哈笑点返还取整、雪衣零碎削韧和飞霄主目标提前阵亡时的扩散。

| 角色与回归 | 实现范围 |
| --- | --- |
| [001 星神★阿哈](../../../core/battle/tests/currency_wars/aha.rs) | 基础技能、令使、愿望、欠债与压轴。货币战争 151112、151122、151132 各一至三星替换压轴并借用面板 |
| [002 翡翠](../../../core/battle/tests/currency_wars/jade.rs) | 基础 1314、货币战争智识后台 131402，签约与改签、附伤、扣血、充能、追击、典当、终结技与星魂 |
| [003 阿格莱雅](../../../core/battle/tests/currency_wars/aglaea.rs) | 常规技能、秘技、行迹、星魂、衣匠与连携，货币战争前台 140202 一至三星的金玫之剑舞和基础连击率 |
| [004 不死途](../../../core/battle/tests/currency_wars/ashveil.rs) | 基础 1504、货币战争巡猎后台 150402，一至三星、战技、终结技、两种追击、队伍暴伤与零至六魂 |
| [005 卡芙卡](../../../core/battle/tests/currency_wars/kafka.rs) | 强化基础 1005、货币战争前台 100502，一至三星、零至六魂、秘技、追击、引爆与支配 |
| [006 克拉拉](../../../core/battle/tests/currency_wars/clara.rs) | 基础 1107、玩法 110702 前后台、一至三星、零至六魂、反击与超级拼装 |
| [007 丹恒·饮月](../../../core/battle/tests/currency_wars/imbibitor_lunae.rs) | 基础 1213、玩法前台 121302、逆鳞、强化普攻、零至六魂、额外星魂、四项赋能与双龙吟 |
| [008 丹恒·腾荒](../../../core/battle/tests/currency_wars/permansor_terrae.rs) | 玩法后台 141402 一至三星、自动选同袍、战技、龙灵、零至六魂和双龙吟联动 |
| [009 雪衣](../../../core/battle/tests/currency_wars/xueyi.rs) | 基础 1214、玩法前台 121402 一至三星、恶报、追击、枷锁灵柩、判官天平、行迹和零至六魂 |
| [010 白厄](../../../core/battle/tests/currency_wars/phainon.rs) | 基础 1408、玩法 140802 前后台一至四星、变身、薪火、盗火行者、行迹和零至六魂 |
| [011 帕姆王](../../../core/battle/tests/currency_wars/pom_pom.rs) | 玩法专属量子后台 604202，一至三星、自动战技和终结技、开拓意志、两件专属植入物 |
| [012 寒鸦](../../../core/battle/tests/currency_wars/hanya.rs) | 常规同谐 1215，货币战争物理后台 121502，承负、秘技、行迹、星魂和一至三星技能 |
| [013 缇宝](../../../core/battle/tests/currency_wars/tribbie.rs) | 常规同谐 1403、货币战争前后台 140302，结界、追击、火箭零件、身高、行迹与星魂 |
| [014 风堇](../../../core/battle/tests/currency_wars/hyacine.rs) | 常规记忆 1409、货币战争前后台 140902，小伊卡、累计治疗、雨过天晴、虹、行迹与星魂 |
| [015 千冶·刃](../../../core/battle/tests/currency_wars/blade_sp.rs) | 常规虚无 1507、货币战争前后台 150702，嘲讽、结界、强化攻击、充能追击、行迹、星魂与淬刀 |
| [016 砂金·戏浪](../../../core/battle/tests/currency_wars/aventurine_sp.rs) | 常规欢愉 1513、货币战争前台 151302，热意、强化欢愉技、行迹、星魂与开战升星 |
| [017 希露瓦](../../../core/battle/tests/currency_wars/serval.rs) | 常规智识 1103、货币战争前台 110302，触电、天赋附伤、音阶弹射、电音摇滚、延期与引爆 |
| [018 刃](../../../core/battle/tests/currency_wars/blade_lineup.rs) | 强化毁灭 1205、货币战争 120502 前后台，地狱变、累计失血、充能追击、低血回满和减伤转增伤 |
| [019 藿藿](../../../core/battle/tests/currency_wars/huohuo.rs) | 强化丰饶 1217、货币战争 121702，前台禳命、驱散与回能，后台灵灼、护灵符与群疗 |
| [020 砂金](../../../core/battle/tests/currency_wars/aventurine.rs) | 存护 1304、S2 130402 前后台，坚垣筹码、盲注、惊惶、追加投注与胜者通杀 |
| [021 黄泉](../../../core/battle/tests/currency_wars/acheron.rs) | 虚无 1308、S2 前台 130802，残梦、集真赤、三斩选人、独立奇缘星魂、五月雨 |
| [022 昔涟](../../../core/battle/tests/currency_wars/cyrene.rs) | 记忆 1415、S2 前台 141502，追忆、结界、德谬歌、黄金裔祝福与召唤羁绊 |
| [023 姬子·启行](../../../core/battle/tests/currency_wars/himeko_nova.rs) | 智识 1510、S2 前台 151002，助战技、同行协议、拓星者、开拓银轨 |
| [024 镜流](../../../core/battle/tests/currency_wars/jingliu.rs) | 毁灭 1212、S2 前后台 121202，转魄、朔望、月色与炼魄伏魔 |
| [025 符玄](../../../core/battle/tests/currency_wars/fu_xuan.rs) | 存护 1208、S2 120802，穷观阵、分摊、抵控、回天 |
| [026 乱破](../../../core/battle/tests/currency_wars/rappa.rs) | 智识 1317、S2 131702，结印、分段选敌、附加击破与超击破，一魂退出结印前结算爻光的攻击附伤 |
| [027 爻光](../../../core/battle/tests/currency_wars/yao_guang.rs) | 欢愉 1502、S2 150202，结界、大吉大利、固定笑点额外时刻 |
| [028 银狼 LV.999](../../../core/battle/tests/currency_wars/silver_wolf_999.rs) | 欢愉 1506、S2 150602，隐藏分、变身、跨波弹射与控制台 |
| [029 罗刹](../../../core/battle/tests/currency_wars/luocha.rs) | 丰饶 1203、S2 120302，白花之芽、急救、结界与净化 |
| [030 椒丘](../../../core/battle/tests/currency_wars/jiaoqiu.rs) | 虚无 1218、S2 121802，烬煨、结界、额外结算持续伤害 |
| [031 飞霄](../../../core/battle/tests/currency_wars/feixiao.rs) | 巡猎 1220、S2 前台 122002，飞黄、追击、锁定选招、战勋 |
| [032 大丽花](../../../core/battle/tests/currency_wars/dahlia.rs) | 虚无 1321、S2 前后台 132102，共舞者、结界、败谢、追击与固定削韧 |
| [033 赛飞儿](../../../core/battle/tests/currency_wars/cipher.rs) | 虚无 1406、S2 后台 140602，老主顾、记录、追击、真伤与翻飞之币 |
| [034 遐蝶](../../../core/battle/tests/currency_wars/castorice.rs) | 记忆 1407、S2 前后台 140702，新蕊、死龙、连携、晦翼、龙力和昔涟祝福 |
| [035 开拓者（欢愉）](../../../core/battle/tests/currency_wars/trailblazer.rs) | 本体 8009、8010，S2 前后台 800902，指定欢愉技、升格、主播连播 |
| [036 娜塔莎](../../../core/battle/tests/currency_wars/natasha.rs) | 本体 1105、S2 110502，一至四星、零至六魂、持续治疗、急救和裂伤 |
| [037 白露](../../../core/battle/tests/currency_wars/bailu.rs) | 本体 1211、S2 121102，一至四星、零至六魂、弹射治疗、生息、致命救治和同羁绊增伤 |
| [038 云璃](../../../core/battle/tests/currency_wars/yunli.rs) | 本体 1221、S2 122102，前后台一至四星、零至六魂、格挡、勘破、锋还和装备倍率 |
| [039 花火](../../../core/battle/tests/currency_wars/sparkle.rs) | 强化本体 1306、S2 前台 130602 一至四星，零至六魂、幻相、谜诡、谜语和战技点储备 |
| [040 知更鸟](../../../core/battle/tests/currency_wars/robin.rs) | 本体 1309、S2 前台 130902 一至四星、零至六魂、咏叹调、协奏、附伤和倒计时加速 |
| [041 流萤](../../../core/battle/tests/currency_wars/firefly.rs) | 强化本体 1310、S2 前台 131002 一至四星、零至六魂、完全燃烧、超击破和超新星过载 |
| [042 星期日](../../../core/battle/tests/currency_wars/sunday.rs) | 本体 1313、S2 前后台 131302 一至四星、零至六魂、战技拉条、蒙福、召唤轴和忆灵 |
| [043 大黑塔](../../../core/battle/tests/currency_wars/the_herta.rs) | 本体 1401、S2 前台 140102 一至四星、零至六魂、解读、灵感、谜底、智识与群攻 |
| [044 万敌](../../../core/battle/tests/currency_wars/mydei.rs) | 毁灭 1404、S2 前后台 140402 一至四星、零至六魂、血仇、两种强化战技与反击王 |
| [045 海瑟音](../../../core/battle/tests/currency_wars/hysilens.rs) | 虚无 1410、S2 前后台 141002 一至四星、零至六魂、持续伤害补种与引爆、结界追加和众声归海 |
| [046 绯英](../../../core/battle/tests/currency_wars/evanescia.rs) | 欢愉 1505、S2 前后台 150502 一至四星、零至六魂、双向回能、狐狸老师、弹射、幻月游戏与升格 |
| [047 知更鸟·晴歌](../../../core/battle/tests/currency_wars/robin_sp.rs) | 记忆 1512、S2 前后台 151202 一至四星、零至六魂、气氛、乐手、Fever、特邀嘉宾和倒计时 |
| [048 瓦尔特](../../../core/battle/tests/currency_wars/welt.rs) | 强化虚无 1004、S2 前后台 100402，弹射、减速附伤、禁锢与失重 |
| [049 托帕&账账](../../../core/battle/tests/currency_wars/topaz.rs) | 巡猎 1112、S2 前后台 111202 一至四星，负债证明、被执行、账账独立行动、强化次数及相邻目标伤害 |
| [050 景元](../../../core/battle/tests/currency_wars/jing_yuan.rs) | 智识 1204、S2 前后台 120402 一至四星，神君逐段弹射、同波补位与跨波续击、召唤羁绊与奇缘星魂 |
| [051 桂乃芬](../../../core/battle/tests/currency_wars/guinaifen.rs) | 虚无 1210、S2 前后台 121002 一至四星，灼烧引爆、吞火、弹射扩散与燎印 |
| [052 灵砂](../../../core/battle/tests/currency_wars/lingsha.rs) | 丰饶 1222、S2 前后台 122202 一至四星，浮元行动轴、驱散、急救与醇醉 |
| [053 三月七·巡猎](../../../core/battle/tests/currency_wars/march_7th_hunt.rs) | 巡猎 1224、S2 前后台 122402 一至四星，拜师、充能、强化普攻、师父强度转化与战后成长 |
| [054 忘归人](../../../core/battle/tests/currency_wars/fugue.rs) | 虚无 1225、S2 前后台 122502 一至四星，狐祈、强化普攻、虚韧性、超击破和击破羁绊联动 |
| [055 黑天鹅](../../../core/battle/tests/currency_wars/black_swan.rs) | 强化本体 1307、S2 前后台 130702 一至四星，奥迹、揭露、四类持续伤害引爆和后台追击 |
| [056 波提欧](../../../core/battle/tests/currency_wars/boothill.rs) | 本体 1315、S2 前台 131502 一至四星。对峙、优势口袋、物理弱点、额外击破和全队击破特攻 |
| [057 那刻夏](../../../core/battle/tests/currency_wars/anaxa.rs) | 本体 1405、S2 前台 140502 一至四星。弱点植入、质性揭露、升华、魔术技巧和 510 号奇美拉 |
| [058 刻律德菈](../../../core/battle/tests/currency_wars/cerydra.rs) | 本体 1412、S2 141202 一至四星。军功、爵位、奇袭、后台自动授勋与原生连击成员普攻复制 |
| [059 长夜月](../../../core/battle/tests/currency_wars/evernight.rs) | 本体 1413、S2 141302 一至四星。长夜、忆质、至暗之谜、后台联动治疗、召唤羁绊和 504 奇美拉 |
| [060 火花](../../../core/battle/tests/currency_wars/sparxie.rs) | 本体 1501、S2 150102 一至四星。直播与逐次互动、礼物、强化普攻、欢愉技、额外回合和后台乐队增益 |
| [061 真珠](../../../core/battle/tests/currency_wars/pearl.rs) | 本体 1503、S2 前后台 150302 一至四星。选择模特儿、学习、好活减伤、致命保护、欢愉技和学习期间的强化普攻 |

桂乃芬的终结技引爆技能和击破灼烧，保留剩余回合。四魂按本人施加的灼烧回能，分摊给其他目标的份额不重复回能。S2 前台普攻的行迹与攻击结束时的赋能分别判定燎印，同一次战技的多段弹射对每名受击者只判定一次赋能。

以上按 4.8.0（1d1c113d0）的 Guinaifen、HimekoNova 和强化 Jingliu 技能、星魂、前后台配置与 Ability 核对。桂乃芬三星小队攻击力采用前后台配置的 90%。技能说明可对照[桂乃芬本体](https://srl.keqingmains.com/characters/fire/guinaifen)、[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/桂乃芬)、[姬子·启行赛季说明](https://sr.mihoyo.com/news/165186?nav=news)与[强化镜流机制](https://hsr.keqingmains.com/e/jingliu/)。

灵砂本体的浮元自然行动消耗一次次数，战技补充三次，最多五次。终结技让已在场的浮元行动提前 100%。S2 的浮元常驻，终结技直接插入追击。浮元附加攻击优先选择有火弱点且仍有韧性的敌人，其次选择有火弱点的敌人，最后在存活敌人中随机选择。六魂各段重新选敌。

按 4.8.0（1d1c113d0）的 Lingsha、Fuxuan、Rappa 技能、星魂与前后台 Ability 核对。符玄的阵按直接受击的持有者回能，分摊伤害不重复触发。乱破强化普攻前两段独立选敌，第三段自动群攻。灵砂双急救的同次攻击顺序已用模拟用例固定，仍待实战录像核对。可对照[灵砂机制](https://hsr.keqingmains.com/q/lingsha-quickguide/)、[货币战争灵砂](https://wiki.biligame.com/sr/货币战争/灵砂)、[符玄](https://wiki.biligame.com/sr/符玄)和[乱破](https://www.prydwen.gg/star-rail/characters/rappa)。

巡猎三月七（1224）用战技选择师父。攻击型命途提供附加伤害，其他命途提高削韧。七点充能触发立即行动，强化普攻消耗七点，最多保留十点。S2（122402）前台沿用本体，后台每次行动施放强化普攻，同时获得附加伤害和削韧加成。

组装时可用 `TeamBuild::march_7th_hunt_master` 指定前台队员实例。未指定时按装备安装后的强度和队伍输出权重自动选择。后台将当前强度的 40%／50%／60%／70% 转给师父。结算时调用 `march_7th_hunt_growth(&result, owner)?`，把返回值直接写入下一场的 `TeamBuild::march_7th_hunt_growth`。累计值已包含此前成长和本场师父未计转化强度的 8%。未结束的模拟不能结算，重试时沿用本场初值。

按 4.8.0（1d1c113d0）的 Mar_7th_10、YaoGuang 和 SilverWolf999 本体、S2 技能表与 Ability 核对。自动拜师偏好仍待实战校准。银狼控制台 353405、353505 的扑满替换与掉落仍需敌人模板和奖励结算支持。可对照[本体技能](https://www.icy-veins.com/honkai-star-rail/the-hunt-march-7th-profile)、[货币战争三月七](https://wiki.biligame.com/sr/货币战争/三月七•巡猎)、[爻光](https://wiki.biligame.com/sr/爻光)和[银狼 LV.999](https://www.prydwen.gg/star-rail/characters/silver-wolf-lv-999)。

忘归人、罗刹和椒丘按 4.8.0（TurnBasedGameData 1d1c113d0）本体、S2 技能表和 Ability 核对。站位和星级以 GridFightRoleStar 为准。可对照[忘归人机制](https://www.hoyolab.com/article/35857162)、[罗刹](https://wiki.biligame.com/sr/货币战争/罗刹)和[椒丘](https://hsr.keqingmains.com/q/jiaoqiu-quickguide/)。忘归人自动战技按组装时的击破特攻和输出权重选人，战斗中属性变化后的重新评分待接入。

黑天鹅按 4.8.0（1d1c113d0）Advanced BlackSwan、GridFightRoleStar、GridFightBackBESkillConfig 和 S2 BattleEvent 核对。奥迹同时符合风化、裂伤、灼烧和触电筛选。每个目标上的一份奥迹在一次引爆中造成一次风属性伤害。自然结算时向相邻目标扩散，揭露期间保留层数。后台用战技和敌方回合的持续伤害积累记忆，每五点触发追击。参见[强化前后对照](https://www.hsrarchive.cc/characters/1307/enhancement-comparison/)、[强化机制](https://www.prydwen.gg/star-rail/characters/black-swan)及[货币战争黑天鹅](https://wiki.biligame.com/sr/货币战争/黑天鹅)。

飞霄按同版本 Feixiao、GridFightFrontSkill 和 S2 Ability 核对。终结技施放时按战勋确定段数，星级赠送的战勋仅用于本场判档。可对照[飞霄连击说明](https://hsr.keqingmains.com/q/feixiao-quickguide/)。

波提欧按 4.8.0 TurnBasedGameData（1d1c113d0）的 AvatarSkillConfig、GridFightRoleStar、GridFightFrontSkill 和两种形态的 Ability 脚本核对。本体开枪时读取优势口袋，最多三层。S2 六段射击合计基础削韧 50，零层也能触发天赋。实际层数上限 99，按星级提高全队击破特攻。对峙期间可以插入终结技，击破和击杀分别计层，参见[中文机制解析](https://news.17173.com/z/xqtd/content/06032024/223404249.shtml)与[技能和星魂说明](https://www.prydwen.gg/star-rail/characters/boothill)。

跨场测试在胜利后读取波提欧的 `dynamic_values["boothill/pocket"]`，用该总数覆盖下一场的 `TeamBuild::boothill_pocket`。整局会话仍需接入。首领转阶段按场景的 `clear_modifiers` 处理，清除标记时解除对峙，保留标记时延续对峙。该边界待实战核对。

那刻夏按 4.8.0 TurnBasedGameData（1d1c113d0）的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightFrontSkill 和 Anaxa 两套 Ability 核对。施放前主目标已有五种弱点时，普攻或战技可追加一次免费战技。每段命中后植入弱点，后续段数按当前弱点数计算增伤。本体 ComplexSkillAI 的普攻和战技对揭露目标使用 0.8 权重，乘以 Global_FactorGroups 的 100 分后加 80 分。该评分尚未实机校准。可对照[那刻夏技能资料](https://wiki.biligame.com/sr/那刻夏)和[英文机制解析](https://www.prydwen.gg/star-rail/characters/anaxa)。

S2 用 `TeamBuild::anaxa_magic_layers` 接收已积攒的层数。普通战技和额外战技共用计数，每两次施放增加一层，每五层在战技攻击后追加一次随机属性伤害。下一场传入 `anaxa.magic_layers` 总数，余下的单次战技计数留在本场。整局自动回写仍需接入。510 号奇美拉按 GridFightChimeraInfo 和技能说明实现，未找到该表引用的独立脚本，个人与全队战技增幅按同一乘区相加，待实战复核。

那刻夏、波提欧、刻律德菈、希露瓦、藿藿、长夜月、火花和真珠在安装时调用各自的 `generated_skills::resolve`，读取当前养成对应的倍率、回能和削韧等字段。生成器逐个技能核对行迹归属和星魂加级。同一行迹下的多个技能可以有不同的加级规则。角色模块保留目标选择、命中次数、消耗时点和赛季覆写。

固定的行迹和星魂参数由各自的 `generated_bonuses` 提供。希露瓦的击杀加攻和藿藿的终结技加攻使用 `generated_properties` 返回的属性变化，角色负责叠加、持续时间、目标和施加时机。核对版本为 4.8.0 `dde48a738`。

私有生成器按 4.8.0（`dde48a738`）的配置和已确认映射输出 `generated_keys.rs` 和 `generated_skills.rs`。新增身份时先用 `audit avatar` 核对声明与引用，确认名称、变量槽号和参数用途后运行 `generate avatar`。手写变量的槽号在映射中保留。基准更新后用 `check avatar` 核对文件。

刻律德菈的[赛季参数](../../../core/battle/src/content/characters/harmony/cerydra/parameters.rs)在本体参数上调整。[第三行迹回能监听器](../../../core/battle/src/content/characters/harmony/cerydra/generated_listeners.rs)使用生成的军功修饰器常量。角色安装代码决定解锁条件、军功归属和登记顺序。

生成与手写逻辑以完整回调为单位。用 `audit avatar` 查看本体全局修饰器已选和未生成的回调，未生成清单不代表手写实现进度。角色装配依次登记普通充能、生成的回能、首次终结技充能。生成器无法识别已选回调中的任务时会报错，切回手写时须同时撤销该回调的生成绑定。

回能监听器依据刻律德菈本体能力脚本的军功子修饰器与 `AvatarSkillTreeConfig` 的 `PointB3` 生成。前台解锁行迹时，军功持有者在普攻或战技施放前为刻律德菈恢复能量。复制战技单独回能，仅原战技增加充能。此行为已通过模拟对照，尚未实机复核。

刻律德菈按 4.8.0 TurnBasedGameData（1d1c113d0）的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightBackBESkillConfig、GridFightBackRoleRank 及 Cerydra 与 Windfury 脚本核对。秘技通过 `TeamBuild::cerydra_target` 指定前台接收者。充能达到六点时晋升并解除控制，最多保留八点。奇袭先执行副本，再复查原动作和目标。波提欧进入对峙后原战技失效，卡厄斯兰那只复制对敌陨石。参见[奇袭机制解析](https://www.gamersky.com/handbook/202509/2006910_3.shtml)与[那刻夏联动说明](https://www.prydwen.gg/star-rail/characters/cerydra)。

S2 前台沿用本体技能。后台自动选取前台角色，重复授勋共获得三点充能。普攻奇袭按赛季原生连击成员判断。后台军功的暴击伤害随身高层数增加。后台战技按零消耗、零回复处理，复制普攻保留动作自带的战技点收益，待实战核对。

绯英的能量上限为 480，每次终结技消耗 240。初始能量与开场好活当赏分开结算。组装时用 `TeamBuild.moon_game` 选择幻月游戏进度，用 `evanescia_layers` 传入历史增伤层数。战后从绯英的 `evanescia/amplification` 读取累计层数。愿力增长、商店升级和跨场保存由运营调用方处理。

默认参演顺序取自 4.8 的 `ElationSkill.PriorityValue`。爻光、欢愉开拓者、绯英、砂金·戏浪、银狼 LV.999 的编号依次为 116、120、146、156、999。手写场景可以预先给同一实例的欢愉技指定编号。绯英的转移按实际参演编号比较，队友到期时按留存量计算回收。

海瑟音按每次攻击实际命中的目标施加天赋。结界按敌人分别计数，在攻击结束或回合初持续伤害结算后追加伤害。S2 组装时，通过 `TeamBuild.hysilens_ultimates` 传入此前的终结技次数，通过 `hysilens_chimera_stars` 传入生效的 503 奇美拉星级。战后从本人 `hysilens.ultimates` 读取累计次数。当前星级决定每次成长的幅度。

整队组装的 `TeamBuild.trait_status` 表示本场全部羁绊。空列表会清空模板中的旧羁绊。风堇据此按当前激活档位累计其他治疗者的治疗量。

### 知更鸟·晴歌的目标和行动

[本体](../../../core/battle/src/content/characters/remembrance/robin_sp.rs)和[货币战争](../../../core/battle/src/content/currency_wars/characters/remembrance/robin_sp.rs)共用一个忆灵实例。战技首次召唤时额外回能 20，已有乐手时治疗并增加 6 点气氛。气氛达到 6、12 时分别加入第二、第三名乐手。全员登台后本人的自然行动条暂停，仍可插入终结技。速度 140 的倒计时每次扣除当前气氛的一半，最低扣 12。归零后乐手退场，晴歌行动提前 50%。

前台自动优先使用可用的战技，战技点不足时使用普攻。后台战技自动施放，免战技点。终结技只选其他参战角色，S2 限前台。六魂自动选人等待状态在受益者回合结束时解除，嘉宾增益按受益者回合开始另计两次。手动施放沿用技能合法目标。

`TeamBuild.scores` 按战斗实例提供自动选人输入。本体使用 `damage_carry`，S2 使用 `carry_weight` 近似队内战力占比。[自动评分](../../../core/battle/src/engine/automatic.rs)叠加充能偏好和按实时速度估计的剩余行动值。满能目标仍可获选。S2 对立即可行动的目标大幅降权。缺少真实战力和角色 AI 标签时，选人结果需对照实战。

规则核对使用 4.8.0（1d1c113d0）的 RobinS、RobinSServant 能力，GridFightRoleStar、前后台技能、星魂及 ComplexSkillAI。可对照[本体说明](https://wiki.hoyolab.com/pc/hsr/entry/6565?lang=en-us)、[乐手回能解析](https://www.prydwen.gg/star-rail/characters/robin-summeretto)和[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/知更鸟•晴歌)。

### 长夜月和火花的部署与操作

登记长夜月时，为长夜单独预留忆灵身份。前台按本体动作和忆质门槛行动，后台由长夜行动并消耗两者的当前生命治疗前台。队伍通过 `TeamBuild.evernight_chimera_stars` 和 `TeamBuild.anaxa_chimera_stars` 传入已生效的 504、510 奇美拉星级。组装器按实际参战阵容分发收益，羁绊计数保留未参战队员。

手动操作火花时，先选择战技开播，每次点互动都要重新提交一次操作。每次结算战技点或免费次数、礼物和笑点后，仍由火花选招。单次直播最多互动 20 次，强化普攻结束直播。二魂的额外回合在整次阿哈时刻结束后申请。

数值与时序按 4.8.0 `dde48a738` 的本体和货币战争 S2 配置核对，参考[长夜月机制](https://hsr.keqingmains.com/evernight/)、[火花机制](https://www.prydwen.gg/star-rail/characters/sparxie)和[货币战争火花](https://wiki.biligame.com/sr/货币战争/火花)。回归使用合成战斗。长夜在致死与重召交界处的收益、火花的外部保底来源和后台实战连点次序仍待录屏复核。

### 生成普通攻击

角色在组装时调用 `generated_segments::basic`。按 4.8.0（`dde48a738`）的普攻配置核对技能身份、等级、星魂加级、战技点、回能、伤害和削韧。等差倍率按全等级表核对后保留原有浮点运算顺序，避免在刚好击杀时改变结果。

| 生成范围 | 角色 | 角色模块保留的逻辑 |
| --- | --- | --- |
| 整次普攻 | 白露、寒鸦、大黑塔、赛飞儿、星期日、刻律德菈、万敌、真珠 | 技能可用条件、额外效果和赛季差异。赛飞儿二魂在命中前施加易伤，真珠学习期间改用强化普攻 |
| 普攻伤害段和回能 | 砂金、桂乃芬 | 砂金二魂先减抗，桂乃芬先判定行迹灼烧。角色代码安排回能和攻击结束时点 |

攻击段支持攻击力、防御力和生命上限倍率。同步投射物须等待单次命中，攻击结束可以位于命中回调内或外。异步投射物、命中时附带条件分支等情况保留手写逻辑。替换前后按相同阵容、养成、指令和随机种子核对事件顺序、施加者、伤害、削韧、战技点和能量。

### 星魂解锁的自身增益

白露二魂、飞霄四魂和赛飞儿一魂使用 `generated_self_buffs` 生成的状态定义和施加效果。组装时读取本体星魂的属性与持续时间。角色代码决定插入位置，重复施加会刷新同来源增益的持续时间。

| 效果 | 施加位置 |
| --- | --- |
| 白露二魂的治疗加成 | 终结技群疗及生息结算完成后，从下一次治疗起生效 |
| 飞霄四魂的加速 | 追击增伤之后、追击首段之前 |
| 赛飞儿一魂的攻击加成 | 追击开始时，从第一段起生效 |

三项均依据 4.8.0 `dde48a738` 的本体星魂表与技能脚本，沿用原角色的驱散规则。白露后台的治疗加成由后台技能单独处理。

### 护盾、减伤与治疗的等级

砂金、符玄和风堇在组装时分别读取战技、终结技和天赋的实际等级。砂金一魂追加的护盾使用战技等级。符玄的减伤和回血使用天赋等级，终结技伤害使用终结技等级。风堇给队友和小伊卡的治疗各取对应技能的固定值，雨过天晴的生命上限取终结技等级。

按 4.8.0 `dde48a738` 的本体技能和星魂表核对。部分等级的配置小数与现有计算存在尾数差异，符玄穷观阵和风堇治疗的比例沿用原运算顺序。货币战争形态按各自的赛季规则覆盖本体参数。

### 真珠的模特儿与回能

真珠在前台和后台时，终结技都从其他前台角色中选择模特儿。没有合格队友时，自动和手动都无法施放该终结技。前台秘技以发起战斗的其他前台队友为模特儿，后台按前台队员的优先级选择开场模特儿。学习期间可用的强化普攻取决于模特儿的命途。

本体和前台真珠统计前台欢愉角色，后台真珠统计前后台欢愉角色。终结技的额外回合、二魂行动提前和欢愉技的伤害档位沿用相应的队员范围。欢愉技授予的下次攻击附伤仅作用于本次攻击中存活的受击者。真珠阵亡时撤销她授予的附伤，复活后需重新获得。

前台真珠的自动治疗按可选前台队员的最低生命比例决定是否施放战技。战技先群体治疗，再从前台重新选择生命比例最低者。前台真珠开通解控行迹后先解控再治疗，后台真珠先治疗再解控。

前台真珠的一魂欢愉度、二魂增笑、六魂穿透和行迹效果抵抗都排除后台。学习期间新入场的忆灵可以获得有效光环。后台真珠的星魂增益覆盖前后台。欢愉技的下次攻击附伤由前台真珠发给可选前台队友，由后台真珠发给全队。

无论真珠站在哪一排，好活抵挡和低血减伤都保护前台，涵盖前台忆灵。一魂只在前台角色受到致命伤时消耗救援次数。前台真珠在每波开始和自身从零血恢复时复查前排，平时按目标的生命变化检查。后台真珠在目标损失生命或从零血恢复时检查。初始半血的前台队友单纯接受治疗时，后台真珠不会提前提供减伤。

同段分摊伤害先扣血，再判定保命。真珠在这一段暂时归零时，好活仍可抵挡后续份额，一魂仍按实际救援次数扣费。后台真珠触发锁血时，仍对本段实际损血且存活的前台队友检查半血阈值。治疗型保命、直接抬血与系统复活也会触发防护检查。

同段归零的施救者可以消耗自己的状态。例如二魂藿藿用完最后一次禳命后立即撤销治疗和加速增益，随后真珠救回藿藿时按撤销后的治疗加成结算。

当前治疗型保命先派发治疗事件，再通知生命变化。若在治疗回调内对刚获救的目标追加伤害，该伤害会早于本次恢复触发的半血减伤。这个顺序已用构造场景复现，正式角色组合与实战顺序仍待核实。

组装时用 `generated_listeners::refund_energy` 传入当前形态的回能点数。模特儿施放终结技时，回能给真珠，再移除模特儿身上由真珠施加的返能状态。普通攻击、战技和其他队员施放终结技均保留该状态。

按 4.8.0 `dde48a738` 的本体、行迹、星魂和 S2 前后台配置核对，可对照[真珠机制说明](https://www.prydwen.gg/star-rail/characters/pearl)。后台强化普攻的削韧显示值与分项表换算不同，现按显示值结算，待实战复核。
