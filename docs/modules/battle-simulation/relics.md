# 遗器和位面饰品

战斗装配读取[生效配装和账号面板](../account/playable-configuration.md#转换规则)。账号已计算主副词条及无条件常驻属性，战斗只登记下表中的动态规则。未列出的套装可能已有面板属性，其动态效果尚未接入。

## 装配

1. 调用 `character.relics.set_counts(&account.owned_relics)?`，保留当前角色实际生效的套装编号和件数。四件套同时享有二件属性，散件不会补齐档位。
2. 将生命上限、攻击力、防御力和速度的面板总值写入单位的 `Stats`。暴击率和暴击伤害沿用账号比率。按下表传递其余属性，并为单位设置实际能量上限 `Unit.max_energy`。
3. 用件数和账号的完整能量恢复倍率（无加成为 1.0）、效果命中加成（50% 填 0.5）构造 [`RelicLoadout`](../../../core/battle/src/relics.rs)。确定阵容并填好全队的忆灵模板和继承规则后，对每名穿戴者调用一次 `loadout.install(&mut scene, index)?`。下标遵循[完整阵容顺序](../../../core/battle/src/model/identity.rs)，只上阵未参战者跳过。
4. 将装配好的场景交给 `BattleSession`。回读已装配的场景直接运行。单独登记过客的 `install_passerby` 已包含在整套装配中，重复登记会多发战技点。

| 账号面板 | 战斗入口 | 计算口径 |
| --- | --- | --- |
| `attack.base`、`defense.base` | `Mechanics.base_attack`、`Mechanics.base_defense` | 按穿戴者编号写入角色与光锥的白值之和，百分比加成不乘固定加值。 |
| `outgoing_healing_boost` | `Stats.healing_bonus` | 用治疗提供者的加成。 |
| `elemental_damage_boost` | `ElementProfile.damage_bonus` | 按穿戴者和元素写入。 |
| `break_effect` | `BreakDamage.break_effect` | 削韧动作读取穿戴者的击破特攻。 |
| `elation` | `AhaMoment.elation` | 启用阿哈时刻时按穿戴者编号写入。 |

龙骨、出云或坠星二件使用 `loadout.install_with_team(&mut scene, index, &team)?`。按 `scene.allies` 的顺序为每一位队员提供 `RelicTeammate`，包括未参战者。每次调用只把穿戴者本人的 `panel.effect_resistance` 写入战斗，已经包含龙骨二件的 10%，无需另挂一份抵抗。命途取角色资料的 `path`，可直接使用账号的 `GamePath`。没有命途的角色不参与同命途匹配。坠星读取开拓同行角色组（`AstralExpress`）的成员资格，由调用方为当前角色形态提供 `astral_express`。资料只在装配时使用，诊断场景保存判定后的效果。

仙舟按受益者分别计算。先为参战角色填好 `Mechanics.base_attack`。忆灵沿用[引擎的攻击力计算](../../../core/battle/src/engine/attributes.rs)，取模板 `Stats.attack`，不含继承值。首波按参战队员选人，排除界外站位。忆灵入场时按当前实例接收加成。未参战者不需要提供白值。

露莎卡按前排、后排的顺序选最左侧参战角色，排内未提供格号时按阵容顺序。后援、界外和忆灵不占编队格。装配前填好受益者的 `Mechanics.base_attack`。多名穿戴者各提供一份加成，首位选择尚待货币战争实战核对。

仙舟、龙骨和露莎卡都读取穿戴者的当前生命。即使倒下时未发出死亡事件，生命为零期间也不再提供加成。露莎卡收到死亡事件后撤销本场加成，未收到时按存活状态计算。各套装的复活行为仍待实战核对。

穿戴者与忆灵共享的套装效果由装配登记到 `Mechanics.memosprite_status_links`，按模板的 `owner` 关联。忆灵入场时直接接收一份效果。装配用 `ExcludeFromInheritance` 将这份效果从继承的面板中扣除，快照继承和动态继承都保留其余面板加成。

## 已接入的效果

首波开战时先登记常驻战斗属性，再在角色增益阶段（`EnterBattle::CharacterBuff`，−80）处理战技点和首次行动提前。
实时门槛在使用该属性时读取总值。跨回门槛以下时，额外加成随之撤销。

| 套装与参数 | 账号面板 | 战斗规则 | 能力配置 |
| --- | --- | --- | --- |
| [101 云无留迹的过客](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L3-L28) | 二件治疗量 +10% | 四件在首波开战时为己方恢复 1 个战技点，受上限约束。不同穿戴者分别结算，换波和复活不重发。 | [Ability51011](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L11) |
| [308 生命的翁瓦克](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L583-L606) | 二件能量恢复效率 +5% | 首波开战时速度 ≥120，穿戴者行动提前 40%。之后变速不会重新触发。普通回能读取效率，固定回能保持原量。 | [Ability53081](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L4737) |
| [103 净庭教宗的圣骑士](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L71-L100) | 二件防御力 +15% | 四件使穿戴者提供的护盾量提高 20%，按护盾提供者结算。 | [Ability51031](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L125) |
| [301 太空封印站](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L408-L431) | 二件攻击力 +12% | 实时速度 ≥120 时，另加攻击力白值的 12%。 | [Ability53011](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L3434) |
| [304 筑城者的贝洛伯格](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L483-L506) | 二件防御力 +15% | 实时效果命中 ≥50% 时，另加防御力白值的 15%。 | [Ability53041](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L4154) |
| [307 盗贼公国塔利亚](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L558-L581) | 二件击破特攻 +16% | 实时速度 ≥145 时，击破特攻另加 20%。 | [Ability53071](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L4589) |
| [311 苍穹战线格拉默](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L793-L822) | 二件攻击力 +12% | 实时速度 ≥135 时增伤 12%，达到 160 后改为 18%。 | [Ability53111](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L5598) |
| [110 晨昏交界的翔鹰](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L302-L331) | 二件风属性伤害 +10% | 穿戴者施放终结技后，四件使自身行动提前 25%。按当前行动条扣减，若在本人普通回合收尾前插入，已归零的行动条不会将这一提前量留给下一条。 | [Ability51101](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L886) |
| [111 流星追迹的怪盗](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L333-L372) | 二件、四件各加 16% 击破特攻 | 四件在穿戴者击破敌方目标弱点时恢复 3 点基础能量。队友击破敌人、本人击破己方均不触发。 | [Ability51111](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L970) |
| [109 激奏雷电的乐队](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L268-L300) | 二件雷属性伤害 +10% | 四件在穿戴者使用战技前增加攻击力白值的 20%，持续 1 回合，重复施放刷新。 | [Ability51091](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L788) |
| [104 密林卧雪的猎人](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L102-L134) | 二件冰属性伤害 +10% | 四件在穿戴者施放终结技前提高 25% 暴击伤害，当次终结技生效，持续 2 回合，重复施放刷新。 | [Ability51041](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L180) |
| [105 街头出身的拳王](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L136-L168) | 二件物理属性伤害 +10% | 四件在穿戴者攻击或受击后提高攻击力，每层为白值的 5%，两种触发共用 5 层上限。同次攻击的多段命中只计一次。 | [Ability51051](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L278) |
| [106 戍卫风雪的铁卫](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L170-L198) | 两档均由战斗处理 | 二件独立减伤 8%。四件在穿戴者自然回合开始时，若当前生命不超过上限的 50%，回复上限的 8% 和 5 点基础能量。只判定一次，治疗后越过门槛仍回能。 | [Ability51060](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L418)、[Ability51061](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L473) |
| [305 星体差分机](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L508-L531) | 二件暴击伤害 +16% | 首波开战时暴击伤害 ≥120%，暴击率提高 60%，持续到穿戴者首次攻击结束。非攻击动作不消耗。 | [Ability53051](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L4302) |
| [313 无主荒星茨冈尼亚](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L926-L949) | 二件暴击率 +4% | 每击败一个敌人，穿戴者的暴击伤害提高 4%，最多 10 层。队友击败的敌人也计入。 | [Ability53131](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L5890) |
| [113 宝命长存的莳者](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L658-L693) | 二件生命上限 +12% | 四件受击后或被我方单位实际消耗生命时，暴击率提高 8%，持续 2 个穿戴者回合，最多 2 层。自身耗血也生效。 | [Ability51131](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L1140) |
| [328 寰宇生研院](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1826-L1842) | 无静态加成 | 首波开战的角色增益阶段，能量上限超过 200 的部分每点增伤约 0.2%，最多 32%。系数取 0.0019999999，此前的开场伤害不享受加成。 | [Ability53281](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip44.json#L1720) |
| [329 神的瞬息欢愉](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1924-L1947) | 二件速度 +6% | 首波开战时，欢愉度 ≥40% 则穿戴者行动提前 40%。 | [Ability53291](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip47.json#L415) |
| [303 泛银河商业公司](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L458-L481) | 二件效果命中 +10% | 将基本区效果命中的 25% 转为攻击力百分比，最高 25%，按攻击力白值加算。 | [Ability53031](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/RelicAbility.json#L3759) |
| [319 谧宁拾骨地](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1305-L1328) | 二件生命上限 +12% | 穿戴者当前生命上限 ≥5000 时，自己和自己的忆灵暴击伤害 +28%。生命上限降回门槛以下时同时失效。 | [Ability53191](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip31.json#L808) |
| [320 渊思寂虑的巨树](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1330-L1359) | 二件速度 +6% | 穿戴者当前速度 ≥135、≥180 时，自己和自己的忆灵分别获得 12%、20% 的治疗量加成，只取最高档。 | [Ability53201](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip31.json#L1053) |
| [124 哀歌覆国的诗人](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1252-L1303) | 二件量子伤害 +10%，四件速度 −8% | 按扣除减速后的入战前速度定档。低于 95 时穿戴者和自己的忆灵暴击率 +32%，达到 95 且低于 110 时 +20%。战斗内变速不换档。 | [Ability51241](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip30.json#L365) |
| [324 天国@直播间](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1570-L1596) | 二件暴击伤害 +16% | 每个自然回合只清零一次。回合开始时由状态或角色被动扣除的点数也计入该回合。穿戴者本人在同回合内实付的战技点累计达到 3 点时，暴击伤害 +32%，持续 3 个本人回合。同回合只触发一次。 | [Ability53241](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip37.json#L783) |
| [314 出云显世与高天神国](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L951-L971) | 二件攻击力 +12% | 另一名参战队友与穿戴者命途相同时，首波开战给穿戴者暴击率 +12%。不计召唤物。 | [Ability53141](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/RelicAbility.json#L6795) |
| [327 坠星启航地](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1804-L1824) | 二件暴击率 +8% | 穿戴者和至少一名其他参战队友均为开拓同行角色时，首波开战给穿戴者暴击伤害 +32%。 | [Ability53271](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/Equip44.json#L1591) |
| [317 沉陆海域露莎卡](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L1100-L1120) | 二件能量恢复效率 +5% | 首波开战时，穿戴者以外的编队首位角色获得自身攻击白值的 12%。本人居首时不生效。穿戴者倒下时撤销自己的加成。 | [Ability53171](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/RelicAbility.json#L7465) |
| [310 折断的龙骨](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L633-L656) | 二件效果抵抗 +10% | 穿戴者当前效果抵抗 ≥30% 时全队暴击伤害 +10%。每名穿戴者独立判定，后入场的忆灵也生效。穿戴者倒下时撤销，复活后重新按当前抵抗判定。 | [Ability53101](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/RelicAbility.json#L5367) |
| [302 不老者的仙舟](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/ExcelOutput/RelicSetSkillConfig.json#L433-L456) | 二件生命上限 +12% | 穿戴者存活且当前速度 ≥120 时，参战队员和新入场的忆灵各自提高自身攻击白值的 8%。多名穿戴者分别提供。 | [Ability53021](https://github.com/DimbreathBot/TurnBasedGameData/blob/dde48a7383175f4f12782d145f57c3054d3a5c93/Config/ConfigAbility/Equip/RelicAbility.json#L3817) |

猎人和乐队都在技能效果开始前获得增益，重复施放时刷新。当前在穿戴者的每个自然回合结束时扣 1 回合。配置未指明到期阶段，插入动作及后续普攻能享受几次增益仍需实战确认。

拳王、莳者和星体差分机以[完整攻击收尾](../../../core/battle/src/model/events.rs)（`AttackCompleted`）为准。同一次攻击有多个 `AttackFinish` 时只结算一次。两次独立攻击分别结算。拳王和莳者在其他单位实际命中穿戴者时叠层，包括队友的直接攻击。传统召唤物按本次攻击的主人判断受击，受控召唤物仍以自己的行动轴报告出手。自己命中自己和纯削韧都不算受击。穿戴者或队友主动消耗穿戴者的生命时，莳者另按实际耗血叠层。在分组受击事件内读取属性时仍为旧值，游戏内相同时点的响应顺序待核对。

泛银河商业公司在开战、穿戴者回合开始和结束、任意单位执行技能前及动作收尾刷新攻击加成。动作中途改变效果命中时，已生效的攻击加成保留到下一次刷新。对应配置的 `OnPhase1`、`OnPhase2` 和技能前后监听，同阶段与其他效果的先后顺序仍需实战确认。

## 验证

表内链接指向 [TurnBasedGameData 4.8.0](https://github.com/DimbreathBot/TurnBasedGameData/commit/dde48a7383175f4f12782d145f57c3054d3a5c93) 的套装属性、参数和对应能力。账号转换使用的版本见[生效配装和账号面板](../account/playable-configuration.md)。更新套装时，先核对默认分支的最新提交，再按套装编号和件数核对属性、能力引用与触发条件。

运行 `cargo test --locked -p battle-core --test battle --features diagnostics relics::`。[合成战斗](../../../core/battle/tests/relics.rs)经过账号转换与回读，使用相同种子比较内存场景和诊断回读的结算。例如过客和翁瓦克同时生效时，速度 120 的角色在 50 AV 首次行动，初始 3 点战技点变为 4 点。没有接入整局选人流程，实际游戏结算仍待对账。
