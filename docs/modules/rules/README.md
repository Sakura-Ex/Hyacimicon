# 货币战争共用规则

[`currency-wars-rules`](../../../core/rules/src/lib.rs) 提供运营与战斗需要一致解释的规则与输入类型。当前工作区可以单独验证规则。运营和战斗的接入分别在后续改动中完成。

| 接口 | 约定 |
| --- | --- |
| `requires_back_row` | 识别强制后台角色。调用方另行检查角色编号是否合法。 |
| `silver_wolf_console_star` | 返回选项对应的解锁星级，未知选项返回 `None`。 |
| `phainon_flame_value` | 按角色编号和星级查询火种值，表外组合返回 `None`。 |
| `SvarogBuild` | 保存已选强化，调用 `validate` 检查编号与重复选择。战备升级可重复。 |
| `DamagePercent` | 造成和承受伤害各自以 100 为基准。 |
| `LineupTrait`、`ImbibitorLunaePath` | 运营提供羁绊人数、门槛和生效分支，战斗据此安装效果。 |

角色表沿用 4.7 版本，来源表名见源码注释。测试覆盖当前实现的边界，游戏实测依据按[规则验证约定](../../project/game-rules.md)维护。

## 扩展与验证

当运营和战斗需要对同一输入给出一致结果时，在这里增加纯函数或输入类型，并用两端的典型输入补充回归测试。运营负责选择和跨节点状态，战斗负责触发与结算。共用规则保持独立，调用方负责读取配置和传入状态。

默认构建无需私有资料。`diagnostics` 为伤害倍率和羁绊进度提供序列化支持，旧记录可省略羁绊编号。

```powershell
cargo test --locked -p currency-wars-rules
cargo test --locked -p currency-wars-rules --features diagnostics
```
