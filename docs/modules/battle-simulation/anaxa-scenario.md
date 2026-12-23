# 那刻夏 S2 开发场景

[那刻夏样例](../../../core/battle/examples/anaxa-s2-full-battle.json)用手写动作和人工面板演示弹射选敌、额外施放和排队补位，适合检查引擎与工具的配合。场景版本为 `anaxa_s2_explicit_queue_v3`，与[图鉴角色注册](characters.md)分开维护。

## 运行和核对

在仓库根目录执行。第一次编译后，配对实验沿用同一份调试版命令行程序。

```powershell
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- inspect core/battle/examples/anaxa-s2-full-battle.json
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- simulate core/battle/examples/anaxa-s2-full-battle.json 42
cargo run --locked -p battle-core --features diagnostics --bin hcwa-battle -- batch core/battle/examples/anaxa-s2-full-battle.json 8 42
python -B core/battle/tools/evaluate_anaxa.py --count 4
```

当前样例以种子 42 运行时，战斗在第 36 个动作后胜利，用时约 1083.33 AV。以 42 为主种子的 8 场批次全部完成。批次派生各场种子，每场结果可能与单局不同。[配对实验](../../../core/battle/tools/evaluate_anaxa.py)让各组使用相同的一组种子，还会对每组重复运行种子 42 并比对完整报告。

## 复建场景

[构建脚本](../../../core/battle/tools/scenarios/anaxa.py)使用 Python 标准库。下面的命令将样例写入临时目录，再运行场景和工具测试。确认差异符合预期后，可用同一脚本更新仓库中的样例。

```powershell
Set-Location core/battle
python -B -m tools.scenarios.anaxa (Join-Path $env:TEMP ([IO.Path]::GetRandomFileName() + '.json'))
python -B -m unittest discover -s tools/tests -q
```

## 样例约定

- 敌人按顺序排成一队，共 6 名，场上同时容纳 2 名。敌人阵亡后，后备敌人按队列顺序补位。
- 战技首段攻击主目标，后续 4 段优先随机选择本次施放还未命中的敌人。当所有可选目标都命中过一次后，重新从全部可选目标中抽取。
- 对处于揭秘状态的目标使用普攻或战技可登记一次免费战技。额外战技重新建立弹射候选名单，优先沿用原主目标。额外战技本身不能再次触发这项效果。
- 样例采用[货币战争那刻夏](https://wiki.biligame.com/sr/货币战争/那刻夏)与[常规技能资料](https://wiki.biligame.com/sr/那刻夏)中的部分机制。面板、随机选敌和结算权重是样例约定。弱点植入、目标专属增伤和控制仍有简化。样例的结算报告用于诊断，正式节点结算由整局环境处理。
