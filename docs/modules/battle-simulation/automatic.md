# 自动选招与目标配置

在 [`Mechanics`](../../../core/battle/src/model/scenario.rs) 中按施放者实例和动作名登记规则。内置策略从当前合法操作中选招。手动会话用 `legal_primary_targets` 查询本次可选的目标，省略主目标时沿用引擎选人。

## 治疗门槛

`auto_healing` 中的 `AutoHeal::AtMost` 检查己方全体可选单位。`AtMostOnRow { row, limit }` 只检查当前在指定排的可选单位，包含该排的忆灵。任一单位的生命比例小于或等于 `limit` 即通过。整排无人可选时跳过，建场时检查阈值在 0 到 1 之间，含两端。

排位门槛用于决定是否施放。需要限定治疗对象时，用 `ally_action_rules` 设置单体资格，或用 `TargetArea::Row` 指定群体效果的范围。

## 分段选敌

在 [`automatic_actions`](../../../core/battle/src/model/formation/automatic.rs) 中为普攻或战技设置 `segment_target`，并在 `break_blast_targets` 或 `enemy_scores` 登记本动作的评分。顶层 `SelectNextEnemy` 省略目标时，`Rescore` 按当前阵列重新选敌，`Retain` 优先沿用上段仍可选的敌人，失效后重新评分。两种模式都先检查当前合法的强制嘲讽来源。

手动指定可以改选本段的任一合法敌人。省略配置时，后续各段继续使用效果声明的选择器，包括原有随机抽取。选择队员的 `ChoosePartyMember` 保留自己的候选和评分。见[分段选敌测试](../../../core/battle/tests/session/segmented_turn.rs)。

## 验证

以上为 4.8 模拟约定，已用[合成场景](../../../core/battle/tests/session/automatic.rs)检查选招和手动范围，游戏内表现待实测。
