# 从运营进入战斗

4.8 S2 的 [`run-core`](architecture.md) 已提供战斗签发、名单组装和逐怪回执。训练集成计划由 `core/match` 同时持有生效账号、运营会话和当前战斗。下文把当前可调用的接口与 2026-12-28 核对的跨分支接入任务分列。

| 由谁持有 | 类型与用途 |
| --- | --- |
| 运营会话 | `run_core::route::session::{BattleStart, AttemptId, BattleInput}`。开战结果给出编号，[按编号读输入](../../../core/run/src/route/session/input.rs)可重复进行 |
| 战斗驱动 | `run_core::UnitId` 和 `run_core::opponents::SpawnId` 关联本次参战单位与出场实例。`route::session::BattleReport` 保存本次统计和指定的跨场累计值 |
| 整局驱动 | `run_core::simulation::{RunSession, StepId, Operation}`。从当前步骤提交战果，按[应用层约定](../match-interface/contract.md#与运营模拟的关系)映射尝试编号和进度 |

## 一次尝试

1. 导入或生成 `RawAccount` 后，用 [`CurrencyWarsAccount::from_raw`](../../../core/account/src/currency_wars/mod.rs) 完成试用、映射与静态配置。将 `operations` 传给 `RunSession::with_account(seed, operations)`，把 `playable` 留在胶水层。载入时按 [S2 编号对照](role-ids.md)建立数字角色编号到生效配置的索引。玩法解锁、账号星魂、局内星级各有来源。
2. 运营策略只读 [`observe()`](observation.md)。用观察里的 `actions.step` 提交操作。普通开战、遭遇选边、直接重开、暂离重进都以 `ActionResult::Battle(start)` 为准。
3. 驱动调用 [`battle_input(start.id)`](../../../core/run/src/simulation.rs)，用签发的种子和本场名单创建战斗。记录两张映射表，分别把运营卡牌 `UnitId` 和敌人出场 `SpawnId` 关联到战斗实例。怪物配置可能重复，空场格也要保留。
4. 驱动按出场编号记录最低生命比例、退场和击败，调用 `finish_with_spawns`。若已有实际触发的 [`DropId`](loot.md)，也可调用 `finish_with_receipt(start.id, result, progress, report, &ids)` 得到结算操作，用**开战后**的当前步凭证提交。结算操作含未开启的晶矿内容，交给驱动保管。策略通过下一次观察获知结果。

`battle_input` 收到失效编号会返回 `BattleInputError::StaleAttempt`。直接重开沿用种子与本场临时资源，暂离重进换种子并重新抽取。两者都重新签发 `AttemptId`，需清空此前的触发记录。战斗中分叉时分别复制运营会话、战斗会话和本次尝试的映射与统计。每个分支独立接收后续操作。

## 远端接口核对

下表按所列历史提交对照。接入工作由战斗驱动及对应集成模块完成。

| 核对对象 | 当前行为 | 接入工作 |
| --- | --- | --- |
| `origin/codex/match-integration` · `33b32dfe`，`core/match/src/assembly.rs` | 从 `MatchSession::battle_roster` 取名单，由调用方先备好友方单位。已有站位、装备回调、饮月、双龙、史瓦罗和跨战计数的处理 | 改用 [`BattleInput`](../../../core/run/src/route/session/input.rs)，接入账号、场格和本场实际生效值。先核对形态、角色配置和实例绑定，再一次性安装 |
| 同一分支的 `progress.rs`、`console.rs` | 按字符串敌人编号计算击败权重和银狼替换，替换奖励使用外部回调。结算走 `finish_battle_with_counters`，掉落由调用方提供 | 用出场编号映射每个权重与触发事件，保留进度精度。银狼替换后的额外奖励还需确定与普通掉落的合并规则。新训练路径通过整局操作结算 |
| `origin/codex/battle-roster` · `9a38f3a6`，`core/battle/src/content/assembly/lineup.rs` | `CharacterBuild` 以战斗 `UnitId` 绑定 `CharacterConfig`。已有 `TeamBuild`、按件安装和按角色定义创建单位的入口 | 将旧胶水直接写入角色的字段迁移到该配置。开局预建账号索引，按本场形态读取养成。阿哈保留实际费用，商店概率档位只参与发牌 |
| `origin/codex/battle-runtime` · `36f34585`，`core/battle/src/engine/session.rs`、`model/result.rs` | `PreparedBattle` 接受种子，`BattleSession` 支持分叉。`BattleResult` 有战斗结果、终止原因、行动值和单位终态，事件回放依赖诊断构建 | 给货币战争扩展保留随战斗分叉的统计和掉落记录。逐次触发与峰值需要在战斗过程中采样，常规训练可关闭诊断 |

以上三个提交分别核对。当前运营工作区没有引入战斗和胶水 crate，跨分支编译与实战验收留给集成分支。

## 组装时逐项对照

| 来源 | 对接要点 |
| --- | --- |
| [账号角色](../account/playable-configuration.md) | 结合角色来源、能力版本、光锥、遗器、行迹和星魂。技能等级已经含星魂加级。若战斗从装备重算面板，需核对账号生效值，避免再加一遍面板属性 |
| [成员与队伍](README.md#按运营场格组装战斗) | 保留 `field`、实际星级、临时换装、普通改件与光环锁定改件。分别处理 `bonuses`、`growth`、`damage_multiplier` 和 `rules`。旧胶水的临时提拔、花园幸运一击率、身高和前台倍率需逐项核对，已计入的数值只应用一次 |
| [羁绊和指定对象](preparation.md#角色与羁绊) | 羁绊计数沿用运营档位。借用羁绊只传效果。把舞伴、巡海游侠、双龙和反击王的引用映射到本场单位。同步阿哈装备栏、特殊单位、花园、列车、召唤力、能量、分解液与史瓦罗改装 |
| [连击地格](../../../core/run/src/traits/combo.rs) | 从 `roster.combo_tiles.fields` 取场格。地格常驻的普攻与战技增伤已合并到成员。战斗按每名站格者分别处理普通回合的连击率增加、首次必定连击与连击额外回合的真实伤害 |
| [杨叔](companions.md#杨叔的机械支援) | `singularity` 仅在场上穿戴时提供，按实例绑定 353005 并使用当前百分比。名单中 204 的 `robot_support()` 提供速度和火伤倍率，行动后按本场累计伤害决定立即行动的角色。202、203 由运营发牌 |
| [敌人和词缀](simulation.md#竞争对手和怪物名单) | 运营给出竞争对手、出场顺序、怪物编号、星级、实际难度、伙伴与生效词缀。怪物行为、技能和战斗内词缀由战斗解析。`enemy_difficulty` 已含遭遇分支增量。[运营侧词缀规则](operations-audit.md#难度与词缀)另列。伙伴降星已经计入名单。吸星魔王被禁用后，保留已吸收数量用于诊断，战斗按当前有效列表决定是否加成 |
| [狂化与弱化](simulation.md#狂化与弱化) | 以 `BattleInput.fury` 为准。仅 `Furious` 且 `affixes` 仍含 4036 时，战斗对狂化敌人额外增加 20% 生命、20% 速度和 20% 伤害。弱化按 `Weakened` 处理。状态与词缀的战斗加成单独结算，`enemy_stats` 只含难度倍率。改成奖励战也需读取标记 |
| 银狼控制台 | `silver_wolf` 提供本节点削弱与替换概率。运营按本次种子执行替换，签发名单的 `console_trotters` 保留出场关联。对照旧胶水中各波次和首领阶段的削弱处理。神奇动物的额外扑满和泡泡狼替换的普通小怪已出现在名单中。按 `bonus_trotter`、`hacked_trotters` 和 `console_trotters` 区分来源，分别回传击败掉落 |

### 职级与关卡参数

4.8.0 `dde48a738` 的 `GridFightLevelBaseValue` 共 23 行。`BattleInput.template` 给出生成敌人名单时使用的原始节点。例如周天鸽提前补给后，实际 2-3 的敌人沿用 2-1 模板。`plane` 和 `node` 始终指向实际格子，`BattleInput` 按当前路线下标提供 `level_base_hp`、`level_base_attack`、`level_base_counter`。三列保持原始数值，`Counter` 的单位和含义待战斗侧复核。对照 [71 档小难度](../../../core/run/src/shop/division.rs)的 `stage.level_ratios()`，各列用百分数，100 表示原值。A4 第五、六、七档攻击为 285%、275%、285%。A8 超过第 20 档暂沿用第 20 档的职级倍率，敌人难度仍按既有曲线继续增长。

`enemy_stats` 按实际敌人难度和位面查询。`GridFightEnemyDifficultyLv` 的 903 行 `AllDamageReduce` 均为 0.7，接口保留在 `EnemyDifficultyStats::ALL_DAMAGE_REDUCE`，由战斗侧核对与自身机制的叠加。4026 的 `rust_stacks` 暂按未穿戴普通装备计数，上限 10，排除独立改件、阿哈专属栏和未打开的装备箱。`population_limit` 给出当前团队规模上限。

## 回传与联调验收

- `squad_health` 为签发时的生命和上限。普通战出现 4035 时，`required_stats.assassin_attacks` 为真。回报 `BattleStats.assassin_attacks`，一次攻击按一次触发统计，替换后没有触发就填 0。缺少整份统计、非本场签发或无此刺客却报正数时拒收。重开或暂离后以最后一次尝试为准。
- 每次攻击扣 2 点，暂按固定失血处理，独立于战败失血倍率和失败转胜。运营合并两类扣血、计算累计实际损失，再按战后回血、投资保护和保险的顺序处理生还。实战中途归零是否立即终止仍需联调。[词缀回归](../../../core/run/tests/simulation/affixes.rs)覆盖重开、补交、非法回执、分叉和背包计数。

- 通过战斗实例查找 [`DropTrigger`](../../../core/run/src/simulation/actions/loot.rs)。退场、击败、生命百分比阈值和遭遇进度分别记录。`stage.difficulty()` 给出本档复活罚时与最低进度，守阵者免除本人的阵亡惩罚。一次伤害跨过多档时逐条触发，每个编号最多一次。额外扑满逃跑时不给击败奖励，双矿击败时两个编号一起回传。
- `roster.trait_equipment` 含已解锁剧本和饭店进度。剧本静态增伤已合并。红烧狮子头生效时，`required_stats.meatball_hits` 要求报告当次实际成长次数，每场 0–20。战斗开始时按 `permanent_hp` 给穿戴者加生命上限。重复触发、菜品加成和饭店星级统一见[剧本与今日菜单](preparation.md#剧本与今日菜单)。
- 按 [`required_stats`](../../../core/rules/src/investment.rs) 采集列车撞击、奖券金币、击杀、是否有人倒下、零伤害人数、剩余完整行动值和前后台最高强度。另传含战前累计的飞霄战勋与赛飞儿充能。重开丢弃上次尝试的增量。
- 按击败权重结算的普通关卡用完整名单计算进度，保留小数。旧胶水已区分胜利、失败、平局和未结束。联调要覆盖超时、逃跑、复活、候场敌人和同种怪物重复出场，逐项核对有效击败与行动值罚时。
- [整局回归](../../../core/run/tests/simulation/observation.rs)已用模拟全胜和全部掉落回执推进到第三位面首领，另在同一遭遇分叉验证两边的名单。真实联调还需分别用导入和生成的账号跑完整局，在相同步骤重开、暂离重进和分叉，比较诊断开关两种构建的战果与资源变化。
