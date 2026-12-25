# 光锥系统勘察与设计

本文档记录 `battle-core` 光锥（Light Cones）系统的规则勘察、静态与动态边界、战斗引擎通用原语缺口以及 Rust 模块设计。

- 适用游戏版本：`4.7.0`
- 证据来源：`DimbreathBot/TurnBasedGameData@dfdfe3337bcfa14f000074d2dae7058118193ea6`（同步核对 `4.8.0@dde48a7383`：仅新增 `23066`/`23067`，既有 172 件光锥的 `ParamList` 与 `AbilityProperty` 均无变更）
- 关联实现：[`content/assembly/light_cone.rs`](../../../core/battle/src/content/assembly/light_cone.rs)、[`content/assembly/lineup.rs`](../../../core/battle/src/content/assembly/lineup.rs)、[`content/light_cones.rs`](../../../core/battle/src/content/light_cones.rs)
- 模块边界：光锥注册表、安装入口与全部具体光锥均位于受 `roster` 特性控制的 `core/battle/src/content/` 下，仅依赖 `model`/`mechanics`/`modifiers` 接口，绝不反向依赖 `engine`（由 [`tests/boundaries.rs`](../../../core/battle/tests/boundaries.rs) 与 `cargo check -p battle-core --no-default-features` 守护）。
- 合规说明：仓库仅记录设计说明、参数索引与验证口径，不包含任何 `TurnBasedGameData` 或 `Hyacimicon-data` 的原始整表 JSON；所有测试使用自包含的合成/最小夹具。

## 1. `TurnBasedGameData` 4.7 光锥完整数据链路

```mermaid
flowchart LR
    EC["ExcelOutput/EquipmentConfig.json"] -->|EquipmentID = SkillID| ES["ExcelOutput/EquipmentSkillConfig.json"]
    EC -->|EquipmentID| EP["ExcelOutput/EquipmentPromotionConfig.json"]
    ES -->|AbilityProperty| ACC["core/account (静态面板)"]
    EP -->|BaseHP/ATK/DEF + Add| ACC
    ES -->|AbilityName + ParamList| AB["Config/ConfigAbility/Equip/*.json"]
    AB -->|PriorityConfig.json| PR["model/priority.rs"]
    EC -.->|货币战争后台映射| GF["ExcelOutput/GridFightBackEquipment.json"]
```

