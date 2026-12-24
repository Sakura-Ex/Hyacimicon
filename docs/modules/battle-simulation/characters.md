# 角色开发与进度

## 开发顺序

按[角色图鉴顺序](skill-granularity.md)逐个实现。第一版按完整机制验收，逐项核对每个角色的形态、星级、前后台、技能、天赋、行迹、星魂、自动行为和操作权限。当前开发范围包括角色本体与货币战争 S2。同一角色在 S2 有多个玩法 ID 时分别检查。旧赛季数据用于辨别同名条目，开发时跳过 S1 赋能。

1. 在 [characters](../../../core/battle/src/characters/) 下用 Rust 编写角色。优先组合现有动作、效果、状态和事件。记录游戏版本、数据来源和验证状态。
2. 角色模块与 `engine` 平级，通过明确的接口读取信息、请求操作。由组装端校验并写入场景。运行时状态保持私有，生命结算、行动队列和随机选择由引擎维护。
3. 遇到无法正确表达的规则，先写一个能区分正确与错误结果的用例。已有功能缺少入口时补接口，缺少结算语义时再扩展引擎。回查此前受影响的角色，确认目标、时点和来源一致后再简化。
4. 每完成一个角色，更新下表。按[规则验证](../../project/game-rules.md#规则验证)记录实现范围、回归结果、资料或实测依据和待核对项。已有“待实测”项也可凭充分的公开资料确认。

每次交付检查[定期清理与遗留问题](cleanup.md)。已完成 001 至 006、010、015、020、025、030、035、040 的检查。040 记录见[架构复查](architecture-review-040.md)。030 合并执行五人和十人检查，并追加[六人架构复查](architecture-review-030.md)。

开场档位、追击分类与待核实项见[图鉴 001 至 005](priority-checklist.md#图鉴前五位的开场与追击)、[图鉴 006 至 010](priority-checklist.md#图鉴第六至十位的开场与追击)、[图鉴 011 至 015](priority-checklist.md#图鉴第十一至十五位的开场与追击)、[图鉴 016 至 020](priority-checklist.md#图鉴第十六至二十位的开场与追击)、[图鉴 021 至 025](priority-checklist.md#图鉴第二十一至二十五位的开场与追击)、[图鉴 026 至 040](priority-checklist.md#图鉴第二十六至四十位的开场与追击)和[图鉴 041 至 042](priority-checklist.md#图鉴第四十一至四十二位的开场与追击)。

## 光锥输入

整队组装使用 `CharacterBuild.light_cone: Option<LightConeBuild>`，未装备传 `None`。光锥独立于局内装备栏，叠影等级取 1 至 5。[LightConeId](../../../core/battle/src/assembly/light_cone.rs) 使用游戏原始非零 `u16` 编号。编号段用于推断星级，光锥是否存在仍以版本数据为准。按实际需要增加具名常量，当前覆盖星期日、白厄、万敌和缇宝的后台光锥。

角色开发完成后再集中接入光锥效果。当前组装校验叠影，沿用外部传入的面板。后续由战斗侧定义常驻与战斗中触发的效果，接入前核对后台专属效果与普通被动的关系，防止重复计入。账号转换目前会补默认光锥，后续考虑由货币战争适配层按映射补齐，让真实账号与普通战斗保留未装备状态。

## 角色数据版本

从 032 大丽花与 001 星神★阿哈这组开始，使用 4.8.0 正式服 `TurnBasedGameData@1d1c113d0`。按提交定位版本，S2 脚本所在的 `GridFight/4.7` 目录在 4.8 继续使用。此前其他角色保留各自记录的验证版本。

- 新角色直接查这版的本体和 S2。迁移旧角色字段时，对照原记录的快照，按角色、技能、等级和星级匹配条目，同时检查行为脚本、目标选择、AI 权重和开场顺序。按实际差异补反例、修正并跑原有专项，记录核对结论。只改了分类或表现的条目保留原有结算。
- 第一组从 `dfdfe3337` 对照到 `1d1c113d0`。两人的本体和玩法技能倍率未变。阿哈的 151131 标为星神权能（`Aeon`），151120 和 151129 分别为欢愉技和串联欢愉技。S2 的 `LightTeamSelectTarget` 属于普攻阵型，普攻仍选敌，战技仍选自己以外的队友。专项覆盖本体和三个费阶的合法目标。

## 逐轮迁移

从 032 开始，每轮实现一位新角色，同时按图鉴顺序迁移一位旧角色，直到 001 至 031 全部迁完。先跑旧角色原有专项，保留能区分行为差异的断言。新角色和迁移角色一起通过整队组装、手动与自动战斗、诊断回放和混编检查后，再更新两条进度。

- 新角色和本轮旧角色的本体、玩法形态共用 [VariableKey、ActionKey、ModifierKey](../../../core/battle/src/model/keys.rs)。名称保留给场景、旧角色、表达式和观测。编号只在所属单位、动作表或当前场景内解释。
- 迁移过程中，新旧入口共享同一份运行值。检查旧名写入、新入口读取及反向读写，验证重排、换表、快照和分支。专属机制另写用例，通用检查沿用已有测试工具。
- 每轮登记图鉴号、迁移的全部形态、回归结果和下一组。旧角色迁移不改变五人、十人、二十人检查节点。

| 轮次 | 新角色 | 已迁移旧角色 | 核对结果 |
| --- | --- | --- | --- |
| 1 | 032 大丽花 | 001 星神★阿哈，本体 1511 和 151112、151122、151132 各一至三星 | [阿哈专项](../../../core/battle/tests/currency_wars/aha.rs)迁移前后 22 项通过。[大丽花专项](../../../core/battle/tests/currency_wars/dahlia.rs)用阿哈、乱破与前后台大丽花比对反序组装和诊断读回。 |
| 2 | 033 赛飞儿 | 002 翡翠，本体 1314、前后台 131402 | [翡翠专项](../../../core/battle/tests/currency_wars/jade.rs)检查充能读回、分支和契约。[赛飞儿专项](../../../core/battle/tests/currency_wars/cipher.rs)覆盖两人换位混编、反序组装和诊断回放。 |
| 3 | 034 遐蝶 | 003 阿格莱雅，本体 1402、前台 140202 和衣匠 | [阿格莱雅](../../../core/battle/tests/currency_wars/aglaea.rs)检查手动分支、织线与剑舞观测、各星魂回放。[遐蝶](../../../core/battle/tests/currency_wars/castorice.rs)检查两只忆灵混编与反序组装。 |
| 4 | 035 开拓者（欢愉） | 004 不死途，本体 1504、前后台 150402 | [不死途](../../../core/battle/tests/currency_wars/ashveil.rs)检查充能与婪酣读回、手动分支和自动选敌。[开拓者](../../../core/battle/tests/currency_wars/trailblazer.rs)检查两人反序组装、星魂、站位和诊断回放。 |
| 5 | 036 娜塔莎 | 005 卡芙卡，本体 1005、S2 前台 100502 | [混编](../../../core/battle/tests/currency_wars/natasha.rs)检查反序装配、裂伤引爆和自然跳伤。[卡芙卡](../../../core/battle/tests/currency_wars/kafka.rs)检查追击次数、分支隔离与支配分类重配。 |
| 6 | 037 白露 | 006 克拉拉，本体 1107、S2 前后台 110702 | [混编](../../../core/battle/tests/currency_wars/bailu.rs)检查多段群攻的治疗与反击、反序装配。[克拉拉](../../../core/battle/tests/currency_wars/clara.rs)检查手动分支、自动决策和反击重选。 |
| 7 | 038 云璃 | 007 丹恒·饮月，本体 1213、S2 前台 121302 | [云璃](../../../core/battle/tests/currency_wars/yunli.rs)检查格挡、锋还和装备件数。[饮月](../../../core/battle/tests/currency_wars/imbibitor_lunae.rs)检查分支独立、六魂和反击计数。 |
| 8 | 039 花火 | 008 丹恒·腾荒，S2 后台 141402 | [花火](../../../core/battle/tests/currency_wars/sparkle.rs)检查溢出、免耗、身高与笑点。[腾荒](../../../core/battle/tests/currency_wars/permansor_terrae.rs)检查换同袍与龙灵驱散。[混编](../../../core/battle/tests/currency_wars/imbibitor_lunae.rs)检查战技点上限、强化档位和合击余量。 |
| 9 | 040 知更鸟 | 009 雪衣，本体 1214、S2 前台 121402 | [知更鸟](../../../core/battle/tests/currency_wars/robin.rs)检查计时、固定暴击、十人回放和反序混编。[雪衣](../../../core/battle/tests/currency_wars/xueyi.rs)检查选招、恶报、溢出与枷锁灵柩的冲突和分支隔离。 |
| 10 | 041 流萤 | 010 白厄，本体 1408、S2 前后台 140802 | [流萤](../../../core/battle/tests/currency_wars/firefly.rs)检查倒计时、逐目标转化、复活和反序装队。[白厄](../../../core/battle/tests/currency_wars/phainon.rs)检查变身、守势、行迹与盗取进度。 |
| 11 | 042 星期日 | 011 帕姆王，S2 后台 604202 | [星期日](../../../core/battle/tests/currency_wars/sunday.rs)检查目标切换、召唤物、速度和回能。[帕姆王](../../../core/battle/tests/currency_wars/pom_pom.rs)检查锁血、真伤、植入物、自动优先级和变量冲突。 |
| 12 | 043 大黑塔 | 012 寒鸦，本体 1215、S2 121502 | [大黑塔](../../../core/battle/tests/currency_wars/the_herta.rs)检查解读、灵感、混编和回放。[寒鸦](../../../core/battle/tests/currency_wars/hanya.rs)检查承负、选敌和非法评分输入。 |
| 13 | 044 万敌 | 013 缇宝，本体 1403、S2 前后台 140302 | [万敌](../../../core/battle/tests/currency_wars/mydei.rs)验证血仇、致命伤、充能、混编和换位。[缇宝](../../../core/battle/tests/currency_wars/tribbie.rs)验证光环、火箭落点和零件时序。 |

下一组为 045 海瑟音与 014 风堇。完成后执行 045 定期清理。

## 统一组装

[`assembly`](../../../core/battle/src/assembly.rs) 按[注册表](../../../core/battle/src/assembly/registry.rs)选择本体或玩法形态，集中处理养成、站位与组装校验。调用方继续通过 `battle_core::model` 访问 `CharacterBuild`、`TeamBuild` 和阵容安装入口。组装完成后，引擎按场景中的动作、效果与规则推进。

### 本体与货币战争形态

同一角色的本体和货币战争形态分别注册，沿用同一个 `battle-core`。本体技能按命途放进 [`characters`](../../../core/battle/src/characters.rs)。玩法替换与专属形态放进 [`currency_wars/characters`](../../../core/battle/src/currency_wars/characters.rs)，有对应命途的角色沿用本体的目录名。注册表用 `id` 选择入口，用 `base_id` 关联同一角色。

| 变化 | 写法 | 例子 |
| --- | --- | --- |
| 技能完全相同 | 玩法入口处理面板和羁绊后调用本体安装函数 | [风堇前台](../../../core/battle/src/currency_wars/characters/remembrance/hyacine.rs) |
| 范围、数值或时机改变 | 在玩法入口指定具体参数或触发条件 | [爻光](../../../core/battle/src/currency_wars/characters/elation/yao_guang.rs)和[砂金](../../../core/battle/src/currency_wars/characters/preservation/aventurine.rs) |
| 部分动作增加效果 | 先构造本体动作，补上玩法效果后统一安装一次 | [飞霄](../../../core/battle/src/currency_wars/characters/hunt/feixiao.rs)按施放时的战勋计算段数、扩散和倍率 |
| 整招替换 | 玩法侧构造独立动作，复用本体提供的治疗、驱散等效果 | [罗刹后台](../../../core/battle/src/currency_wars/characters/abundance/luocha.rs) |

本体用 `CharacterSetup` 登记动作、资源与监听。队友技能和忆灵全部登记后，`after_install` 按登记顺序完成联动。战斗运行时从场景读取动作和规则，技能生效条件按当时的状态求值。

[形态注册测试](../../../core/battle/tests/characters/registration.rs)检查编号、角色关联和技能复用。飞霄的[本体回归](../../../core/battle/tests/characters/hunt/feixiao.rs)验证飞黄、天赋、连击和分段选择，[玩法回归](../../../core/battle/tests/currency_wars/feixiao.rs)验证战勋、星级赠送、扩散及连续施放。两组通过[同一套场景工具](../../../core/battle/tests/support/lineup.rs)选招和核对战果。

### 忆灵联动

普通忆灵使用 `register_memosprite` 登记模板、继承和监听。需要跨动作维护主人与忆灵关系时，角色通过 `CharacterSetup::register_link` 为当前主人登记一份 `LinkBuild`。[联动注册表](../../../core/battle/src/characters/remembrance/registry.rs)在每次建场时校验并创建实例。单个角色的本体与玩法组合放在该注册表的角色文件中。

[联动接口](../../../core/battle/src/characters/remembrance/links.rs)按用途分为只读查询、局部状态更新、需要战斗操作的事件。回能、召唤、伤害等可以触发嵌套结算，提交操作前释放状态借用，返回后再读取当前绑定。命中记录归产生记录请求的实例，快照按实际主人和在场忆灵投影。

开发用场景通过 `install_lineup` 生成。联动配置保存在 `mechanics.characters.links`，开场监听通过 `Effect::Linked` 发送事件。

### 站位与参战资格

玩家确认的规则见[棋盘与阵容](../run/README.md#按运营场格组装战斗)。白厄按实际前台名单转化。前台型角色放在后台时只贡献羁绊，保留身份和面板，跳过装备效果、技能、行动条、选中与全灭判定。战果中该成员保留生命，`absent` 为真。饮月调到后台后仍与腾荒绑定，腾荒和龙灵可以行动。

欢愉角色在组装时确定技能顺序和监听条件。爻光分别配置结界持续时间、回点时机、附伤目标和二魂的生效条件。砂金·戏浪分别配置追击分类、队友奖励和升格加速。银狼 LV.999 按形态确定额外回合是否消耗变身。三人的规则均按实例名绑定，角色组装时写入 `mechanics.characters`。

已盘点 001 至 044。前台型为阿哈各费阶、阿格莱雅、卡芙卡、饮月、雪衣、砂金·戏浪、希露瓦、黄泉、昔涟、姬子·启行、银狼 LV.999、椒丘、飞霄、花火、知更鸟、流萤和大黑塔。帕姆王与腾荒仅后台。翡翠、不死途、寒鸦、藿藿、符玄、乱破、爻光、赛飞儿、娜塔莎和白露有前台本体入口。克拉拉、白厄、缇宝、风堇、千冶·刃、刃、砂金、镜流、罗刹、大丽花、遐蝶、开拓者（欢愉）、云璃、星期日和万敌已有前后台两套行为。

[翡翠](../../../core/battle/src/characters/erudition/jade.rs)已按 4.8 核对。翡翠本体和后台的动作、状态与数值使用强类型键，保留旧名称供场景与观测使用。对照 `dfdfe3337` 和 `1d1c113d0`，技能倍率、星魂与星级参数保持一致。前后台普攻自动选择扩散中心时评估邻位、量子弱点和击破状态。4.8 后台另给当前生命最低者加分。依据为 Avatar_Jade_00_ComplexSkillAI 和 S2 后台评分，公开对照见[后台图鉴](https://wiki.biligame.com/sr/货币战争/翡翠)及[本体英文说明](https://www.prydwen.gg/star-rail/characters/jade)。

[不死途](../../../core/battle/src/characters/hunt/ashveil.rs)本体已核对 4.8.0 私有快照 `TurnBasedGameData@1d1c113d0` 的角色、技能、星魂、行迹和能力配置。秘技按入战效果处理。角色面板与基础速度、攻击白值由调用方提供。[前台本体回归](../../../core/battle/tests/currency_wars/front_base.rs)检查手动选人、追击、能量、零至六魂自动对照，以及不参战的成员是否被排除在受击和全灭判定之外。合成回归不能替代实战数值校准。


[CharacterBuild 与 TeamBuild](../../../core/battle/src/assembly/lineup.rs) 供基础战斗和货币战争共用。已有队员实例提供名称、等级和有效面板，角色配置按实例 ID 绑定。所有队员先准备阵位、资源和元素，再按场上顺序安装技能和队友效果。整队安装失败时保留原场景。

```rust
let builds: Vec<_> = roster.iter().map(|entry| {
    let mut build = CharacterBuild::new(&entry.owner, entry.role_id);
    build.stars = entry.stars;
    build.eidolons = entry.eidolons;
    build
}).collect();
scene.install_lineup(&builds, team)?;
```

- `install_lineup` 和 `install_lineup_with_equipment` 要求每位队员各提供一份配置，包括已上阵但不参战的成员。可乱序传入，组装成功后不能追加或重复安装。对照试算从未组装的模板重新开始。手写陪练场景使用 `install_lineup_with_fixed_allies`，未列出配置的成员按已有动作随整队一起锁定。单人测试同样提交整队输入，阵容中只填一名队员。组队后仍可以安装全队词缀。
- [注册表](../../../core/battle/src/assembly/registry.rs)用同一个索引登记基础和玩法形态。账号本体和 S2 形态分别按精确编号查找，调用方可用 `character_forms(base_id)` 取得同一角色的已注册形态。131402、150402、121502 在前台分别采用本体 1314、1504、1215，在后台安装赋能。未知编号直接报错。
- 传入星魂加级前的技能等级和三条行迹，默认使用试用配置。初始能量填 `Some(0.)` 可覆盖玩法默认值。飞霄和黄泉用装队时确定的初值初始化飞黄和残梦。全队配置提供自动选人评分和阿哈时刻的速度、基础伤害等参数。有星神时需要时刻参数，无星神且无参演者时可传同一份参数，组装器会跳过该轴。
- 装队端按实例 ID 核对参战身份，给每次安装提供绑定本人的 [CharacterSetup](../../../core/battle/src/assembly/setup.rs)。角色用 `unit()`、`participants()` 和只读的 `Team` 查询事实。通过 `set_actions`、`set_value`、`add_trigger` 等方法写入本人。监听的执行者由装配端确定，`subject` 指定事件来自谁。队员下标用于选人和构造效果。
- 新角色先复用[共用操作](../../../core/battle/src/assembly/setup/common.rs)。需要新增写入时，用实际反例确定对象和范围。命途扩展把持有者绑定到当前实例，角色文件负责倍率、条件和效果。本人、召唤物和变身实体的监听分别登记。跨成员效果用具体的队伍加成、受祝福者或[装队后联动](../../../core/battle/src/assembly/setup/links.rs)接口，选人依据取自实际参战名单。基础技能可被玩法入口复用，玩法形态由注册表单独接入。
- 白厄转化由玩法给出原格号，装队端移除对应队员并保留装备下标。装备回调可以改属性，须保留每一位留场队员的实例 ID 和位置顺序。敌方同名实例可以共存，所有波次敌人的 ID 须与我方分开。阿哈在全员安装后核对预设参演者的技能。任一安装或联动失败，原场景可直接纠正输入并重试。
- 队伍共用属性先保留显式值和角色自己确定的白值，装队末尾再补齐队友的速度白值。开场或复活的队伍加速用 `add_speed_aura`，依赖它的速度快照单独用 `add_speed_snapshot`。本次新建的忆灵在队伍加成确定后复制主人面板，保留自身所在行。角色为忆灵登记的额外回合计时跟随实际执行者。角色用 `turn_ticks_on_actor` 指定需要在行动结束时扣回合的实例。
- 同名敌人逐元素使用显式抗性。缺省抗性不同的实例在直伤和击破时分别读取自身数值。旧场景从装配前的模板重建，详见[抗性](architecture-review-030.md#030-同名敌人的抗性)和[计时记录](architecture-review-030.md#030-行动计时与实际执行者)。
- 角色规则通过[运行时入口](../../../core/battle/src/engine/runtime.rs)接入操作与状态。选人和令使判定见[阿哈规则](../../../core/battle/src/characters/elation/aha/rules.rs)，衣匠、星魂、织线及速度计算见[阿格莱雅运行状态](../../../core/battle/src/characters/remembrance/aglaea/runtime.rs)。引擎保留战斗状态写入、调度、事件和观测转换。
- [组装回归](../../../core/battle/tests/currency_wars/lineup.rs)覆盖混编、乱序、错误回滚、账号覆盖、快照、共享状态与基础阿哈六魂。对照 b5bbdfde 的三人阵容，种子 1、42、123 各运行 16 次行动，核对行动值、剩余生命、战技点、能量和愿望。

## 开发记录

当前已推进到 [044 万敌](#044-万敌)，下一组是 **045 海瑟音与 014 风堇**。下表的未确认项保留到第一版验收。

基础角色和共享机制按命途放在 [characters](../../../core/battle/src/characters/)，玩法替换与专属形态放在 [currency_wars/characters](../../../core/battle/src/currency_wars/characters/)。场景负责装配和校验。001 至 044 已统一使用绑定本人身份的装配入口。后续角色沿用上述约定。

| 角色 | 实现范围 | 回归 | 规则依据和缺口 |
| --- | --- | --- | --- |
| 001 星神★阿哈 | 基础技能、令使、愿望、欠债与压轴。货币战争 151112、151122、151132 各一至三星替换压轴并借用面板 | [阿哈](../../../core/battle/tests/currency_wars/aha.rs)，含无玩法面板、无星神参演、阻止插队和九种组合 | 待实测笑点返还取整、面板取值时点、护盾与溢出伤害的累计口径。动态共享生命池待接入 |
| 002 翡翠 | 基础 1314、货币战争智识后台 131402，签约与改签、附伤、扣血、充能、追击、典当、终结技与星魂 | [翡翠](../../../core/battle/tests/currency_wars/jade.rs)，含一至三星、自动选人、操作权限与追击边界 | 待实测同分签约、目标离场与改签时点。前台本体的六魂自选收债人和到期回合顺序待校准 |
| 003 阿格莱雅 | 常规技能、秘技、行迹、星魂、衣匠与连携，货币战争前台 140202 一至三星的金玫之剑舞和基础连击率 | [战斗回归](../../../core/battle/tests/currency_wars/aglaea.rs)与[剑锋结算](../../../core/battle/src/currency_wars/aglaea_tests.rs)，含自动与手动、翡翠同队、存档和削韧 | 资料已核对。自动治疗暂按衣匠生命低于 50% 处理。倒计时同刻优先级、目标提前死亡和主人临时增益对衣匠的继承范围待核对 |
| 004 不死途 | 基础 1504、货币战争巡猎后台 150402，一至三星、战技、终结技、两种追击、队伍暴伤与零至六魂 | [不死途回归](../../../core/battle/tests/currency_wars/ashveil.rs)和[棋盘混编](../../../core/match/tests/character_lineup.rs) | 已接入首领原地转阶段和 4.8 自动选敌。独立增幅同区加算 |
| 005 卡芙卡 | 强化基础 1005、货币战争前台 100502，一至三星、零至六魂、秘技、追击、引爆与支配 | [专项回归](../../../core/battle/tests/currency_wars/kafka.rs)和[棋盘混编](../../../core/match/tests/character_lineup.rs) | 怪物控制分类与段数需要场景提供，实战对照见下文 |
| 006 克拉拉 | 基础 1107、玩法 110702 前后台、一至三星、零至六魂、反击与超级拼装 | [专项回归](../../../core/battle/tests/currency_wars/clara.rs)和[棋盘与改造](../../../core/match/tests/character_lineup.rs) | 已接入改造选择与战斗效果。候选抽取及特殊时序见下文 |
| 007 丹恒·饮月 | 基础 1213、玩法前台 121302、逆鳞、强化普攻、零至六魂、额外星魂、四项赋能与双龙吟 | [专项回归](../../../core/battle/tests/currency_wars/imbibitor_lunae.rs)和[棋盘选羁绊](../../../core/match/tests/character_lineup.rs) | 真实装备效果、反击削韧和回能待核 |
| 008 丹恒·腾荒 | 玩法后台 141402 一至三星、自动选同袍、战技、龙灵、零至六魂和双龙吟联动 | [腾荒专项](../../../core/battle/tests/currency_wars/permansor_terrae.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 选人权重合成及同袍退场、复活待核 |
| 009 雪衣 | 基础 1214、玩法前台 121402 一至三星、恶报、追击、枷锁灵柩、判官天平、行迹和零至六魂 | [专项回归](../../../core/battle/tests/currency_wars/xueyi.rs)和[棋盘交接](../../../core/match/tests/character_lineup.rs) | 玩法追击回能、零碎削韧取整和自动评分待核 |
| 010 白厄 | 基础 1408、玩法 140802 前后台一至四星、变身、薪火、盗火行者、行迹和零至六魂 | [专项及混编](../../../core/battle/tests/currency_wars/phainon.rs)和[备战至重开](../../../core/match/tests/character_lineup.rs) | 自动选招、特殊关进度、转化监听及满星奖励见[清理记录](cleanup.md) |
| 011 帕姆王 | 玩法专属量子后台 604202，一至三星、自动战技和终结技、开拓意志、两件专属植入物 | [战斗回归](../../../core/battle/tests/currency_wars/pom_pom.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 真伤分母与锁血量纲待实战核准 |
| 012 寒鸦 | 常规同谐 1215，货币战争物理后台 121502，承负、秘技、行迹、星魂和一至三星技能 | [战斗回归](../../../core/battle/tests/currency_wars/hanya.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 后台转火留印和自动选人待校准 |
| 013 缇宝 | 常规同谐 1403、货币战争前后台 140302，结界、追击、火箭零件、身高、行迹与星魂 | [战斗回归](../../../core/battle/tests/currency_wars/tribbie.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 开局同刻施放与火箭落地时点待实战核准 |
| 014 风堇 | 常规记忆 1409、货币战争前后台 140902，小伊卡、累计治疗、雨过天晴、虹、行迹与星魂 | [战斗回归](../../../core/battle/tests/currency_wars/hyacine.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 多人同时残血的虹消耗顺序和群疗叠层时点待核 |
| 015 千冶·刃 | 常规虚无 1507、货币战争前后台 150702，嘲讽、结界、强化攻击、充能追击、行迹、星魂与淬刀 | [战斗回归](../../../core/battle/tests/currency_wars/blade_sp.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 战中装备变化未接入，持刀并列、退界和开场时序待核 |
| 016 砂金·戏浪 | 常规欢愉 1513、货币战争前台 151302，热意、强化欢愉技、行迹、星魂与开战升星 | [战斗回归](../../../core/battle/tests/currency_wars/aventurine_sp.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 低费角色已验证到安装前，待实跑升星后的技能与核对三赌牌局分档 |
| 017 希露瓦 | 常规智识 1103、货币战争前台 110302，触电、天赋附伤、音阶弹射、电音摇滚、延期与引爆 | [战斗回归](../../../core/battle/tests/currency_wars/serval.rs)和[运营交接](../../../core/match/tests/character_lineup.rs) | 音阶封顶、秘技入场天赋和替换战技的触电概率待实测 |
| 018 刃 | 强化毁灭 1205、货币战争 120502 前后台，地狱变、累计失血、充能追击、低血回满和减伤转增伤 | [整队战斗](../../../core/battle/tests/currency_wars/blade_lineup.rs)、[低血和追击边界](../../../core/battle/tests/currency_wars/blade.rs)、[暂离换位](../../../core/match/tests/character_lineup.rs) | 后台锁血记账与护盾吸收、前台两种追击的回能待实测 |
| 019 藿藿 | 强化丰饶 1217、货币战争 121702，前台禳命、驱散与回能，后台灵灼、护灵符与群疗 | [专项回归](../../../core/battle/tests/currency_wars/huohuo.rs)、[暂离换位](../../../core/match/tests/character_lineup.rs) | 护灵符与二魂同时可用时的优先级、灵灼跨目标转移待实测 |
| 020 砂金 | 存护 1304、S2 130402 前后台，坚垣筹码、盲注、惊惶、追加投注与胜者通杀 | [战斗专项及十人混编](../../../core/battle/tests/currency_wars/aventurine.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 秘技权重与保底、自动战技评分、免控时点、追加投注取整待校准 |
| 021 黄泉 | 虚无 1308、S2 前台 130802，残梦、集真赤、三斩选人、独立奇缘星魂、五月雨 | [专项与混编](../../../core/battle/tests/currency_wars/acheron.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 五月雨品级与抽取时点待校准 |
| 022 昔涟 | 记忆 1415、S2 前台 141502，追忆、结界、德谬歌、黄金裔祝福与召唤羁绊 | [专项与混编](../../../core/battle/tests/currency_wars/cyrene.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 未接入角色的专属祝福、自动选人和实战判定见[清理清单](cleanup.md) |
| 023 姬子·启行 | 智识 1510、S2 前台 151002，助战技、同行协议、拓星者、开拓银轨 | [战斗专项](../../../core/battle/tests/currency_wars/himeko_nova.rs)、[整局换位与羁绊](../../../core/match/tests/character_lineup.rs) | 歼破真实组队、自动发射和特殊锁血见[清理清单](cleanup.md) |
| 024 镜流 | 毁灭 1212、S2 前后台 121202，转魄、朔望、月色与炼魄伏魔 | [战斗专项](../../../core/battle/tests/currency_wars/jingliu.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 六魂上限、连击与插大同窗见[清理清单](cleanup.md) |
| 025 符玄 | 存护 1208、S2 120802，穷观阵、分摊、抵控、回天 | [战斗专项与五人清理](../../../core/battle/tests/currency_wars/fu_xuan.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 特殊伤害及多人回天见[清理清单](cleanup.md) |
| 026 乱破 | 智识 1317、S2 131702，结印、分段选敌、附加击破与超击破 | [战斗专项](../../../core/battle/tests/currency_wars/rappa.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 后台充能与削韧见[清理清单](cleanup.md) |
| 027 爻光 | [共用欢愉运行时](architecture-review-030.md#爻光的运行时迁移)，欢愉 1502、S2 150202，结界、大吉大利、固定笑点额外时刻 | [战斗专项](../../../core/battle/tests/currency_wars/yao_guang.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 后台回能、附伤归属见[清理清单](cleanup.md) |
| 028 银狼 LV.999 | 欢愉 1506、S2 150602，隐藏分、变身、跨波弹射与控制台 | [战斗专项](../../../core/battle/tests/currency_wars/silver_wolf_999.rs)、[运营选择](../../../core/run/tests/roster.rs)、[整局传递](../../../core/match/tests/character_lineup.rs) | 盲盒、改件与扑满见[清理清单](cleanup.md) |
| 029 罗刹 | 丰饶 1203、S2 120302，白花之芽、急救、结界与净化 | [战斗专项](../../../core/battle/tests/currency_wars/luocha.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 自动评分见[清理清单](cleanup.md) |
| 030 椒丘 | 虚无 1218、S2 121802，烬煨、结界、额外结算持续伤害 | [战斗专项与混编](../../../core/battle/tests/currency_wars/jiaoqiu.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 抽取、互妨归属见[清理清单](cleanup.md) |
| 031 飞霄 | 巡猎 1220、S2 前台 122002，飞黄、追击、锁定选招、战勋 | [战斗专项](../../../core/battle/tests/currency_wars/feixiao.rs)、[整局结算](../../../core/match/tests/character_lineup.rs) | 星级赠送、天将增幅与提前击杀时点见下 |
| 032 大丽花 | 虚无 1321、S2 前后台 132102，共舞者、结界、败谢、追击与固定削韧 | [战斗专项](../../../core/battle/tests/currency_wars/dahlia.rs)、[暂离换位](../../../core/match/tests/character_lineup.rs) | 击破当段时序与六魂同分选人见下 |
| 033 赛飞儿 | 虚无 1406、S2 后台 140602，老主顾、记录、追击、真伤与翻飞之币 | [战斗专项](../../../core/battle/tests/currency_wars/cipher.rs)、[昔涟祝福](../../../core/battle/tests/currency_wars/cyrene.rs)、[整局累计](../../../core/match/tests/character_lineup.rs) | 终结技中途击杀、同生命上限换标与自动选招待实战对照 |
| 034 遐蝶 | 记忆 1407、S2 前后台 140702，新蕊、死龙、连携、晦翼、龙力和昔涟祝福 | [角色专项](../../../core/battle/tests/currency_wars/castorice.rs)、[忆灵生命](../../../core/battle/tests/timeline/memosprites.rs)、[祝福](../../../core/battle/tests/currency_wars/cyrene.rs) | 见下文 |
| 035 开拓者（欢愉） | 本体 8009、8010，S2 前后台 800902，指定欢愉技、升格、主播连播 | [专项](../../../core/battle/tests/currency_wars/trailblazer.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 036 娜塔莎 | 本体 1105、S2 110502，一至四星、零至六魂、持续治疗、急救和裂伤 | [专项](../../../core/battle/tests/currency_wars/natasha.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 037 白露 | 本体 1211、S2 121102，一至四星、零至六魂、弹射治疗、生息、致命救治和同羁绊增伤 | [专项](../../../core/battle/tests/currency_wars/bailu.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 038 云璃 | 本体 1221、S2 122102，前后台一至四星、零至六魂、格挡、勘破、锋还和装备倍率 | [专项](../../../core/battle/tests/currency_wars/yunli.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 039 花火 | 强化本体 1306、S2 前台 130602 一至四星，零至六魂、幻相、谜诡、谜语和战技点储备 | [专项](../../../core/battle/tests/currency_wars/sparkle.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 040 知更鸟 | 本体 1309、S2 前台 130902 一至四星、零至六魂、咏叹调、协奏、附伤和倒计时加速 | [专项和混编](../../../core/battle/tests/currency_wars/robin.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 见下文 |
| 041 流萤 | 强化本体 1310、S2 前台 131002 一至四星、零至六魂、完全燃烧、超击破和超新星过载 | [专项和混编](../../../core/battle/tests/currency_wars/firefly.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 多段跨击破和开场竞争见下文 |
| 042 星期日 | 本体 1313、S2 前后台 131302 一至四星、零至六魂、战技拉条、蒙福、召唤轴和忆灵 | [战斗及混编](../../../core/battle/tests/currency_wars/sunday.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 传统轴速度与自动选人待实战对照 |
| 043 大黑塔 | 本体 1401、S2 前台 140102 一至四星、零至六魂、解读、灵感、谜底、智识与群攻 | [战斗及混编](../../../core/battle/tests/currency_wars/the_herta.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 同强度选敌和强化战技结算待实战核对 |
| 044 万敌 | 毁灭 1404、S2 前后台 140402 一至四星、零至六魂、血仇、两种强化战技与反击王 | [战斗及混编](../../../core/battle/tests/currency_wars/mydei.rs)、[整局换位](../../../core/match/tests/character_lineup.rs) | 后台入态生命、同装备数选人和自动评分待实战核准 |

### 044 万敌

- [本体](../../../core/battle/src/characters/destruction/mydei.rs)的 160 能量和 200 点天赋充能分别结算。普通战技可在零战技点时使用。消耗 100 点充能进入血仇，按提高后的上限治疗并拉条。血仇接管回合招式，保留手动终结技和选人。弑神登神消耗 150 点充能，六魂为 100 点，额外回合优先使用最新终结技标记，施放期间暂停充能。首条行迹保留前三次致命伤后的血仇，第四次治疗并退出。
- [S2](../../../core/battle/src/currency_wars/characters/destruction/mydei.rs)前台按开场生命快照计算受击充能。后台事件 62536 入场开启血仇，前台累计治疗每满 2000 点触发回复。反击激活时从前台反击成员中选装备最多者，同数按最终站位。未激活时取前台一号位。依据 GridFightTraitBasicInfo、GridFightTraitEffect 和队伍传入的成员、装备与激活状态。
- 本地 `TurnBasedGameData@1d1c113d0` 对齐 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank、GridFightRankSkillModify、GridFightRoleAutoWeight、Mydeimos 技能和 AI 脚本。二魂对后台联动回复乘 1.2，四魂给弑神登神第四参数加 0.2。按 4.8 表值与伤害后的治疗任务取 70% 和 90%，与[公开玩法页面](https://wiki.biligame.com/sr/货币战争/万敌)的 20% 有差异，待实测。常规机制参考 [Prydwen](https://www.prydwen.gg/star-rail/characters/mydei) 和 [TapTap](https://www.taptap.cn/moment/651393655860365879)。
- 后台入态脚本未见直接补满指令。当前以生命 1000 入场，上限提高至 1500 后当前生命保持 1000，首动消耗 350，获得 70 点充能。若实战保持生命比例，则会剩余 975、获得 105 点充能。保留这组对照。

### 043 大黑塔

**验收状态**　已接入敌方被击败后的解读转移。敌方逃离、进入和结束不可选状态的独立通知尚缺，对应脚本回调待接入。

S2 的 `Skill21_Phase02` 先读取攻击倍率需要的层数，保留旧标记，再依次加天赋 10 层、星魂分支 1 或 15 层和战技模板 1 层。关闭行迹、初始 42 层时，回归检查零魂 54 层、一魂 68 层。此处依据本地 4.8.0 脚本，待实战核准。

- [本体](../../../core/battle/src/characters/erudition/the_herta.rs)按 4.8.0 的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、技能脚本与自动选敌配置实现。本体每名敌人入场 1 层解读，每波优先给强敌追加 25 层，上限 42。终结技重排层数并立即行动，普攻可保留灵感。参考 [KQM 大黑塔机制](https://hsr.keqingmains.com/the-herta/)与[中文技能资料](https://wiki.biligame.com/sr/大黑塔)。
- [S2 前台](../../../core/battle/src/currency_wars/characters/erudition/the_herta.rs)按 GridFightRoleStar、GridFightFrontSkill 和玩法脚本替换天赋。初始 42 层，上限 999。每满 42 层增加一档易伤，四档星级每档分别为 3%、4%、5%、6%。智识与群攻按参战成员去重，四魂加速只看真实命途。后台保留阵容贡献。
- 自动战技按邻位和强度评分，强化战技另读解读层数。回归覆盖手动选人、击杀转移、终结技重排、寒鸦混编反序组装与诊断回放。同分选敌、连续退场和 S2 强化战技的层数变化保留实战校准。

### 042 星期日

- [同谐本体](../../../core/battle/src/characters/harmony/sunday.rs)和[技能](../../../core/battle/src/characters/harmony/sunday/actions.rs)按 4.8.0 `TurnBasedGameData@1d1c113d0` 的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig 及 Avatar_Sunday_10_Ability 实现。行迹分别提供 40 点保底、首波 25 点能量及战技净化。每次施放对主目标及当时在场的忆灵各解除最新一条可驱散负面状态。秘技增伤由首个战技或终结技消耗。
- 战技让非同谐目标先行动，在场召唤物随后行动。传统计时轴沿用主人面板，一魂对本人和召唤物分别提供 16% 与 40% 无视防御。忆灵独立持有增益，后入场时跳过先前的单体加成。交叉核对[行动顺序](https://news.17173.com/z/xqtd/content/11292024/195435167.shtml)、[KQM 星期日](https://hsr.keqingmains.com/q/sunday-quickguide/)和[忆灵机制](https://hsr.keqingmains.com/misc/memosprite-mechanics/)。
- 蒙福按星期日自己的三次回合开始计时。对自己开大保留原目标，改选他人或星期日无法战斗时撤销原蒙福。二魂首次开大恢复两点战技点，四魂自身回合开始回能，六魂天赋最多三层，溢出暴击率按两倍换算暴伤。
- [S2](../../../core/battle/src/currency_wars/characters/harmony/sunday.rs)对照 GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank、GridFightRankAttachment、GridFightRoleAutoWeight、前台与后台 62528 的 Sunday_10 脚本及 ComplexSkillAI。四档基础连击率为 15%、20%、30%、40%。前后台终结技给蒙福者加速，并为全队提供暴伤。后来入场的忆灵可领取全队暴伤。后台自动选择前台角色，战技不耗点，终结技自带 40 点回能保底。前台保底取决于第一行迹。
- 已查 GridFightBackEquipment。后台光锥 23034 五档全队独立增伤为 6%、9%、12%、15%、18%。当前由有效面板承接，账号光锥及叠影尚未自动传入。GridFightSpecialModify、GridFightCyreneModify、GridFightFrontSpecialSP 中未查到该 S2 角色的额外条目。传统轴同步加速按技能文字实现，脚本明确列出的是主人与忆灵，需实战核对。

### 041 流萤

- [本体](../../../core/battle/src/characters/destruction/firefly.rs)用 4.8.0 `TurnBasedGameData@1d1c113d0` 的强化组 11310。用 AvatarEnhancedSkill、AvatarEnhancedSkillTree 和 AvatarEnhancedRank 对照前后差异，再查 AvatarSkillConfig、AvatarRankConfig 和 Avatar_Advanced_Sam_00_Ability。强化战技在伤害前给主目标及邻位植入两回合火弱点。行迹在击破特攻 150% 和 300% 时分别按 100% 和 150% 转化。对照[强化改动](https://esports.gg/news/honkai-star-rail/firefly-novaflare-buffs-4-2/)和[削韧分析](https://www.miyoushe.com/sr/article/60496882)。
- [天赋与行迹](../../../core/battle/src/characters/destruction/firefly/talent.rs)在开战补足半能量，满能解负面。完全燃烧自带速度 70 的独立倒计时。强化攻击每击破一名敌人延后 10%，本次变身最多三次。二魂的额外回合按自身自然回合重置。秘技每波先植入再伤害。组装传入基础攻击与速度、击破等级系数、单位和面板击破特攻，启用削韧时提供敌方韧性与弱点。
- [S2 前台](../../../core/battle/src/currency_wars/characters/destruction/firefly.rs)取 GridFightRoleStar、GridFightFrontSkill 13100298 与 13100299 四档。ConfigCharacter 的 SkillPC01 对应 Avatar_GridFight_S2_Sam_00_Ability。首波战吼进入常驻完全燃烧，行动提前 100% 并回满能量。后续波次保留能量。Skill32 的 ComplexSkillAI 归入 DamageAndBuff。强化战技按 Avatar_Sam_00_ComplexSkillAI 的 Skill21Groups 和 LockWeakness 评估敌人强度、邻位、火弱点和锁韧。专项对比普通三敌和边位首领。速度每满 35、30、25、20 点增加一点基础削韧。强化普攻、战技额外固定回能 10、15。超新星过载按 40% 和 60% 分两段攻击全体。
- [超击破结算](../../../core/battle/src/engine/effects/breaks/super_break.rs)在每段开始判断转化资格，攻击结束按目标分别汇总技能和行迹。回归覆盖开打前已击破、首段击破、末段击破、首笔转化致死后复活。待实战对照大丽花结界下的提前转化、跨击破段计量及多名角色同时开场时的先后。

### 040 知更鸟

按 4.8.0 `TurnBasedGameData@1d1c113d0` 核对 Avatar_Robin_00_Ability、技能 130901–07、行迹、星魂和 S2 13090202、03、99 系列。交叉参考[角色指南](https://www.hoyolab.com/article/28292181)与[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/知更鸟)。

[本体](../../../core/battle/src/characters/harmony/robin.rs)普攻三段计一次攻击。秘技每波恢复 5 点能量，行迹只在首波提前 25%。咏叹调按本人回合开始计时。协奏拉起其他队友，暂停本人行动条并免疫控制。独立计时条速度 90，到期时本人立即行动。友方每次攻击后从本次命中的存活对象中随机选一人，附伤固定暴击，暴伤 150%，六魂前八次为 600%。

[S2 前台](../../../core/battle/src/currency_wars/characters/harmony/robin.rs)开场直接施加咏叹调。协奏内先结算天赋回能，达到上限后每次攻击为倒计时增加基础速度的 10%、15%、20%、25%，否则额外恢复 2、2.5、3、3.5 点能量。加速保留已走过的距离。自动模式在队友行动期间等待终结技窗口，手动权限独立。天赋恰好回满时的先后顺序、目标侧暴伤修正和传统召唤物触发资格待实机对照。

### 039 花火

按 4.8.0 `TurnBasedGameData@1d1c113d0` 核对强化技能组 1130601–07、行迹 11306101–03、星魂 1130601–06 和 GridFightFrontSkill 1306020301–04。参照[英文图鉴](https://wiki.hoyolab.com/pc/hsr/entry/1807?lang=en-us)、[花火](https://wiki.biligame.com/sr/花火)与[货币战争花火](https://wiki.biligame.com/sr/货币战争/花火)。

[强化本体](../../../core/battle/src/characters/harmony/sparkle.rs)增加两点战技点上限，四魂再加一点。整队先汇总上限，饮月再生成强化档位。战技给队友提前 50% 行动，对自己施放时仅获得增益。幻相按实付点数叠至三层。谜诡按攻击者持有状态增加每层易伤。终结技回六点，四魂再回一点，溢出最多存十点。我方角色回合结束时按缺口补点。

[S2 前台](../../../core/battle/src/currency_wars/characters/harmony/sparkle.rs)终结技额外施加谜语，易伤为每星 6% 加每层身高 6%，持续三个花火回合。公开图鉴三星写作 12%，本版 1306020303 取 18%。场上有阿哈时刻时每星获得 10 笑点。后台仅参与运营羁绊统计。

用户实测花火无法战斗时，已有战技点保持不变。被动监听器的 OnDestroy 仅说明销毁时的处理，角色倒下和白厄使队友离场均不据此扣点。模拟沿用组装时的上限。倒下后能否从低余额重新补至原上限仍需独立核实。自动战技沿用队伍输出评分，终结技按 OnlyBuff 排序。真实暴击需求权重、谜语仍生效时终结技评分乘 0.2 对自动插入顺序的影响待校准。

### 038 云璃

按 4.8.0 `TurnBasedGameData@1d1c113d0` 的 AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig、GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank 和云璃战斗脚本核对。

[本体](../../../core/battle/src/characters/destruction/yunli.rs)储能上限 240，终结技消耗 120。格挡期间受击时以勘破·灭替代反击，未受击时在回合结束发动勘破·斩。第一行迹使下一次斩替换为灭，六魂在敌方主动施放技能时补判。勘破保留追加攻击分类并视为终结技伤害。[前台](../../../core/battle/src/currency_wars/characters/destruction/yunli_front.rs)按星级取独立的勘破倍率。参照[云璃图鉴](https://wiki.biligame.com/sr/云璃)、[行迹说明](https://www.gamersky.com/handbook/202407/1795016_3.shtml)和 [KQM 机制分析](https://hsr.keqingmains.com/q/yunli-quickguide/)。

[后台](../../../core/battle/src/currency_wars/characters/destruction/yunli.rs)没有自然回合。前台角色受击后可消耗锋还反击，敌人退场时重选。终结技直接发动勘破·灭并补充锋还，最多三层。本人追加攻击和其他队员伤害分别按各自的普通装备件数计算，最多三件，排除植入物。参照[货币战争云璃](https://wiki.biligame.com/sr/货币战争/云璃)，版本差异按 S2 战斗事件 62518 处理。

天赋每次独立受击额外回能 15。普通反击按 SPBase 10 乘 Counter_Phase02 的 0.5 回能 5。勘破按 SkillP01 主目标分段合计回能 10，秘技触发时也沿用此值。格挡持续至勘破出队，同名反击等待时按 AbilityOwnerInsertUnusedCount 合并请求。当前 S2 前台自动选择沿用本体评分。实战待核对勘破回能、连续攻击期间的排队、回合收尾插入终结技的格挡期限和跨波次中止后的反击。

整局通过 `CharacterBuild.equipment_ids` 传入实际生效的装备，含腾荒给饮月的复制装备。普通装备计数按本场覆盖，未穿戴普通装备时清理模板旧值。4.8 的 71 个植入物编号已与 GridFightEquipment 比对，数据升级时复查。战斗内临时装备的发放效果需同步更新普通装备件数。

### 037 白露

按 4.8.0 `TurnBasedGameData@1d1c113d0` 的 AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig、GridFightBackBESkillConfig、GridFightBackRoleRank 和白露本体、S2 后台战斗脚本核对。

[本体](../../../core/battle/src/characters/abundance/bailu.rs)与 S2 前台共用技能。战技指定首个治疗对象，再独立随机选取两次，允许重复，每次保留上一段的 85%。秘技和终结技赋予生息，一魂在生息消失时检查是否满血。致命救治按白露的面板计算，全场次数由全队共用。参照[白露图鉴](https://wiki.biligame.com/sr/白露)、[英文技能说明](https://www.prydwen.gg/star-rail/characters/bailu)和[受控与救治说明](https://news.17173.com/z/xqtd/content/03212024/144428185.shtml)。

[后台](../../../core/battle/src/currency_wars/characters/abundance/bailu.rs)自动治疗前台。生息常驻，增加生命上限、减伤并在受击后治疗。一魂按目标分别计算满血回能冷却。整局组装把每人实际拥有的羁绊写入 `TeamBuild.member_traits`，白露按共有羁绊追加一次增伤。门槛未达也计入，同一人共享多个羁绊仍只追加一次。参照[货币战争白露](https://wiki.biligame.com/sr/货币战争/白露)。

4.8 本体终结技对已有生息执行 LifeTime 加一。回归验证续期后保留剩余次数和原治疗快照。后台一魂在持续满血时按各自第 1、4、7 回合触发。生命上限增加沿用引擎现有行为，当前生命数值保持不变。实战待核对开场生命比例、多段致命伤的救治顺序及战斗中新增忆灵能否补领常驻生息。

### 036 娜塔莎

按 4.8.0 `TurnBasedGameData@1d1c113d0` 的角色技能、行迹、星魂、S2 星级和后台战斗事件 62503 核对。[本体](../../../core/battle/src/characters/abundance/natasha.rs)和 S2 前台共用技能。战技持续治疗与二魂分别计时，施放时保留治疗者面板，每跳重判目标当前生命比例。生命恰为 30% 时仍有天赋加成。对照[娜塔莎图鉴](https://wiki.biligame.com/sr/娜塔莎)和 [HoYoLAB 机制分析](https://www.hoyolab.com/article/20568663)。

[后台](../../../core/battle/src/currency_wars/characters/abundance/natasha.rs)自动扩散普攻并施加裂伤，终结技治疗前台并逐人驱散，持续治疗每跳读取治疗者当前加成。急救最多三次，敌人死亡从零回充时立即检查最低生命比例的前台角色。裂伤按施加时攻击力封顶，自然跳伤和卡芙卡引爆都读取当前阶段生命上限。公开对照见[货币战争娜塔莎](https://wiki.biligame.com/sr/货币战争/娜塔莎)。

实战待核对一魂受控期间的自救、回合开始时持续治疗与其他效果的先后、自动治疗临界选择。当前前台终结技在最低生命比例不高于 50% 时自动释放。

### 035 开拓者（欢愉）

[本体](../../../core/battle/src/characters/elation/trailblazer.rs)和 [S2](../../../core/battle/src/currency_wars/characters/elation/trailblazer.rs)采用 4.8.0 `TurnBasedGameData@1d1c113d0`。核对男女主角 PlayerBoy_40 和 PlayerGirl_40、S2 前后台战斗脚本、GridFightFrontSkill、GridFightBackBESkillConfig 与星魂表。公开资料见[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/开拓者•欢愉)、[英文机制说明](https://www.icy-veins.com/honkai-star-rail/elation-trailblazer-guide-best-builds)和 [Prydwen](https://www.prydwen.gg/star-rail/characters/trailblazer-elation/)。

- 普攻两段单攻，战技群攻并按队伍最高好活当赏结算附伤。欢愉技先弹射八次，末段由存活可选敌人均分。每次完整攻击后固定回能和获得笑点。
- 终结技驱散控制、提供暴伤。目标有欢愉技时单独施放一次，保留共享笑点。其他目标行动提前一半。升格后选中星神★阿哈，开拓者先按全队最高好活当赏施放三倍倍率欢愉技，阿哈再按本次伤害的 20% 均分真伤。
- S2 前台保留本体操作。后台自动施放战技，终结技只选前台。终结技连播按星级最多存一至三点充能，转移人气主播时保留充能。免费重放不再触发自身连播，重放受限时改给额外回合。
- 秘技按单次抽取模拟，暂用 0 至 99 中达到 60 视作大成功。探险脚本的跨战未中奖次数、保底及概率阈值还需采样核实。自动选友按输出标签、命途、升格和 S2 战力加分计算，待核对同分及权重全零时的分布。重放遇到特殊终结技的交互仍需实战校准。

### 034 遐蝶

[本体](../../../core/battle/src/characters/remembrance/castorice.rs)和 [S2](../../../core/battle/src/currency_wars/characters/remembrance/castorice.rs)使用 4.8.0 `TurnBasedGameData@1d1c113d0`。核对 Avatar_Castorice_00_Ability、Servant_CastoriceServant_00_Ability、Avatar_GridFight_S2_Castorice_00_Ability、后台两份 S2 战斗事件、前后台技能表和 GridFightTraitLayer 200602。公开对照见[本体图鉴](https://wiki.biligame.com/sr/遐蝶)、[入画奇航](https://wiki.biligame.com/sr/货币战争/遐蝶)、[英文技能分析](https://www.prydwen.gg/star-rail/characters/castorice)和[昔涟祝福](https://wiki.biligame.com/sr/昔涟)。

- 本体的 `TeamBuild.world_level` 达到 5 时按 80 级计算新蕊上限，其他情况按参战角色最高等级计算，缺省时采用后者。S2 固定为 120000。未用秘技召龙入场时，本体和前台获得 30% 新蕊。普通战技按当前生命扣血，最低保留一点，战技点保持原值。
- 本体和前台召龙后切换为连携。死龙按生命点数接受补给，普通治疗不直接恢复龙血。每次吐息重新判断可用操作，手动可选龙爪结束，末回合强制连续吐息。二魂优先消耗炽意。前台死龙溢出在退场时结转。
- 账号持有遐蝶或试用遐蝶实际参战时启用全局技。组装时用 `TeamBuild.castorice_global_ready` 传入账号持有情况，用 `castorice_trial` 标明试用。持有情况缺省时从基础遐蝶参战推断，单独上阵 S2 棋子无法证明账号持有。账号库自动读取待接入。月茧保护同一次行动中受到致命伤的队员，受治疗恢复到一点以上或获得护盾后解除，否则在获救后的第二个自然回合开始时倒下。
- 后台自动召龙。按前台失血和治疗量积攒新蕊，满值发动晦翼，结算后召回新龙。保命按致命伤发生前的余额判断，每场一次。召唤羁绊生效时按召唤次数记录龙力。
- 昔涟对本体及 S2 前台的专属祝福允许新蕊积至两倍。终结技清账前按完整百分点记录溢出，召唤时按敌人数确定本次晦翼额外倍率。后台计入黄金裔人数。
- 实战待核对后台保命和其他救援同时满足时的优先级、晦翼排队期间保命扣费的处理，以及龙力和昔涟祝福同时生效时的加算顺序。当前按晦翼出手前复查余额、两项倍率加算处理。

### 033 赛飞儿

[本体](../../../core/battle/src/characters/nihility/cipher.rs)与 [S2 后台](../../../core/battle/src/currency_wars/characters/nihility/cipher.rs)按 4.8.0 `TurnBasedGameData@1d1c113d0` 的 Avatar_Cipher_00_Ability、BattleEvent_GridFight_S2_Cipher_00_Ability、角色技能、行迹、星魂及 GridFightBackBESkillConfig 核对。公开对照见[本体图鉴](https://wiki.biligame.com/sr/赛飞儿)、[英文机制说明](https://www.prydwen.gg/star-rail/characters/cipher)与[货币战争入画奇航](https://wiki.biligame.com/sr/货币战争/赛飞儿)。

- 缺少老主顾时按生命上限选人。本体战技与终结技允许指定新目标。后台战技重新选取生命上限最高者，群体施加虚弱。队友攻击命中老主顾时申请追击，每个自身回合最多一次。
- 按实际结算的非真实伤害记账，排除溢出。终结技单体真伤分五段，后续真伤由仍存活的技能目标均分。本体按扩散范围，后台按全体。六魂结算后保留部分记录。
- 昔涟的专属祝福按当前老主顾分配两档减防，换标后同步刷新。资料为 AvatarServantSkillConfig 的 1141520 和 Servant_CyreneServant_00_Ability。
- 后台每消灭一名敌人累积一点翻飞之币充能，每十点提高后续记账倍率。结算有效战果后再推进路线，首领前按每十五点一金币发放。奇美拉基础充能随[花园](../run/README.md#奇兽花园)重算，战后仅写回实际累计。阿哈同名奇缘按购买规则独立处理。

### 032 大丽花

[本体](../../../core/battle/src/characters/nihility/dahlia.rs)与 [S2](../../../core/battle/src/currency_wars/characters/nihility/dahlia.rs)采用 4.8.0 私有快照 `TurnBasedGameData@1d1c113d0`。本体核对 AvatarSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig 和 Avatar_Constance_00_Ability。玩法核对 GridFightRoleBasicInfo、GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig 及 BattleEvent_GridFight_S2_Constance_00_Ability。公开对照见[中文本体](https://wiki.biligame.com/sr/大丽花)、[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/大丽花)与 [Prydwen](https://www.prydwen.gg/star-rail/characters/the-dahlia)。

- 本体优先与发起战斗的队友共舞。组队时用 `TeamBuild.initiator` 指定实例，缺省或失去舞伴时按在场队友的击破特攻选人。秘技开战时展开结界，额外转化限开战者对已击破目标的开场削韧。开战者的攻击由场景或对应角色提供。需要削韧结算时给实际攻击者提供 `CharacterBuild.break_damage`，并设置敌人韧性和弱点。
- 结界在扩散战技前展开。未破韧时按弱点和无视比例取有效削韧，锁韧期间实际扣除为零，仍可转化有效削韧。对照[锁韧讨论](https://www.reddit.com/r/FireflyMains/comments/1u6dmaa)及[弱点匹配讨论](https://www.reddit.com/r/ConstanceMains/comments/1purs05)。一魂提高同一笔共舞转化的倍率，额外固定削韧逐敌记录，复活和原地转阶段后重置。
- S2 前后台均按实际参战角色总星级加穿透。前台替换天赋，后台开场自动施放战技并持续展开结界。后台回合开始的追击由配置中的 `MDF_InsertNoCost` 标记免计次，队友攻击触发的追击单独按星级限次。终结技先施加败谢，再对存活目标均分伤害。每个目标各自承受完整削韧。
- 回归覆盖本体和前后台一至三星、零至六魂、手动分支、自动重放、混编换序与暂离换位。击破当段暂按段首判断转化资格，普通击破先结算，随后按该段有效削韧转化一次。后台六魂使用前台累计有效伤害，同分取站位靠前者。两项保留实战核对，分别用刚好破韧的一击和两名前台同伤的追击录像比对。
- 本体共舞候选并列也按阵位顺序取首位。前台自动在结界存续时，战技点不超过 3 点用普攻，达到 4 点可刷新结界。手动仍可自行选择。后台开场战技按扩散覆盖、火弱点、韧性和敌人强度评分，当前生命值最低者加分，同分按阵位取首位。后续弹射仍走随机选择。
- 自动行为依据两份 Global_FactorGroups 中的击破与邻位评分及 Sam 单体评分。当前用剩余韧性是否为正和普通、精英、首领分档近似评分。生命值排序方向、同分顺序和刷新阈值待实战复核。固定队友缺少元素或击破面板时，无法复现其属性相关的固定削韧。

### 031 飞霄

[本体](../../../core/battle/src/characters/hunt/feixiao.rs)构造飞黄获取规则和[终结技](../../../core/battle/src/characters/hunt/feixiao/ultimate.rs)。货币战争入口接入后台计数、战勋、扩散和收尾效果，最后统一安装一次。连续两次施放时，后一次按前一次结束后的战勋重新计算段数、目标和倍率。

- [本体](../../../core/battle/src/characters/hunt/feixiao.rs)与[逐段终结技](../../../core/battle/src/characters/hunt/feixiao/ultimate.rs)采用 4.7 私有快照 `TurnBasedGameData@dfdfe3337` 的 AvatarSkillConfig、角色行迹与星魂配置。对照[中文机制解析](https://news.17173.com/z/xqtd/content/09042024/234548125.shtml)、[追击换目标](https://news.17173.com/z/xqtd/content/09222024/191857296.shtml)、[削韧数据](https://news.17173.com/content/09062024/163019755.shtml)和 [KQM](https://hsr.keqingmains.com/q/feixiao-quickguide/)。完整攻击计一次，战技自带追击独立结算。满 12 点额外保留半点进度。二魂每回合前六次符合条件的追击各提供一点。秘技牵引数由场景变量 `feixiao/dragged` 提供，缺省为一。
- 终结技启动时选择主目标并支付六点。手动在每次 `SegmentTarget` 选择闪裂刃舞或钺贯天冲，自动按每段开始时的击破状态选择。目标退场或等待转阶段时结束本次连击，保留原目标绑定。专项覆盖手动分叉、击破后换招、跨波追击、三档星级与零至六魂混编回放。
- [S2](../../../core/battle/src/currency_wars/characters/hunt/feixiao.rs)依据 GridFightRoleStar、GridFightRankAttachment、GridFightFrontSkill、GridFightRoleGlobalModifier 的 122002 条目及[入画奇航图鉴](https://wiki.biligame.com/sr/货币战争/飞霄)。前台每两次、后台每一次攻击提供一点飞黄。执旗、飞骑、云麾、天将从有效战勋 0、20、60、120 起生效，分别攻击 6、9、9、15 段后收尾。前两档扩散，后两档覆盖其他敌人。
- [整局入口](../../../core/match/src/assembly.rs)通过 `BattleStartExt::finish_battle` 从胜负已定的战果写回 `feixiao/merit`。重试、暂离、过期尝试与无效结果不累计。纯运营模拟沿用原有战勋。当前按一至三星分别加 0、10、30 点计算勋阶，赠送与实际累计分开。本次施放结束后加一战勋，天将每多两点对各段和尾击追加倍率。升星后再降星、刚好跨档、主目标提前死亡时的剩余扩散，以及后台追击与二魂叠加仍需同版本录像校准。

### 030 椒丘

- [本体](../../../core/battle/src/characters/nihility/jiaoqiu.rs)按 4.7 `TurnBasedGameData@dfdfe3337` 的 1218 技能、行迹、星魂与角色能力配置实现，参照 [Prydwen](https://www.prydwen.gg/star-rail/characters/jiaoqiu)。烬煨按层数增易伤，灼烧每个状态结算一次。战技扩散判定后对中心再判定一层。终结技先统一最高层数，结界的作用范围包含不可选敌人，伤害仍受选敌规则约束。
- [S2 前台](../../../core/battle/src/currency_wars/characters/nihility/jiaoqiu.rs)采用 GridFightFrontSkill 12180204xx、12180299xx 和[玩法图鉴](https://wiki.biligame.com/sr/货币战争/椒丘)。一星 10 级烬煨的通用易伤和持续伤害易伤各从 12% 起步，后续每层各加 4%，五层合计 56%。与 6 级的 9%、3% 分开回归。开场被动回能 50，结界在敌方回合开始时判定额外引爆，按星级最多选 2、3、4 个持续伤害状态。后台只计入阵容。
- 混编固定罗刹、椒丘、爻光和卡芙卡的位置，交换登记顺序，以三个星级、零至六魂、种子 1、42、123 对照行动值、双方生命、能量和战技点。整局重进检查前台、后台、调回前台和外部决策权限。

### 029 罗刹

- [本体](../../../core/battle/src/characters/abundance/luocha.rs)按同一快照的 1203 技能、行迹、星魂和能力配置实现，参照 [Prydwen](https://www.prydwen.gg/star-rail/characters/luocha)。白花之芽叠满后申请展开结界，受控期间保留层数，实际开结界时清零。急救包含恰好半血，二魂读取治疗前生命，低于半血提高治疗，半血及以上给盾。结界治疗按攻击完成触发，群攻按一次处理。
- [S2 前后台](../../../core/battle/src/currency_wars/characters/abundance/luocha.rs)参照 GridFightFrontSkill、GridFightBackBESkillConfig 和[玩法图鉴](https://wiki.biligame.com/sr/货币战争/罗刹)。开场常驻结界，主动治疗积攒次数，后台上限四层。本体和 S2 按[实际损血顺序](design.md#目标顺序与急救)登记急救对象，当前行动结束后再治疗。S2 有剩余次数时可连续急救。后台主动战技治疗最低生命比例前台并净化，结界分别治疗攻击者与其他前台。

### 028 银狼 LV.999

[运行时迁移与对照](architecture-review-030.md#银狼的运行时迁移)覆盖三人混编、隐藏分跨档、防火墙、二魂连续跨波和最后一弹清场后补尾击。

- [本体](../../../core/battle/src/characters/elation/silver_wolf_999.rs)按 4.7 `TurnBasedGameData@dfdfe3337` 的 1506 技能、行迹、星魂和角色能力配置实现，参考 [Prydwen](https://www.prydwen.gg/star-rail/characters/silver-wolf-lv-999)。隐藏分独立存储，60 分开放终结技。进入无敌玩家后立即行动，普通欢愉技改为六次弹射。强化普攻按百弹、三次盲盒及尾击结算。清场时保存剩余弹数、盲盒和原回合类型，下一批敌人到场后续打，完成时统一扣次。
- [S2 前台](../../../core/battle/src/currency_wars/characters/elation/silver_wolf_999.rs)按 GridFightFrontSkill 15060297 至 99 和 GridFightRoleStar 150602 开场加 60 分，额外回合强化普攻免扣次。普攻按星级借用 60%、70%、80%，欢愉技借用 100%。[公开页面](https://wiki.biligame.com/sr/货币战争/银狼LV.999)混有旧赛季升费和不同三星数值，当前采用 4.7 的 1506029703 和 GridFightSPSilverWolfChoose。上阵和升星由[运营选择改件](../run/README.md#银狼-lv999-控制台)。后台只计入阵容。
- [专项测试](../../../core/battle/tests/currency_wars/silver_wolf_999.rs)覆盖 21 个改件逐项安装及速度、非法组合回滚、变身退出、二魂额外回合和阿哈属性借用。二魂达分奖励采用普通额外回合顺序，跨波续射使用连携顺序。第 25 弹清场时保留 75 弹和 3 个盲盒，续打先开盒。触发位置仍需对照游戏。

### 027 爻光

- [本体](../../../core/battle/src/characters/elation/yao_guang.rs)按同一 4.7 快照的 1502 技能、行迹、星魂与 StageAbility_Elation 实现，参考 [Prydwen](https://www.prydwen.gg/star-rail/characters/yao-guang)。普攻四段扩散，秘技开场免费施放战技。结界动态分享欢愉度。大吉大利随机选一个命中目标，耗点攻击再触发一次，使用攻击者与爻光中较高的欢愉度。
- [S2 后台](../../../core/battle/src/currency_wars/characters/elation/yao_guang.rs)按 GridFightBackBESkillConfig 150202、GridFightBackRoleRank 和[玩法资料](https://wiki.biligame.com/sr/货币战争/爻光)开场施放结界。大吉大利按命中名单去重，欢愉技借用阿哈属性。前台沿用本体。
- 终结技在当前动作结束后插入完整阿哈时刻。参演者按顺序施放，压轴最后，结束时按固定笑点发放好活当赏并按存活人数补点。常规行动条继续推进。[回归](../../../core/battle/tests/currency_wars/yao_guang.rs)中零魂单人开场有 1 点，终结技加 5 点，额外时刻按 20 点结算，结束补 1 点，速度 200 的常规时刻在 50 AV 读取 7 点。

### 026 乱破

- [本体](../../../core/battle/src/characters/erudition/rappa.rs)用 4.7 `TurnBasedGameData@dfdfe3337` 的 1317 技能、行迹、星魂和 Avatar_Rappa_00 配置。参考 [Prydwen](https://www.prydwen.gg/star-rail/characters/rappa) 和[分段操作说明](https://xin.18183.com/cn/wiki/4451407.html)。终结技给予额外回合和 3 点彩墨。前两段分别选择中心进行扩散，末段自动群攻，整次消耗 1 点彩墨。第二段后锁定充能，末段新击破所得留到下次。具体接口见[分段操作](stepping.md#分段操作)。
- [S2](../../../core/battle/src/currency_wars/characters/erudition/rappa.rs)前台调用本体。后台按 GridFightRoleStar、GridFightBackBESkillConfig 13170218xx、04xx、99xx 和 BattleEvent_GridFight_S2_Rappa_00 的 Skill14 处理。永久结印，每点充能固定加速 2。首领击破额外加 4 点。无额外增益、同一主目标、有虚数弱点且韧性充足时，一次后台强化普攻主目标、邻位、其余分别削韧 75、45、15。二魂提高前两段主目标的击破效率。
- 组装方提供 `CharacterBuild.break_damage`、敌人当前及最大韧性和弱点。单阶段首领写入 `Mechanics.boss_enemies`，多阶段首领由引擎识别。缺少击破面板时沿用普通伤害路径，评估击破阵容时须补齐输入。独立附加击破伤害可作用于未破韧目标。本体行迹在本次击破计算前施加易伤，后台在击破后施加。

### 025 符玄

- [本体](../../../core/battle/src/characters/preservation/fu_xuan.rs)按 4.7 `TurnBasedGameData@dfdfe3337` 的 1208 技能、行迹、星魂及 Avatar_FuXuan_00 配置。穷观阵先分摊，再按承伤者分别计算减伤和护盾。控制抵抗覆盖同一敌方行动，二魂每场一次，在触发行动内保护多人。参考 [KQM](https://hsr.keqingmains.com/fu-xuan/) 与[续阵时点说明](https://m.hupu.com/bbs/62180827.html)。自动战技后接两次普攻，最后一回合续阵仍享受额外回能，未刷新则在回合结束撤阵。
- [S2](../../../core/battle/src/currency_wars/characters/preservation/fu_xuan.rs)前台调用本体。后台依据 GridFightBackBESkillConfig 12080299xx、98xx、97xx、03xx 和 BattleEvent_GridFight_S2_FuXuan_00 配置。[公开图鉴](https://wiki.biligame.com/sr/%E8%B4%A7%E5%B8%81%E6%88%98%E4%BA%89/%E7%AC%A6%E7%8E%84)的击杀翻转与该快照不同。按 4.7 的穷观万界分摊，反击羁绊 200802 激活时前台一号位承担 60%，其他前台均分余量。分摊损血不重复触发受击回能。回天在申请时锁定生命比例最低且低于 40% 的可选前台，出队时复查同一个人。绑定后才受到指定限制的患者仍可获救。原目标恢复到 40% 或离场后重新申请。治疗时扣点，覆盖目标和相邻队员，排除忆灵。终结技补回天并治疗全前台。
- 二魂按[分摊段结算](design.md#伤害分摊与死亡时点)。同段多人归零都可获救。4.7 前台 `Avatar_FuXuan_00_Rank02_Insert` 先驱散再按生命上限 70% 回复。后台调用 `StageAbility_61255101_Camera`，先按 100% 回复再驱散。回归给目标挂可驱散的受治疗量降低 50% 与控制，前台最终为 70%，后台为 50%，控制均解除。
- 同一行动内各目标可在不同段首次获救。当前模拟让已获救者后续致命段保留至多 1 点生命，个人天赋仍可触发。无所属动作的开波伤害在本段结束时清理保护。续阵不会恢复本场已使用的二魂。跨段保底值的实战核验见[清理清单](cleanup.md)。

### 024 镜流

- [本体](../../../core/battle/src/characters/destruction/jingliu.rs)采用 4.7 `TurnBasedGameData@dfdfe3337` 中 `AvatarEnhancedSkill` 对应的 11212xx 生命倍率、行迹和六个常规星魂，核对 `Avatar_Advanced_Jingliu_00_Ability`。秘技进场回能与朔望只发一次，每波判定冻结。参照 [KQM 强化镜流](https://hsr.keqingmains.com/e/jingliu/)、[TapTap 强化机制解析](https://www.taptap.cn/moment/689744460501747869)和 [Prydwen](https://www.prydwen.gg/star-rail/characters/jingliu)。
- 本体累计 20 次实际失血补 1 层朔望，同一次攻击按每个失血目标计一次，护盾全吸收不计。达到 2 层后申请转魄，具备行动权限和可选敌人时入态并提前行动。选招中插入终结技触发转魄时，恢复选招已经可以使用强化战技。强化战技消耗最后一层时，插入终结技可保留转魄与月色。放弃插入后，回合结束时退出。
- [S2 前后台](../../../core/battle/src/currency_wars/characters/destruction/jingliu.rs)核对 `GridFightRoleStar`、`GridFightFrontSkill`、`GridFightBackBESkillConfig`、`GridFightBackRoleRank`、两套 S2 Skill21 和[入画奇航图鉴](https://wiki.biligame.com/sr/%E8%B4%A7%E5%B8%81%E6%88%98%E4%BA%89/%E9%95%9C%E6%B5%81)。首次转魄拉条，重入时补朔望、刷新队伍增伤。前台能手动选中心和插大，统计全队失血。后台自动行动，只统计前台失血。两者均按其他前台队员各自实际耗血的 80% 发起治疗，刃会将治疗转成耗血。
- 前后台清空加成均在原五段主目标和邻位公式内结算。每次连击重新判定耗层和耗血。29 项战斗专项覆盖三档星级、零至六魂重放、数值、续转魄、跨波冻结、连击与刃混编。整局验证同一角色暂离换位后重装。战斗默认 1051 项、全特性 1354 项，整局 59 项，工作区默认 1755 项、全特性 1817 项通过。

### 023 姬子·启行

- [本体](../../../core/battle/src/characters/erudition/himeko_departure.rs)依据 4.7 `TurnBasedGameData@dfdfe3337` 的 `AvatarSkillConfig`、`AvatarRankConfig`、`AvatarSkillTreeConfig`、`GameCoreConstValue` 和 `Avatar_HimekoNova_00_Ability`。中英文对照[技能与行迹](https://www.hsrarchive.cc/characters/1510/)、[Prydwen 技能表](https://www.prydwen.gg/star-rail/characters/himeko-nova)、[助战回能说明](https://a.4399.cn/gl/53435201_359324.html)及[实战轮转分析](https://hsr.dev/showcases/himeko-nova)。
- [助战](../../../core/battle/src/engine/assist.rs)消耗使用者的回合，攻击与战技事件归姬子。姬子恢复 18 点能量，交出回合的队友另回 4 点。开场共享 1 次，战技补满，领航旗语持续 3 个姬子回合。二魂提高次数上限。秘技按每波入场施放战技处理。行迹提供的额外回合允许插入终结技，不能再次触发同一额外回合。
- 4.7 脚本 6195–6282 和 13214–13347 行显示，三种助战技命中前安装 `CoDrive_Base`。暴伤、穿透、无视弱点削韧从第一次助战起生效，姬子阵亡后移除。裁决按队友施放终结技计数，歼破按攻击命中的不同目标数计数。共享的额外助战次数在姬子终结技结束后刷新。
- [拓星者](../../../core/battle/src/characters/erudition/himeko_departure/ultimate.rs)每次操作都能选光束，有源能时还能选脉冲。脉冲消耗全部源能，群攻一次，消耗至少 2 点时每点追加一次随机弹射。光束耗尽自动结算脉冲和最后三击。自动模拟按源能满时优先发射脉冲处理。操作方式见[分段操作](stepping.md#分段操作)。
- [S2](../../../core/battle/src/currency_wars/characters/erudition/himeko_departure.rs)依据 `GridFightRoleStar`、`GridFightFrontSkill` 15100204xx、15100299xx、15100298xx 和 `Avatar_GridFight_S2_HimekoNova_00_Ability`。队友助战为本轮增加光束，合计最多 12 次，姬子回合开始重置。后台同行可助战，含帕姆王。同行助战固定进入裁决，战技伤害兼具终结技标签。全队暴伤按脚本的非本人助战条件处理。
- [整局组装](../../../core/match/src/assembly.rs)根据开场星级和本次运营提供的固有及额外羁绊计算开拓银轨成员总星级。直接构造启用 100502 的姬子阵容时传入 `TeamBuild.trailblaze_stars`。每星前台强度加成按姬子星级分别为 8%、15%、30%。
- 37 项战斗专项和 2 项整局专项通过。战斗默认 1022 项、全特性 1325 项，整局 58 项，工作区默认 1725 项、全特性 1787 项通过。格式与 Clippy 通过。

### 022 昔涟

- [本体](../../../core/battle/src/characters/remembrance/cyrene.rs)依据 4.7 `TurnBasedGameData@dfdfe3337` 的 `AvatarSkillConfig`、`AvatarSkillTreeConfig`、`AvatarRankConfig`、`Avatar_Cyrene_00_Ability` 与 `Servant_CyreneServant_00_Ability`。对照[技能表](https://www.hsrarchive.cc/characters/1415/)和[追忆与未来机制](https://hsr.keqingmains.com/cyrene/)。
- `initial_energy` 输入初始追忆，运行时读 `ultimate_resource`。首次需要攒到 24 点，每次消耗 12 点，上限 27 点。首次召唤与施放各给 1 点故事，紧接着再开大可触发自动花箭，参见[首次连续施放](https://www.taptap.cn/moment/735037375855462514)。队友终结技激活后按原有窗口选招。昔涟此后仅有强化普攻和后续终结技，强化普攻不回战技点。
- [德谬歌](../../../core/battle/src/characters/remembrance/cyrene/demiurge.rs)通过额外回合行动，不占自然行动条。对照[黄金裔专属效果](https://wiki.biligame.com/sr/昔涟)和[配队解析](https://www.taptap.cn/moment/735215924767885519)核对[祝福](../../../core/battle/src/characters/remembrance/cyrene/blessings.rs)。组装先收集参战者的本体身份，队员安装完毕后绑定忆灵的共享状态。
- [S2](../../../core/battle/src/currency_wars/characters/remembrance/cyrene.rs)按 `GridFightRoleStar`、`GridFightFrontSkill` 的 14150202xx、14150299xx、14150298xx、14150297xx 和 `GridFightTraitLayer` 200602 处理。前台强度依次为 175、245、400。开波与首领转阶段触发解控和群攻。激活召唤羁绊后记录有效伤害，排除真实伤害。德谬歌每行动两次，向敌人分摊记录值并结算冰伤。
- 已接入普通祝福、昔涟自身的故事和当前角色中阿格莱雅、缇宝、风堇、白厄、丹恒·腾荒的联动。S2 腾荒固定在后台，前台手选列表不含腾荒。尚未注册的八位黄金裔需要各自的技能和状态接口，见[清理清单](cleanup.md)。
- 28 项专项覆盖 24 与 27 点起手连开、普通与强化普攻、结界、零至六魂自动重放、德谬歌选招与生命、角色混编和召唤记录。整局另测暂离换位后从前台转为后台非参战成员。战斗默认 986 项、全特性 1288 项，整局 56 项，工作区默认 1686 项、全特性 1748 项通过。格式和 Clippy 通过。

### 021 黄泉

- [本体](../../../core/battle/src/characters/nihility/acheron.rs)参照 4.7 `TurnBasedGameData@dfdfe3337` 的 `AvatarSkillConfig` 130801 至 130804、130814 至 130817、`AvatarRankConfig`、`AvatarSkillTreeConfig` 与 `Avatar_Acheron_00_Ability`。普攻、战技、秘技、行迹与六个星魂对照[角色资料](https://wiki.biligame.com/sr/%E9%BB%84%E6%B3%89)和[机制分析](https://hsr.keqingmains.com/acheron/)。常规能量上限为零，`initial_energy` 在组装时作为初始残梦输入，运行时从 `ultimate_resource` 读取余额。
- [残梦和集真赤](../../../core/battle/src/characters/nihility/acheron/resources.rs)按一次技能成功施加负面计一次，优先给受影响敌人中集真赤最多者。持有者阵亡后转移，清场时保留到下一波。四魂普通入场易伤不充能，参考[入场与行动中召唤的区别](https://www.reddit.com/r/AcheronMainsHSR/comments/1tzr75h/psa_misconception_with_mortenax_blade_zone/)。残梦达到九点可施放终结技，开启对应行迹后最多保留三点溢出。
- [终结技](../../../core/battle/src/characters/nihility/acheron/ultimate.rs)在一次行动内依次结算三斩和返渡。启动时消耗一次残梦，每斩单独选人。先扣除本斩消去的集真赤，目标阵亡后将剩余层数转给存活敌人中层数最多者。下一斩可根据更新后的层数改选目标，第三斩后自动结算返渡。操作和回放见[分段选人](stepping.md#分段选人)。
- `CharacterBuild.ex_rank` 单独控制奇缘星魂。`AvatarExRankConfig` 130801 与[4.7 奇缘星魂解析](https://www.taptap.cn/moment/869481077134066931?group_id=311675)对应。队友攻击带集真赤的目标后触发一次群攻和六次弹射，追击按终结技伤害处理，黄泉回合开始重置次数。
- [货币战争](../../../core/battle/src/currency_wars/characters/nihility/acheron.rs)采用 `GridFightRoleStar` 的 210、420、900 前台强度。奈落计入实际参战的后台虚无角色。五月雨按 `GridFightFrontSkill` 1308029901 至 1308029903 和 S2 SkillPC01 的命中回调判定。旧图鉴 `characters-021` 明确三星才包含精英及以上，4.7 判定字段混淆，暂沿用该限制，详见[清理清单](cleanup.md)。
- 36 项专项覆盖逐斩改选、击杀后转移、清场、自动选人、逐斩回放、卡芙卡与藿藿混编、反向组装和多阶段首领，另测整局换位。战斗默认 958 项、全特性 1260 项，整局 55 项，工作区默认 1657 项、全特性 1719 项通过。格式与 Clippy 通过。

### 020 砂金

- [存护本体](../../../core/battle/src/characters/preservation/aventurine.rs)按 4.7 `TurnBasedGameData@dfdfe3337` 的 `AvatarSkillConfig` 130401 至 130404、130407、行迹 1304101 至 1304103、`AvatarRankConfig` 和 `Avatar_Aventurine_00_Ability` 实现。对照[砂金技能与星魂](https://wiki.biligame.com/sr/%E5%8D%A1%E5%8D%A1%E7%93%A6%E5%A4%8F)、[群攻受击计数分析](https://news.17173.com/content/04172024/141211458.shtml)及[追击说明](https://www.prydwen.gg/star-rail/characters/aventurine)。攻击前按施加者和盾编号记录资格，攻击收尾按存活受击者计数。四人全持盾时，一次敌方群攻给 5 点盲注，破盾和多段都不改变本次计数。满 7 点排队，执行时扣除，最多 10 点。四魂先按防御白值增防再打十段。终结技先挂惊惶，当前攻击的暴击就能受益。
- [货币战争](../../../core/battle/src/currency_wars/characters/preservation/aventurine.rs)按 `GridFightRoleStar`、`GridFightFrontSkill`、`GridFightBackBESkillConfig`、`GridFightBackRoleRank` 及 S2 前后台 Ability 核对。[入画奇航专题](https://www.miyoushe.com/sr/wiki/content/8195/detail?bbs_presentation_style=no_header)可核对追加投注来源。前台按技能等级授盾，后台只护前台，开场两倍战技盾，前台每名持盾者受击加 2 点。两种形态叠盾上限均为战技盾的三倍。终结技和枪口以右分别投注，按实时幸运一击率抽取，未直接中奖时累计注金并排除上次普通点数。胜者通杀独立群攻，消耗十点或一次直接中奖，保留余数，胜者通杀本身不再投注。
- `Mechanics.base_defense` 可传入防御白值，省略时沿用入场防御。`CharacterBuild.technique_uses` 为零时沿用 `technique`，正数表示入战前使用次数。砂金本体和前台多次使用取最高档。`LocalPlayer_Aventurine_00_Ability` 的三档权重和保底阈值来自动态参数，当前以 2∶3∶1 近似，保底未接通。自动战技按是否缺盾选择，尚缺战技点评分。其余疑点及本轮验证见[020 清理](cleanup.md#020-清理与架构复查)。

### 019 藿藿

- 4.7 数据快照 `dfdfe3337`。`SpecialAvatar` 的 3701217 使用强化形态。前台按 `Avatar_Advanced_Huohuo_00_Ability` 和 11217 系列技能、行迹、星魂核对。[4.7 技能说明](https://hsr.gachabase.net/characters/1217/huohuo/release/4.7.0/17128178?lang=chs)与[强化前后对照](https://www.hsrarchive.cc/characters/1217/enhancement-comparison/)可交叉核对禳命的触发和治疗次序。先治疗行动者，再选生命比例最低者，最后按更新后的血量处理半血及以下的队友。[行迹说明](https://shouyou.3dmgame.com/gl/618694.html)用于核对开场回能和能量上限 160 的分界。
- S2 后台按 `GridFightRoleStar`、`GridFightBackBESkillConfig`、`GridFightBackRoleRank` 和 `BattleEvent_GridFight_S2_Huohuo_00_Ability` 核对。自动战技按当前生命选择主目标，灵灼覆盖相邻单位，身高与缇宝共用羁绊输入。按受击者累计一次攻击的多段伤害，收尾结算真实伤害。护灵符分开记录持有数和全场发放数。持符时为受到致命伤的前台阵容角色即时锁血。当前动作结束后复查是否仍有前台队员生命比例不高于 30%，成功群疗时扣符。后台二魂先治疗再驱散。主动耗血只参与低血检查，跳过锁血和二魂救援。
- 前台自动行动参考 `Avatar_Advanced_Huohuo_00_ComplexSkillAI`。自身回合扣减后仍有禳命且全队高于半血时保留战技点，手动可以提前刷新。自动选人沿用生命比例最低者，邻位收益与受控状态的评分待补齐。灵灼目前计入攻击中主动引爆的持续伤害，排除派生真伤，需对照实战。
- [23 项战斗专项](../../../core/battle/tests/currency_wars/huohuo.rs)覆盖三个入口的零至六魂重放、各星级、160 能量上限分界、手动刷新、驱散、灵灼转移、群攻与同动作两次攻击、护灵符和二魂、刃的治疗转耗血及逆序组装。[整局换位](../../../core/match/tests/character_lineup.rs)验证从前台转后台后的面板与自动权限。战斗默认 895 项、全特性 1194 项，整局 53 项，工作区默认 1589 项、全特性 1651 项通过。

### 018 刃

- 新增 26 项战斗和 1 项整局回归，覆盖自然与额外回合续选、插入终结技、手动选人、各星级和星魂自动回放、满能后台与暂离换位。战斗集成测试默认 872 项、全特性 1171 项，整局 52 项，工作区默认 1565 项、全特性 1627 项通过。
- [强化版刃](../../../core/battle/src/characters/destruction/blade.rs)以生命上限计算风伤。战技扣除 30% 生命并进入地狱变，本回合继续选招。无间剑树消耗 10% 生命，不能恢复战技点。大辟万死将当前生命调到一半，本次下降也计入伤害。无尽形寿保留一半计入上限后的失血值，吞忍百死将治疗量的四分之一计入终结技。参考[强化技能说明](https://m.ali213.net/news/gl2506/1670481.html)和[强化机制分析](https://www.taptap.cn/moment/689821978055410062)。
- [S2 前台](../../../core/battle/src/currency_wars/characters/destruction/blade.rs)终结技改为消耗 20% 生命，治疗和护盾按比例转为耗血。剑葬此身将减伤率转成增伤。低血回满后的免费追击使用专属被动倍率乘天赋倍率，满充能追击只使用天赋倍率。免费追击先耗血，满充能追击在伤害后清充能并耗血。见[前台回放与追击规则](design.md#刃的前台天赋)及[4.7 阵容攻略](https://www.miyoushe.com/dby/article/80151608)。
- [S2 后台](../../../core/battle/src/currency_wars/characters/destruction/blade_back.rs)开场耗血一半，自动施放无间剑树。同一行动内先合计己方前台受击和主动耗血，再按比例扣血一次，上限为刃生命上限的 25%。低于 1% 时申请恢复，当前动作结束后直接恢复至可回复生命上限，为自己和前台一号位叠加增伤，并请求免费终结技。满能时也只能通过该机制施放。追击先耗血，伤害结算后清空充能。
- 核对 4.7 `TurnBasedGameData@dfdfe3337` 中的 `AvatarSkillConfig` 11205xx、星魂和行迹、`GridFightRoleStar`、`GridFightFrontSkill`、`GridFightBackBESkillConfig`、`GridFightBackRoleRank` 以及 `Avatar_Advanced_Ren_00`、`Avatar_GridFight_S2_Ren_00`、`BattleEvent_GridFight_S2_Ren_00` 对应的技能执行配置。疑点见[清理清单](cleanup.md#待处理清单)。

### 017 希露瓦

- 新增 17 项战斗回归和 1 项整局回归，覆盖手动选人、自动回放、卡芙卡混编、连续弹射封顶和暂离换位。战斗集成测试默认 846 项、全特性 1145 项，整局 51 项，工作区默认 1538 项、全特性 1600 项通过。
- [常规角色](../../../core/battle/src/characters/erudition/serval.rs)使用雷属性智识。攻击结束时对每名触电敌人各追加一次伤害，二魂按触发人数回能。战技本次施加的触电、队友触电和击破触电都能触发。四魂终结技先给未触电敌人补触电，再延长全部触电两回合。六魂对触电目标的增伤按命中时状态判定，同一目标有多种触电时只算一次。参考 [HoYoWiki](https://wiki.hoyolab.com/pc/hsr/entry/16?lang=zh-cn)、[米游社机制与回能分析](https://www.miyoushe.com/sr/article/42562425)和[游民星空击破触电说明](https://www.gamersky.com/handbook/202307/1614162.shtml)。
- [货币战争 S2](../../../core/battle/src/currency_wars/characters/erudition/serval.rs)保留本体天赋，另加磁流音阶。前台战技免费，主目标承受直伤，邻位承受即时持续伤害，主目标与邻位逐个判定普通触电。弹射使用施放前的音阶，每轮随机遍历可选敌人，命中叠加电音摇滚，战技结束加一层音阶。电音摇滚最多 100 层，属于触电。终结技延长所有来源的触电，再引爆所有属性的持续伤害。后台只贡献羁绊。玩法参考 [4.7 寒鸦与希露瓦实战](https://www.miyoushe.com/sr/article/79541343)和 [S2 持续伤害攻略](https://www.taptap.cn/moment/873978407107431822)。
- 4.7 `TurnBasedGameData@dfdfe3337` 的 `AvatarSkillConfig`、`AvatarSkillTreeConfig`、`AvatarRankConfig`、`GridFightRoleStar`、`GridFightFrontSkill` 11030202xx、03xx、99xx 与常规、S2 的 ConfigCharacter、Ability、ComplexSkillAI 用于核对技能和选招。S2 初始音阶 6／9／12。文本上限为 12／18／24，执行配置在入场和叠层时都将 `SkillPC01` 两项参数相加，运算与常规战技的基础概率加行迹相同。按总上限 18／27／36 执行，见[待核对项](cleanup.md#待处理清单)。

### 016 砂金·戏浪

- [运行时规则](../../../core/battle/src/characters/elation/aventurine_sp/rules.rs)通过欢愉技持有者接口接收施放、攻击组结束和行动结束通知。前台队友的追击按组触发旧梦。见[迁移与混编对照](architecture-review-030.md#砂金戏浪的运行时迁移)。
- [基础角色](../../../core/battle/src/characters/elation/aventurine_sp.rs)按量子欢愉注册，试用欢愉技默认 8 级。普攻选单体，战技与终结技群攻，有好活当赏时追加欢愉伤害。按攻击次数累计热意，普通触发保留热意，下一次阿哈时刻强化并按热意增加弹射。二魂提高上限并回补热意，六魂施放两次后持续强化，时刻外保留热意。参考 [TapTap 机制解析](https://www.taptap.cn/moment/847721370505708679)和[星魂说明](https://www.hsrarchive.cc/characters/1513/)。
- 组队传入 `TeamBuild.moment`。`base_damage` 传等级基数，引擎按[笑点公式](https://news.17173.com/content/04012026/095051478.shtml)乘 `1 + 5n/(240+n)`。阿哈时刻使用本次消耗量，砂金时刻外欢愉技固定按 20 点，战技与终结技附伤看好活当赏。按[开局规则](https://news.17173.com/content/02132026/094321155.shtml)发放 20 点好活当赏，各批独立到期，砂金多持续一回合。首波和时刻结束按存活欢愉人数补笑点。指定 `bonus_source` 时，每次施放前重新读取来源面板。
- [S2 前台](../../../core/battle/src/currency_wars/characters/elation/aventurine_sp.rs)四费，基础修正 +25%，一至三星前台强度 175、280、500。纵享骇浪使欢愉技兼算追击，全队欢愉度提高 20%、30%、40%，自身再提高 80%、160%、240%。一、二、三名欢愉时阿哈加速 100、50、25。三赌牌局暂按星神的 `extended_manifold` 区分两档。砂金放在后台时只贡献羁绊，不触发开战升星。
- [苏乐达畅饮！](../../../core/battle/src/currency_wars/soulglad.rs)在角色安装前随机挑一名可升星的低费队员，仅本场提高一星，保持生命比例。无候选者或前台白厄转化砂金时跳过。已按 4.7 `TurnBasedGameData` 的 `dfdfe3337` 核对 38 名低费角色的 140 条星级数据。前 16 位尚无低费队友可供完整技能回放。
- 数据依据为同版 `AvatarSkillConfig`、`AvatarSkillTreeConfig`、`AvatarRankConfig`、`Avatar_AventurineW_00_Ability`、`GridFightFrontSkill` 15130299xx、15130298xx、15130229xx 和 `GridFightRoleStar`。待实测项见[清理清单](cleanup.md#待处理清单)。

### 015 千冶·刃

[基础角色](../../../core/battle/src/characters/nihility/blade_sp.rs)按 4.7 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig 和 Avatar_MortenaxBlade_00_Ability 实现。开界消耗 20% 生命上限，固定速度 70。结界内普攻强化为五段，战技耗血 10%，不耗战技点，群攻后随机命中四次。再开终结技改为群攻。致命伤害解除结界并恢复至半血，煞火缠身按敌方回合独立计时。对照 [TapTap 角色解析](https://www.taptap.cn/moment/810486624809914225) 和 [4399 机制分析](https://a.4399.cn/gl/53257093_279921.html)。

[日文攻略的天赋分析](https://wikiwiki.jp/star-rail/千冶・刃)明确追击自充和回能。十级天赋触发合计回复 55 点，常规九点追击，二魂七点。1 点生命时继续累积，17 点充能后回血可连发两次。行迹直接读取实际能量，只保存上限 80 的溢出值。注册表提供命途，组装按留场队员判断其他虚无角色。

[玩法实现](../../../core/battle/src/currency_wars/characters/nihility/blade_sp.rs)核对 GridFightRoleStar、GridFightBackBESkillConfig、GridFightBackRoleRank 和前后台 4.7 能力。S2 后台开场展开结界，按十位技能编号 1507020201 等读取规则。淬刀按留场队员装备总数放大倍率，属性取持刀者，生命上限取千冶·刃。根据 OnAfterAttack 的 AttackTargetList.GetAliveOnly、ByRandom 和 MaxNumber，群攻也只随机选一名存活受击者。早期 forge 测试使用逐目标附伤，仍作为通用命中名单用例。

专项 31 项和运营阵容 26 项通过。工作区开启诊断 1466 项、战斗默认配置 800 项通过。实战校准与未接入项见[清理记录](cleanup.md)。

### 014 风堇

[基础角色](../../../core/battle/src/characters/remembrance/hyacine.rs)持有累计治疗。秘技在首次召唤前的治疗和溢出量计入累计。首次战技回能合计 75，存活时再次施放沿用同一只小伊卡。退场清除失血标记，保留累计量，重召获得 15 点召唤回能。一次行动内多名队友失血，小伊卡分别治疗，自身支付一次生命消耗。

小伊卡没有自然回合，拉条无法让它出手。雨过天晴期间它紧跟风堇行动，期间关闭终结技插入窗口。魔灵技按出手前的累计治疗计算伤害，通常扣除 50%，六魂扣除 12%。[TapTap 机制分析](https://www.taptap.cn/moment/674145411430091159)用于核对消耗、累计与回能，[日文攻略](https://wikiwiki.jp/star-rail/ヒアンシー)和[BWIKI](https://wiki.biligame.com/sr/风堇)用于核对魔灵回合和插入限制，[速度行迹分析](https://news.17173.com/content/05152025/091206736.shtml)用于核对速度阈值。

[货币战争](../../../core/battle/src/currency_wars/characters/remembrance/hyacine.rs)按 4.7 S2 的 GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank 和前后台能力配置核对。前后台都带虹和速度增益，队员生命变化时扫描可选前台角色。有人生命比例不高于 30% 时申请群疗，轮到执行时检查虹和权限，每次扣一层，按各自生命上限治疗。后台常驻雨过天晴，魔灵在前台。运营传入召唤羁绊，战斗按激活档位计入其他治疗者的治疗量。

本次通过风堇专项 32 项、运营阵容 25 项、工作区开启诊断 1434 项和战斗默认配置 770 项。专项已计入整套回归。公开攻略用于核对常规机制，S2 同刻结算仍需对照录屏，详见[清理记录](cleanup.md)。

### 013 缇宝

- 044 迁移对照 `dfdfe3337` 与 `1d1c113d0`。本体和 S2 三档技能、星魂、行迹参数一致。四魂在本体神启与后台常驻光环中生效，S2 前台替换神启未包含该子状态。后台事件 62535 按增益类优先级申请终结技。常规追击另参考 [HoYoLAB](https://www.hoyolab.com/article/37302256) 和 [Prydwen](https://www.prydwen.gg/star-rail/characters/tribbie)。
- 前后台 MissileBarrage 先抽取整批落点，再结算群攻和火箭。失效落点跳过，追击按一次攻击记账。终结技在动作结束时补额外零件，六魂自身追击读取补件后的库存。两人核对 GridFightBackEquipment 的 23038 和 23039，使用具名光锥编号做混编回归。GridFightCyreneModify 和 GridFightSpecialModify 的关联条目指向旧编号，未套用到 S2。

- [常规缇宝](../../../core/battle/src/characters/harmony/tribbie.rs)按本人回合开始扣减神启与结界。自动模式在神启有效时优先普攻，手动可以提前刷新。其他角色各有一次终结技触发追击的额度，缇宝开大重置额度，保留已排队的追击。出队时选取当前敌人，可跨波次。
- 结界在终结技伤害前开启。一次攻击命中几名敌人就向其中当前生命最高的一名结算几次附伤，先选人再循环。按本次攻击总伤害计算一魂真伤，计入溢出与结界附伤，排除真伤和持续伤害。行迹二实时读取队伍生命上限，排除自身转化所得的部分。行迹三按其他队员命中人数回能。
- [货币战争形态](../../../core/battle/src/currency_wars/characters/harmony/tribbie.rs)按已有阵位安装。后台无自然回合，入场请求免费战技，前台攻击后按攻击次数与命中人数回能。前后台各自使用星级表，零件在追击时每两枚换一发，余数清空，攻击收尾再得一枚。身高来源见[运营交接](../run/README.md#缇宝的额外身高)。
- 依据为 4.7 S2 快照 dfdfe3337 的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank 及三套 Tribbie Ability。常规机制交叉参考 [TapTap 追击与生命变化实测](https://www.taptap.cn/moment/643883053017464962)、[日文 Wiki 的结界与追击分析](https://wikiwiki.jp/star-rail/トリビー)和 [4399 一魂溢出说明](https://a.4399.cn/gl/48370604_217170.html)。合成回归通过 32 项角色战斗、1 项运营双站位测试。工作区开启诊断通过 1400 项，战斗默认特性通过 739 项，格式及严格 Clippy 通过。

### 012 寒鸦

- 043 迁移按 4.8.0 核对本体和 S2 三档技能、后台星魂与 GridFightRankSkillModify。动作、状态和变量改用类型化键。前台普攻复用承负与单攻评分。后台事件 62514 增加最低当前生命加分，六魂仍只提高天赋增伤。承负的后台 AI 引用名与施加名有差异，保留带印优先并待实战核对。参考[寒鸦机制解析](https://www.hoyolab.com/article/23465574)。

- [常规寒鸦](../../../core/battle/src/characters/harmony/hanya.rs)通过战技或秘技施加承负，换标时清除旧标。战技首次挂标计一次，从后续命中承负目标的普攻、战技或终结技开始给施放者增伤。每两次施放回一点战技点，常规最多回两次。多段攻击合并计数，追加攻击不计入。同目标重挂保留未凑成一对的那次计数。扩散和弹射检查可选范围，弹射可以触发承负而不实际命中带印敌人。
- [后台寒鸦](../../../core/battle/src/currency_wars/characters/harmony/hanya.rs)自动施放。战技分别结算主目标及其余敌人的伤害，再给受击者施加易伤。主目标获得三层承负，每次回点消耗一层，并按关卡基础攻击力造成物理附伤。终结技给指定前台连击率和完整加速，其他队友获得一半加速，全队加攻。连击成功后保留基础概率。开场时速度快照读取队友加速，星魂增伤仍按声明顺序生效。复活时保留已有的后台速度快照，避免把二魂临时加速固定在入场倍率里。
- 依据为 4.7 S2 数据快照 dfdfe3337 的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightBackBESkillConfig、GridFightBackRoleRank、GridFightRankSkillModify 和两套 Hanya Ability。常规版按 [KQM 攻略](https://hsr.keqingmains.com/hanya/)和[日文 Wiki 计数表](https://wikiwiki.jp/star-rail/寒鴉)复核弹射、重挂和天赋持续时间。后台按[米游社 4.7 三鞋寒鸦攻略](https://www.miyoushe.com/sr/article/79522204)复算二星二魂速度。输入含星级修正的面板 286 和白值 110，战技后速度为 (200 + 110 × 20%) × 1.43 × 2 = 634.92，主目标加速 177.7776。合成面板回归通过 29 项战斗、1 项运营交接。工作区开启诊断通过 1367 项，战斗默认特性通过 708 项，格式与严格 Clippy 通过。

### 011 帕姆王

- [帕姆王](../../../core/battle/src/currency_wars/characters/pam.rs)通过统一注册表安装。6042 用于关联档案，604202 为可组装的货币战争后台编号。按有效面板和星级安装速度倍率、后台强度与伤害修正。4.8 后台星魂列表为空。
- 开局默认 60 能量，上限 120。无死角洗涤分六段攻击全体，攻击完成后施加两回合易伤，回能 60。饱和式大扫除先造成十一段量子伤害，再对当时存活的敌人均分记录值，最后清零。首段至末段独立削韧。两项技能均自动执行。
- 开拓意志在每笔伤害结算后记录本队角色、忆灵和所属召唤轴对敌方造成的非真实伤害。按护盾吸收与实际扣血之和计入，排除溢出、友伤和独立事件。战技当次不享受新易伤，终结技自身量子伤害计入当次真伤。后台锁血按生命上限的 0.1% 处理。专属植入物及重开规则见[运营交接](../run/README.md#帕姆王专属植入物)。
- 042 迁移按 4.8.0 `TurnBasedGameData@1d1c113d0` 复查 GridFightRoleBasicInfo、GridFightRoleStar 的 604202，GridFightBackBESkillConfig 的 604202021 至 023、031 至 033、041 至 043，战斗事件 62560 的 BattleEvent_GridFight_Origin_100502_00、GridFight_Equipment_05 与 GridFightEquipUpgrade。九条技能、三档星级和 18 条星魂附加配置与 4.7 一致。两件植入物各增加 20% 后台强度。353201 额外增加 20 个百分点记录比例，行动后回能 10。353202 的临时升级映射由运营维护。
- 动作、修饰与四个记录变量采用强类型键，保留场景名称。自动终结技登记 DamageAfterHeal。专项覆盖团队优先级、终结技中途击杀、全灭换波、不同生命上限连续致命伤、双植入物和三星 120% 记录比例。

### 010 白厄

- [基础角色](../../../core/battle/src/characters/destruction/phainon.rs)用火种发动终结技，变身后用毁伤选招。普通战技获得两点火种，队友施技选中、受敌方技能攻击和行迹回能分别判定。白厄开大后与队友一起暂离。[卡厄斯兰那](../../../core/battle/src/characters/destruction/phainon/khaslana.rs)作为独立实体入场，首回合立即行动，第八回合执行最终一击。自然耗尽时可在最终一击后续期。致命伤由实体自身的濒死监听拦截并提前收尾，随后原队归队。手动模式按形态和毁伤筛选，自动模式优先满额天裁，其次对多个敌人使用守势，否则强化普攻。
- [玩法角色](../../../core/battle/src/currency_wars/characters/destruction/phainon.rs)共用一个编号。前台在组装时把其他前台队友临时转为薪火，保留运营提供的完整羁绊。[后台卡厄斯兰那](../../../core/battle/src/currency_wars/characters/destruction/phainon/khaslana.rs)常驻原棋子位置，提供全队幸运一击率，自动打出十六次弹射，再按存活人数均分末段。六魂真伤前台取当前生命最高者，后台取本次命中者中生命上限最高者。星级生命、速度及账号白值按有效面板约定传入。
- [盗火行者](../../../core/battle/src/currency_wars/fire_thief.rs)读取运营提供的 300202。前台随变身出入，后台常驻。每次行动降低挑战进度上限 3 个百分点，通常最多 18，后台二魂最多 28。按全场敌人实例提供 `mechanics.challenge_weights`，空表按等权击败计算。达标返回 `Victory` 和 `ChallengeProgressReached`，保留存活敌人、后续波次与真实击杀数。
- 041 迁移时按 4.8.0 `TurnBasedGameData@1d1c113d0` 复查 AvatarSkillConfig、AvatarRankConfig、GridFightRoleStar、GridFightPhanionUniqueTrait、GridFightBackBESkillConfig、GridFightBackRoleRank、前后台 Ability 和 300202 StageAbility。交叉对照[米游社专题](https://www.miyoushe.com/sr/wiki/content/8195/detail?bbs_presentation_style=no_header)和[盗火行者说明](https://wiki.biligame.com/sr/index.php?title=货币战争/羁绊/盗火行者&oldid=106586)。黄金裔高星收益按分档表读取。
- 本体、临时实体、后台和盗火行者使用强类型键。队友一次施技多段回能只补一次行迹火种，一魂暴伤在施放终结技时交给变身实体。三敌且毁伤不足四点时，低于 10% 生命自动普攻，手动仍能守势。守势遇致命伤直接结算最终一击。
- 4.8 Avatar_Phainon_00_Ability 的最终攻击收尾分支和 Servant_CyreneServant_00_Ability 的白厄增益共同决定自然续期。德谬歌给白厄施加祝福后写入 `phainon.cyrene_renewal`。卡厄斯兰那自然耗尽时续期并补充毁伤，致命伤仍触发退场。四人测试覆盖首次自然续期后遭遇致命伤，另有移除保命监听的对照。手动回放按[临时实体规则](design.md#临时替换与归队)指定执行者。

### 009 雪衣

- [基础角色](../../../core/battle/src/characters/destruction/xueyi.rs)注册 1214，普攻两段、战技扩散，秘技开场全攻。终结技无视弱点，按命中前的韧性与击破效率预估削韧增伤。行迹覆盖击破特攻转增伤、半韧性判定与溢出返还。星魂覆盖追击增伤、跨属性削韧和回血、技能等级、终结技击破特攻与恶报上限。本体自动比较战技点、敌方生命、弱点和扩散收益，偏好未击破的量子弱点目标，终结技偏好未击破目标，手动可覆盖。玩法独立 AI 表为空，选敌沿用通用策略。
- [恶报](../../../core/battle/src/characters/destruction/xueyi/karma.rs)按独立攻击累计实际削韧，需由调用方提供 BreakDamage、目标韧性和弱点。自身正削韧保底一层，每 10 点计一层，尾数向下取整。队友一次攻击在基础形态削韧时获得一层，在玩法中先得一层、实际削韧再得一层。八层追击，六魂降至六层，第三行迹保留至多六层溢出。秘技与天赋追击按动作 ID 分开，追击自身不充能。
- [玩法前台](../../../core/battle/src/currency_wars/characters/destruction/xueyi.rs)按星级替换终结技和天赋，终结技的枷锁灵柩由雪衣按星级决定时长和次数，成功后在角色动态变量中计次，时间推进和行动权限见[通用暂停回归](../../../core/battle/tests/effects/enemy_timeline_suspension.rs)。普通追击弹射三次，玩法追击弹射六次后全攻。判官天平比较运营传入的击破 200502 与仙舟舰队 100102 人数，击破人数更多时提高追击削韧，否则提高伤害倍率。零魂生效，当前 AvatarExRankConfig 无雪衣条目。
- 对照 4.7 `dfdfe3337` 和 4.8.0 `1d1c113d0` 的 Avatar_Xueyi_00、Avatar_GridFight_S2_Xueyi_00 的 Ability 与 AI、AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleBasicInfo、GridFightRoleStar 和 GridFightFrontSkill 12140203、04、99 各星级。[17173 角色解析](https://news.17173.com/content/05132024/114201781.shtml)与 [Prydwen](https://www.prydwen.gg/star-rail/characters/xueyi)均支持普通追击合计回能 6。玩法按 SPBase 与 SPHitRatio 每段回能 2，全攻按一段计，完整追击共 14，提前击杀时按实际出手结算。基础攻略与当前 Passive_AddCount 对不足 10 点的削韧描述不同，采用 4.8 配置。
- 恶报、溢出和枷锁灵柩次数分别使用角色变量槽 0、1、2。保留场景名称，三个变量均验证冲突回滚。4.8 技能、行迹、星级与星魂参数未变。普通追击资料另见 [HoYoLAB](https://www.hoyolab.com/article/23983741)。选招和选敌仍共用部分权重，同类目标排序、终结技强敌加分、零行动值边界与锁韧目标的预估增伤见[复查记录](architecture-review-040.md)。

### 008 丹恒·腾荒

- [后台腾荒](../../../core/battle/src/currency_wars/characters/preservation/permansor_terrae.rs)按存护命途注册。运营决定双方上场、装备复制与羁绊，详见[备战规则](../run/README.md)。[双龙吟](../../../core/battle/src/currency_wars/twin_dragons.rs)按运营绑定结算。初始 8 点，饮月行动加 2 点，腾荒或龙灵行动加 1 点。合击扣 12 点，保留余量。合击盾按各自生命上限的 30% 计算，召唤赋能使一至三星的比例分别升至 55%、65%、80%。治疗赋能增加腾荒每次施盾量，叠盾上限仍按战技基础盾计算。换同袍时清除旧绑定，龙灵驱散包含暂不可选的前台。参照[玩法腾荒](https://wiki.biligame.com/sr/货币战争/丹恒•腾荒)与[双龙吟](https://wiki.biligame.com/sr/货币战争/羁绊/双龙吟)，星级和效果采用 S2 表。腾荒可独立组装，后台自动施放战技，首次选中同袍时部署龙灵，再次施放保留进度。
- 战技和龙灵共用三回合叠盾，按施加时的攻击力和护盾量加成计算战技三倍上限。同袍攻击开始时龙灵提前 15%。龙灵为前台驱散最新的一个负面效果并加盾，对每名敌人造成四段物理追击，再由同袍按自己的属性、暴击和伤害面板造成一次附伤。传入击破参数时每段物理追击削韧 5。
- 一魂监听饮月终结技开始并恢复战技点，二魂在终结技结束后拉条，龙灵附伤和基础盾翻倍。三、五魂各提供 3% 全队独立增幅。四魂给同袍减伤。六魂增加附伤倍率和同袍无视防御，随同袍和敌人进出场刷新全敌易伤。
- 依据 4.8.0 S2 `TurnBasedGameData@1d1c113d0`，核对 GridFightBackBESkillConfig 1414020201–03、1414020401–03，GridFightBackRoleRank 14140201–06，BattleEvent_GridFight_S2_DanHengPT_00 的 Ability 与 Config。该后台形态使用战技与龙灵，未注册常规模式基础角色 1414。
- 自动选人沿用 Avatar_Tingyun_00_ComplexSkillAI 的 Base_Tingyun_CompareDPT。配置给出 DamageNeedAttack 默认 0.1 和 DamageCarry 指数 2。模拟按非负输出评分平方乘标签权重抽取前台，未传评分或全零时等概率抽取。权重组合为推断，真实战力输入和同袍死亡、复活及不可选时的龙灵行为待实战核对。
- 16 项腾荒专项覆盖动态盾量、三档行动速度、同袍选人、四段命中、拉条、星魂、驱散与换人。合击盾按无固定时限、再次合击覆盖处理，跨回合存续待实测。整局和全仓结果见[第八轮迁移](cleanup.md#039-第八轮角色迁移)。

### 007 丹恒·饮月

- 动作、状态、逆鳞和反击计数使用强类型键，强化普攻以层数生成对应动作。六魂穿透的命中和移除条件均检查 Skill13。S2 超过三层时使用 Skill14。反击按完整攻击累计，排队时预留次数，出手再扣除。自动选敌分别评估各档普攻和终结技。公开资料见[饮月技能](https://www.prydwen.gg/star-rail/characters/imbibitor-lunae)及[双龙吟](https://wiki.biligame.com/sr/货币战争/羁绊/双龙吟)。公开图鉴含旧赛季，当前赋能按 121302 读取。

- S2 四层以上的攻击保留六魂穿透，后续三层攻击再消耗。自动强化沿用最高可支付档，队伍留点需要补齐 AdvancedBPReserve 与相关羁绊标记。反击技能表缺少有效基础削韧及回能参数，两项暂取零，保留实战校准。
- [基础角色](../../../core/battle/src/characters/destruction/imbibitor_lunae.rs)按 4.8.0 TurnBasedGameData `1d1c113d0` 的 AvatarSkillConfig、AvatarRankConfig、AvatarExRankConfig 及 Avatar_DanHengIL_00_Ability 实现。技能等级取星魂加级前的值，`CharacterBuild.ex_rank` 单独开启额外星魂。开启第三行迹时场景须提供每个敌人的 `natural_weaknesses`，没有弱点的目标传空列表。
- [龙力自在](https://wiki.biligame.com/sr/丹恒•饮月)每按一次强化一层。基础和 S2 的 Skill02_Phase02 均切换普攻费用。手动与策略每次只能确认当前普攻、继续强化至可支付的下一档，或取消全部强化。自动操作逐次强化到最高可支付档。强化、取消只更新本回合选择，不视作施放战技，不推进时间、扣点或触发连击、双龙吟。终结技插入后恢复原选择，额外回合单独从零层开始。
- 确认普攻时按当时的逆鳞抵扣，剩余费用一次结算，实际消耗共享点数才发出耗点事件。额外回合在选招或检查指定动作费用前补逆鳞。七段主伤害按前六段各 14.2%、末段 14.8% 结算，扩散从第四段起四等分。叱咤在段前、亢心在段后增加，主副目标共享同段层数。
- [玩法替换](../../../core/battle/src/currency_wars/characters/destruction/imbibitor_lunae.rs)按 4.8.0 S2 图鉴 121302、GridFightFrontSkill 和 Avatar_GridFight_S2_DanHengIL_00_Ability 核对。超过三点后其余目标全部受击，每个额外点数的固定倍率单独叠加。连击与阿格莱雅共用一次判定，反击每五次独立受击登记一次。运营层将已确定的个人赋能传给 `TeamBuild.imbibitor_lunae`。空列表表示没有赋能，战斗端按传入列表安装效果。
- 4.8.0 `GridFightRoleStar` 121302 的三档基础修正均为 +125%，每魂另加 10%。一星零魂、攻击力 10、前台强度 200，未强化普攻的两段实际伤害合计为 `(5 + 5 × 1.14) × 2 × 2.25 = 48.15`。回归同时核对一至三星的绝对伤害。
- [双龙吟](../../../core/battle/src/currency_wars/twin_dragons.rs)按 GridFight_Origin_300102_StageAbility 和 BattleEvent_GridFight_S2_DanHengPT_00 结算。饮月 121302 与后台腾荒 141402 分别走统一注册表。`TeamBuild.twin_dragons` 传入双方实例 ID 和本关基础伤害，缺少绑定时两人可独立参战，绑定指向缺失队员时组装失败。绑定后初始充能 8 点，饮月、腾荒、龙灵行动分别充能 2、1、1 点，满 12 点合击并给前台加盾。腾荒使用输入的有效面板，速度已计星级和后台倍率，治疗赋能在安装时另加，基础速度可由 `base_speed` 提供。
- 回归覆盖手动目标、自动选档、实际扣费、预选与自由额外回合、跨轮次增益、弱点暴伤、五次与十次受击、超额消费连续追击、双龙吟护盾、装备复制和三种种子存档回放。实战待核项见[清理记录](cleanup.md)。

### 006 克拉拉

- 本体与 S2 前后台的动作、状态、反击次数及改造效果使用强类型键，观测保留原名。自动战技比较战技点、标记人数和普攻最高分。反击目标失效时本体取消，S2 重选。后台反击在整次攻击收尾登记。前台强化反击次数随状态到期清零。S2 前台专用自动评分组为空，暂沿用本体评分。三名敌人带标记时按前一段右端点计分，待实战核对。公开对照见 [Prydwen](https://www.prydwen.gg/star-rail/characters/clara)。

- [基础克拉拉](../../../core/battle/src/characters/destruction/clara.rs)在本人受击前给攻击者挂标，解锁行迹后有机会解除最新一项可驱散负面状态。一次群攻命中多名队员或同一人多段时只登记一次反击。明确分开的攻击分别登记，成功入队扣强化次数。基础终结技提供两次强化反击，六魂额外一次。战技在结算标记伤害后清标，一魂保留。
- [前台](../../../core/battle/src/currency_wars/characters/destruction/clara_front.rs)和[后台](../../../core/battle/src/currency_wars/characters/destruction/clara_back.rs)都用 110702，默认能量 55/110。前台可以手选普攻或战技，终结技提供三次强化反击。后台按自身速度自动发射导弹，终结技提供四次强化反击，六魂增加两次。后台星魂单独读取，四魂为小队减伤。两种形态的导弹都以四发起步，导弹升级增加群伤次数，标记追伤按总弹数折算成四段。
- [超级拼装](../../../core/battle/src/currency_wars/characters/destruction/clara_assembly.rs)读取 TeamBuild.svarog.enhancements。每条实际选择加 6% 伤害增幅。23 条配置包括反击、导弹、响指、机兵、战备升级和天命模组。天命切换到二级参数，关联部件提高响指等级，无额外改造计数。史瓦罗默认没有独立自然行动，响指二级起才占用周期行动轴。甲虫、战犬和快慢手的规则见[机兵部件](../../../core/battle/src/currency_wars/characters/destruction/svarog_parts.rs)。
- 依据 4.8.0 S2 TurnBasedGameData 快照 1d1c113d0 的 AvatarSkillConfig、AvatarSkillTreeConfig、AvatarRankConfig、GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、GridFightBackRoleRank、GridFightRankAttachment、GridFightClaraEnhance、GridFightClaraLinkRelation、GridFightTraitMazebuffS2 及 Klara、Svarog、SvarogPart 战斗配置。节点规则交叉核对[机心巧匠](https://wiki.biligame.com/sr/%E8%B4%A7%E5%B8%81%E6%88%98%E4%BA%89/%E7%BE%81%E7%BB%8A/%E6%9C%BA%E5%BF%83%E5%B7%A7%E5%8C%A0)。
- [运营进度](../run/README.md#机心巧匠)接受已确认的改造选择。仍需核实同色候选权重、首次改造是否计入前三次，以及群攻反击扣层时点、甲虫同血量选人和响指与其他插入动作同帧时的次序。精英目标由场景提供，配置多阶段的敌人也按首领处理。以上回归使用合成场景，实战对照仍保留在第一版验收中。

### 005 卡芙卡

- 本体和 S2 前台的动作、状态、追击次数与支配登记使用强类型键，观测与回放保留原名。对照 4.7 `dfdfe3337`，4.8 强化技能、星魂、行迹及一至三星倍率相同。自动战技对带持续伤害的敌人加 50 分，手动选敌优先。公开对照见 [Prydwen](https://www.prydwen.gg/star-rail/characters/kafka) 与[货币战争卡芙卡](https://wiki.biligame.com/sr/货币战争/卡芙卡)。
- [怪物配置入口](../../../core/battle/src/currency_wars/characters/nihility/kafka_control.rs) `Mechanics::configure_kafka_enemy` 按实例替换旧分类和魅惑段数。4.8 新增唯一编号 300303 至 300305 为自妨候补。首领不能互妨，仍可自妨。自妨优先选常规目标，再选候补。

- [基础技能](../../../core/battle/src/characters/nihility/kafka.rs)按强化版实现。基础追击沿用队友主目标，[货币战争前台](../../../core/battle/src/currency_wars/characters/nihility/kafka.rs)换成群攻并逐人判触电。同一时刻最多排队一次，最多存两次机会。本人回合末和解锁对应行迹后的终结技各恢复一次。
- [心控](../../../core/battle/src/engine/operations/mind_control.rs)按场景敌方实例 ID 读取 Mechanics。mind_control_excluded 排除选人，mind_control_resistant 在缺少可互妨目标时允许自妨。其余默认可互妨。受控者立即行动，攻击其他敌人中当前生命值最高者。mind_control_hits 指定魅惑技能段数，默认一段，均分伤害后引爆一次。自妨保留原行动，孤立的互妨对象仍替换行动。
- 互妨直伤按卡芙卡面板计算，命中归受控者。自妨和孤立自伤归卡芙卡，引爆沿用各持续伤害的原来源。四魂据此判断回能。首领转阶段不发击杀奖励。回归覆盖多段互妨、补位重选、手选目标、自动战斗和回放。
- 依据 4.8.0 S2 TurnBasedGameData 快照 1d1c113d0 的 AvatarSkillConfig（1100501 至 1100504、1100507）、AvatarRankConfig、AvatarSkillTreeConfig、Avatar_Advanced_Kafka_00_Ability、Avatar_GridFight_S2_Kafka_00_Ability、GridFightRoleStar、GridFightRankAttachment 与 GridFightFrontSkill（1005020401 至 03、1005029901 至 03）。强化技能文本参照[卡芙卡图鉴](https://wiki.biligame.com/sr/%E5%8D%A1%E8%8A%99%E5%8D%A1)。
- 第一版待核对实际怪物的魅惑技能、免疫和排除名单，按怪物配置接入场景。用实战对照同血量选敌、自动战技选择和秘技削韧。命中达标的攻击加成按受益者攻击白值计算。常规增益覆盖前台及前台忆灵。

### 004 不死途

- 按 [角色注册表](../../../core/battle/src/assembly/registry.rs)安装 150402，默认初始能量 75，上限 150。角色面板和小行迹由调用方提供。设置 `CharacterBuild.break_damage` 后启用雷削韧。前台使用[常规形态 1504](../../../core/battle/src/characters/hunt/ashveil.rs)，后台以玩法专属被动替代常规行迹。
- [玩法规则](../../../core/battle/src/currency_wars/characters/hunt/ashveil_back.rs)按 4.8.0 `TurnBasedGameData@1d1c113d0` 复查，原 4.7 快照 `dfdfe3337` 的技能、星魂、行迹与后台星级倍率沿用。核对 `GridFightBackBESkillConfig` 中 150402 的十二项技能、`GridFightRoleStar`、`GridFightBackRoleRank` 中 15040201 至 15040206、`GridFightRankSkillModify` 和 `BattleEvent_GridFight_S2_Ashveil_00_Ability`。充能取天赋初始 2、上限 3，二魂婪酣上限 24。三星消耗婪酣的每轮倍率为 3.6，与战技附伤倍率分开。
- 战技先读取旧饲饵，再转移。前台攻击按命中当时的标记判定，每次攻击固定回能，待执行的同名追击合并。普通追击出手时扣充能。强化追击首击后每轮先扣四层再打两段，敌人全灭时跳过后续攻击。尾击后加层，二魂按整次实际消耗返还并向下取整。
- [首领原地转阶段](design.md#首领原地转阶段)和实际击杀分别增加两层婪酣。首领等待转阶段时保留饲饵归属，避免同时击杀小怪产生第二个标记。另一名敌人转阶段时，[暂不可选的原持有者](../../../core/battle/tests/currency_wars/ashveil.rs)也保留饲饵。转移和撤销覆盖场上暂不可选者，攻击仍按可选目标结算。阶段清除状态后重新检查饲饵和减防。独立追击可在下一阶段出手，强化追击的剩余群伤只打仍可选的目标。
- 自动普攻按生命、强度和雷弱点击破评分，战技与终结技优先可选饲饵。后台额外检查最低当前生命。普攻和战技分开选敌，手动指定的目标优先。普通和强化追击分别等待出手。仍需实战核对普通、精英、首领强度映射及连续受控后的追击顺序。三魂与五魂同区加算，四魂按攻击白值计算。以上是配置与合成场景回归结果，尚未逐帧对照实战。

### 003 阿格莱雅

- 使用 `CharacterBuild::new(owner, 1402)` 组装本体，货币战争使用 `140202` 并填写星级。通过 [整队入口](../../../core/battle/src/assembly/lineup.rs) 一次提交。前台能量上限为 350，玩法形态在后台仅计入阵容。玩法形态未指定初始能量时优先采用模板的非零值，缺省取 330。显式传入 `Some(0.)` 可从零能量开始。默认采用试用等级 5/8/8/8、衣匠 5/5，三条行迹开启。可填星魂加级前的等级，显式启用秘技，配置 `break_damage` 和敌方弱点以启用削韧。
- [基础动作](../../../core/battle/src/characters/remembrance/aglaea.rs)使用已有忆灵与连携接口。[阿格莱雅联动](../../../core/battle/src/characters/remembrance/registry/aglaea.rs)核对主人、衣匠和动作绑定，组合本体、昔涟祝福与可选的剑舞。角色决定进退场时点、连携命中、倒计时和状态投影，通过[战斗操作接口](../../../core/battle/src/engine/companions.rs)执行。衣匠的倒计时速度固定为 100。再次施放终结技刷新倒计时。连携共用一次行动，两方各自攻击，分别结算一魂回能。常规规则参考[游民星空的战技、终结技、强化普攻与星魂分析](https://www.gamersky.com/handbook/202502/1879700.shtml)及 [17173 的技能分析](https://news.17173.com/content/02082025/101504613.shtml)。
- [金玫之剑舞](../../../core/battle/src/currency_wars/characters/remembrance/aglaea.rs)按目标合计双方连携伤害，按当时剑锋逐层结算真伤，行动结束再兑换强化。观察中可读取剑锋、剑舞层数、速度层数、织线标志和倒计时。普攻和战技完成后按 25%／30%／50% 基础连击率抽取额外回合，羁绊和地格另行组装。
- 对照 4.7 `dfdfe3337` 与 4.8 `1d1c113d0`，本体、衣匠、星魂与剑舞参数一致。S2 脚本的存活筛选改用 Bit_Alive，连携仍核对当时存活的衣匠。动作和观测键已改为强类型，织线、速度与剑舞数值仍由联动状态持有。公开对照见 [Icy Veins](https://www.icy-veins.com/honkai-star-rail/aglaea-profile)。依据为 AvatarSkillConfig、AvatarServantSkillConfig、AvatarRankConfig、AvatarSkillTreeConfig、GridFightRoleStar、GridFightFrontSkill 1402029901 至 1402029903，以及 Avatar_GridFight_S2_Aglaea_00_Ability 和 GridFight_Origin_200402_StageAbility。图鉴索引为 `encyclopedia-4.6.54-679438c4be1c` 的 characters-003。自动治疗参考 Avatar_Aglaea_00_ComplexSkillAI 的 Skill21，该配置采用综合评分，当前阈值为近似。

### 001 和 002 的接入与依据

- 阿哈的生命占据按同一首领上阶段的比例继承。零至五魂最多保留 10%，六魂固定保留 20%。[阶段回归](../../../core/battle/tests/currency_wars/aha.rs)覆盖生命上限改变及清除状态。

- [欢愉](../../../core/battle/src/assembly/elation.rs)通过 `TeamBuild.moment` 接收共享轴。没有星神时也可以随整队登记参演者。按编号连续施放欢愉技，星神在场时最后压轴，期间收到的追击和终结技等到时刻结束。场景提供速度与等级基础伤害。笑点和借用面板由[欢愉结算](#016-砂金戏浪)动态计算。
- 星神★阿哈本体用 1511，货币战争用 151112、151122 或 151132。通过 `TeamBuild.moment` 传入时刻，队友权重取自 `scores`。压轴与欠债随角色一起安装。试用角色 3701511 的星魂列表为空。可通过 `AhaBuild.eidolons` 指定零至六魂，默认零魂。
- 一魂增加开场愿力并在存活时提高全队欢愉伤害相关加成。二魂提高暴击率，串联欢愉技获得防御无视。三魂、五魂各提高一级欢愉技等级。四魂按存活队友的好活当赏修正阿哈伤害和分配比例。六魂首次终结技增加 100 笑点并将阿哈时刻提前 100%。S2 压轴按实际技能等级与星魂加成取值。
- [后台翡翠](../../../core/battle/src/currency_wars/characters/erudition/jade_back/assembly.rs)用 131402。通过 `TeamBuild.scores` 传入队友的技能标签权重和输出定位，开场和重签时按有效前台成员选人。实机对照待验。
- 资料取自 4.7 S2 的 TurnBasedGameData 版本 `dfdfe3337`。核对 GridFightRoleStar、GridFightFrontSkill、GridFightBackBESkillConfig、AvatarSkillConfig、AvatarSkillTreeConfig、SpecialAvatar，以及 Nihilux_10 的常规和玩法能力、BattleEvent_GridFight_S2_Jade_00_Ability 与 Avatar_Jade_00_ComplexSkillAI。图鉴顺序与文本来自快照 `encyclopedia-4.6.54-679438c4be1c` 的 characters-001、characters-002。

## 组装入口

[刃](#018-刃)通过 `CharacterBuild` 提供星级和技能等级，形态 120502 按站位选用前台或后台规则。前台的两种追击与常规动作一起安装，见[完整实现](../../../core/battle/src/currency_wars/characters/destruction/blade.rs)。

[词缀与状态](../../../core/battle/src/model/currency_wars/affix.rs)沿用 4.7 图鉴和[面板观察](design.md)。

| 入口 | 行为 |
| --- | --- |
| `scene.add_permanent_wound()?` | 组队后安装永久创伤（affixes-036）。先检查全队，再分别累计实际损血的 20%，按入场生命上限的 60% 封顶，降低可回复上限。 |
| `scene.register_life_drain()?` | 将返回效果放入敌方「玄气噬身」（202303005）命中后的效果列表。噬命按录像降低 30% 可回复上限，跨来源覆盖。 |
| `scene.register_restraint()?` | 将返回效果放入辅助机械臂「巨掌之间」（101401003）。主目标无法行动或被选中，击破施加者后解除对应拘束。 |

自定义状态用 `scene.register_status(id, definition, rule, target)?` 传入短名、`ModifierDefinition`、`StatusRule` 和目标。完整 ID 为 `cw/status/{id}`。基础概率可大于 1，固定概率范围为 0 至 1，省略概率时仍检查免疫。限时控制与免疫示例见[控制测试](../../../core/battle/tests/currency_wars/control.rs)。

## 验证与基准

[角色测试共用方法](../../../core/battle/tests/support/lineup.rs)负责养成、场景、操作和观测。新角色在自己的文件保留数值依据、触发条件、攻击顺序和断言。

- 用 `build_at("owner", id, Some(0.))` 配置明确的零初始能量。传 `None` 沿用实际入口的默认值。额外能力默认关闭，技能等级按 6、10、10、10 设置，需要时单独覆盖。
- 用 `quantum_scene` 建立固定站位和十万生命的靶子，`add_elements` 补充需要的元素。按编号用 `enemy_loss`、按实例名用 `target_loss` 查看靶子损血。改变初始生命的用例单独计算。
- 用 `play` 传入每一步的施放者、技能类型和可选目标。需要控制诊断开关或种子时用 `play_steps`。逐段选人、取消、插入权限等用例通过 `next_decision` 和 `observed` 核对每次选择。需要检查空插入窗口时直接调用 `advance`。

[登记冲突检查](../../../core/battle/tests/currency_wars/installation.rs)由各用例显式传入场景、效果 ID 和安装入口。分别预置同名定义或同名状态，核对拒绝安装、原场景不变、移除冲突后与干净安装一致。速度装备、永久创伤和角色效果共用这条约定。哪些星魂会登记效果、每级数值和生效时点由对应专项用例确定。

在仓库根目录运行以下命令。

```powershell
cargo test --locked -p battle-core --all-features characters::
cargo test --locked -p battle-core currency_wars
cargo run --release --locked -p battle-core --features diagnostics --example benchmark_talents
```

[刃的基准](../../../core/battle/examples/benchmark_talents.rs)按星级输出场景指纹、种子 0 至 127 的战果指纹、组装耗时与单场耗时。跨版本比较前先核对输入和战果。历史性能数据见[机制交互审查](interaction-review.md)。

刃的首次迁移以 `b393fd06` 为对照。前台刃一至三星的合成场景指纹逐星级相同，三个星级各 128 场的战果指纹也一致。此项检查验证迁移前后的模拟结果，实机规则仍按上表单独核对。
