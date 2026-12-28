# 自动选招与目标配置

在 [`Mechanics`](../../../core/battle/src/model/scenario.rs) 中按施放者实例和动作名登记规则。内置策略从当前合法操作中选招。手动会话用 `legal_primary_targets` 查询本次可选的目标，省略主目标时沿用引擎选人。

## 治疗门槛

`auto_healing` 中的 `AutoHeal::AtMost` 检查己方全体可选单位。`AtMostOnRow { row, limit }` 只检查当前在指定排的可选单位，包含该排的忆灵。任一单位的生命比例小于或等于 `limit` 即通过。整排无人可选时跳过，建场时检查阈值在 0 到 1 之间，含两端。

排位门槛用于决定是否施放。需要限定治疗对象时，用 `ally_action_rules` 设置单体资格，或用 `TargetArea::Row` 指定群体效果的范围。

## 选友与同分顺序

为 `ally_target_actions` 的动作登记 `ally_target_weights` 或 `ally_preferences` 后，可在 `automatic_actions` 设置以下选项。

- `minimum_score` 用于自动选招。先按手动资格、能量缺口与来源锁筛选。至少一人的基础权重按来源状态依次加分、乘倍率后达到门槛才施放。预检跳过随机加分、属性和拉条项。
- `score_attribute` 用于实际选友。`Speed` 乘当前速度，`FrontPower` 乘当前前台基础强度及其增幅。前台强度需要目标的货币战争面板。群体选人用 `TargetOrder::HighestFrontPowerScore` 对 `target_scores` 做同样的加权，同分沿用等概率抽取。
- `formation_ties` 让自动评分同分的队友按前排、后排、后援依次比较，同排优先较大格号。用于默认选敌时，同生命比例或同等偏好的敌人优先较小格号。同格保留入场顺序。手动列表和随机抽取顺序保持不变。

省略选项时，选友评分同分仍优先高攻击力，无评分的最低生命比例选友同分仍优先先入场者。

## 分段选敌

在 [`automatic_actions`](../../../core/battle/src/model/formation/automatic.rs) 中为普攻或战技设置 `segment_target`，并在 `break_blast_targets` 或 `enemy_scores` 登记本动作的评分。顶层 `SelectNextEnemy` 省略目标时，`Rescore` 按当前阵列重新选敌，`Retain` 优先沿用上段仍可选的敌人，失效后重新评分。两种模式都先检查当前合法的强制嘲讽来源。

手动指定可以改选本段的任一合法敌人。省略配置时，后续各段继续使用效果声明的选择器，包括原有随机抽取。选择队员的 `ChoosePartyMember` 保留自己的候选和评分。见[分段选敌测试](../../../core/battle/tests/session/segmented_turn.rs)。

## 验证

以上为 4.8 模拟约定，已用[合成场景](../../../core/battle/tests/session/automatic.rs)检查选招和手动范围，游戏内表现待实测。
