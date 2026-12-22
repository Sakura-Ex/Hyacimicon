# 桌面原型归档

桌面开发暂停。`apps/src/` 保留[会话类型声明](../../../apps/src/match-session-contract.ts)，供已有规则快照按原路径查阅。当前工作区保留账号导入与校验、账号生成和[对局接口参考](../match-interface/README.md)。开发和测试 Rust 核心时可直接使用根目录的 Cargo 工作区，数据配置见[运行数据说明](../../development/runtime-data.md)。

玩家版面向真实对局，记录玩家可见的局面并展示建议。研究版支持生成账号、模拟对局与观战。恢复开发前，先对照当前运营和战斗接口核对原型中的动作、状态和结算字段。

## 查看原型

标签 `archive/desktop-prototype-v1` 指向提交 `15d535e7`，保留[桌面源码](https://github.com/Sakura-Ex/Hyacimicon/tree/15d535e7ecd0c771964f15ad5808cc3ff6872a78/apps)、[双版本设计](https://github.com/Sakura-Ex/Hyacimicon/blob/15d535e7ecd0c771964f15ad5808cc3ff6872a78/docs/modules/player/editions.md)和[原构建说明](https://github.com/Sakura-Ex/Hyacimicon/blob/15d535e7ecd0c771964f15ad5808cc3ff6872a78/docs/modules/player/README.md)。在仓库根目录执行以下命令，可在独立目录查看当时的代码和依赖清单。

```powershell
git fetch origin tag archive/desktop-prototype-v1
git worktree add --detach ../hyacimicon-desktop-v1 archive/desktop-prototype-v1
```

后续在 [7022e815 的桌面源码和测试](https://github.com/Sakura-Ex/Hyacimicon/tree/7022e8157addc72d08ce9f213e9360aa8533554c/apps)中补充了暂离期间的调位限制、开战与重进时的前台检查。恢复这些行为时可用上述命令另建工作树，指定该提交并换用新目录。

原型的 Windows 界面操作和安装包仍待人工验收。
