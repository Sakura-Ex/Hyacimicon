# 战斗模型能表达哪些技能

初评基线为 `b6b68ffc`。建议保留施放、攻击、段、命中和伤害结算这几层。后续已用队友附伤、逐段扩散和额外战技验证这套划分。当前风险集中在触发者、原主目标和各段落点的区分。

## 技能清单

按数据仓库第 2 赛季快照 `encyclopedia-4.6.54-679438c4be1c` 的 `character_details` 统计。61 个条目、990 条记录、796 个不同技能 ID，按[粒度总表](skill-granularity.md)合并为 283 行。逐行依据见 [001–020](skill-granularity-01.md)、[021–040](skill-granularity-02.md)、[041–061](skill-granularity-03.md) 的最后两列。

| 技能 | A 可组合 | B 部分可表达 | C 缺核心机制 | U 暂不判断 |
| --- | ---: | ---: | ---: | ---: |
| 普攻 | 8 | 2 | 0 | 0 |
| 战技 | 28 | 21 | 1 | 0 |
| 终结技 | 19 | 24 | 0 | 0 |
| 天赋 | 56 | 80 | 14 | 2 |
| 固有行迹 | 2 | 3 | 1 | 0 |
| 召唤 | 5 | 3 | 0 | 0 |
| 忆灵技和忆灵天赋 | 2 | 6 | 0 | 0 |
| 欢愉技 | 0 | 2 | 4 | 0 |
| 合计 | 120 | 141 | 20 | 2 |

A 表示在队伍已知、数值可配置、引用的其他技能另行提供的前提下，现有 Rust 动作、触发器、表达式和效果预计能组合出文本明确要求的行为。B 至少缺一条关键规则，表中列首个缺口。C 缺少技能赖以运作的机制。U 表示信息不足或主要行为在战斗外。

**当前可组合候选占 42.4%（120/283）。** 初评为 117 行。加入[实时击破判断](../../../core/battle/tests/combat/toughness_condition.rs)后，飞霄的凿破大荒、闪裂刃舞和钺贯天冲三行从 B 调整为 A。两种招式属于同一个终结技。比例统计的是技能文本行，有些角色只收录货币战争特有天赋。角色完成度还要看跨技能联动、时序和实际配置。

## 从代码能观察到的行为

### 持续伤害与命中（已修复并回归）

持续伤害状态属于负面效果。直接攻击命中并挂上触电，之后结算一次触电，合计一次 Hit、两次 DamageResolved。单独结算一次持续伤害产生一次 DamageResolved，零次 Hit。引爆技能本身的直接攻击另计。

[持续伤害入口](../../../core/battle/src/engine/combat/damage/dots.rs)共用[伤害结算](../../../core/battle/src/engine/combat/damage.rs)。原先只要有攻击类型就发 Hit，Dot 也有类型。修复后保留伤害类型并排除 Dot 的命中通知。[回归用例](../../../core/battle/tests/combat/dots.rs)覆盖自然跳伤、即时结算和引爆。独立即时结算探针中，修复前后 AttackStart 和 AfterAttack 均为零。

### 队友读取命中名单（基线已复现，后续已修复）

基线中，[事件分发](../../../core/battle/src/engine/effects/events.rs)以监听者执行回调。[目标遍历](../../../core/battle/src/engine/effects.rs)要求执行者就是攻击者。最小场景中，对一个敌人普攻，攻击者在 AfterAttack 中逐目标加 7，结果从 20 变 27。把同样的监听交给队友，报错 `attack target list does not belong to callback owner`。事件里的 TargetCount 可以读，单凭人数无法从这次打中的敌人中随机选一个。

修复后，同阵营监听者能在本次回调逐个访问存活目标或随机抽取，攻击者与附伤来源分开。回归用例中两段群攻击中三个目标，首段击杀一个，最终共五次命中、三个不同目标、两笔队友附伤。见[攻击实例与多段事件](design.md#攻击实例与多段事件)。

### 弹射换中心（基线已复现，后续已修复）

基线中，[弹射](../../../core/battle/src/engine/effects/hits.rs)首段固定主目标，后续段更新当前目标。[扩散选人](../../../core/battle/src/engine/operations/formation.rs)和[段结束事件](../../../core/battle/src/engine/effects/attack.rs)仍读取初始绑定目标。敌人依次为 A、B、C、D，首段打 B，下一段打 C。此时按初始中心取相邻位会取 A、C，按本段中心应取 B、D。

现已提供[两种中心](design.md#弹射分段)。传统召唤物依次打 B、C、B，每段含中心与两个邻位，合计 9 次命中、4 个不同目标。队友按 B、A、C、D 的顺序分别附伤一次。另用空格、原主目标阵亡和落点退场核对选人。

## 哪些抽象值得收紧

1. **统一攻击结束的责任（已整理）。** [攻击执行](../../../core/battle/src/engine/effects/attack.rs)同时处理隐式攻击、手动 AttackFinish、AttackInstance 和 WithAttackScope。普通动作有自动收尾，裸监听效果的执行路径不同。现由 AttackFrame 整体保存与恢复，AttackBoundary 标识收尾方式。原先提前执行空的 AttackFinish 会漏掉后续真实攻击的收尾，已用回归测试修复。保留刃的耗血前手动收尾，监听中需要独立起止事件时使用 AttackInstance。
2. **把行动类型与插入时机分开判断。** 基线中额外战技借用 FollowUp 调度，依赖单独动作 ID。现有[那刻夏场景](anaxa-scenario.md)用 ExtraSkill 请求复用战技。一次普通战技加一次额外施放触发两次战技监听、零次追击监听。反击也要区分受击者与反击者，当前 RequestCounter 要求二者相同。
3. **保持一套效果执行逻辑。** [动作定义](../../../core/battle/src/model/action.rs)已有多种通用效果和角色专用入口。[天赋编译器](../../../core/battle/src/model/talent/compiler.rs)只覆盖部分触发方式。优先让重复出现的写法编译到现有效果。单个角色的特例先保留，等第二个技能需要相同时序再提取共用能力。

下一轮用上述实例逐项复核 B 类。每补一项，沿技能完整调用链检查剩余缺口，再调整评级。
