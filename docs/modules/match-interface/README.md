# 对局接口

[`match-core`](../../../core/match/src/lib.rs) 连接运营与战斗，负责参战组装和计时节点结算。运行 `cargo test --locked -p match-core` 验证联调场景。

[桌面原型已归档](../player/README.md)。原型中的研究版使用可见局面、合法动作和版本化会话，与运营、战斗及模型服务协作。玩家版的真实局面记录采用独立数据源，后续模型接入统一观测与动作编码。

| 文档 | 内容 | 状态 |
| --- | --- | --- |
| [运营原型迁移记录](operations-migration.md) | 原型来源、配置与接入验收条件 | 历史参考 |
| [会话接口](contract.md) | 原型行为与正式服务的设计目标 | 接口参考 |
| [原型类型声明](../../../apps/src/match-session-contract.ts) | 请求、快照、动作、订阅、战斗交接 | 已用于桌面演示 |
| [后续接口草案参考](../../game-data/match-contract-draft.d.ts) | 遭遇、溢出格、光环重选、多选机制、结算字段 | 冻结参考，按需接入 |
| [整局规则](../../game-data/match.md) | 开局、节点、备战、资源及结算 | 规则资料 |
| [优势布局](../../game-data/advantage-layout.md) | 常驻和赛季解锁 | 规则资料 |
| [观察与差异记录](../../game-data/match-observations.md) | 早期描述及证据核对 | 待实测 |
| [后续会话设计记录](../../game-data/match-contract-notes.md) | 草案动作、状态和联调验收细节 | 设计稿 |

原型声明与后续草案分别记录各自的接口版本。正式服务按运营状态、可见观测、合法动作和结算需求逐项核对后定义新版本。不同来源的规则差异以实测核对为依据。
