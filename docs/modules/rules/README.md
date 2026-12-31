# 货币战争共用规则

[`currency-wars-rules`](../../../core/rules/src/lib.rs) 提供运营与战斗模块须保持一致解释的规则与共用输入类型。当前工作区支持独立验证本模块规则，[整局运营](../run/README.md)已接入，战斗模块待接入。

| 接口 | 约定 |
| --- | --- |
| `requires_back_row` | 判断角色是否为强制后台角色。角色编号的合法性由调用方另行校验。 |
| `silver_wolf_console_star` | 返回选项对应的解锁星级，未知选项返回 `None`。 |
| `phainon_flame_value` | 按角色编号与星级查询薪火值，表外组合返回 `None`。 |
| `SvarogBuild` | 保存已选强化项，调用 `validate` 校验编号合法性与重复选择（战备升级允许重复）。独立战斗场景可以直接配置高阶效果。正式对局由运营在每次选择时检查前置等级、次数和费用。 |
| `DamagePercent` | 表示造成与承受伤害倍率，两者均以 100 为基准值。 |
| `LineupTrait`、`ImbibitorLunaePath` | 由运营侧提供羁绊人数、激活门槛与生效分支，战斗侧据此应用对应效果。 |

银狼控制台、史瓦罗强化和白厄薪火等玩法规则按 4.8 配置实现，来源表名见[源码注释](../../../core/rules/src/lib.rs)。[账号转换](../account/playable-configuration.md)使用独立的 4.7 角色养成快照。现有测试覆盖部分边界条件，游戏实测依据按[规则验证约定](../../project/game-rules.md)维护。

## 扩展与验证

当运营与战斗模块需要对同一输入产生一致结果时，应在本模块新增纯函数或共用输入类型，并结合两端的典型输入补充回归测试。职责划分上，运营侧校验选择并维护跨节点状态，战斗侧负责效果触发与单场结算。共用规则保持独立，配置读取与状态传入均由调用方负责。

例如，运营侧保存跨战斗资源，战斗侧计算单场战斗中的增减，组装层负责传递初值与结算结果。仅当两端都需要校验同一上限时，再将该上限及校验函数提取至共用规则中。

### 分支协作

- 共用规则尚在评审期间，优先将两端共同依赖的改动补充到规则分支。运营与战斗分支各自同步规则分支，避免彼此直接合入。
- 规则 PR 合入后，从最新 `main` 创建短期分支进行扩展。多模块共用的新接口宜先单独合入，再由各调用方同步。若仅涉及少量配套类型，可在功能 PR 中以独立提交一并交付。
- 基础 PR 通过 squash 合入后，按[协作规范](../../development/git-workflow.md)同步目标分支，并确认 PR 差异中仅保留当前功能的相关改动。

接入 `battle-core` 时，在战斗 PR 的根清单中声明该包继承的 `sha2` 和 `rand_core`，将战斗包加入工作区后运行 `cargo test --locked -p battle-core --all-features`。

### 本地验证

默认构建无需私有数据。启用 `diagnostics` feature 可为伤害倍率与羁绊进度提供序列化支持，且兼容省略羁绊编号的旧记录。

```powershell
cargo test --locked -p currency-wars-rules
cargo test --locked -p currency-wars-rules --features diagnostics
```