| 维度 | 精确路径（`TurnBasedGameData@dfdfe3337`） | 条目数与关键字段 | 说明 |
| --- | --- | --- | --- |
| 基础元信息与命途 | `ExcelOutput/EquipmentConfig.json` | 172 条；`EquipmentID`、`Rarity`、`AvatarBaseType`、`MaxPromotion`（固定 6）、`MaxRank`（固定 5）、`SkillID` | `20xxx` 三星、`21xxx`/`22xxx` 四星、`23xxx`/`24xxx` 五星；172 条均满足 `SkillID == EquipmentID`。命途枚举映射：`Warrior`=毁灭、`Rogue`=巡猎、`Mage`=智识、`Shaman`=同谐、`Warlock`=虚无、`Knight`=存护、`Priest`=丰饶、`Memory`=记忆、`Elation`=欢愉。 |
| 等级与晋阶基础白值 | `ExcelOutput/EquipmentPromotionConfig.json` | 1204 条（172 × 7 阶）；`BaseHP`、`BaseHPAdd`、`BaseAttack`、`BaseAttackAdd`、`BaseDefence`、`BaseDefenceAdd` | 80 级 6 阶静态白值由 `core/account` 计算并计入 `PanelStat.base`。 |
| 叠影 1–5 技能与常驻属性 | `ExcelOutput/EquipmentSkillConfig.json` | 860 条（172 × 5 阶）；`Level`（1–5）、`AbilityName`（固定为 `Ability{EquipmentID}`）、`AbilityProperty`、`ParamList` | `AbilityProperty` 包含 15 类无条件常驻属性；`ParamList` 按零基下标 `P[i]` 供能力脚本经 `DynamicValues.Floats.<hash>.ReadInfo = {Type: "SkillEquip", Index: i}` 读取。 |
| 动态战斗技能脚本 | `Config/ConfigAbility/Equip/EquipmemtAbility.json`（116 条，含 `23034`/`23035`）与 `Config/ConfigAbility/Equip/Equip30.json`–`Equip47.json` | 合并覆盖 172/172 件光锥（注意根目录 `Config/ConfigAbility/EquipmemtAbility.json` 仅 114 条，缺少 `23034`/`23035`） | `OnStart` 将主修饰器 `MEquip_<id>_Main` 挂载到 `Caster`。常见回调：`OnStack`（165）、`OnBeforeHitAll`（60）、`OnAfterSkillUse`（41）、`OnBeforeSkillUse`（39）、`OnEnterBattle`（35）、`OnAfterAttack`（28）、`OnDestroy`（17）、`OnListenCharacterCreate`（15）、`OnPhase1`（14）、`OnCreate`（10）、`OnHPChange`（9）、`OnTriggerDeath`（8）、`OnAfterBeingAttacked`（8）、`OnPhase2`（4）等。 |
| 叠层与退场清理 | 同上 | `Stacking`: `ReplaceByCaster`（152）、`Replace`（25，对应跨来源唯一替换）、`ReplaceByCasterOrUnStack`（3）、`RetainGlobalLatestUnique`（1）；`BehaviorFlagList`: `RemoveWhenCasterDead`（19） | 光环使用 `AdditionConfig.SubModifierList`（`IsHaloStatus: true`）；能量回复在 `ModifySPNew` 中区分 `AddValue`（受充能效率缩放）与 `FixedAddValue`（固定回能）。 |
| 优先级表 | `Config/GlobalConfig/PriorityConfig.json` | 光锥脚本共 41 处显式 `Priority`：35 处 `OnEnterBattle` 全部为 `-80`，`Ability23044` 的 `MEquip_23044_Sub` 有 1 处 `OnPhase1` 为 `200` | `-80` 对应 [`priority::EnterBattle::CharacterBuff`](../../../core/battle/src/model/priority.rs)；`200` 对应 [`priority::PhaseOne::BuffTick`](../../../core/battle/src/model/priority.rs)。 |
| 货币战争后台规则 | `ExcelOutput/GridFightBackEquipment.json` | 345 条（69 个后台角色 × 5 阶）；仅出现 `ExtraAllDamageTypeAddedRatio3` | 对应 `CurrencyWarsPanel::independent_multiplier`，由传入的有效面板承接（见 `content/currency_wars/characters/harmony/sunday.rs` 注释）；后台角色不挂载前台动态光锥战斗被动。 |

## 2. 静态 vs 动态边界（防双算）

| 归属模块 | 职责内容 | 命途不匹配规则 |
| --- | --- | --- |
| `core/account`（[`panel.rs`](../../../core/account/src/playable/panel.rs)、[`conversion.rs`](../../../core/account/src/playable/conversion.rs)） | 光锥基础白值（HP/ATK/DEF）、`BaseSpeed` 及全部 15 类 `AbilityProperty` 常驻静态面板加成（含 `HPAddedRatio`、`AttackAddedRatio`、`DefenceAddedRatio`、`SpeedAddedRatio`、`CriticalChanceBase`、`CriticalDamageBase`、`AllDamageTypeAddedRatio`、`BreakDamageAddedRatioBase`、`SPRatioBase`、`StatusProbabilityBase`、`StatusResistanceBase`、`HealRatioBase`、`HealTakenRatio`、`ElationDamageAddedRatioBase`）。 | `definition.path == Some(cone_data.path)` 时才计入 `AbilityProperty`；基础白值始终计入。 |
| `core/battle`（[`content/light_cones.rs`](../../../core/battle/src/content/light_cones.rs)） | 仅处理 `Config/ConfigAbility/Equip/*.json` 中的动态战斗被动：条件属性、触发型增益/减益、持续伤害、治疗、回能（区分 `RegenerateEnergy` 与 `DynamicEnergy`）、战技点回复、行动提前、光环同步与退场清理、层数/冷却/计时器、队伍唯一互斥（`StackMode::ReplaceGlobal`）。**严禁重复叠加任何 `AbilityProperty` 静态属性。** | `reg.path != Some(entry.path)` 或 `setup.row() != BattleRow::Front` 时跳过动态被动挂载，不报错。 |

## 3. 战斗引擎能力勘察与通用原语缺口

