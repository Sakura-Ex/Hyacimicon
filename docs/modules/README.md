# 模块文档

先进入模块总览，查看用途、当前状态和阅读入口，再查阅具体设计。

| 模块 | 当前内容 |
| --- | --- |
| [对局接口](match-interface/README.md) | 开局、备战、投资、特殊节点和战斗结算的局面与动作核对 |
| [Windows 玩家界面](player/README.md) | Tauri 2 书册界面、账号与对局流程、常规与货币战争战斗回放及后端接口契约 |
| [Python 模拟绑定](sim-native/README.md) | 规划中的战斗与局面模拟绑定，登记构建、安装和验证步骤 |
| [账号生成器](account-generation/README.md) | 账号金数与统一配装、推荐关联和资源分配，角色及遗器生成接口与共用数据流 |
| [Rust 账号数据与配置](account/README.md) | 原始账号与导入、实际游玩配置结构、文档数值 JSON、试用补齐与映射设计 |
| [基础战斗模拟](battle-simulation/README.md) | Rust `battle-core` 战斗规则、[优先级接入清单](battle-simulation/priority-checklist.md)、分步决策、蒙特卡洛评估与 CLI |
| [整局路线与结算](run/README.md) | Rust `run-core` 的对局内存状态、路线阶段推进及普通计时节点小队血量预览 |

模块后续增加的设计、接口和验证文档由各自目录内的入口组织。
