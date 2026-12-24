# Run settlement

[4.7 S2 标准博弈机制审阅稿](development-plan.md)

`run-core` previews squad HP changes for completed ordinary timed nodes. Keep the battle outcome, termination reason, and remaining total action value (AV) from `BattleResult`, and call [`match_core::settle_ordinary_timed_node_hp`](../../../core/match/src/lib.rs) to calculate the HP changes. The caller that owns the run state decides when to apply them.

## Inputs and rules

Use this interface for ordinary timed nodes without an additional threshold penalty. Supply the effective base loss and progress loss coefficient, the squad's current HP and cap, the actual progress percentage (including fractional values) after node adjustments, and the resolved recovery amount.

The 4.7 rules `90013` and `90017` specify a base loss of 5 and a progress loss coefficient of 10. The 4.7 run rules waive both losses at 100% progress. Below 100%, apply the base loss first, then round `(100 - actual progress) × coefficient / 100` to the nearest integer (half up) and apply the progress loss. Intermediate HP may be negative. Apply recovery first, then consume available insurance if the signed result is zero or negative. Cap positive HP at the squad maximum. The preview reports the requested and applied amount for each step. [4.7 penalty table](https://github.com/DimbreathBot/TurnBasedGameData/blob/dad9155eb00fdeda31fb8456507c53590d49071f/ExcelOutput/GridFightPenaltyRule.json#L823-L956) · [4.7 reference settlement](https://github.com/Mar7thDev/March7thHoney/blob/d729daba9604e1e183e52519d0bc5590cb6f2bef/GameServer/Game/GridFight/GridFightSession.cs#L1835-L1883)

`Incomplete` means the battle has yet to reach settlement. `ProgressUnknown` means the effective progress is missing. `RecoveryUnknown` retains the two loss components and the HP after applying them. Pass `Some(0)` when the caller has established that no recovery applies. The caller resolves effective progress and talent activation. Verifying them against a complete in-game settlement remains separate from the reference calculation.

## 用站位对照核对节点结算

在仓库根目录运行 `cargo test --offline --locked -p match-core --test linked_counter_node`。[八场合成对照](../../../core/match/tests/linked_counter_node.rs)从 1-3 备战换位，经开战、自动战斗和按击败权重计算进度，再将实际进度交给 `MatchSession::finish_battle`。核对小队生命和下一节点，见[输入与预期差异](../battle-simulation/model-evaluation.md#换位对节点结算的影响)。

## Preview HP after a scripted replay

Run the development example with a battle scenario, a seed, an [operation script](../battle-simulation/README.md), and a node context file. Use a scenario without a provisional `mechanics.settlement` policy.

```sh
cargo run -p match-core --example replay_timed_node --locked -- SCENARIO.json 42 OPERATIONS.json NODE.json
```

For a synthetic timeout with supplied 20% effective progress, `NODE.json` can contain the following values.

```json
{
  "hp_before": 92,
  "hp_cap": 100,
  "base_loss": 5,
  "progress_loss_coefficient": 10,
  "progress_percent": 20,
  "post_battle_healing": 2
}
```

Use `null` or omit the progress or recovery value to report it as unknown. Use `0` for known inactive recovery. The example outputs the original `battle` replay report, the supplied `node_context`, and `ordinary_timed_node_hp` from the same battle result. For a completed battle with the inputs above, the preview reports 5 base loss, 8 progress loss, 79 HP after losses, 2 recovery, and 81 final HP. The example runs a preview without applying the change to run state.

For an ordinary defeat-only node, the caller can use `defeat_progress_weights` instead of supplying `progress_percent`. Include a weight for every planned enemy in the scenario, even when it has yet to enter battle. Each `enemy_id` is the assembled instance ID. Copies of the same monster template need different IDs. Assign zero only when the caller has resolved that the instance does not contribute. A scoring enemy starts with positive HP. The example rejects ambiguous roster IDs, missing weights, and requests supplying both forms of progress.

```json
{
  "hp_before": 84,
  "hp_cap": 100,
  "base_loss": 5,
  "progress_loss_coefficient": 10,
  "defeat_progress_weights": [
    {"enemy_id": "wave-one-enemy", "weight": 3},
    {"enemy_id": "wave-two-enemy", "weight": 3}
  ],
  "post_battle_healing": 2
}
```

The optional `ordinary_defeat_progress` section shows changes at decision or terminal boundaries and the resulting settlement percent. The code derives earned weight from the retained, permanently defeated enemy instances. An enemy alive after immediate revival earns no score. Future or unspawned instances remain in the denominator. An ambiguous retirement leaves that snapshot's progress unknown, and an incomplete battle has no effective settlement progress. For a node with HP-based, escape-based, or other progress adjustments, supply a separately resolved effective progress value. The A5 replay uses caller-supplied weights. Native scoring and the actual complete encounter roster require their own evidence.

检查点的 `percent` 向下取整用于展示。结算用 `exact_percent()` 按实际击杀权重占比计算，仅在扣血时四舍五入。例如击杀权重 3、总权重 17、进度扣血系数 20 时，面板显示 17%，进度扣血 16 点。

## Validation

Run `cargo test -p match-core --locked` from the repository root. The tests run the existing battle engine with synthetic fixtures and compare the HP preview with independently calculated values. A 150 AV fixture with rounds of 50 and 100 AV clears at AV 100 with 50 AV remaining, or times out at AV 150 with zero remaining after one enemy is defeated. With 20% effective progress, 2 points of recovery, and 92 starting HP, the losses are 5 and 8. The squad goes to 79 HP before recovery and finishes at 81 HP.

## 整局路线

4.7 S2 需要玩家或策略选择开局环境时，先使用[投资环境](environment.md)。已知无环境的对照局仍可直接使用标准开局。

标准开局调用 `RunState::start_standard(layout, catalog, starting_hp, lineup, below)`，返回局面和已进入 `1-1` 的路线。初始满血值必须大于零，传零会触发断言。调用方同时传入四个一星角色的定义 ID、站位，每个角色占一个不同的场格或备战格，上阵角色的定义 ID 必须互异。先从本局牌库扣除初始阵容，再按 3 级商店概率免费发一次货架。此时余额为 3 金币，商店经验为 0，可直接买牌。

标准开局可通过 `start_standard_with_bonuses` 传入金币赐福解锁状态和上一局第一位面通关记录。两项成立时，1-1、2-1、3-1 各追加一枚含 2 金币的白矿，开矿后到账。前一关的掉落排在入场白矿之前。

普通战斗、遭遇及首领战先调用 `route.start_battle(&run)`。溢出格有角色或箱典时返回 `StartBattleError::OverflowOccupied`，整理后可重试。成功时路线进入 `BattleStarted`，保存此刻金币用于本场利息。结算时调用 `route.finish_node(&mut run, outcome, below)`。返回值包含金币与经验明细以及下一步路线变化。战斗传 `NodeOutcome::Combat { result, progress_percent }`，常规奖励传 `RewardClaimed { opening_coins }`，沿用调用方记录的奖励关计息余额，实际触发幕后茶歇并领取时传 `TeaBreakClaimed`。茶歇可替代 1-8、2-6、3-6 中的一关，每局最多一次。战斗按实际进度扣除小队生命，剩余生命为零时结束路线，否则推进。请在开始对局时设置小队生命。

路线停在投资选择时，应用选项后调用 `complete_investment(&mut run, below)` 再记录开战余额。停在补给选择时，调用 `route.take_supply(&mut run, &options, choice, below)`，按下标领取一组并推进，期间节点金币与经验均为零。

补给候选由调用方按显示顺序传入，每个 `SupplyOption` 含一个角色定义 ID 和一组装备定义 ID，选中并领取时才创建装备实例。基础三组，每解锁一项「额外补给」增加一组；候选数量、品质与刷新由提供候选的一侧控制。第一、二位面提供简易装备，第三位面提供进阶装备，钻石装备另有解锁条件。依据为[4.7 规则快照](https://github.com/Sakura-Ex/Hyacimicon-data/blob/a2fa24d/match.md#补给)。

2026-12-11 玩家确认：候选独立于牌库，仅在领取时扣一张，库存为零也能领取。角色优先进入最左空备战格，满席进入溢出格，随后按现有配方和位置优先级立即尝试升星。装备按顺序进入部品栏。开战入口通过 `has_overflow_occupants()` 检查溢出占位，角色可出售或换位，箱典可开启。超额领取采用有符号库存记账，归还时先抵消超领份数，商店仅抽取正库存。


`run_core::route` 保存 4.7 S2 的路线配置和阶段推进，区分补给、投资待选、正式节点进入和结束。该规则原型来自 `f6a56916`，保留其完整路线及错误阶段回归测试；正式运营接入应复用此路线或由同一版本规则数据生成路线，避免重复维护。早期独立 `match-session` crate 的向上取整结算不再接入。

普通计时节点预览和标准战斗结算共用四舍五入算法（资料快照 `a2fa24d`，2026-12-10 玩家确认采用）。按实际百分数与半点对应的进度分界比较，保留输入精度。系数为 125 时，97.2% 的进度失血为 4，97.21% 为 3。第一位面普通战斗进度 85% 扣 7，85.01% 扣 6，100% 免除两项失血。标准路线按位面和节点取基础值与系数，遭遇低于 25%、首领低于 33% 时将两项之和翻倍。投资生效时通过 `set_investment_loss_multiplier` 设置当前整数倍率（默认 1），在节点门槛翻倍后乘入。开局用 `set_health_bonuses` 设置长线作战及可用保险。按 2026-12-11 玩家确认，扣血后保留负值，发生战斗时计入长线作战的 2 点回血（含常规奖励关），净血量 ≤ 0 时才消耗可用保险保留 1 血，否则归零。正数受生命上限约束。详见[整局规则](../../game-data/match.md#战斗血量结算)。

### 重开与暂离

使用 `session::MatchSession::new(run, route)` 接管备战中的局面。普通备战通过 `preparation()` 操作，投资和补给待选时可用 `open_crystal` 开矿。战斗中只读局面。奖励战和其他战斗均可通过 `start_battle` 开始，取得本局尝试编号、战斗种子和敌人难度修正 `BattleStart.enemy_difficulty_delta`。组装战斗时将修正值加到敌人基础难度上。按 `Scenario.allies` 的顺序把实际场格下标传给 `start.apply_to(&game, &mut scenario.mechanics, &fields)?`，写入个人伤害倍率、开场效果和队员站位。场格 0 至 3 对应前台，4 起对应后台，各行格号从 0 开始。已提供的货币战争面板同步更新前后台。每次尝试都要从未组装的模板开始。单独调用 `apply_to` 会覆盖上次的这些数值。直接重开 `restart_battle` 沿用种子并换编号。暂离 `leave_battle` 后，`reposition` 仅允许两个场格之间的移动或交换。备战席、溢出格、装备和羁绊选择保持锁定，重进 `reenter_battle` 在确认前台和溢出格合法后向调用方取得新种子。

每次开战、重开和暂离重进都签发进程内唯一的 `AttemptId`。克隆已开战的局面会保留当前尝试，再次签发时各分支取得不同编号。编号只用于校验，独立于种子和战斗随机过程。跨分支误用新回执时，阵容、词缀、组装和结算入口在调用回调或写入场景前拒绝。`finish_battle` 只接收当前尝试的战果、实际进度和最终掉落。迟到或重复的回执保留输入和局面。按 2026-12-12 玩家说明，矿内内容由掉落来源决定。待开列表展示编号和品质，开启才发放内容。[战斗规则](../../game-data/match.md#战斗与结算)

## 按运营场格组装战斗

玩家确认，帕姆王和丹恒·腾荒只能放在后台。其他后台型角色放在前台时使用本体技能。前台型角色放在后台时仍占用场格和人口，保留装备并贡献羁绊，但不参与战斗。游戏界面用红色提示这一状态。完整阵容仍含这些成员，战斗场景用 `mechanics.roster_only` 标出其在当前 `allies` 中的下标。前后台型按实际站位安装对应技能。见[棋盘边界回归](../../../core/run/tests/roster.rs)。

[运营会话](../../../core/run/src/route/session.rs)通过 `game.battle_roster(start.id)` 导出当前尝试的阵容，保留实际场格、实例、装备和羁绊。整局调用方引入 `match_core::BattleStartExt` 后可在开战回执上使用下列方法。`MatchSession` 仍由运营维护，整局包也导出同一个类型。

普通击杀计分节点用 [DefeatProgressPlan::ordinary_result](../../../core/match/src/progress.rs) 取得胜负与击杀进度。将本次尝试编号、胜负、`progress.exact_percent()` 和掉落交给 `finish_battle`。显示用的整数进度会损失精度。中断、平局或击杀尚未确定时返回 `None`，保留当前尝试。其他计分规则由对应节点提供。

[BattleStartExt::install_lineup_with](../../../core/match/src/assembly.rs) 接收签发本次尝试的会话、场景、全队配置和按运营实例提供养成数据的函数。场景按场格递增顺序提供有效面板，跳过空位和备战席，动作留空。显式站位须与棋盘一致。角色目录须已通过 `bind_s2_roles` 绑定赛季编号，局内目录下标仅用于查表。

```rust
use match_core::BattleStartExt;

start.install_lineup_with(&game, &mut scene, team, |unit, build| {
    build.levels = levels[&unit];
})?;
let result = simulate(&scene, start.seed)?;
```

由运营层提供场格、角色编号、星级与开场修正。调用方提供已计入装备、羁绊等影响的面板和全队参数。只需默认试用配置且无需阿哈时刻时可用 `install_lineup`。阵容、开场效果、词缀与结算共用 `MatchSession::require_attempt`。暂离和结算立即停用回执，重开或重进使用新编号。见[棋盘到战斗的回归](../../../core/match/tests/character_lineup.rs)。

### 白厄与盗火行者

备战时用 [MatchSession::phainon_sacrifices](../../../core/run/src/traits/phainon.rs) 预览白厄、材料实例和新增薪火，再用 `sacrifice_to_phainon` 执行。每次备战一次。移除材料，装备退包，卡牌回池，金币不变。进入新节点恢复次数。重开和暂离保留本局薪火与使用记录。

开战回执传递完整阵容、羁绊计数和永久薪火。每次组装从未安装阵容的模板开始，运营羁绊全量覆盖模板，空目录会清除旧计数。前台白厄在装备和角色安装前临时转化其余前台成员，保留后台原场格。该场景的参战者下标可能变化，装备仍按原棋子实例查找。后台白厄保留阵容。直接组装战斗时，通过 `TeamBuild.phainon_flame` 和 `trait_status` 传入永久薪火及 300202 的激活状态。见[角色规则](../battle-simulation/characters.md#010-白厄)。

砂金·戏浪的临时升星使用本次战斗种子，抽取过程独立于策略随机源。`start.prepare_lineup(&game, &scene)` 返回当场面板副本与角色配置，供预览和检查。正式安装传原模板，培养配置回调收到当场星级。重复使用已升星的预览模板会报错。运营星级保持原值，重试和换位按新回执重新准备。

### 羁绊编号与运营交接

建目录时用 `CharacterCatalog::define_s2_trait` 一次登记游戏编号、类别和人数门槛。目录检查编号所属类别和重复项，返回本地 TraitId 供角色引用。运营按本地下标统计，交接时从同一条定义读取编号，保留人数与实际档位。简化场景用 `define_trait` 创建的本地羁绊保留空编号。白厄的盗火行者也由目录登记。

`BattleMember.trait_ids` 按固有、额外、个人选择顺序列出成员所属的 S2 羁绊编号，重复编号只计一次，未激活的归属也保留。饮月一星、二星计入当前所选项，运营三星计入全部四项。个人战斗效果仍由 `imbibitor_paths` 传递。开拓银轨激活时，整局用这份名单和苏乐达畅饮升星后的星级合计成员星数。只贡献羁绊的后台队员也计入。本场升星不改运营星级。

4.7 S2 风堇（140902）的阵营编号为 100202，两个流派编号为 200602 和 201002，登记顺序任意。[阵容回归](../../../core/match/tests/character_lineup.rs)覆盖双流派、白厄独立羁绊和未编号条目。
### 缇宝的额外身高

四费角色 140302 的阵营和流派分别绑定 100902 和 200102。运营交接传递已激活档位，将个人成长 ExtraHeight 换算为整数后加到 `CharacterBuild.extra_height`。战斗依据 100902 的 2 至 6 人档分别取 1、2、3、4、6 层，再计入个人成长。羁绊未激活时按零层计算。

### 关卡基础攻击力

运营在 `BattleStart.install_lineup_with` 中将本关的 `level_base_attack` 写入 `TeamBuild`。后台寒鸦的承负附伤使用这个值。直接组装该形态的战斗样例须提供正的有限值，缺少时整队安装失败并保留原场景。

### 帕姆王专属植入物

[装备规则](../../../core/run/src/items/pam.rs)按 S2 编号 604202 限制穿戴。两件植入物各增加 20% 后台强度。战斗交接把有效装备定义写入 `CharacterBuild.equipment_ids`。装备回调与角色安装读取同一份清单，回调应跳过由帕姆王自身结算的两件植入物，避免重复加成。

- 353201 增加 20 个百分点的记录比例，行动后回能 10。已启用开拓商店的对局中，穿戴者在场上进入新节点，按一至三星获得 10、20、100 开拓力。重开沿用本节点的奖励记录。
- 353202 按装备槽顺序临时升级首件进阶装备，跳过垃圾袋。优先使用注入的特权映射，缺省时使用赛季映射。战斗接收替换后的定义，棋盘和背包保留原实例和原定义。升级后装备的具体战斗效果由装备回调安装。

## 银狼 LV.999 控制台

- 上阵后用 `pending_silver_wolf_star()` 查询尚未选择的星级，按顺序调用 `choose_silver_wolf_console(id)`。连升时可依次补选。按 4.7 GridFightSPSilverWolfChoose 校验传入的改件。当前由调用方提供已选编号，稀有选项出现条件待核。
- [运营状态](../../../core/run/src/traits/silver_wolf.rs)保留选择。下场撤销羁绊加成，再次上阵按当前星级恢复。获得角色后的概率复制用 `resolve_silver_wolf_copies` 传入随机源，剩余抽取在结算时处理。完成节点后累计参战场数，重开沿用原选择。
- [整局组装](../../../core/match/src/assembly.rs)按节点弱化降低敌人生命、伤害和速度，按参战成员传递改件。需要扑满替换时，先用 [ConsoleTrotters::prepare](../../../core/match/src/console.rs) 传入随机源和单位模板，再安装阵容。结算前用 `drops` 核对本次凭证和击杀结果，传入奖励并合并至结算掉落。替换时保留敌人实例编号和节点进度权重，清除原敌人的品级、韧性和特有规则。可反复预览，同一会话的同一次尝试仅能领取一次有效扑满掉落。试算副本独立核销，重开后旧凭证失效。

## 对局内存状态

源码位于 [core/run/src](../../../core/run/src)。`lib.rs` 组装对局状态并导出公共接口。模块入口使用模块名作为文件名，子模块放在同名目录中。例如，`traits.rs` 组织各项羁绊，`traits/garden.rs` 实现奇兽花园，`traits/garden/tests.rs` 存放对应测试。

| 模块入口 | 职责 |
| --- | --- |
| [`board.rs`](../../../core/run/src/board.rs) | 角色定义、实例、站位与人口 |
| [`shop.rs`](../../../core/run/src/shop.rs) | 货架、牌库、买卖、升星和商店经验 |
| [`items.rs`](../../../core/run/src/items.rs) | 装备、道具、武装箱和晶矿 |
| [`traits.rs`](../../../core/run/src/traits.rs) | 羁绊计数、指定目标、饮月选择、愿力、阿哈装备栏、幻乐之主、奇兽花园和开拓商店 |
| [`route.rs`](../../../core/run/src/route.rs) | 开局、节点推进、补给、经济结算和战斗尝试 |

`RunState::empty(layout, catalog)` 创建空局面。调用方提供货位、上阵区和备战区的槽数。根模块维护金币和整局血量，并导出接口使用的值类型。

| 模块 | 状态与接口 |
| --- | --- |
| `unit` | `insert_unit` 分配本局稳定的实例 ID，`unit` 访问单个角色，`units` 遍历存活实例及 ID，`unit_slots` 读取含空槽的切片。清空站位并收回装备后可调用 `remove_unit`，离场角色留下空槽。 |
| `shop` | `set_shop_progress` 成功返回 `true`，等级越界或降级导致超人口时保留原等级与经验并返回 `false`。购买越界或空货位返回 `EmptyOffer`，`set_offer` 将单个货位写为一星或清空，`offers` 顺序读取货架。 |
| `board` | `field`、`bench` 读取站位，`set_position` 放置或清空角色，`swap_positions` 交换两个格子，可跨区使用。前后台合计，每个角色定义 ID 最多上阵一个实例。跨区放置或交换会在写入前检查，冲突返回 `Err(PositionError::CharacterAlreadyFielded)`。备战席和溢出格可保留同名实例，同名角色可直接换下场上的实例。 |
| `items` | `equipment` 读取装备，`add_equipment` 添加实例，`set_equipment_location` 和 `remove_equipment` 使用装备切片下标。删除后后续下标前移，实例 ID 保持稳定。 |

普通战斗、遭遇和首领战通过 `route.finish_combat_node(&mut run, result, progress_percent, &mut drops, below)` 结算本场掉落，包括小队生命归零的最后一战。常规奖励关通过 `route.finish_reward_node(&mut run, opening_coins, &mut drops, below)` 结算。调用方按掉落顺序传入每枚矿的品质和内容（`CrystalDrop`），零掉落传空列表。结算成功后矿进入待开列表，输入列表清空；结算失败时原列表可直接重试。备战席满时仍可领矿，空位检查在开矿时执行。

晶矿由独立的 `crystal` 模块维护。2026-12-11 玩家确认晶矿可以晚开。模拟方通过 `add_crystal(quality, contents)` 存入一枚白、蓝、金或彩矿。内容由调用方提供，序列可包含金币、角色、装备、道具、箱典和子矿，同类奖励可重复。策略用 `pending_crystals()` 查看待开编号与品质，按 2026-12-11 玩家确认的规则，`open_crystal(id)` 在开矿前检查备战席。满席时保留晶矿并返回 `None`，包括纯金币矿。有空位时先核对本次直接获得的金币总额。若余额会溢出，返回 `None` 并保留整枚矿，消费金币后可重试。子矿在单独开启时检查。通过检查后发放奖励，返回已发奖励清单。角色按补给规则扣牌、优先进入空备战格、满席进入溢出格并立即尝试升星。金币直接入账，装备创建于部品栏，道具发往道具栏。再次开启同一编号返回 `None`。

用 `CrystalReward::Crystal(CrystalDrop { quality, contents })` 指定子矿。开启母矿时，每枚子矿取得独立编号，按奖励顺序追加到待开列表；返回清单用 `GrantedCrystalReward::Crystal(id)` 标识它。玩家随后用该编号单独点开，届时按当时的备战席空位检查、发放该层奖励。资料中的[蓝色连锁晶矿](https://github.com/Sakura-Ex/Hyacimicon-data/blob/203d7c8480dc11472e1dbeed4a1a9c317f387330/currency-wars-crystal-rewards.md#L447)包含当层奖励和下一枚晶矿。

用 `run.add_equipment(definition_id)` 创建部品栏装备并取得本局的实例 ID。每次创建分配一个新编号，移除或合成消耗的编号不再使用。用 `EquipmentCatalog::new(recipes, reforge_pool, privilege_upgrades)` 创建装备定义表，分别传入材料配方、重铸分组和进阶→特权映射。同一对材料按任意顺序都能匹配，每对材料登记一次。对局初始化时调用一次 `with_equipment_catalog(Arc::clone(&catalog))`。多个对局共享同一份只读数据，每局独立保存装备、道具及次数。默认定义表为空。

晶矿可通过 `CrystalReward::Item(Consumable::RemovalWrench)` 发放拆装扳手。2026-12-11 玩家确认，普通拆装扳手按次数堆叠，每领取一把增加一次。道具栏读取 `removal_wrench_uses()`，正数显示一叠及剩余次数，零次隐藏。`use_removal_wrench(unit)` 卸下目标角色的全部装备，按槽位从左到右将原实例追加至部品栏，成功时扣一次。当前模拟约定为无扳手或目标未穿装备时返回 `false`，保留道具。其他道具仍可按定义 ID 登记为 `Consumable::Other(id)`。

投影仪按种类分别堆叠。`projector_uses(kind)` 查询数量，`can_use_projector(kind, unit)` 只读查询当前能否复制，`use_projector(kind, unit)` 对目标使用一个。实习生投影仪限一费，员工投影仪限一至三费，完美投影仪没有费用限制。三者都复制一张同名一星。费用与星级见 Nanoka 4.6.54 的 `forge-consumable.json` 条目 350108、350105、350106。

按 2026-12-11 玩家确认的规则，有空席时副本进入备战席并参与升星。满席时须有两张可参与合成的同名一星，副本直接作为第三张材料并可触发连续升星。无法合成时返回 `false`，保留道具和库存。复制成功扣一张牌库库存，允许负库存。

精密扳手用 `Consumable::PrecisionWrench` 发放。`consumables()` 按领取顺序返回独立道具实例，通过 `kind` 读取种类、`id` 选中具体的一把。2026-12-11 玩家确认，`use_precision_wrench(id, unit)` 卸下目标角色的全部装备，使用后同一把立即可再次使用。多把精密扳手各自保留本局签发的稳定 ID。

普通冶金炉（350103）按次数堆叠，用 `Consumable::Furnace` 发放，`furnace_uses()` 返回余量。冶金炉从共享装备定义表读取重铸分组。2026-12-11 玩家确认简易、进阶、特权、星辉分别重铸为同组另一件，蓝钻与红钻互换。模拟从其他同组定义中等概率选择，只有一个候选时直接采用。调用 `use_furnace(target, below)` 对部品栏单件装备重铸时，仅成功才扣一次；对穿有装备的角色使用时，按槽位从左到右处理并把全部装备追加到部品栏，即使全部无法重铸也扣一次。装备保留实例 ID，不支持重铸的装备保留原定义。当前模拟约定为空装备角色返回失败并保留次数。依据见[整局规则](https://github.com/Sakura-Ex/Hyacimicon-data/blob/203d7c8480dc11472e1dbeed4a1a9c317f387330/match.md#L91)及[道具数据 350103](https://github.com/Sakura-Ex/hsr-currency-wars-data/blob/735534e0a5bed70a9b8f5be0a8b0eeee6394fa0e/data/nanoka/4.6.54/zh/forge-consumable.json)。

简易武装箱（99999）、进阶武装箱（99998）、特权武装箱（99997）和星徽秘典（99991）共用查看与领取接口。调用 `view_equipment_box(position, below)` 查看候选，首次查看从该种类的装备定义中等概率、不放回抽四件，按抽取顺序显示。调用方提供均匀随机源；种类内少于四件时返回 `None` 并保留箱典。关闭查看窗口只需结束展示。四件候选随箱典保留，再次查看或换位后查看都返回原来的选项。用 `open_equipment_box(position, choice)` 确认已查看的选项，下标从零开始。成功后原格腾空，所选装备进入部品栏；未查看或下标无效时保留箱典。[四种普通箱典的道具原文](https://github.com/Sakura-Ex/hsr-currency-wars-data/blob/735534e0a5bed70a9b8f5be0a8b0eeee6394fa0e/data/nanoka/4.6.54/zh/forge-consumable.json)

2026-12-11 玩家确认，溢出格属于备战席。晶矿通过 `CrystalReward::Box(kind)` 发放箱典，优先放入最左空普通格，普通格满后可发到溢出格。箱典可在普通格之间移动，与角色或其他箱典交换；发到溢出格的箱典可原地查看、开启，也可移回普通格。手动换位时，任何一方的箱典从原位移入溢出格就返回 `PositionError::BoxIntoOverflow`；箱典上阵返回 `PositionError::BoxOnField`。

普通特权赋予卡（350104）以 `Consumable::PrivilegeCard` 逐张领取。升级使用共享装备定义表中的进阶→特权映射。对部品栏装备使用时直接选装备，对角色使用时由玩家从其已穿戴的进阶装备中选一件，选定后调用 `use_privilege_card(card_id, equipment_id)`。升级成功才消耗指定卡。升级保留装备实例 ID。2026-12-11 玩家确认，对角色使用时选中的装备升级后回到部品栏；原本就在部品栏的装备原位升级。道具规则见[道具数据 350104](https://github.com/Sakura-Ex/hsr-currency-wars-data/blob/735534e0a5bed70a9b8f5be0a8b0eeee6394fa0e/data/nanoka/4.6.54/zh/forge-consumable.json)，定义 ID 示例见[装备数据](https://github.com/Sakura-Ex/hsr-currency-wars-data/blob/735534e0a5bed70a9b8f5be0a8b0eeee6394fa0e/data/nanoka/4.6.54/zh/s2/item.json)。

部品栏内合成调用 `combine_in_bag(first_id, second_id)`，传入两件装备的实例 ID。匹配配方后，第一件变为产物，第二件消耗，其余装备保持相对顺序。成功返回 `true`；材料缺失、重复选中同一实例、材料已穿戴或无配方时返回 `false`，保留原装备。

手动穿装备调用 `equip_from_bag(instance_id, unit)`，传入本局装备实例 ID 和目标角色实例。按槽位从左到右，用已穿装备和部品栏装备的定义 ID 查询配方。首个匹配材料保留实例 ID 和槽位，定义更新为产物，部品栏材料被消耗。有配方时满三槽也能合成。无配方时放入第一个空槽；满槽且无配方、实例已消耗或已穿戴时返回 `false`，成功返回 `true`。依据为 2026-12-11 玩家确认，适用游戏版本待补。

站位和装备引用使用同一局面的角色实例 ID。调用方提供有效槽位，装备实例 ID 由对局签发。调试构建会核对角色占位、装备归属与 ID 约定。运行 `cargo test -p run-core --locked` 验证。

### 角色定义表

`CharacterCatalog::new(groups)` 按一至五费接收五组 `CharacterSpec { max_stars }`。组别决定基础费用，组内顺序决定 ID。`catalog.character_id(cost, ordinal)` 取得 ID，`catalog.get(id)` 读取其 `base_cost` 和 `max_stars`。初始化一次后，用 `Arc<CharacterCatalog>` 在多个局面间共享定义。每局用 `CardPool::new(catalog.clone())` 创建独立库存。未来的数据适配层可以在构造时保存外部角色编号与此 ID 的映射。

### 购买与连续升星

用 `shop_unit(index)` 查看角色 ID 和星级，用 `shop_unit_price(index)` 查看单格价格。调用 `buy_shop_offer(index)` 购买指定货位的角色，成功返回最终保留的实例 ID。普通货位出售一星角色，[人才下沉](environment.md#人才下沉的二星货架)还可出现二星角色。单格买价为基础费用乘以该星级对应的一星张数。例如二费二星角色的买价为 6 金币。升星上限取自角色定义，装备合成使用局面共享的配方表，有配方的两个简易装备即可配对。

- 有备战空格时，只买点击的一张，放入第一个空格，再检查能否用三个同名同星的角色升星。
- 满席时，在上阵区、备战席和溢出格中查找与所选角色同名同星的材料。已有两张时只买点击的一张。已有一张时还要补购另一格同名同星的角色，同时支付两格的价格。无法升星或金币不足时局面保持原样。
- 实例的 `Unit.stars` 是当前星级，`catalog.get(unit.character).max_stars` 是共享定义中的上限。同局同名实例使用同一份定义。每次升星后，只要低于上限且还有两个同名同星实例，就继续合成。每一级单独决定保留位置和装备顺序，购买接口返回最后保留的实例 ID。
- 保留位置按前台、后台、备战席、溢出格排序，各区从左到右。调用方按前台、后台的顺序排列 field 槽。
- 按角色位置优先级拼接装备，同一角色按原装备槽排序。两个简易装备可以隔着进阶装备合成，产物占用第一件材料的位置。合成后前三件穿在保留实例上，其余回物品栏。

普通一星购买依据为 2026-12-10 的玩家说明，适用游戏版本待补。二星货位的预留与补购按回放约定试算。多个可补购货位中选择下标最小者、合成产物使用第一件材料的实例 ID，是当前模拟约定。测试使用合成价格与配方。

### 出售角色

`run.sale_price(id)` 预览售价，`sell_unit(id)` 出售指定实例并返回入账金额。出售按角色 ID 读取本局当前的一星费用。每升一星，等价一星牌数乘三。一费角色按全部一星牌的总价出售；费用大于一的角色在二星及以上从总价扣一金币。一星按原价出售。

出售会腾出原格，将角色装备按装备槽从左到右追加到物品栏，再移除实例。规则依据为 2026-12-10 的玩家说明，游戏版本待补。

### 上阵与赋能

标准布局前台 4 格、后台 6 格。用 `front()` 和 `back()` 读取已开放格位。商店等级决定基础人口，升到 11 级时同步开放一个后台格。`set_extra_population` 设置商店等级和腾荒以外的额外人口，每点增加一个后台格。人口最多 13，后台最多 9 格，前台不足 4 格的自定义布局不开放后台。缩容时只将被收回格上的成员移至剩余后台空位。人口或后台格不足时拒绝变更，保留原状态。满人口允许换人，同名角色高低星可双向交换。普通战斗、遭遇和首领战开始时前台至少一人。角色定义表通过 `set_skill_ids` 登记技能编号，赋能由战斗系统处理。

### 羁绊

在共享角色定义表前，用 `define_trait(kind, thresholds)` 登记羁绊并取得 `TraitId`，门槛按人数递增排列。流派用 `TraitKind::Style`，阵营用 `TraitKind::Faction`；需要区分类别时读取 `catalog.trait_definition(id).kind`。用 `set_innate_traits(character, ids)` 设置角色的固有羁绊。

每局按角色定义 ID（`CharacterId`）保存额外羁绊，默认列表为空。用 `add_extra_trait`、`remove_extra_trait` 和 `extra_traits` 按角色增删与读取。同一角色的所有星级和实例共用这份列表，全部卖出后再次获得也会沿用。固有与额外羁绊分别保存，同一羁绊重叠时，上阵角色贡献一人。

`trait_status(id)` 直接返回上阵人数和最高已达门槛（0 表示未激活）。上下阵、出售及在场角色的额外羁绊变化都会更新对应人数与档位，场内换位保持计数。备战席和溢出格不贡献人数。

每个动作完成后，上层可用 `drain_trait_changes()` 取出变化，按羁绊 ID 分发给关心它的机制。每条记录包含原档位和当前档位，0 表示未激活。跨多个动作读取时，每个羁绊合并为一条净变化，回到原档位的羁绊会抵消。

舞伴、巡海游侠和从师的指定对象按同名角色保留。用 `set_target_rule` 登记对应羁绊的选人规则，`select_trait_targets` 设置目标，`trait_targets` 读已选角色，`active_trait_targets` 读当前生效的组合。2026-12-12 玩家确认，同名换星保留指定，羁绊失效或前台目标转到后台时暂停，恢复资格时自动生效。目标离开上阵区后清除该目标，重新上阵需再指定。

2026-12-12 玩家确认，饮月初次上阵时由玩家主动选择羁绊。用 `enable_imbibitor` 登记角色和四个羁绊，`imbibitor_options` 读取候选，`choose_imbibitor_trait` 选择或改选，`imbibitor_traits` 读取生效项。上阵三星饮月自动贡献全部四项并关闭选择。固有、额外和所选羁绊重合时只计一人。

[双龙吟](../../../core/run/src/board/twin_dragons.rs)在备战棋盘生效。S2 目录应同时登记 121302 和 141402。召唤成功时，`run.twin_dragons()` 返回饮月与同星腾荒的实例 ID。腾荒出现在 `field()` 和 `back()`，可在后台换位。饮月升星时同步星级，下场时收回腾荒和装备。腾荒按星级开放 1、2、3 个装备栏，`battle_equipment` 按穿戴者和复制关系列出实际生效的装备，库存只保留原件。

饮月上场后，腾荒自动提供一点人口和一个后台格，并占用一点人口和首个后台空位。即使后台原有空格，也同步扩容。腾荒离场时按剩余来源重算容量，反复上下阵不会累积格子。饮月为第 13 人时仍能上场。腾荒在备战时有合法后台空位后自动补入，星级取补入时的饮月星级。九个后台格全满且只有前台空位时，当前按等待后台空位处理，实机表现待核。暂离调位保持原名单，结算后再检查补入。饮月调到后台后，保留腾荒原实例、站位和装备，腾荒照常行动。饮月是否需要选择个人羁绊由本人上阵情况决定。随队腾荒不消耗卡池，不能独立出售、投影或与普通腾荒同时上阵。换成低星饮月时，多出的装备退回物品栏。

[战斗交接](../../../core/match/src/assembly.rs)按已占用场格顺序接收全员面板。运营层传入羁绊人数与生效门槛、百相共吟个人赋能和双龙吟绑定。个人赋能按玩家选择或三星规则生效，独立于全队人数门槛。开战前缺少选择时保留备战状态。饮月的个人羁绊在备战时通过 `RunState::choose_imbibitor_trait` 选择，暂离和重进沿用开战时的选择。幻乐之主升费保留阿哈原卡牌，开战、重试和白厄薪火按当前四、五、七费形态分别读取 151112、151122、151132。关卡基础伤害按 4.7 GridFightLevelBaseValue 和当前路线节点签发。已有装备效果的面板用 `install_lineup_with`，未计装备的面板用 `install_lineup_with_equipment` 并提供装备规则。

雪衣在场时，判官天平需要前后台合计的击破与仙舟舰队人数。建目录时通过 `define_s2_trait` 登记击破 200502 和仙舟舰队 100102，交接直接读取这两项的编号。人数包含未达到激活门槛的上场成员，备战席不参与。未识别的条目保留目录顺序和人数，编号为空。

### 机心巧匠

绑定 S2 编号 110702 后，通过 [RunState::svarog_progress](../../../core/run/src/traits/svarog.rs) 查看上阵状态、已进入的新节点数、剩余机会和已选改造。首次上阵立即给一次，此后按在场新节点 1、2、3、5、7……发放。暂离、重试和换下再上阵保留进度，补给选择期间等待路线实际进入下一节点。

备战时调用 `choose_svarog_enhancement(id)` 输入已确认的选择。检查剩余机会、金币、等级前置和唯一性后扣费。4001 可重复，5001 消耗本次机会再给五次。当前没有生成随机候选或模拟同色加权。战斗组装合并已选记录和手动场景配置，重复的 4001 取两边次数较大值。见[棋盘组装和进度回归](../../../core/match/tests/character_lineup.rs)。

### 欢愉与阿哈专属装备

阿哈和普通角色各自持有装备。阿哈版简易、进阶装备沿用对应的定义编号和配方，通过 `add_aha_equipment` 创建独立的 `AhaEquipmentId`，放入 `aha_bag()`。普通角色的穿戴、合成、升星和卸装只处理普通装备。阿哈专属装备无法作为普通合成材料，普通装备也无法穿给阿哈。

配置好装备定义表及简易、进阶分组后，调用 `enable_aha(trait_id, below)` 绑定欢愉。用 `aha_stars()` 和 `aha_slots()` 读取当前星级和生效栏位。

| 欢愉人数 | 阿哈星级 | 生效栏位 |
| --- | --- | --- |
| 低于 3 | 未激活 | 0 |
| 3 至 4 | 一星 | 1 |
| 5 | 二星 | 2 |
| 6 至 7 | 三星 | 3 |
| 8 及以上 | 四星 | 4 |

- `equip_aha(id)` 从左到右找能与传入简易装备合成的第一件阿哈简易装备。合成保留原栏位和实例编号。无配方时穿到第一个空位，满栏仍可合成。
- `use_aha_removal_wrench(id)` 使用一把 `Consumable::AhaRemovalWrench`，按栏位顺序将装备退回专属部品栏。未激活、没有可卸装备或使用其他扳手时保留原状。

依据为 4.7 S2 数据仓库快照 `270e1d4` 的 `data/encyclopedia/trait_details.json`（`traits-020`）、`shops.json`（`shops-regular`）、`special_items.json`（`special_items-014`）及玩家确认的装备隔离规则。羁绊总述写明初始穿戴三件随机简易装备，分档说明从二星两格开始列出栏位。暂按绑定时独立随机预装前三格、允许重复、逐星开放、第四格初始为空处理。降档保留暂时锁定的装备，专属扳手可卸下所有曾开放栏位中的装备，尚未开放的初始装备继续保留。以上初始配置和降档行为待实测。

#### 普通商店第 5 格的阿哈商品

玩家于 2026-12-12 确认，阿哈商品占用普通商店最右侧的第 5 格。前四格照常发牌。第 5 格命中阿哈商品时跳过该格的角色抽取，牌库只扣前四格的牌。手动刷新和节点自动刷新共用此规则。锁店保留整份货架，包括已买空的第 5 格。

调用 `enable_aha` 绑定欢愉后，用 `set_aha_shop_weights(five, six)` 分别指定 5 欢愉、6 欢愉及以上的相对权重。每组 `AhaShopWeights` 包含普通角色和下表六类商品。低于 5 欢愉、货架不足五格或未配置有效商品权重时沿用普通发牌。装备在对应分组中等概率抽取，空分组和候选不足四件的武装箱跳过。

| 阿哈商品 | 售价（金币） | 购买后去向 |
| --- | --- | --- |
| 简易装备 | 4 | 阿哈专属部品栏 |
| 进阶装备 | 6 | 阿哈专属部品栏 |
| 简易武装箱 | 6 | 第一个空备战格 |
| 拆装扳手 | 1 | 独立道具实例 |
| 冶金炉 | 1 | 独立道具实例 |
| 特权赋予卡 | 0 | 独立道具实例 |

用 `shop_offer(4)` 读取第 5 格角色、阿哈商品或空位。`offers()` 保留角色视图，其中阿哈商品对应 `None`。用 `buy_aha_offer(below)` 购买当前上架的阿哈商品。余额不足或购买武装箱时备战席已满，保留金币和商品。

档位与价格依据为 4.7 S2 数据仓库快照 `270e1d4` 的 `trait_details.json`（`traits-020`）及 `shops.json`（`shops-regular`）。实际概率未确认。暂按降档后已上架商品仍可购买、满席拒绝购买箱子处理。玩家于 2026-12-12 确认，直接购买阿哈·特权赋予卡免费，神迹「阿哈，点点关注！」按图鉴售价收取金币，普通版 12 金币，升格版 9 金币。幻乐之主可覆盖小道具权重，神迹单独判定。

#### 阿哈·简易武装箱与阿哈·冶金炉

- 用 `CrystalReward::Box(EquipmentBoxKind::AhaBasic)` 发放武装箱。与普通箱典共用备战席、溢出格和 `view_equipment_box`。从简易池等概率抽四个不同选项，换位或关闭后保留原选项。调用 `open_aha_equipment_box(position, choice)` 领取一件阿哈简易装备并腾空原格。普通箱与阿哈箱各自的领取入口只接受对应箱种。
- 用 `CrystalReward::Item(Consumable::AhaFurnace)` 发放独立的阿哈冶金炉。通过 `view_aha_furnace(furnace, target, below)` 选中阿哈生效栏位中的一件装备，查看四件同类型候选。调用 `use_aha_furnace(furnace, target, choice)` 确认，选项从零编号。成功后消耗指定炉子，目标保留实例编号和原槽位，其他装备保持原状。
- 两种冶金炉共用同类抽取规则。普通炉随机抽取一件替换品，阿哈炉提供四个不同选项。候选按炉子和目标实例保存，反复查看及切换目标保留选项。目标合成或重铸后，旧选项失效。目标卸下或所在栏位锁定时无法确认。候选不足、道具无效或选择越界时保留道具和装备。

依据为 4.7 S2 数据仓库快照 `270e1d4` 的 `data/encyclopedia/special_items.json`（`special_items-008`、`special_items-015`）。阿哈炉排除原装备定义、四个候选等概率不重复、关闭保留候选和原位替换均为当前模拟约定，待实测。

#### 阿哈·特权赋予卡

使用 `CrystalReward::Item(Consumable::AhaPrivilegeCard)` 发放，或在普通商店第 5 格购买。每张卡独立持有。调用 `use_aha_privilege_card(card_id, target)`，从阿哈当前生效栏位中选一件进阶装备。升级沿用装备定义表的进阶到特权映射。成功后消耗指定卡，原装备实例保留编号，旧的冶金炉候选失效。普通卡和阿哈卡各自适用于本类装备。目标在部品栏、栏位锁定、装备等级不符或缺少对应配方时，卡和装备保持原状。

依据为 4.7 S2 数据仓库快照 `270e1d4` 的 `data/nanoka/4.6.54/zh/forge-consumable.json`（`350117`）及 `data/encyclopedia/special_items.json`（`special_items-016`）。道具原文确认可选一件阿哈进阶装备升级，未说明升级后的去向。暂按普通特权卡的卸装规则退回阿哈专属部品栏，可再次穿给阿哈，待实测。

### 幻乐之主

开局通过 `MoonLordRules::new(aha, elation, moon_game)` 指定四费星神★阿哈、欢愉和幻月游戏的 ID，调用 `enable_moon_lord` 绑定本局规则。允许绑定时已有一名一星本体。角色定义表按四费登记，星级上限填写七费形态的上限。升费沿用同一角色 ID 和实例，`character_cost(id)` 返回实际买卖费用。`moon_lord_progress()` 返回幻月之力、当前费用、两组场上总星级和上阵状态。

| 当前费用 | 重复获取 | 上阵后进入新节点 |
| --- | --- | --- |
| 4 | 本体计 1 点幻月之力，重复获取每张加 1 点，满 5 点升至五费 | 至多替换一格，最高换到四费 |
| 5 | 重复获取折算 5 金币，完美投影仪同样适用 | 至多替换两格，最高换到五费 |
| 7 | 恢复一星副本和普通三合一升星 | 沿用两格强化，神迹进入升格阶段 |

- 幻月之力满 5 点且阿哈在场时，欢愉总星级达到 10 或幻月游戏总星级达到 12 即升七费。两组分别累计，同一角色可计入两组，每组内只计一次。上阵、换人、升星和额外羁绊变化后重新判定，达到时可直接从四费升至七费。
- 未锁店的节点自动刷新先按普通规则发牌，再从可升费的不同角色货位中等概率选择，按下一费用档剩余份数抽牌，归还被替换的牌。目标档抽空时保留原牌。手动刷新和锁店不触发角色替换。第 5 格若已是阿哈商品，则保留商品。
- `enhanced_props` 可提供幻乐之主上阵时的阿哈小道具权重。小道具仍需达到 5 欢愉，未提供时沿用当前欢愉档位的权重。

4.7 S2 依据为数据仓库快照 `270e1d4` 的 `characters-001`、`traits-026` 及[米游社入画奇航资料](https://www.miyoushe.com/sr/wiki/content/8195/detail?bbs_presentation_style=no_header)。玩家于 2026-12-12 确认采用欢愉 10 星或幻月游戏 12 星，五费重复获取折算 5 金币，五费与七费形态共用五费抽取档并沿用原库存总量。七费阿哈不参与四升五换牌。

待实测的处理包括四费和五费重复获取后退回商店预留的牌，以及卖出或撤下后保留进度和已升费用。

#### 神迹商品

4.7 S2 数据仓库快照 `270e1d4` 的 `shops.json`（`shops-regular`）记录了 66 种神迹及各形态售价。玩家于 2026-12-12 确认，阿哈上阵并完成一场战斗后，商店才可刷出神迹。每个节点最多购买一次神迹。阿哈撤到备战席时立即失去刷新资格，重新上阵后须再打完一场战斗。四费、五费抽取 57 种普通版，七费抽取 65 种升格版。“敲敲打打”仅有普通版，“阿哈请客”至“直接毕业！”共 9 种仅有升格版。

- `miracle_ready()` 返回当前是否具备刷新资格。阿哈在场打完战斗或常规奖励关后，下一节点自动刷新即可出现神迹。胜负均可，场内换位保留资格。补给和茶歇沿用原状态。已上架商品暂按原规则保留。
- 成功购买神迹后关闭本节点的神迹抽取，包括免费神迹和购买时立即刷新的同类相吸。购买失败、刷新未买的神迹和购买阿哈小道具均不消耗资格。小道具与角色升费仍按原规则触发。
- `MoonLordRules::miracle_chance` 设置出现率，取值 0 至 100，默认 0。实际概率待实测。暂按第 5 格先判定神迹，命中后在当前形态内等概率抽取，未命中时沿用小道具和角色的发牌规则。
- 手动和节点自动刷新共用抽取规则。暂按上架时确定形态和价格，锁店期间升费保留原商品，下次刷新使用新形态。
- `shop_offer(4)` 可查看神迹 ID、形态和售价。`buy_aha_offer(below)` 按货架上的形态结算，成功后扣款并返回成交商品。刷新类神迹保留新货架，其余商品成交后清空对应货位。余额不足时保留货位和随机源。尚未接入的神迹仍可出现，余额足够时购买返回 `PurchaseError::UnsupportedMiracle`，保留货位与金币。

下表列出已接入的即时效果。数值按普通版 / 升格版排列。数值相同时只列一次。

| 神迹 | 成交效果 |
| --- | --- |
| 来，财来、阿哈请客 | 前者获得 1 / 3 金币，后者仅有升格版，获得 6 金币 |
| 翻飞之币 | 购买时等概率获得 1 或 5 金币，升格后为 2 或 6 金币 |
| 装备补完 | 3 金币。普通版将物品栏 1 件简易装备补成 1 件进阶装备，升格版将 2 件简易装备合成 1 件进阶装备 |
| 哈基维利 | 16 / 15 金币。阿哈加入开拓银轨，获得 150 / 500 点开拓力 |
| 开幕雷击 | 1 / 0 金币。下场开战时，敌方全体失去各自生命上限的 12% / 18% |
| 开幕叠甲 | 免费。下场开战时，前台角色获得各自生命上限 25% / 50% 的护盾 |
| 负重回报 | 免费。下场战斗前台造成和承受的伤害均为原来的 150%，完胜获得 2 / 3 金币 |
| 舍命悬赏 | 3 金币。下场战斗前台 1 号位造成 200% 原伤害，其他前台角色造成 50% 原伤害，完胜获得 6 / 8 金币 |
| 难度削减 | 免费。下一场战斗敌人难度降低 3 / 6 |
| 风险回报 | 4 金币。下一场非奖励战敌人难度提高 10 / 6，完胜获得 1 个简易武装箱和 3 次免费刷新 |
| 战后香槟 | 1 金币。从当前节点起，下一场战斗完胜时获得 5 / 6 金币 |
| 垄断亮相 | 30 金币。立即获得一名五费角色，此后每个正式节点入场再获得一张同名角色 |
| 下个窗口见 | 2 / 1 金币。接下来两次商店刷新各出现上场战斗中的两名随机角色 |
| 阿哈返现 | 仅升格版，1 金币。本节点接下来购买的两张五费角色牌各返 2 金币 |
| 对影成双 | 仅升格版，3 金币。本节点下次购买五费角色时额外获得该角色的一星版 |
| 同类相吸 | 花费 1 / 0 金币，立即刷新商店，保证两格为备战席随机一名可升星角色的一星版 |
| 同费易容 | 花费 5 / 4 金币，将备战席最左侧角色换成三名同费用随机角色 |
| 本心侧写 | 免费。当前生命变为 1，备战席一费角色换实习生投影仪，二至三费换员工投影仪，四至五费换完美投影仪 |
| 商店变绿！ | 1 / 0 金币，立即刷新商店，角色变为二星 |
| 商店变蓝！ | 立即刷新为三费角色，升格版额外获得 1 金币。两版均免费 |
| 商店变紫 | 立即刷新为四费角色，售价 1 / 0 金币 |
| 商店镀金！ | 立即刷新为五费角色，售价 3 / 2 金币 |
| 免费视窗、幸运连环 | 分别增加 2 次、7 / 10 次免费刷新 |
| 优秀新人、王牌新人 | 分别获得一名随机四费、五费角色。售价分别为 4 / 3、5 / 4 金币 |
| 新人报到 | 7 金币，获得两名未拥有且不同的一星四费角色 |
| 明星汇演 | 45 金币，每名五费角色各获得一张 |
| 谒者登场 | 仅升格版，3 金币，随机获得一名四费及以上的幻月游戏或欢愉角色 |
| 摇身一变！、摇身一变！！！ | 免费。前者随机选一名备战席三费角色变为随机四费，后者将一名随机四费变为随机五费 |
| 变身魔术 | 免费。备战席全员变为同星级的随机费用角色 |
| 变身魔法 | 备战席全员变为同星级、费用提高一档的角色，售价 10 / 9 金币 |
| 浅浅小憩、深度睡眠 | 前者恢复 2 / 4 点生命，至多回满。后者当前生命和上限各加 15 |
| 教练热身？！、阿哈亮相 | 前者为阿哈添加幻月游戏羁绊并重算升费。后者按角色奖励规则发放一张阿哈 |
| 肖像速写、完美光影 | 分别增加一次员工投影仪、完美投影仪 |
| 敲敲打打、火与钢 | 前者仅有普通版，获得普通冶金炉。后者获得普通冶金炉和普通拆装扳手 |
| 欢愉武备 | 普通简易武装箱和阿哈·简易武装箱各一个 |
| 阿哈，拆拆捡捡！ | 阿哈·拆装扳手，升格后另获阿哈·冶金炉 |
| 阿哈，敲敲打打！ | 阿哈·冶金炉，升格后另获普通冶金炉 |
| 阿哈，点点关注！ | 阿哈·特权赋予卡，升格后另获阿哈·简易武装箱 |
| 阿哈，机械降神 | 1 金币。备战席最左侧的一名五费角色原位变为同星级阿哈 |
| 阿哈，倍投加注！ | 免费。各取最左侧的一名二星三费、一星四费、一星五费角色，合成一名二星阿哈 |
| 阿哈，华丽变身！ | 免费。用最左侧的三名一星五费或一名二星五费角色，合成一名二星阿哈 |
| 直接毕业！ | 30 金币。获得一名三星七费阿哈 |

商店变绿！的价格、立即刷新和二星效果来自 4.7 S2 图鉴快照 `270e1d4` 中 `shops-regular` 的 `aha-miracle-07`。以下交互待实测。

- 按当前等级发牌后再升星。刷新解除锁店，保留免费刷新次数。第 5 格仍可出现阿哈小道具。星级上限为一星的角色和四、五费阿哈保持一星，七费阿哈可变为二星。
- 二星商品按当前费用的三倍出售给玩家，占三份库存。每格先抽一张，发牌完毕后每个二星货位再扣两张，库存可以暂时为负。锁店保留星级，刷新时未买的二星商品归还三张。购买后沿用同星合成和高星出售规则。
- 满席已有一个同名二星时，可一次买两个二星合成三星。已有两个同名二星时只买一个。返现和赠送按成交货位数计次。

装备补完与哈基维利依据 4.7 S2 图鉴快照 `270e1d4` 中 `shops-regular` 的 `aha-miracle-14`、`aha-miracle-47`。价格、件数和开拓力按图鉴填写，以下交互待实测。

- 装备补完仅从物品栏的普通简易装备中抽取。普通版先等概率抽一件有配方的材料，再从它能合成的不同进阶装备中等概率抽一件，无需第二件材料。升格版从能合成进阶装备的实例对中等概率抽一对，按配方合成，保留靠前的位置。材料不足时保留商品、金币和购买机会。
- 哈基维利要求已启用开拓银轨商店。阿哈在场时立即计入羁绊人数，重复购买时开拓力累加，阿哈仍计一人。阿哈离场后保留额外羁绊和开拓力余额。

开幕雷击与开幕叠甲的价格、目标和比例来自 4.7 S2 图鉴快照 `270e1d4` 中 `shops-regular` 的 `aha-miracle-20`、`aha-miracle-21`。以下交互待实测。

- 首批在场的敌人直接扣除生命，跳过伤害倍率和减伤。后续补位、换波和复活时保持正常入场生命。
- 开场盾按当前前台站位发放，持续到耗尽、角色倒下或战斗结束。与限时盾共存时先消耗限时盾。
- 备战时购买可作用于本场。茶歇和补给保留效果，同种效果百分比相加。奖励战也触发。每次尝试从初始场景重新计算，最终有效战斗结算后清除效果。

负重回报与舍命悬赏的价格、倍率和奖金来自 4.7 S2 图鉴快照 `270e1d4` 中 `shops-regular` 的 `aha-miracle-28`、`aha-miracle-29`。以下交互待实测。

- 备战时用 `front_damage().at(i)` 预览场格倍率。下标从零开始，前台 1 号位空缺时其他位置仍按原编号计算。暂离后换位按新站位生效。
- 倍率在护盾吸收前作用于直接伤害和击破伤害。后台、召唤物和开场事件沿用自身倍率。小队战败扣血仍按节点进度计算。
- 奖励战也结算效果。茶歇和补给保留效果，多份倍率相乘，奖金相加。仅最终有效战斗胜利且进度达到 100% 时，奖金计入 `gold.miracle_gold`。未完胜也消耗效果。

难度削减与风险回报的价格、数值和奖励来自 4.7 S2 图鉴快照 `270e1d4` 中 `shops-regular` 的 `aha-miracle-34`、`aha-miracle-27`。以下时机和叠加规则待实测。

- 用 `enemy_difficulty_delta(kind)` 预览修正。备战时购买可影响本场战斗。普通战、遭遇战和首领战同时结算两种效果，奖励战仅结算难度削减。茶歇和补给保留两种效果。重开、暂离重进、过期回执和无效结果均保留效果。
- 难度修正相加。每次购买风险回报都单独计奖，即使难度增减相抵，胜利且进度达到 100% 仍发放全部奖励。备战席已满时武装箱进入溢出格。未完胜时消耗效果，奖励不顺延。

战后香槟与垄断亮相依据 `shops-regular` 中的 `aha-miracle-26`、`aha-miracle-38`。图鉴确认价格、奖励和触发时机。以下交互沿用现有规则，待实测。

- 战后香槟与愿力共用完胜判定。战斗胜利且实际进度达到 100% 时，奖金计入 `gold.miracle_gold` 和金币合计，利息仍按开战余额计算。`pending_champagne_gold()` 返回待结算奖金。常规奖励关也算战斗，未完胜时同样消耗效果。茶歇和补给保留效果。简化接口 `preview_node`、`settle_node` 没有进度参数，按胜利或常规领奖即完胜处理。实际对局使用路线结算接口。
- 垄断亮相按购买时的实际五费角色等概率抽取一次。`recurring_recruits()` 按购买顺序列出绑定的角色 ID。卖出角色后仍继续发放，多次购买分别生效。若选中五费阿哈，重复获取折算金币，升七费后按同一 ID 发放一星副本。
- 后续发放在节点自动刷新前执行，锁店照常发放。选择投资或补给期间暂不发放，进入下一正式节点时发一次。沿用角色奖励的空池扣减、满席溢出和即时升星规则。

用 `shop_effects()` 读取返现、赠送和阵容刷新的剩余次数，`last_battle_lineup()` 返回最近一场已结算战斗的上阵角色 ID。限次效果依据 `shops-regular` 中的 `aha-miracle-05`、`aha-miracle-59`、`aha-miracle-62`。以下联动暂按这些规则处理，待实测。

- 购买神迹后开始计次。阿哈返现与对影成双受每节点一次的限制，同一节点只能购买其中一种。每张实际买下的五费牌算一次，满席一次买两张可返 4 金币。成交前需付足原价。失败、购买七费阿哈、领取赠品均保留次数。赠送的一星副本沿用奖励规则，可进溢出格并立即升星。战斗、常规奖励关和茶歇结算后清空返现与赠送次数。
- 下个窗口见跨节点保留。战斗和常规奖励关结算时记录阵容，茶歇和补给保留上次记录。每次刷新从最近一场阵容中等概率抽两名不同的可发牌角色，只有一名时发一名，全部不可发时保留次数。锁店跳过自动刷新、三种变色神迹强制换牌时也保留次数。
- 普通手动刷新、未锁店的节点自动刷新、同类相吸均可触发下个窗口见。先为同类相吸预留前两格，再为上场阵容留出至多两格。第 5 格照常判定阿哈商品。幻乐之主的节点升费跳过这些保底角色。

表末四种阿哈专属神迹仅有升格版（`aha-miracle-63` 至 `aha-miracle-66`）。材料按备战席从左到右、再到溢出格的顺序选取，跳过箱典和上阵角色。材料不足时保留商品与金币。多人合成按原星级归还各材料的牌库份数，二星阿哈占三张，三星占九张。新阿哈立即参与后续升星，沿用上阵优先规则。

暂按以下方式处理待实测的交互。华丽变身同时满足两套配方时，选择首名材料更靠左的完整配方。多人合成保留最左材料的位置与实例，装备按材料站位顺序合并。直接毕业按独立奖励发放，保留原有阿哈，满席进入溢出格，库存不足时仍可发放。

角色奖励按购买时的实际费用筛选。五费阿哈参加王牌新人和明星汇演，重复获得折算 5 金币。七费阿哈可由谒者登场抽到。谒者登场同时检查固有羁绊和额外羁绊，符合两种羁绊的角色只计一次。新人报到将上阵区、备战席和溢出格的角色视为已拥有，货架预留的角色仍可入选。

随机奖励暂按候选角色等概率抽取，独立于牌库剩余份数。候选不足时返回 `PurchaseError::InsufficientCandidates`，保留金币、货架和随机源。获得角色时沿用补给规则，空池仍可发放，新增副本扣减库存，满席进溢出格，满足条件立即升星。明星汇演按定义表顺序发放。抽取权重、候选不足和发放顺序待实测。

同类相吸、同费易容、本心侧写依据 `shops-regular` 中的 `aha-miracle-04`、`aha-miracle-10`、`aha-miracle-45`。三者都包含溢出格，跳过箱典。以下交互待实测。没有合适目标时保留金币、商品、生命和随机源。

- 同类相吸按可升星的角色实例等概率抽取。排除已达星级上限、已持有九张、尚未升至七费的阿哈，以及退回旧货架后仍不足两张的角色。前两格各预留一张，其余货位照常刷新，第 5 格可出现角色或阿哈小道具。解除锁店，保留免费刷新次数。
- 同费易容按购买时的实际费用独立等概率抽三次，允许重复和抽回原角色。按一星奖励依次发放，满席进入溢出格，满足条件立即升星。最左角色为七费阿哈时无法购买。
- 本心侧写按角色实例各换一次，保留七费阿哈。只改变当前生命，生命上限和保险状态保持原值。同费易容与本心侧写都按原星级归还角色份数，装备回部品栏，转换不发售卖金币。

两种摇身一变、变身魔术和变身魔法包含溢出格，跳过箱典。保留实例、站位、星级与装备，按当前星级对应的张数归还原角色并扣减新角色。全席变换结束后按站位顺序合成，仍优先保留场上角色。目标星级上限须能容纳原星级。全席变换中缺少目标的角色保持原样，整次无可变换角色时保留金币和商品。

变换的以下细节待实测。随机目标独立于库存，按角色等概率抽取。变身魔术先从有候选的一至五费档中等概率选档，再选不同于原角色的目标。变身魔法保留五费及以上角色。四费和五费阿哈仅在没有本体时可作为一星变换目标，换出后保留幻月之力。七费阿哈不进入一至五费候选。

三种变色神迹先归还未售角色，再按目标费用的剩余份数抽取全部货位。第 5 格也发角色。此次刷新解除锁店，只收神迹售价，保留免费刷新次数。目标费用不受商店等级限制。镀金按实际费用筛选，五费阿哈可出现，七费阿哈排除。若目标费用抽空，剩余货位按商店当前等级的其他费用概率补齐。缺牌补位、七费筛选和解锁行为待实测。

神迹赠送的箱子暂按发奖规则依次进入备战席，满席时进入溢出格。免费刷新暂按本局累加，跨节点保留，购买正价或折扣刷新时优先抵扣一次。节点自动刷新和外部已免单的刷新保留次数。这些交互待实测。

### 开拓银轨与开拓商店

用 `enable_trailblaze_shop` 绑定开拓银轨羁绊和本局固定商品表。每个 `TrailblazeOffer` 指定最低羁绊档位、单价、库存和商品。商店不能刷新，普通商店刷新也保留这份库存。

| 羁绊人数 | 每场战斗结束获得的开拓力 |
| --- | --- |
| 2 | 20 |
| 4 | 45 |
| 6 | 75 |
| 8 | 125 |
| 10 | 225 |

- 战斗胜负均结算，奖励战也计入。补给、茶歇和作废的战斗尝试不发开拓力。用 `trailblaze_shop()` 查看余额 `power()`、累计消费 `spent()` 和打开状态 `is_open()`。
- 调用 `open_trailblaze_shop()` 打开商店，`offers()` 列出已解锁且有库存的商品和原始下标。四档、六档可开放更高档商品，羁绊专属改件最低六档。调用 `close_trailblaze_shop()` 关闭。羁绊失效时自动关闭。
- `buy_trailblaze_offer(index)` 每次购买一件。商店关闭、下标无效、档位不足、售罄或余额不足时返回 `false`，保留余额和库存。成功后按售价累计消费，即使商品本身返还开拓力也按原价记录。
- 一星角色扣牌库份数并自动升星，消耗品进入道具栏，改件进入部品栏。属性加成和列车强化按购买顺序记录在 `upgrades()`，具体战斗效果与强化前置条件留待接入。

依据为 4.7 S2 数据仓库快照 `270e1d4` 的 `data/encyclopedia/trait_details.json`（`traits-006`）与 `shops.json`（`shops-trailblaze`）。图鉴列出 44 种商品，实际货架、售价和数量由调用方提供。暂按当前档位决定可购买范围，降档后保留余额、库存和已购强化，重新达档后恢复购买。满席买角色沿用补给的溢出格规则。降档与满席行为待实测。

### 奇兽花园

开局前调用 `CharacterCatalog::set_garden` 绑定 3、5、7、10 档羁绊。基础池至少三种，五档起加入扩展池。`ChimeraId::index()` 按基础池、扩展池的顺序从零编号。每局通过 `garden()` 查看能量、待招聘次数、当前候选和已入住的奇美拉。

| 羁绊人数 | 每次招聘消耗的能量 | 每轮刷新次数 |
| --- | --- | --- |
| 3 | 4 | 0 |
| 5 | 3 | 1 |
| 7 | 2 | 1 |
| 10 | 2 | 1 |

- 每档首次激活各得一次免费招聘。首次十档还会发放每种奇美拉各一只一星。
- 激活期间，每次进入正式节点先加 1 点能量，够用时自动兑换一次招聘，保留余量。开局已激活时计入 1-1。投资待选、补给和重开均不计入。羁绊失效时暂停招聘，保留进度和候选。
- `open_recruitment` 等概率抽出三个不同选项，重复查看沿用本轮选项。按打开时的档位确定候选池和刷新次数。`refresh_recruitment` 重新抽取，允许与上一组重合。`recruit_chimera` 选择本轮候选并消耗一次招聘机会。
- 角色专属奇美拉同种同星两只自动合成，连续合成至三星。普通奇美拉和多余的三星分别保留。

使用正式服编号时，在 `set_garden` 后调用 `CharacterCatalog::bind_s2_chimeras`，按基础池、扩展池的原顺序传入编号。目录校验数量、唯一性、普通与专属分类。自定义目录未绑定时保留原来的招聘与合成行为。

4.8.0 `TurnBasedGameData@1d1c113d0` 的 GridFightChimeraInfo 511「猫咪神偷」在花园生效期间为全队增加 10%／20%／30% 幸运一击率，另给后台赛飞儿 10／20／40 点基础充能。多只共存时暂按当前住客相加，仍需实战核对。基础充能参与记录倍率和进入首领节点前的金币结算，战后单独保存击杀累计。上场、重开和重新激活时从花园重新读取基础充能。见[整局回归](../../../core/match/tests/character_lineup.rs)。

招聘与合成依据为 4.7 S2 数据仓库 `data/encyclopedia/trait_details.json` 的 `traits-004` 及玩家确认的实现方案。三选一、三星上限、十档发放方式与能量消耗、跨档和重新激活行为按当前方案模拟，仍待实测。具体奇美拉名录与战斗效果后续接入。

#### 奇美拉投影仪与奇巧零食

按 4.7 S2 数据仓库快照 `270e1d4` 的 `data/encyclopedia/items.json`，两件道具都用于已经入住的角色专属奇美拉。用 `CrystalReward::Item` 发放，调用 `use_garden_item(item_id, target)` 时从 `consumables()` 选道具，从 `Garden::residents()` 按种类和星级选目标。成功后消耗选中的一件道具，立即按招聘规则合成，保留当前招聘选项和次数。

| 道具 | 效果 |
| --- | --- |
| 奇美拉投影仪 `ChimeraProjector`（`items-152`） | 保留原目标，新增同种一星。已有一星和二星时，再复制一只会连升到三星。 |
| 奇巧零食 `ChimeraSnack`（`items-153`） | 目标直接升一星。已有一星和二星时，给一星使用后，两只二星合成三星。 |

暂按花园失效时暂停使用、三星可复制且无法继续吃零食处理，这些边界待实测。使用失败时保留道具和花园状态。

### 幻月游戏·愿力

按[愿力等级与奖励](../../game-data/match.md#愿力等级与奖励)和 2026-12-12 玩家批注，调用 `enable_wish` 绑定本局羁绊并提供二级至满级的十份矿内奖励。门槛必须为 3、5、7、9，配置不匹配时返回 `false`，可重新绑定。战斗结束按 3、5、7、9 档分别加 3、10、20、60 点，胜利且实际进度达到 100% 时翻倍。奖励战通过 `MatchSession::finish_battle` 传入胜负和实际进度，便捷接口 `finish_reward_battle` 默认胜利并接收实际进度，原 `finish_reward_node` 对应打满领取。补给、茶歇和未激活时保留进度。跨级按顺序发矿，余量带入下一级，满级停止累计。调用 `wish_progress()` 查看等级和进度。

### 按费用刷新商店

`set_shop_progress(level, experience)` 设置等级与经验。空局面的商店为一级，支持等级 1～11。普通升级由经验结算推进，特殊等级由调用方解锁。概率采用项目快照 `a2fa24d` 的[商店等级与刷新概率](../../game-data/economy-rules.md)，已固化在 `shop.rs`；游戏版本与实测状态见该资料。

- `shop_cost_odds()` 返回当前等级的一至五费概率。仅模拟费用时，将 0～99 的均匀随机数传给 `roll_shop_cost(roll)` 即可得到费用。
- `CardPool::new(catalog)` 从各费用组的角色数量初始化库存。每种角色的初始张数依次为 30、25、18、10、9（同上规则快照）。`pool.character_id(cost, ordinal)` 根据费用与从零开始的档内序号取得角色定义 ID；角色定义 ID 由定义表发放，货位与局内实例共用该 ID。调用方用 `id.index()` 读取对应角色资料。购买同一角色两次时，两个实例共享 `CharacterId`，各自持有独立的 `UnitId`。角色定义 ID 从零开始跨费用档连续分配。同一份配置下角色列表顺序应固定，调整前面费用档的种类数会改变后面角色的 ID。`capacity(id)` 和 `remaining(id)` 分别读取该 ID 的初始总张数和当前库存。`RunState::with_card_pool(layout, pool)` 建立带牌库的局面，`run.card_pool().unwrap().remaining(id)` 查询剩余库存，负数显示为零。`drawable(id)` 查询可新抽取的张数，持有九张或更多时为零，已有货位仍可购买。`RunState::empty` 用于手动构造无牌库局面。
- `set_shop_locked(true)` 保留货架到下一次回合自动刷新，传 `false` 可提前解锁。锁定期间照常买牌。路线每次进入下一个正式节点时调用 `auto_refresh_shop(below)`（使用调用方传入的随机源），若已锁定就解锁并保留全部货位及库存，跳过随机抽取；否则免费刷新。补给待选、投资待选和路线结束均跳过刷新。手动构造的无牌库局面保留货架。手动刷新成功后解锁。
- 手动刷新调用 `buy_shop_refresh(below)`，普通价格为 2 金币（2026-12-10 玩家确认，游戏版本待补）。其他优惠用 `buy_shop_refresh_at(price, below)` 传入优惠价，免费传 0。用 `free_shop_refreshes()` 查看环境、神迹和战斗奖励合计的剩余次数，用 `shop_refresh_price()` 查看普通手刷实付价。余额不足时返回 `PurchaseError::InsufficientCoins`，保留货架、库存、金币及随机源状态。
- `refresh_shop(below)` 先退回所有未买的旧货位，再逐格调用牌库的 `deal`。先按剩余档位的原权重选费用，再按该档各角色的库存张数抽一张。随机函数返回 `0..n` 的均匀整数。七级只剩三费和四费时，两档概率为 80% 和 20%；所有正权重档抽空后剩余货位为空。
- 按本局实际持有的同名一星等价张数判断禁刷，二、三、四星分别计 3、9、27 张。达到 9 张后从新发货位中排除该角色，卖至 9 张以下恢复。已有货位保留。刷新产生的货位只预留库存，刷新前持有 8 张且库存充足时，同次仍可发多张。[经济规则](../../game-data/economy-rules.md)记录三星禁刷，张数与货架边界由玩家于 2026-12-11 确认。
- 一星货位预留一张，二星货位预留三张。买入和升星转移已预留的牌。出售按一、二、三、四星分别退回 1、3、9、27 张，与售价分别计算。`set_offer` 写入角色时统一设为一星。同名一星改写时库存不变，同名二星改写时保留一张预留牌，退回两张。换人或清空货位时归还原角色的全部预留牌，换人时另为新角色预留一张。恢复货架时要保留角色星级和阿哈商品信息。`offers()` 仅列角色编号，阿哈商品显示为 `None`，逐格用 `set_offer` 回写会把[二星角色](environment.md#人才下沉的二星货架)降为一星并清空阿哈商品。手动插入或移除角色按实例星级扣减或归还。每个角色的内部有符号库存、货位张数和持有张数之和保持初始总量。例如五费角色持有十张、货架零张时，内部库存为 −1，初始总量为 9。
- 单独使用牌库时，`deal(&weights, below)` 发牌，`return_copies(id, count)` 归还已取出的牌。牌库登记顺序固定时，相同初始库存及随机输入能重现相同结果。

### 商店经验

`buy_shop_xp()` 按基础价 4 金币购买 4 点经验。`buy_shop_xp_at(price)` 接受调用方算好的本次成交价，例如半价传 2，免费传 0。两者返回升级后的等级和当前级经验。一次性优惠可由调用方在购买成功后消耗。

回合奖励等直接调用 `add_shop_xp(amount)`。每次达到升级门槛时扣除该级所需经验，余数继续计入新等级，可以一次跨多级。货架保留到下次刷新。普通经验升至 10 级封顶，本库在封顶时将经验归零；10、11 级购买经验会返回 `AtLevelCap`。余额不足时返回 `InsufficientCoins`。

基础价和经验量按 2026-12-10 玩家说明，升级门槛采用上述商店规则快照，适用游戏版本待补。

### 节点金币与火热连胜

`run.preview_node(event, opening_coins)` 预览收益，`run.settle_node(event, opening_coins)` 在正式完成节点时一次性入账金币与商店经验。两者都返回 `NodeSettlement`，其中 `gold` 包含金币明细和结算后的连胜数，`shop_xp` 是该节点发放的经验。利息取开战余额。

普通战斗、遭遇和首领使用 `CompletedNode::Battle(NodeResult::Win)` 或 `Loss`，常规奖励关使用 `CompletedNode::Reward(route.current())`。以上均发 2 点经验，并按商店已有规则升级和结转。补给使用 `Supply`，金币与经验均为 0。调用方确定幕后茶歇替代奖励战后，在 1-8、2-6 或 3-6 备战时调用 `MatchSession::claim_tea_break` 或 `RouteProgress::claim_tea_break`。每局限一次，成功按顺序收下本关晶矿并推进，失败保留掉落列表。领取奖励使用 `TeaBreak`，按领取时的金币余额计息，照发该关基础金币和连胜金币，经验为 0。见 4.7 资料快照 `a2fa24d` 的[玩家观察记录](../../game-data/match-observations.md)。

4.7 标准博弈中，`1-1` 基础奖励 3 金币，`1-2` 为 4，其余正式节点为 5。每 10 个开战前金币产生 1 利息，上限 5。三个补给位（`1-5`、`2-3`、`3-3`）的基础收入和利息均为 0。依据为 2026-12-10 玩家确认、[4.7 晶矿与节点奖励表](https://github.com/Sakura-Ex/Hyacimicon-data/blob/130d4c6f5c722440cf9bd061d307d8a134fe13eb/currency-wars-crystal-rewards.md)和[较早的结算记录](../../game-data/match.md)。入场收益与经验分别计算。

普通战斗、遭遇和首领胜利加一连胜，失败清零。奖励节点保持连胜并按原连胜领奖；补给位保持连胜且金币收入为零。以结算后的连胜数确定金币：0 连胜得 0，1 连胜得 1，2～4 连胜得 2，5 连胜起得 3。已解锁「理赔业务」时 0 连胜得 1，「神奇动物」使 6 连胜起得 4。通过 `set_streak_bonuses` 传入已确认的解锁状态，默认两项均关闭。档位依据为资料快照 `a2fa24d` 的[金币、经验与掉落](../../game-data/match.md#金币经验与掉落)。

### 运营操作微基准

在仓库根目录运行 `cargo bench -p run-core --bench operations --locked --offline`。基准使用单线程、优化构建和可复现的随机种子。合成局面含 60 种角色、5 个货位、13 个上阵格和 9 个备战格。抽尽档位的样例用一个三星角色占完五费档的 9 张牌。

每项预热 5 批，再计时 51 批，每批 256 个独立局面。表中的分位数取自各批的平均每步耗时，单位为微秒。局面克隆和销毁在计时区间外，操作本身引起的分配、随机抽取与状态写入均在区间内。混合场景按第一阶段的 8 个正式节点连续执行刷新、买牌和结算，共 24 步，计时包含途中的投资与补给阶段推进。

2026-12-11 本机参考值（Windows，Intel Core i9-14900K，rustc 1.100.0）。

| 操作 | P10 | 中位数 | P90 |
| --- | ---: | ---: | ---: |
| 普通购买 | 0.039 | 0.041 | 0.055 |
| 满席买两张升二星 | 0.055 | 0.056 | 0.057 |
| 满席连升三星并合成装备 | 0.131 | 0.134 | 0.145 |
| 刷新五个货位 | 0.106 | 0.108 | 0.111 |
| 五费抽尽时刷新 | 0.106 | 0.108 | 0.119 |
| 卖无装备一星 | 0.007 | 0.007 | 0.008 |
| 卖三件装备的三星角色并还牌 | 0.039 | 0.040 | 0.052 |
| 普通战斗结算、推进并刷新 | 0.115 | 0.117 | 0.119 |
| 结算、升级并刷新商店 | 0.120 | 0.122 | 0.125 |
| 第一阶段混合操作（每步） | 0.094 | 0.097 | 0.115 |

混合场景的中位吞吐约为每秒 1034 万步。这里计量内存中的运营操作，完整训练还需计入策略推理、战斗模拟和样本处理。