### 复用现有引擎原语
- 有序优先级监听器：`register_trigger_at` + `priority::{EnterBattle::CharacterBuff, PhaseOne::BuffTick}`
- 修饰器层与叠层模式：`StackMode::{ReplaceBySource, AddBySource, ReplaceGlobal}`、`Lifetime { event, unit, ticks }`、`Property::{DamageBonus, AttackAddedRatio, SpeedAddedRatio, CritDamage, InsertDamageBonus, DefenseReductionTaken, Vulnerability, Dot, Bonus(_)}`
- 忆灵状态联动：`MemospriteStatusLink`（`OwnerToSprite`、`Shared`）
- 光环接收集合与撤销：`Target::{TeamAuraRecipients, EnemyAuraRecipients}`、`Effect::RevokeModifier`
- 能量与资源：`Effect::RegenerateEnergy`（受充能效率缩放）、`Effect::DynamicEnergy`（固定回能）、`Effect::SkillPoints`、`Effect::Advance`
- 目标与随机：`Effect::WithTargets`、`TargetOrder::Random`（使用显式种子）
- 生命消耗与事件数值：`Effect::ConsumeHp`、`BattleEvent::HpConsumed`、`EventValue::HpConsumed`

### 新增的 3 项通用引擎原语（PR #28 层，零角色/零光锥耦合）
1. `Property::BasicDamageBonus`：普攻直接命中时计入增伤（含 `LinkedAttackInstance` 直接命中，不作用于附加伤害、战技、终结技或追加攻击）。
2. `Property::UltimateOrInsertDefenseIgnore`：终结技（含视作终结技）或追加攻击（含视作追加攻击）命中时无视目标防御；同一命中兼具两类时仅计入一次。
3. `Condition::SingleAllyTarget`：判定当前动作是否在 `ally_target_actions` 中、已绑定单个我方主目标，且动作效果不含全体友方、整排友方或友方扩散目标（对 `TargetArea` 穷举匹配，并递归覆盖全部容器效果与 `Chance` 的 `target`，不把独立团队光环当作溅射目标）。

以上 3 项均在 `codex/battle-runtime`（`7f1fe5e7`）层独立实现并附带纯通用单元测试，可在 `--no-default-features` 与纯净引擎分支上独立通过编译、测试、`fmt` 与 `clippy`。

此外，同时施加到主人与忆灵的共享状态与光环（`23036`、`23034`、`23038`、`23051`、`23054`）统一附带 `Property::ExcludeFromInheritance`，防止忆灵通过动态继承重复叠加同一份属性。

## 4. Rust 模块设计与首批实现清单

- **构建输入**：沿用 `content/assembly/light_cone.rs` 中已有的 `LightConeId`、`LightConeBuild` 与 `CharacterBuild.light_cone: Option<LightConeBuild>`（默认 `None`），并补充已实现光锥的 `pub const` 常量；叠影范围 `1..=5` 由 `CharacterBuild::validate` 与 `install_for_character` 校验。
- **安装接口与命名空间**：
  - `core/battle/src/content/light_cones.rs` 定义 `LightConeRegistration { id, path, install }`、`LightConeInstall` 辅助上下文以及 `light_cone_registration(id)` / `install_for_character(...)`。
  - 按持有者作用域隔离的修饰器统一使用 `lc/{owner}/{cone_id}/{slot}`；跨来源全局唯一修饰器（如 `23043`）统一使用 `lc/global/{cone_id}/{slot}`，幂等注册并通过读取施放者动态变量 `lc.{cone_id}.{name}` 支持同队不同叠影相互替换。
  - 动态变量一律使用 `setup.set_value(format!("lc.{cone_id}.{name}"), val)`，避免与角色私有 `VariableKey` 槽位冲突。
  - 挂载位置位于 [`content/assembly/lineup.rs`](../../../core/battle/src/content/assembly/lineup.rs) 角色安装循环之后、`after_install.links` 与 `finish_memosprite_panels` 之前，确保角色动作、忆灵、`ally_target_actions` 和 `base_speed` 已就绪，同时保留速度快照顺序和忆灵面板继承。
- **按命途目录组织**（`core/battle/src/content/light_cones/`）：`destruction.rs`、`erudition.rs`、`remembrance.rs`、`hunt.rs`、`nihility.rs`、`preservation.rs`、`harmony.rs`、`abundance.rs`、`elation.rs`。

### 首批实现光锥（19 件，覆盖全部 9 命途）

