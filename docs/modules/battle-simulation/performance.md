# 战斗引擎性能基准

在仓库根目录运行，保留同一套工具链、编译选项和机器负载。示例使用 `diagnostics` 读取公开输入，只有 `-trace` 项收集事件。正式构建可去掉诊断功能，两种构建的耗时应分别报告。

```powershell
cargo build --locked -p battle-core --release --features diagnostics --example benchmark_auto --example benchmark_allocations
.\target\release\examples\benchmark_auto.exe --verify
.\target\release\examples\benchmark_auto.exe
.\target\release\examples\benchmark_allocations.exe
```

## 读数

每项先预热，再测 9 轮，输出每次操作的中位数、最小值和最大值，单位为微秒。场景解析和构造在计时区间外。可传入单项名称和正奇数轮数，例如 `benchmark_auto.exe anaxa-batch 101`，便于用 CPU 采样器定位热点。比较提交时交替运行两个版本，记录各轮结果和波动范围。

| 后缀 | 单次操作 |
| --- | --- |
| 无 | 从场景运行一场内置自动战斗，取得并释放完整结果 |
| `-setup` | 创建和释放会话，含场景校验、绑定、建场和开战事件 |
| `-start` | 从已经准备好的场景启动并释放会话，含随机流和开战事件 |
| `-prepared` | 从已经准备好的场景运行内置自动战斗并取得完整结果 |
| `-batch` | 串行批次的总耗时除以场数，含种子派生、汇总和诊断摘要 |
| `-policy` | 通过完整观测接口选取第一项合法操作并跑完整场，选招可能与内置策略不同 |
| `-trace` | 内置自动战斗，保留顺序事件 |
| `-fork` | 从种子 42 的首个决策复制并释放一个会话分支 |

`-setup` 与整场的差值可粗估后续推进和生成结果的开销。两者释放状态的时机不同。单场使用从 0 递增的种子，批量使用主种子 0 派生，批量和单场应各自做版本间对比。

[分配统计](../../../core/battle/examples/benchmark_allocations.rs)单独运行。每次申请、清零申请或重新分配计一次，字节数累计每次请求的完整大小。均值包含操作期间释放的临时分配，不能用作峰值内存。该示例也接受单项名称。

## 场景和校验

[场景定义](../../../core/battle/examples/benchmark/scenes.rs)给出每轮场数。单挑检查短战开销，多波战斗检查换波，额外的 128 个监听器订阅未发生的事件，Anaxa 使用公开近似输入。合成场景 `stress` 有 4 名前台、4 名后台、5 名敌人、2 条召唤轴，覆盖三段群攻、幸运一击、开场增益和攻击后叠层。合成参数用于稳定负载。

`--verify` 对每个场景输出一个 SHA-256 摘要。输入包括种子 0、1、42、49、`u64::MAX` 的完整事件和战果、逐步决策与观测、首选策略战果，以及主种子 42 的 32 场批次结果。比较优化前后的输出，出现差异时按场景和种子检查事件和操作记录。规则正确性另由战斗测试验证。
