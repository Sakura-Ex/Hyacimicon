# 文档入口

按当前任务选择入口，具体模块的设计和接口约定在模块目录内查阅。

| 入口 | 主要内容 | 适用场景 |
| --- | --- | --- |
| [项目总览](project/README.md) | 目标、系统设计、实施计划和共用游戏规则 | 了解项目或确认模块之间的关系 |
| [游戏规则与数值资料](game-data/README.md) | 精确规则、角色、光锥、遗器数值和 ID 对照 | 查阅具体机制和数值 |
| [开发约定](development/README.md) | 目录职责、开发测试、Git 协作和文档组织 | 开始开发或调整已有实现 |
| [模块文档](modules/README.md) | 各模块的范围、状态和设计约定 | 领取模块任务或查阅具体设计 |

开发整局运营时，先读[模块总览](modules/run/README.md)和[架构与单局生命周期](modules/run/architecture.md)。战斗驱动的调用顺序见[从运营进入战斗](modules/run/battle-handoff.md)。

开始新任务时，先阅读项目总览中相关的设计，再进入对应模块。开发与协作要求统一在开发约定中维护。

游戏规则与数值资料位于 `docs/game-data/`，获取和版本管理见[Git 协作规范](development/git-workflow.md#规则资料版本管理)。
