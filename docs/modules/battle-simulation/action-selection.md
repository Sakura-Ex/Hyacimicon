# 战斗选招与排轴

同一阵容换一种出招顺序就能改变胜负，这正是排轴的用途。评估时应区分三件事。引擎判断当前能做什么，玩家决定可控动作的招式、目标和时机，敌人和自动行动的队友按各自规则响应。

本文核对战斗核心 `b08ca8af` 和 TurnBasedGameData [4.7.0 构建 D17377843](https://github.com/DimbreathBot/TurnBasedGameData/tree/957e082a26122ad5a9f41d7b7746a363c7fcef25) 的第 2 赛季配置。下文区分项目实测、配置可见行为与接入建议。尚未用同场实机录像校准出招频率、评分公式和同分顺序。

## 现在能排什么

[分步会话](stepping.md)服务于调试、回放和外部决策。[合法列表](../../../core/battle/src/engine/operations.rs#L465-L508)列出当前可提交的动作。普通回合先列当事人的普攻、战技，再列就绪终结技。插入窗口可跳过，额外回合单独选招。默认[自动推进](../../../core/battle/src/engine/session.rs#L548-L576)取首项，脚本可以另选。需要绑定主目标又省略目标时，[执行入口](../../../core/battle/src/engine/operations.rs#L603-L617)默认取对应阵营生命比例最低的可选单位。

以下用 [duel.json](../../../core/battle/examples/duel.json) 构造对照，固定种子 42，比较 `simulate` 自动推进和 `replay` 指定操作的结果。

| 对照 | 观察 | 对排轴的意义 |
| --- | --- | --- |
| 1 点战技点，交换普攻和战技的声明顺序 | 自动推进选排在前面的动作。手选战技可以越过排在前面的普攻，0 点时同一战技被拒绝 | 首项可作为开发样例的固定选法。比较不同排法时需说明各自的出招顺序 |
| 敌人 50 AV 开始回合，我方先插入 300 伤害的终结技 | 敌人有 301 生命时，恢复同一时刻的选招，回合开始只触发一次。有 300 生命时阵亡，下一次自然行动在 80 AV | 玩家能通过插大改变战况。恢复时重读行动者和合法动作 |
| 分别给敌人和后台角色配置普通轴及两招，再用回放指定 | 两者的普攻、战技和可选主目标均可由回放指定。双方终结技同时就绪时也可任选或跳过 | 这份列表可用于复现整场战斗。给玩家列操作时还需确认每个动作由谁决定 |
| 前台遇袭触发后台反击 | 推进期间反击原攻击者。单独提交同一反击被拒绝 | 已绑定动作的反应由事件推进 |

[现有回放](../../../core/battle/examples/linked-counter-operations.json)在跳过首次插入后指定敌人 `raider` 使用 `sweep`，随后观察后台反击。[组合测试](../../../core/battle/tests/diagnostics/linked_counter.rs)覆盖了这条路径，可按[回放命令](model-evaluation.md#复现)核对。以上验证针对战斗核心和回放接口，未发现玩家端直接把整份列表当作操作菜单的证据。

## 角色的配置入口

按 [GridFightRoleBasicInfo](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightRoleBasicInfo.json#L2344-L2365) 的 `SeasonID = 2` 取 63 个角色 ID，涉及 61 个 `AvatarID`。同一 `AvatarID` 可有多个角色 ID。按角色 ID 关联 [GridFightRoleStar](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightRoleStar.json#L33204-L33287) 共 216 条星级记录。以一星去重，21 条仅有前台覆盖，16 条仅有后台技能，26 条两者都有。这里统计赋能配置，实际站位另读本局阵容。

### 前台

47 条有 `JsonOverrideConfig` 的角色记录指向 45 份文件。逐一检查覆盖文件和 `ParentConfigPath` 指向的父文件，在这些 `SkillList` 中未找到直接挂载的 `ComplexSkillAI`。`AIPath` 指向的角色因子组提供了部分线索，不能据此还原整套自动战斗。

以那刻夏为例，[星级记录](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightRoleStar.json#L30677-L30696)有 `BEID` 和 `BackAbilityName`，但后台技能列表为空。[前台配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/GridFight/4.7/Avatar_GridFight_S2_Anaxa_00_Config.json#L1-L12)的替换项是 `SkillPC01`。[当季因子表](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/ComplexSkillAIGlobalGroup/GridFight/4.7/Avatar_GridFight_S2_Anaxa_00_ComplexSkillAI.json)为空，[本体因子表](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/ComplexSkillAIGlobalGroup/Avatar/Avatar_Anaxa_00_ComplexSkillAI.json)有主输出、副输出相关的战技评分组。运行时采用哪些组、战技点取什么值时会普攻，仍缺绑定和执行证据。[开发场景](anaxa-scenario.md)里“战技优先、没点再普攻”应作为固定排法记录。

一次行动内也有技能分支。[飞霄终结技的一段配置](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/GridFight/4.7/Avatar_GridFight_S2_Feixiao_00_Ability.json#L2730-L2760)按目标的 `Break` 标志分派 `ControlSkill03` 的两个子技能。这里能判断这段配置如何分派，无法反推最初应在哪个窗口开大。

### 后台

[角色赋能教程](https://github.com/DimbreathBot/TurnBasedGameData/blob/dfdfe3337bcfa14f000074d2dae7058118193ea6/TextMap/TextMapCHS.json#L458779-L458783)（文本键 `4233776304193762075`）写明后台自动施放技能。取 `BESkillIDList` 非空的 42 个角色 ID。核对时需要沿两条路径查同一次施放。

1. `BEID` 对应 [GridFightBackBEData](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightBackBEData.json#L1288-L1305) 的 `BattleEventID`，`Config` 指向战斗事件。42 个事件的 `AIPath` 都指向 [UseSkillByComplexSkillAI](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/Avatar_ComplexSkilll_AutoFight_AI.json#L16-L29)。
2. `BESkillIDList` 中的技能 ID 关联 [GridFightBackBESkillConfig](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightBackBESkillConfig.json#L51600-L51622)，再按 `SkillTriggerKey` 匹配该事件的 `SkillList[].Name`。同角色不同星级要重新查 ID。事件另外绑定的忆灵单独追踪。

按角色 ID 和技能触发键去重，41 个主事件有 73 项 `ComplexSkillAI`，按 `AttackType` 分为 9 个普攻、37 个战技、27 个终结技。所有 147 条后台星级记录都做了匹配。余下的长夜月由忆灵承接两招。她的[创建忆灵任务](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/BattleEvent/GridFight/4.7/AvatarAbility/BattleEvent_GridFight_S2_Evernight_00_Ability.json#L10049-L10062)指向事件 [62625](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightBackBEData.json#L1856-L1863)，两招的评分配置见[忆灵文件](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_EvernightServant_00_Config.json#L80-L115)。

| 要回答的问题 | 配置证据 |
| --- | --- |
| 这次技能是否已经确定 | 翡翠的[回合监听](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/BattleEvent/GridFight/4.7/AvatarAbility/BattleEvent_GridFight_S2_Jade_00_Ability.json#L65-L78)和[入场监听](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/BattleEvent/GridFight/4.7/AvatarAbility/BattleEvent_GridFight_S2_Jade_00_Ability.json#L406-L428)调用同一[战技模板](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/BattleEvent/GridFight/4.7/AvatarAbility/BattleEvent_GridFight_S2_Jade_00_Ability.json#L3421-L3450)。指定监听状态缺失时，插入 `ControlSkill02`，标记 `AutoCast`、`IgnoreBPDec` 和 `IgnoreSPDec`。即使[角色文件](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Jade_00_Config.json#L81-L166)列了多招，这次请求已经指定战技 |
| 给谁使用 | [星期日战技](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Sunday_10_Config.json#L27-L114)有友方和忆灵选取规则、`AutoLockBySource` 与 `ComplexSkillAI`。评分组引用[战力、忆灵标签及刚被拉条的状态](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/ComplexSkillAIGlobalGroup/GridFight/Avatar_GridFight_ComplexSkillAI.json#L1040-L1245)。自动锁定与战斗评分分别记录 |
| 能否直接复用同职能角色的规则 | [白露](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Bailu_00_Config.json#L89-L107)引用 `Base_Natasha_SingleHeal`。[罗刹](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Luocha_00_Config.json#L63-L81)引用 `Base_GridFight_SingleHeal` 及随机权重。两者均可治疗，参数来源不同 |
| 何时尝试释放终结技 | [星期日终结技](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigCharacter/BattleEvent/GridFight/4.7/AvatarConfig/BattleEvent_GridFight_S2_Sunday_10_Config.json#L116-L171)分别配置预检查、评分和 `AIUltraSkillPriority = AddSP`。27 个终结技里有 24 个显式标出优先级类别。各类别的先后、缺省值以及同分处理仍待验证 |

73 项中有 4 项带 `ComplexSkillAIPreCheck`，6 项带 `AutoLockBySource`。连同 `ComplexSkillAI` 共引用 58 个不同组名，均能在 `Config/ConfigAI/ComplexSkillAIGlobalGroup` 下找到唯一定义。评分源含[队伍战技点](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/ComplexSkillAIGlobalGroup/Global_FactorGroups.json#L2976-L3010)与[随机数](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/ComplexSkillAIGlobalGroup/Global_FactorGroups.json#L1996-L2017)。统计按字段是否存在计算，未假设三类配置的调用顺序。技能费用、出招权限和评分须分开核对。

## 怪物的配置入口

把 [GridFightMonster](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/GridFightMonster.json#L105-L113) 全表 184 个 `MonsterID` 关联到 `MonsterConfig`，再按 `MonsterTemplateID` 查 `MonsterTemplateConfig`。这是怪物表的覆盖数，单个赛季或关卡实际会遇到哪些怪物还需查关卡投放。按实例覆盖优先、空值回查模板的口径，得到 113 份 AI 文件。仅 [405301004](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/MonsterConfig.json#L158086-L158095) 填写了 `OverrideAIPath`，没有实例填写非空 `OverrideAISkillSequence`。

| 配置路径 | 条数 | 如何处理 |
| --- | ---: | --- |
| [通用序列](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/Monster_Common_SequenceThree_AI.json#L14-L38) | 44 | 同时出现 `ChoseSequencedSkillAxis` 和 `UseSequencedSkill`。42 条含一个序列项，2 条含两个 |
| 有 `AISkillSequence`，AI 文件通过 `UseSkill` 指定招式 | 40 | 沿实际决策分支查技能。仅按序列表循环会丢掉条件 |
| 序列为空，AI 文件通过 `UseSkill` 指定招式 | 100 | 查状态、阶段、目标和分支写回。空序列的怪物也有行动规则 |

**按序列选招。** [101202113 的技能表](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/MonsterConfig.json#L30562-L30572)列出四项。[模板 1012021](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/MonsterTemplateConfig.json#L2825-L2835)的两个序列值可分别对到 [Skill02](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/MonsterSkillConfig.json#L9863-L9869) 和 [Skill03](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/ExcelOutput/MonsterSkillConfig.json#L9894-L9900)，排在表头的 `Skill01` 未列入序列。该构建中序列项字段名已混淆，核对了通用序列的全部 46 项，值均对应本怪物持有的技能 ID。起始位置、循环方式和受控后是否推进序列仍需实测。

**按状态选招。** [敌方萨姆](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAI/GridFight/Monster_GridFight_W3_Sam_01_AI.json#L6-L102)的一个决策检查 `AIFlag = 1`。持有 `OneMore` 时写入 2 并使用 `Skill01Pre`，否则写入 3 并使用 `Skill04`。复现后续回合还要保留这次写回的状态。

## 接入时先验证什么

1. **保留调试回放。** 玩家排轴时逐个动作区分控制权。例如「梦境交织」有[临时开启自动战斗的任务](https://github.com/DimbreathBot/TurnBasedGameData/blob/957e082a26122ad5a9f41d7b7746a363c7fcef25/Config/ConfigAbility/BattleEvent/GridFight/4.7/OriginAbility/GridFight_Origin_101002_StageAbility.json#L7880-L7905)。同一窗口可能既有敌人的普通动作，也有我方可插入的终结技。若玩家选择不插大，让敌方规则继续选招。插大后重新检查行动者和目标。可复用现有[行动权限复查](../../../core/battle/src/engine/session.rs#L709-L720)和[恢复选招](../../../core/battle/src/engine/session.rs#L764-L786)流程。
2. **先验收两类指定动作。** 用翡翠检查指定状态存在和缺失时的请求、扣费与选人。用萨姆检查同一阶段下两条分支的招式和后续状态。玩家脚本能改变战况，诊断脚本能重放双方动作。
3. **再校准自由选招和选人。** 对星期日分别改变可选目标、战力、刚拉条状态和能量，记录自动目标与释放窗口。固定可见状态并重复观察，区分固定规则与随机偏好。评分公式、权重缺省值、随机抽取顺序有证据后再接入。已指定的招式直接进入执行路径，需要选人时再计算目标评分。

核对基于[本地数据版本](https://github.com/DimbreathBot/TurnBasedGameData/tree/dfdfe3337bcfa14f000074d2dae7058118193ea6)与文首较新提交的[差异](https://github.com/DimbreathBot/TurnBasedGameData/compare/dfdfe3337bcfa14f000074d2dae7058118193ea6...957e082a26122ad5a9f41d7b7746a363c7fcef25)。13 份相关 ExcelOutput 表的 Git 文件哈希相同。早期构建有罗刹的后台路径但缺对应文件，按新提交补齐后统计。以上是配置和现有接口的核查结果，接入建议尚未实现。