| ID | 命途 | 名称/定位 | 核心触发模型 | 证据文件（`4.7@dfdfe3337`） | 静态排除项 |
| --- | --- | --- | --- | --- | --- |
| `23002` | 毁灭 | 无可取代的东西 | 击杀/受击回血+每回合一次增伤（`MDF_Flag` 计时） | `Equip/EquipmemtAbility.json` (`Ability23002`) | `AttackAddedRatio` |
| `23015` | 毁灭 | 比阳光更明亮的 | 普攻叠层（最多 2 层、2 回合）加攻与充能 | `Equip/EquipmemtAbility.json` (`Ability23015`) | `CriticalChanceBase` |
| `23039` | 毁灭 | 血火啊，燃烧前路 | 战技/终结技耗血（保底 1 点）+ 按实付 >500 分档增伤 | `Equip/Equip31.json` (`Ability23039`) | `HPAddedRatio`、`HealTakenRatio` |
| `23044` | 毁灭 | 黎明恰如此燃烧 | 开场 `-80` 无视防御 + 终结技增伤在 `TurnStart@200` 移除 | `Equip/Equip34.json` (`Ability23044`) | `BaseSpeed` |
| `24000` | 毁灭 | 记一位星神的陨落 | 攻击叠攻（最多 4 层）+ 击破（`SourceIsSelf`）增伤（2 回合） | `Equip/EquipmemtAbility.json` (`Ability24000`) | 无 |
| `21042` | 毁灭 | 铭记于心的约定 | 终结技提升暴击率（2 回合） | `Equip/EquipmemtAbility.json` (`Ability21042`) | `BreakDamageAddedRatioBase` |
| `23028` | 智识 | 偏偏希望无价 | 实时暴伤分档追击增伤 + 开场/普攻终结技与追击无视防御 | `Equip/EquipmemtAbility.json` (`Ability23028`) | `CriticalChanceBase` |
| `23036` | 记忆 | 将光阴织成金 | 主人与忆灵共享叠层暴伤 + 满 6 层普攻增伤（`MemospriteStatusLink`） | `Equip/Equip30.json` (`Ability23036`) | `BaseSpeed` |
| `23056` | 巡猎 | 23056（不死途专武） | 开场 `-80` 及每 4 次追击：加攻 + 敌方全体易伤光环（跨波同步与阵亡清理） | `Equip/Equip41.json` (`Ability23056`) | `CriticalChanceBase` |
| `23006` | 虚无 | 只需等待 | 攻击叠速（最多 3 层）+ 命中附加雷属性游丝 DoT（`NormalTurnStartEnd` 1T） | `Equip/EquipmemtAbility.json` (`Ability23006`) | `AllDamageTypeAddedRatio` |
| `23043` | 虚无 | 谎言在风中飘扬 | 团队唯一减防（`ReplaceGlobal`）+ 速度≥170 附加第二层减防 | `Equip/Equip33.json` (`Ability23043`) | `SpeedAddedRatio` |
| `23051` | 存护 | 23051（丹恒·腾荒专武） | 终结技全队增伤（带召唤物额外增伤）+ 全队及最低血量治疗 | `Equip/Equip36.json` (`Ability23051`) | `AttackAddedRatio` |
| `23034` | 同谐 | 回到大地的飞行 | 单体友方战技/终结技：回能 + 圣咏叠层（1313 含忆灵）+ 每 2 次回 1 点 | `Equip/EquipmemtAbility.json` (`Ability23034`) | 无 |
| `23038` | 同谐 | 如果时间是一朵花 | 开场 `-80` 21 回能 + 追击 12 回能 + 全队暴伤光环（入场同步与阵亡清理） | `Equip/Equip31.json` (`Ability23038`) | `CriticalDamageBase` |
| `21018` | 同谐 | 舞！舞！舞！ | 终结技全队行动提前 | `Equip/EquipmemtAbility.json` (`Ability21018`) | 无 |
| `21021` | 丰饶 | 等价交换 | 回合开始随机给能量 <50% 的其他队友充能 | `Equip/EquipmemtAbility.json` (`Ability21021`) | 无 |
| `24006` | 欢愉 | 24006（黑塔商店欢愉五星） | 单体友方战技/终结技提升欢愉度（2 回合） | `Equip/Equip41.json` (`Ability24006`) | `AttackAddedRatio` |
| `22009` | 欢愉 | 22009（欢愉活动四星） | 按队内欢愉人数与阿哈在场提高自身暴伤 | `Equip/Equip47.json` (`Ability22009`) | 无 |
| `23054` | 欢愉 | 23054（爻光专武） | 开场/换波 `-80` 固定 15 回能 + 终结技刷新自身充能与全队双暴光环 | `Equip/Equip40.json` (`Ability23054`) | `SpeedAddedRatio` |
