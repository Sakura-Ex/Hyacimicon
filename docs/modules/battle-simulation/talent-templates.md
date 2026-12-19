# 天赋机制文件与预编译

[前台刃](../../../core/battle/rules/blade-front.talent) 是第一份机制文件，覆盖货币战争 4.7 的「此身未尽」和「倏忽恩赐」。数据依据、录像推断和待复测行为见[刃的前台天赋](design.md#刃的前台天赋)。格式 1 也支持[永久创伤](../../../core/battle/rules/permanent-wound.talent)这类按队员独立结算的小队词缀。常规动作、属性面板和敌人资料仍由场景提供。

## 使用方式

默认入口 `Scenario::add_blade_front_talents(owner, stars)` 使用编译进程序的文本，首次使用某星级时编译并缓存。修改内置文件后重新构建。开发工具也可以直接传入外部文本，更新后重新编译模板并组装新场景。

```rust
use battle_core::{engine::simulate, model::{Scenario, TalentTemplate}};

fn run(mut scene: Scenario, source: &str, owner: &str) -> Result<(), String> {
    let talent = TalentTemplate::compile(source, 3)?;
    talent.install(&mut scene, owner)?;
    for seed in 0..128 {
        let result = simulate(&scene, seed)?;
        println!("{:?}", result.outcome);
    }
    Ok(())
}
```

[编译器](../../../core/battle/src/model/talent/compiler.rs) 解析条件、动作、星级参数和监听器，检查声明、名称引用、数值和允许的指令位置。编译结果是已有的 Rust 效果树。解析失败会报告行号。调用方可通过 `game_version()` 核对规则版本。

[安装接口](../../../core/battle/src/model/talent.rs) 核对单位、站位与已有配置冲突，给状态绑定持有者 ID，再把动作和监听器加入场景。缺少站位面板时沿用前台默认值。编译产物可以在多个队员和场景之间复用。每场战斗单独维护变量、充能和限制次数。战斗期间沿用引擎现有的动作 ID 查找与变量表，文本解析发生在首次组装前。

### 永久创伤

组队完成后调用 `scene.add_permanent_wound()?`。调用方按关卡词缀选择是否安装。自定义词缀可通过 `TalentTemplate::compile(source, 1)?.install_team(&mut scene)?` 安装。模板先检查当前队员的 ID 和配置冲突，通过后再逐个绑定。每名队员单独记录削减值，前后台均可安装。

4.7 图鉴 `affixes.json` 中的 `affixes-036` 规定每次按损血量的 20% 降低生命上限，累计最多降低 60%。按玩家反馈，削减作用于可回复上限，面板生命上限保持不变。模拟采用入场生命上限作为封顶基数。状态按来源替换，每次写入新的累计削减值。重置技能用的损血记录时保留创伤。具体假设和录像对照见[战斗设计](design.md)。

### 独立状态与敌方动作

[拘束文件](../../../core/battle/rules/restraint.status)用 `control source_break action target` 声明两项限制。将 `scene.register_restraint()?` 返回的效果放入辅助机械臂的动作，主目标用 `AbilityTarget`。普通限时控制写作 `control turns=2 skill ultimate`，可组合 `action`、`skill`、`ultimate`、`follow_up`、`target`。用 `immunity turns=1 control` 免疫控制，或用 `debuff` 免疫含控制在内的负面效果。回合数为正整数，按持有者回合结束计时。

状态末尾可追加一行 `base_chance 0.8` 或 `fixed_chance 0.5`。基础概率允许超过 1，固定概率范围为 0 到 1。省略时通过免疫检查即施加。限时状态默认允许驱散，拘束和噬命默认保留。场景可调整 `mechanics.status_rules` 中的同名规则。

[噬命文件](../../../core/battle/rules/life_drain.status)用 `status 1 life_drain 4.7` 声明格式、名称和适用版本。当前支持 `replace_global recoverable_hp_reduction 0.30`，比例范围为 0 到 1。同一目标上的同名状态跨来源覆盖。

组装时调用一次 `let drain = scene.register_life_drain()?;`，把返回的效果放进敌方「玄气噬身」命中后的动作效果列表。选择器 `AllEnemies` 以施法者为参照。多个动作可克隆返回值。调用方也能用 `scene.register_status(source, target)?` 指定文本和目标。显式移除时用 `RemoveModifier` 指定 `cw/status/life_drain`，解除上限限制后保留当前血量。详见[组合测试与假设](design.md#噬命与连续追击)。

### 目标块

下例在本人自然回合开始时给前台发盾，并给除本人外攻击力最高的一名前台队员叠加增伤。数值为合成测试输入。

```text
talent 1 cover front 4.7
buff bonus damage_bonus 0.2
on turn_start
    targets friendly front
        shield_selected 120 2
    end
    targets friendly front exclude_self highest_attack count=1
        stack_selected bonus
    end
end
```

- `friendly` 和 `opposing` 相对于执行者。范围可选 `all`、`front`、`back`、`front=0` 或 `back=0`。格号从 0 开始。
- 友方支持 `neighbors`（自身左右）、`support`（后援）、`beyond`（明确作用于界外）、`ally=0` 和 `ally_blast=0`（按己方队员下标指定单体和扩散中心）。可加 `exclude_self`。
- 敌方 `blast` 选择主目标和相邻目标，`splash` 仅选两侧。主目标在动作开始时绑定。
- 在 `on after_attack` 中可用 `targets opposing attack_targets highest_hp count=1` 选取本人本次命中且当前生命值最高的一个可选敌人。监听队友攻击时通过战斗配置的 `Trigger` 指定队友。见[受击名单选人](design.md#从本次受击者中选人)。
- 可选一种顺序 `lowest_hp`、`lowest_hp_ratio`、`highest_hp`、`highest_max_hp`、`highest_attack`、`fastest` 或 `random`。默认全选，`count=2` 最多选两名。随机且指定次数时加 `repeat` 表示放回抽取。
- `shield_selected 120 2` 发放固定基础量 120、叠加上限 120、持续 2 回合的盾。`stack_selected` 使用已声明的状态。追击内可用 `hit_selected wind max_hp 1.3` 对选中对象造成伤害。

## 格式 1

UTF-8 输入，每行一条指令，空白分词，`#` 后为注释。缩进仅方便阅读，块用单独一行 `end` 结束，最多嵌套 24 层。名称由英文字母、数字和下划线组成。先声明再引用。数值为有限小数或已声明的 `$参数名`，百分比用小数表示。

| 声明示例 | 含义 |
| --- | --- |
| `talent 1 blade front 4.7` | 首行指定格式版本、名称、站位和游戏版本。站位支持 `front` 和 `back` |
| `affix 1 permanent_wound 4.7` | 声明不限定站位的词缀，指定格式版本、名称和游戏版本 |
| `replace wound recoverable_hp_reduction @reduction` | 将累计点数除以入场生命上限，按所得比例削减可回复上限，替换同来源旧值 |
| `replace penalty max_hp_flat -@reduction` | 施加时读取本人变量的相反数作为生命上限固定修正，替换同来源旧值 |
| `rank ratio 1.30 1.625 2.34` | 按一至三星选出一个数值 |
| `var charge 0` | 单位变量初值，运行时键为 `blade.charge` |
| `buff damage damage_bonus $bonus` | 可按来源持续叠加的增伤状态，运行时键为 `cw/blade/持有者/damage` |
| `support_cost 0.5 0.25 12000 1000 0.01` | 治疗和护盾转耗血，依次设置基础比例、单次上限比例、生命阈值、每档生命值、每档转化率与易伤增量 |
| `follow_up extra` | 定义无资源费用的追击块 |
| `on hp_lost`、`on turn_start` 或 `on after_attack` | 定义本人损血、自然回合开始或攻击结束时的监听器，按文件顺序执行 |

| 块内指令示例 | 含义 |
| --- | --- |
| `if hp_below 0.01`、`restore 1` | 损血监听器中按生命比例严格比较、直接恢复 |
| `if charge < 5` | 变量比较块，支持 `<`、`>`、`==` |
| `set charge 0`、`add charge 1` | 写入或增减本人变量 |
| `once_per_action 12050204`、`reserve 12050204` | 每次行动限一次的块和预占该次数的指令。同一持有者的相同数字键共享次数 |
| `accumulate_hp_loss reduction 0.20 0.60` | 在本人损血监听器中将本次实际损血的 20% 加入变量，结果最多为入场生命上限的 60% |
| `stack damage`、`request extra` | 叠一层状态、从监听器请求已声明的追击 |
| `hit_all wind max_hp $ratio`、`attack_finish` | 追击中按生命上限造成可暴击的全体伤害并结束攻击段。元素名沿用七种元素的小写英文 |
| `consume_max_hp 0.10` | 按当前生命上限耗血，允许归零 |

## 验证与基准

```powershell
cargo test --locked -p battle-core currency_wars
cargo run --release --locked -p battle-core --features diagnostics --example benchmark_talents
```

[基准](../../../core/battle/examples/benchmark_talents.rs) 使用合成单挑场景，分别输出每星级完整场景和种子 0 到 127 的连续战斗结果 SHA-256。计时排除指纹计算。每轮取 9 组中位数，每组分别编译 1000 次、克隆基础场景并安装 4000 次、复用场景模拟 1500 次。

2026-12-13 本机迁移对照使用提交 `32185c4a` 的旧实现和相同基准输入。三个星级的场景及结果指纹逐一相同。新旧程序交替执行 7 轮后取中位数，单位为微秒。

| 星级 | 新版编译一次 | 旧版组装 | 新版缓存后组装 | 旧版单场 | 新版单场 |
| --- | ---: | ---: | ---: | ---: | ---: |
| 一星 | 5.281 | 1.987 | 2.539 | 13.040 | 13.028 |
| 二星 | 5.257 | 1.978 | 2.528 | 12.943 | 13.097 |
| 三星 | 5.468 | 1.976 | 2.521 | 12.962 | 13.052 |

本例组装多花约 0.55 微秒，复用场景的单场耗时差异在 1.2% 以内。大规模队伍和其他机制需分别测量。
