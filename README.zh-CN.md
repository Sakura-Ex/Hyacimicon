# Hyacimicon

[English](README.md) | 简体中文

面向 Windows 玩家的开源 AI 策略研究与辅助项目，用于《崩坏：星穹铁道》的货币战争玩法。

## 项目目标

- 探索并评估阵容、战斗决策和运营策略。
- 根据玩家可用的角色与装备提供适合该账号的策略建议。

## 当前状态

| 模块 | 状态 |
| --- | --- |
| [账号生成器](docs/modules/account-generation/account-generation.md) | Rust 版已实现，使用内置 4.7 数据离线生成样例账号，可直接交给实际配置转换。 |
| [账号适配器与配置转换](docs/modules/account/README.md) | 已实现，支持 reliquary-archiver v4 账号导入、未持有角色试用补齐、练度保底、装备映射和静态面板计算。 |
| [货币战争共用规则](docs/modules/rules/README.md) | 已实现。包含角色规则、站位限制与共用输入类型。运行 `cargo test --locked -p currency-wars-rules` 即可验证，无需私有数据。 |
| [整局环境](docs/modules/run/README.md) | Rust 版已实现路线推进、备战、商店、投资环境及基于外部战果的结算。[match-core](core/match) 已接入计时节点战斗。 |
| 运营决策器 | 设计中。当前优先确定单个节点的可见观测、合法操作和评价方式。模型训练待实现。 |
| [战斗引擎](docs/modules/battle-simulation/README.md) | Rust 引擎已支持自定义场景、分步决策、会话分支、回放与批量模拟。[角色组装](docs/modules/battle-simulation/characters.md)已覆盖图鉴 001 至 044，支持本体技能和货币战争形态。通过 [match-core](core/match) 接入整局会话。 |
| 战斗规划器 | 计划中。比较站位、战斗操作和重试方案。 |
| 阵容研究器 | 计划中。搜索阵容和过渡路线。 |
| 实验评估器 | 计划中。回放对局并比较策略结果。 |
| Windows 玩家应用 | 计划中。展示建议并记录玩家反馈。 |

项目计划、设计和开发指南见[文档入口](docs/README.md)，这些资料使用中文。

## 参考与致谢

| 仓库 | 用途 |
| --- | --- |
| [StarRailRes](https://github.com/Mar-7th/StarRailRes) | 游戏基础数据参考 |
| [TurnBasedGameData](https://github.com/DimbreathBot/TurnBasedGameData) | 游戏基础数据参考 |

## 许可证

本项目采用 GNU 通用公共许可证第 3 版（`GPL-3.0-only`）。完整许可证文本见 [LICENSE](LICENSE)。

本项目由社区独立开发，与 HoYoverse 无隶属关系，也未获得其官方认可。游戏名称和商标属于各自权利人。
