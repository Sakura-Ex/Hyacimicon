# 施放与事件契约

以下行为由 [战斗引擎](../../../core/battle/src/lib.rs) 的合成场景验证。编号的有效期是一场战斗，分支沿用分叉前的编号和随机流。具体技能的触发条件、费用和优先级由场景声明。

## 让追击在动作中间执行

1. 在响应者的动作表声明 `ActionKind::FollowUp` 或 `Action::insert_effects`。用 `Mechanics::set_insert_ability_priority` 指定档位。同档按入队顺序执行。
2. 在 `Hit` 上登记 `Effect::RequestAttackInsert` 可以逐击申请。改用 `AttackCompleted` 时，同一次攻击的所有段和组只触发一次。每条请求保留自己的来源和名单。
3. 在主动作顶层放置 `ResolveAttackInserts`。若余下节点都可独立执行，先通知攻击完成。若还有命中，插入后沿用原攻击帧。结算点取走本次施放已登记的攻击插入，返回后从下一项继续。其他请求按[原调度窗口](timing.md)执行。
4. 出队时先复查资格，再按插入动作的选人规则检查原主目标。失效时重新选取，必需的主目标缺失时取消。追击按一次独立动作付费和计数，纯效果沿用零收支约定。

`Target::InsertRequester`、`InsertAttacker`、`InsertPrimary` 分别指申请者、关联攻击者和原中心。`TargetArea::InsertTargets` 按原名单筛选仍在场的可选实例，`AbilityTarget` 指本次实际落点。通过 `Expression::Field` 读取 `FieldValue::CastId`、`InsertCastId` 和 `InsertAttackId`，分别取得本次施放、上级施放和关联攻击的编号。缺少对应上下文时数值读取报错。

[插入测试](../../../core/battle/tests/timeline/attack_inserts.rs) 覆盖三段命中、次数限制、优先级、死亡后重选、中途恢复和动作间执行。
