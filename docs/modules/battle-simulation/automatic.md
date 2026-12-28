# 自动选招与目标配置

在 [`Mechanics`](../../../core/battle/src/model/scenario.rs) 中按施放者实例和动作名登记规则。内置策略从当前合法操作中选招。手动会话用 `legal_primary_targets` 查询本次可选的目标，省略主目标时沿用引擎选人。

## 治疗门槛

`auto_healing` 中的 `AutoHeal::AtMost` 检查己方全体可选单位。`AtMostOnRow { row, limit }` 只检查当前在指定排的可选单位，包含该排的忆灵。任一单位的生命比例小于或等于 `limit` 即通过。整排无人可选时跳过，建场时检查阈值在 0 到 1 之间，含两端。

排位门槛用于决定是否施放。需要限定治疗对象时，用 `ally_action_rules` 设置单体资格，或用 `TargetArea::Row` 指定群体效果的范围。

## 验证

以上为 4.8 模拟约定，已用[合成场景](../../../core/battle/tests/session/automatic.rs)检查选招和手动范围，游戏内表现待实测。
