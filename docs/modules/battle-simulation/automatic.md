# 自动选招与目标配置

在 [`Mechanics::automatic_actions`](../../../core/battle/src/model/scenario.rs) 中按我方队员或忆灵的实例号和唯一动作名登记 [`AutoActionRule`](../../../core/battle/src/model/formation/automatic.rs)。[`engine::simulate`](../../../core/battle/src/engine.rs) 使用内置策略选招。外部策略 [`decision::Automatic`](../../../core/battle/src/decision.rs) 取合法列表首项。手动提交时可[指定主目标](effects.md#提交主目标)，省略时由引擎选人。

动作槽在建场和切换动作表时确定起手要求。手动点名、默认选择和自动评分共用当前窗口的合法候选。压轴指定战技先按其他参战队员、前排和可选性过滤，再比较指定权重。`ally_target_actions` 与友方选区使用相同规则。敌方评分只比较合法中心，计算邻位时仍读取完整的可命中阵列。见[压轴指定回归](../../../core/battle/tests/effects/elation/damage.rs)。

## 变身选招

[`Transformation`](../../../core/battle/src/model/scenario.rs) 用 `entity_actions` 声明临时实体的动作。建场时检查 `required` 中的动作名，以及 `actions` 引用的普攻或战技。动作条件在选招和施放复查时读取当前战况。

- `required` 决定动作是否可用。手动选招、内置自动战斗与排队请求共用这些条件。动作已被替换、状态禁止施放或起手目标不可用时，跳过该动作的条件。
- `actions` 决定自动选招顺序。引擎从可用动作中选取首个附加条件全部成立的条目。若有合法动作却没有条目通过，自动战斗会报错。手动选招跳过这些附加条件。

每组条件依次求值。遇到假值时停止检查这一组，继续考虑其他候选。求值失败时会话返回动作名、条件位置和原因。例如，主招式要求笑点大于零时，笑点为零可改选备用招式。笑点没有上限，读取 `Maximum` 会返回错误。见[条件短路与请求复查](../../../core/battle/tests/session/extra_turn/conditions.rs)和[同名请求、变身与回放](../../../core/battle/tests/session/extra_turn/input_binding.rs)。

## 治疗门槛

`auto_healing` 中的 `AutoHeal::AtMost` 检查己方全体可选单位。`AtMostOnRow { row, limit }` 只检查当前在指定排的可选单位，包含该排的忆灵。任一单位的生命比例小于或等于 `limit` 即通过。整排无人可选时跳过，建场时检查阈值在 0 到 1 之间，含两端。

排位门槛用于决定是否施放。需要限定治疗对象时，用 `ally_action_rules` 设置单体资格，或用 `TargetArea::Row` 指定群体效果的范围。

## 选友与同分顺序

友方单体和扩散选区会声明友方主目标，也可通过 `ally_target_actions` 按动作名指定。`minimum_score` 和 `score_attribute` 要求动作已登记 `ally_target_weights` 或 `ally_preferences`。`formation_ties` 可独立设置。主目标与选区的关系见[动作与效果](effects.md#单体扩散和群体)。

- `minimum_score` 用于自动选招。先按手动资格、能量缺口与来源锁筛选。至少一人的基础权重按来源状态依次加分、乘倍率后达到门槛才施放。预检跳过随机加分、属性和拉条项。
- `score_attribute` 用于实际选友。`Speed` 乘当前速度，`FrontPower` 乘当前前台基础强度及其增幅。前台强度需要目标的货币战争面板。群体选人用 `TargetOrder::HighestFrontPowerScore` 对 `target_scores` 做同样的加权，同分沿用等概率抽取。
- `formation_ties` 让自动评分同分的队友按前排、后排、后援依次比较，同排优先较大格号。用于默认选敌时，同生命比例或同等偏好的敌人优先较小格号。同格保留入场顺序。手动列表和随机抽取顺序保持不变。

省略选项时，选友评分同分仍优先高攻击力，无评分的最低生命比例选友同分仍优先先入场者。

## 战技预检

在 `automatic_actions` 中为战技登记以下选项。自动决策先检查本窗口的可用动作。指定普攻可用时，战技需要严格高于它的分数。同分保留普攻。普攻被跳过或无法施放时，战技仍需满足自身的目标和门槛。

- `minimum_skill_points` 要求当前战技点达到指定下限。手动操作沿用动作原有费用。
- `blast_precheck` 通过 `basic` 和 `skill` 指定两招各自的预检评分，配合 `auto_blast_attacks` 的普攻名称和战技点加分使用。两招各自检查合法中心、强制嘲讽和邻位。正式选敌重新读取原动作的评分与偏好。
- `marked_coverage` 配合 `auto_marked_attacks` 使用。群攻基础分取 `by_sp`，普攻分取 `basic`。战技点达到 `minimum_points` 且可命中的敌人中有人缺少标记时，群攻加一次 `missing_bonus`。省略该选项时按原有 `by_count` 统计标记数。

各选项沿用既有动作名和基础评分绑定，见[选招对照测试](../../../core/battle/tests/session/automatic/enemy/precheck.rs)。

## 层数评分

对已经使用 `enemy_scores` 的动作，`unmarked_percent` 设定目标没有施放者本人标记时的强度比例，默认 100%。邻位、层数曲线和最低生命加分仍独立计算。

战技可用 `compare_enemy_scores` 指定普攻名称 `attack` 和战技点加分表 `by_sp`。普攻可用 `enemy_scores` 或 `break_blast_targets`。两招各自找出本次可选中心的最高分，战技加上当前档位分数后比较，超出表长沿用末档。该选项与扩散、群攻和治疗比较互斥。见[层数与来源测试](../../../core/battle/tests/session/automatic/enemy/stacks.rs)。

## 选敌加分

单攻权重为零时，`HealthWithStrength` 和 `MidHealthWithStrength` 仍按敌人强度每档分别加 10 分和 20 分。`HealthWithWeaknessBonus` 在天然和临时弱点去重后达到 `minimum` 种时加 `bonus` 分。默认比较、显式 `blast_precheck` 和正式选敌都按各自配置计算这些分值。

在 `break_blast_targets` 登记动作评分后，可通过 `automatic_actions` 的 `enemy_bonuses` 给正式选敌增加条件。每条规则的 `conditions` 全部满足时，按普通、精英、首领顺序从 `by_rank` 取分。空条件直接加分，多条命中逐项累加。三项权重全零时仍计入独立加分。`HealthWithBase` 可指定底分，`MidHealthScaled` 将七成生命曲线乘以敌人强度倍率。

条件可读取施放者的局部变量、目标韧性、有效弱点、击破状态与同排可选邻位数。`Unlocked` 同时检查个人锁韧和队伍锁韧。`OwnMark` 按 `enemy_target_modifiers` 指定的状态检查施放者来源。启用加分后，该标记由条件读取，所有合法中心都参与评分。独立的 `enemy_scores` 和 `strong_enemy_targets` 与这套加分互斥。

动作受强制嘲讽影响时，手动和自动选敌都按状态顺序从后向前检查，选取首个合法来源。动作要求 `required_enemy_marks` 时，跳过缺少施放者本人标记的来源。条件加分用于省略目标时的正式评分，选招预检继续使用原有基础评分。见[选敌合成测试](../../../core/battle/tests/session/automatic/enemy.rs)。

## 分段选敌

为含有顶层 `SelectNextEnemy` 的普攻或战技设置 [`AutoActionRule::segment_target`](../../../core/battle/src/model/formation/automatic.rs)，并在 `break_blast_targets` 或 `enemy_scores` 登记本动作的评分。顶层 `SelectNextEnemy` 省略目标时，`Rescore` 按当前阵列重新选敌，`Retain` 优先沿用上段仍可选的敌人，失效后重新评分。两种模式都先检查当前合法的强制嘲讽来源。

手动指定可以改选本段的任一合法敌人。点名后若开始响应使目标失效，按[分段选人时序](timing.md#选人与批量行动提前)处理。省略配置时，后续各段继续使用效果声明的选择器，包括原有随机抽取。选择队员的 `ChoosePartyMember` 保留自己的候选和评分。见[分段选敌测试](../../../core/battle/tests/session/segmented_turn.rs)。

## 验证

以上为 4.8 模拟约定，已用[合成场景](../../../core/battle/tests/session/automatic.rs)检查选招和手动范围，游戏内表现待实测。
