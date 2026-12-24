# 前 31 名角色的增益、减益与事件顺序审计

代码版本为 `4f6ccf76`。按[角色进度](characters.md)的图鉴顺序核对本体、货币战争覆盖和测试。表中角色名链接到对应测试，另列实现入口。静读项是需要构造的反例，复现项记录模拟器的实际行为。游戏规则尚待核实的部分单独注明。

## 后续修复

最近一次[插入时序核对](#47-插入时序核对)记录了按 4.7 配置更新的行为、可重复的反例和仍需实测的假设。

下文保留审计时的复现结果。009 雪衣在[持续追击复查](design.md#持续监听)中等待可选目标，六魂满额回填后可继续追击。018 货币战争前台刃已接入[持续追击监听](design.md#持续监听)，覆盖多重限制、解控时没有可选敌人和解控后没有再次受击的情况。021 黄泉在返渡时清除切阶段目标的旧层数，待分配的集真赤在恢复选敌后补发一次。024 本体镜流在[转魄条件复查](design.md#持续监听)后于第二次战技的同一行动值获得强化行动。029 罗刹已改为[按来源撤销状态](design.md#按来源撤销状态)，覆盖受限队友身上存在另一来源的同名结界。后续批次对 11 名角色的修改和回归见[转阶段与持续条件复查](#转阶段与持续条件复查)。其余观察项仍按下文核对。

## 优先处理顺序

1. 先查刃的追击丢失和罗刹的结界残留。这两例在限制解除后仍可观察到。前者应验证同一次满充能只追击一次，后者应验证只移除对应来源的结界。
2. 用同一个两阶段敌人分别验证雪衣、镜流和黄泉。先确定转阶段后何时可以选敌，再由角色复查未兑现的条件。直接再次派发波次开始事件会给开波效果多一次触发机会。
3. 核对符玄复活、乱破解控和银狼跨波的规则，补齐对照后再决定是否改动。饮月的负数猜测未复现。

## 事件顺序与状态归属

- [监听登记](../../../core/battle/src/engine/listeners.rs)和[事件派发](../../../core/battle/src/engine/effects/events.rs)按时点查找监听。普通触发保留声明顺序，嵌套事件独立遍历。核对某次回调读到的层数时，先查该事件上的到期计时，再看此前的监听是否已写入新值。
- 独立行动条单位在入场时登记所需回调。星槎读取修正后、护盾吸收前的伤害。角色确实死亡后，先完成死亡监听和护盾清理，再由货币战争倒计时处理复活与扣时，随后派发 Revive。能阻止进入不可战斗的效果在此之前结算。[组合回归](../../../core/battle/tests/currency_wars/starskiff.rs)覆盖一次致命伤害的累计、扣时与复活次数。
- [状态移除](../../../core/battle/src/engine/effects/status.rs)通常沿用[目标选择](../../../core/battle/src/engine/operations/targets.rs)。AllAllies 可能跳过暂时不可选的队友。ParticipantRoster 遍历参战名单，DefeatedSelf 指向本次死亡的自身。撤销来源效果时要核对原持有者、来源和实例，保留其他来源的同名效果。
- [行动请求](../../../core/battle/src/engine/session/requests.rs)需要分别检查入队、出队和重新满足条件三个时点。优先检查角色能否从当前层数恢复动作。全局重试可能重放已消费的行动。
- [敌方阶段切换](../../../core/battle/src/engine/state/field.rs)与换波、增援有不同的通知。需要逐项区分目标身上的状态、角色自身计数、等待分配的资源和排队中的行动。

## 九组临时场景

使用下表所链接的测试夹具，分别改变生命值、控制、复活或换波条件。临时场景用于读取状态，未加入常规测试。以下行动值记作 AV。

### 控制与清理

- **018 刃**。货币战争前台 120502，开启 b3，初始充能 4、生命 800。速度 500 的敌人在 AV 20、40、60、80 群攻。首次行动结束时限制刃，队友在敌人下一回合开始时解除。至 AV 85 已无控制，整场仅敌人行动 4 次，充能 5，对敌伤害 0。无控制时共 5 次行动，剩 3 点充能，伤害约 4095。检查请求失效后满层分支能否重新进入。
- **029 罗刹**。一魂秘技开场，生命 6000，复活一次恢复 80%。敌人先限制生命 5000 的队友再群攻 6100，回合末解除限制。罗刹复活后生命 8000，自身结界已清，队友仍有 `luocha.field`。未受限对照中两人均无结界，对照队友初始生命也更高。建议固定生命值并分别验证受限期间与解除之后的清理。
- **025 符玄**。秘技、b1、生命 1，敌人对最低生命目标造成 20000 伤害，玩法提供一次满血复活并扣 10 AV。复活后自身生命 1060，仍有 `fu_xuan_matrix` 与 `fu_xuan.knowledge`，队友生命 1000 且两项均无。需要区分死亡时未撤销与复活时重新施加，再核对重新开阵的判定。
- **026 乱破**。四魂、能量 140，首次行动结束时限制生命 1 的队友。第 4 次行动后乱破速度已回到 100，队友仍有 `rappa.speed`，速度 1.12，对照为 1。此时队友仍受限，需继续推进至解除后再判断残留时间。

### 转阶段与换波

前三例均为单敌人，下一阶段生命上限 12345。

- **009 雪衣**。货币战争 121402，恶报 7，队友出手，观察至 AV 65。敌人初始生命 1 时进入新阶段，生命仍为 12345，共 1 次行动，恶报 8。初始生命 100000 时共 2 次行动，恶报归零。检查可选敌人恢复后是否像 WaveStart 和 EnemyReinforced 一样复查追加条件。此结果限于玩法版本。
- **024 镜流**。本体连续两次战技，敌人初始生命 1800 或 2500，第二次战技触发转阶段。下次决策已到 AV 300，朔望 2，强化状态关闭。现有非致死场景在 AV 200 即获得强化行动，朔望 3。检查强化状态进入与选敌的依赖关系。
- **021 黄泉**。1308 开启 b1，使用满资源夹具，敌人生命 1。转阶段后残梦 3，目标集真赤 6，另有 `acheron.pending_knots` 3。核对 EnemyPhaseChanged 的同步与后续分配时点，继续至下一次增援检查是否重复入账。
- **028 银狼 LV.999**。二魂、积分 119，开战挂一个自身 TurnEnd 到期的 1 次计时增益。终结技接普攻后剩 2 次。改为三波单敌人，前两波生命各 0.01，再接两次普攻，剩 3 次。两组均在 AV 0 观察，行动数不同。需要逐次记录恢复行动、延长增益和回合结束次数，确认跨波补偿规则。

### 未复现的猜测

- **007 丹恒·饮月**。队友在 AV 50 消耗 5 点，行动结束时使饮月在追加入队后阵亡并立即复活。事件依次为 `spent=5 → 死亡 → 复活至 1000 → spent=0`，最终能量 5。[数值写入](../../../core/battle/src/engine/effects/values.rs)通过 SelfUnit 选择目标时跳过已死亡单位。未观察到重复扣减，复活后仍执行原追加的规则可另行核对。

## 逐角色检查表

| 测试 | 实现 | 证据 | 核对内容 |
| --- | --- | --- | --- |
| [001 星神★阿哈](../../../core/battle/tests/currency_wars/aha.rs) | [本体](../../../core/battle/src/characters/elation/aha.rs) · [玩法](../../../core/battle/src/currency_wars/characters/elation/aha.rs) | 静读 | 占位者死亡后清空归属，已有占位仍在。复活后再触发一次，核对新增占位归属和上限。 |
| [002 翡翠](../../../core/battle/tests/currency_wars/jade.rs) | [本体](../../../core/battle/src/characters/erudition/jade.rs) · [玩法](../../../core/battle/src/currency_wars/characters/erudition/jade_back.rs) | 静读 | 契约第 3 次计时结束时按全队选取对象。让原承契者暂时离场，改签再回场，检查是否同时享受两份效果。 |
| [003 阿格莱雅](../../../core/battle/tests/currency_wars/aglaea.rs) | [本体](../../../core/battle/src/characters/remembrance/aglaea/runtime.rs) · [玩法](../../../core/battle/src/currency_wars/characters/remembrance/aglaea.rs) | 静读 | 额外标记由独立状态记录。带标记转阶段再攻击，核对标记和普通减益是否按同一规则保留。倒计时重置另测。 |
| [004 不死途](../../../core/battle/tests/currency_wars/ashveil.rs) | [本体](../../../core/battle/src/characters/hunt/ashveil.rs) · [玩法](../../../core/battle/src/currency_wars/characters/hunt/ashveil_back.rs) | 静读 | 诱饵转移通过全敌方选择目标。旧目标暂时不可选，转移后再恢复，检查两个目标能否同时触发诱饵。 |
| [005 卡芙卡](../../../core/battle/tests/currency_wars/kafka.rs) | [本体](../../../core/battle/src/characters/nihility/kafka.rs) · [玩法](../../../core/battle/src/currency_wars/characters/nihility/kafka.rs) | 静读 | 来源阵亡后队伍加成到期，复活时重新选取前排。让一名队友错过重挂再回场，检查其加成。 |
| [006 克拉拉](../../../core/battle/tests/currency_wars/clara.rs) | [本体](../../../core/battle/src/characters/destruction/clara.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/clara_back.rs) | 静读 | 前台按 AttackCompleted，后台按 AfterFrontTargetAttacked 结算。群攻首个受击者死亡时比较计数与反击入队时点。 |
| [007 丹恒·饮月](../../../core/battle/tests/currency_wars/imbibitor_lunae.rs) | [本体](../../../core/battle/src/characters/destruction/imbibitor_lunae.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/imbibitor_lunae.rs) | 排查 | 复活前已入队的追加仍执行。计数归零，未见负数。见下文。 |
| [008 丹恒·腾荒](../../../core/battle/tests/currency_wars/permansor_terrae.rs) | [玩法](../../../core/battle/src/currency_wars/characters/preservation/permansor_terrae.rs) | 静读 | 切换战友时检查旧战友处于不可选状态的情况，恢复后核对增益和龙灵实际保护的对象。 |
| [009 雪衣](../../../core/battle/tests/currency_wars/xueyi.rs) | [本体](../../../core/battle/src/characters/destruction/xueyi/karma.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/xueyi.rs) | 复现 | 货币战争中击杀触发转阶段，满层恶报没有立即触发追加。 |
| [010 白厄](../../../core/battle/tests/currency_wars/phainon.rs) | [本体](../../../core/battle/src/characters/destruction/phainon/khaslana.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/phainon/khaslana.rs) | 静读 | 六魂前后台分别在 DamageResolved 和 Hit 累加。把非命中伤害混入同一行动，比较累加范围。 |
| [011 帕姆王](../../../core/battle/tests/currency_wars/pom_pom.rs) | [玩法](../../../core/battle/src/currency_wars/characters/pam.rs) | 静读 | 终结技第 11 击后的真伤快照与清零之间插入缇宝的量子附伤，检查这笔伤害是否进入任一轮统计。 |
| [012 寒鸦](../../../core/battle/tests/currency_wars/hanya.rs) | [本体](../../../core/battle/src/characters/harmony/hanya.rs) · [玩法](../../../core/battle/src/currency_wars/characters/harmony/hanya.rs) | 静读 | 承负触发奇数次时重新施加，比较本体和后台下一次回点的计数起点。 |
| [013 缇宝](../../../core/battle/tests/currency_wars/tribbie.rs) | [本体](../../../core/battle/src/characters/harmony/tribbie.rs) · [玩法](../../../core/battle/src/currency_wars/characters/harmony/tribbie.rs) | 静读 | 友方终结技触发次数受限。缇宝在自己下次开大前死亡并复活，检查同一队友能否再次触发。 |
| [014 风堇](../../../core/battle/tests/currency_wars/hyacine.rs) | [本体](../../../core/battle/src/characters/remembrance/hyacine.rs) · [玩法](../../../core/battle/src/currency_wars/characters/remembrance/hyacine.rs) | 静读 | 群体失血逐人触发治疗。互换队伍顺序，比较后受击者的治疗溢出和实际损失。 |
| [015 千冶·刃](../../../core/battle/tests/currency_wars/blade_sp.rs) | [本体](../../../core/battle/src/characters/nihility/blade_sp.rs) · [玩法](../../../core/battle/src/currency_wars/characters/nihility/blade_sp.rs) | 静读 | 首段攒满 9 层，后续段在追加出队前结束领域。检查追加执行时是否仍具备条件。 |
| [016 砂金·戏浪](../../../core/battle/tests/currency_wars/aventurine_sp.rs) | [本体](../../../core/battle/src/characters/elation/aventurine_sp/rules.rs) · [玩法](../../../core/battle/src/currency_wars/characters/elation/aventurine_sp.rs) | 静读 | 同一行动兼具追击和直接行动标记时，核对追击组结束与 ActionEnd 是否重复结算旧梦。 |
| [017 希露瓦](../../../core/battle/tests/currency_wars/serval.rs) | [本体](../../../core/battle/src/characters/erudition/serval.rs) · [玩法](../../../core/battle/src/currency_wars/characters/erudition/serval.rs) | 静读 | 延长触电后引爆并击杀末个目标，检查天赋附伤与二魂回能的先后。 |
| [018 刃](../../../core/battle/tests/currency_wars/blade_lineup.rs) | [本体](../../../core/battle/src/characters/destruction/blade.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/blade.rs) | 复现 | 追加在受控期间未执行，解控后连续受击仍停在满充能。 |
| [019 藿藿](../../../core/battle/tests/currency_wars/huohuo.rs) | [本体](../../../core/battle/src/characters/abundance/huohuo.rs) · [玩法](../../../core/battle/src/currency_wars/characters/abundance/huohuo/talents.rs) | 静读 | 后台符咒在 HpLost 处理，二魂在进入不可战斗前介入。多人濒死时核对群疗、保命和消耗次数。 |
| [020 砂金](../../../core/battle/tests/currency_wars/aventurine.rs) | [本体](../../../core/battle/src/characters/preservation/aventurine.rs) · [玩法](../../../core/battle/src/currency_wars/characters/preservation/aventurine.rs) | 静读 | 受击前记录护盾。让第一段破盾、段间重新套盾，检查第二段盲注依据哪个快照。 |
| [021 黄泉](../../../core/battle/tests/currency_wars/acheron.rs) | [本体](../../../core/battle/src/characters/nihility/acheron/resources.rs) · [玩法](../../../core/battle/src/currency_wars/characters/nihility/acheron.rs) | 复现 | 转阶段后目标有 6 层集真赤，另有 3 层待分配。分配时点待核实。 |
| [022 昔涟](../../../core/battle/tests/currency_wars/cyrene.rs) | [本体](../../../core/battle/src/characters/remembrance/cyrene.rs) · [玩法](../../../core/battle/src/currency_wars/characters/remembrance/cyrene.rs) | 静读 | 忆灵第二次行动需要可选敌人。行动与转阶段重叠时，检查新目标出现后能否继续释放。 |
| [023 姬子·启行](../../../core/battle/tests/currency_wars/himeko_nova.rs) | [本体](../../../core/battle/src/characters/erudition/himeko_departure.rs) · [玩法](../../../core/battle/src/currency_wars/characters/erudition/himeko_departure.rs) | 静读 | 首次支援前本体已挂加成，玩法暴伤在 other_effects 中施加。比较首击与次击实际暴伤。 |
| [024 镜流](../../../core/battle/tests/currency_wars/jingliu.rs) | [本体](../../../core/battle/src/characters/destruction/jingliu.rs) · [玩法](../../../core/battle/src/currency_wars/characters/destruction/jingliu.rs) | 复现 | 第二次战技触发转阶段，朔望达到 2 层仍未进入强化状态。 |
| [025 符玄](../../../core/battle/tests/currency_wars/fu_xuan.rs) | [本体](../../../core/battle/src/characters/preservation/fu_xuan.rs) · [玩法](../../../core/battle/src/currency_wars/characters/preservation/fu_xuan.rs) | 复现 | 阵亡后即时复活，符玄自身保留穷观阵及生命加成，队友已清除。 |
| [026 乱破](../../../core/battle/tests/currency_wars/rappa.rs) | [本体](../../../core/battle/src/characters/erudition/rappa.rs) · [玩法](../../../core/battle/src/currency_wars/characters/erudition/rappa.rs) | 复现 | 强化结束时受限队友仍保留速度加成。观测截止时其限制仍在。 |
| [027 爻光](../../../core/battle/tests/currency_wars/yao_guang.rs) | [本体](../../../core/battle/src/characters/elation/yao_guang.rs) · [玩法](../../../core/battle/src/currency_wars/characters/elation/yao_guang.rs) | 静读 | 付费攻击多段间重新选敌，让目标存活但不可选，检查后段的目标和消耗。 |
| [028 银狼 LV.999](../../../core/battle/tests/currency_wars/silver_wolf_999.rs) | [本体](../../../core/battle/src/characters/elation/silver_wolf_999/runtime.rs) · [玩法](../../../core/battle/src/currency_wars/characters/elation/silver_wolf_999.rs) | 复现 | 额外行动跨波时，同一个回合末计时增益比对照多剩 1 次。需确认跨波时钟。 |
| [029 罗刹](../../../core/battle/tests/currency_wars/luocha.rs) | [本体](../../../core/battle/src/characters/abundance/luocha.rs) · [玩法](../../../core/battle/src/currency_wars/characters/abundance/luocha.rs) | 复现 | 罗刹阵亡后结界消失，曾受限的队友解控后仍保留结界效果。 |
| [030 椒丘](../../../core/battle/tests/currency_wars/jiaoqiu.rs) | [本体](../../../core/battle/src/characters/nihility/jiaoqiu.rs) · [玩法](../../../core/battle/src/currency_wars/characters/nihility/jiaoqiu.rs) | 静读 | 领域光环覆盖存活敌人，最高烬煨层数统计依赖可选敌人。令最高层目标暂时不可选，核对伤害取值。 |
| [031 飞霄](../../../core/battle/tests/currency_wars/feixiao.rs) | [本体](../../../core/battle/src/characters/hunt/feixiao/ultimate.rs) · [玩法](../../../core/battle/src/currency_wars/characters/hunt/feixiao.rs) | 静读 | 主目标在连击中途死亡时，核对当段扩散、后续段、终结一击，以及 ActionEnd 能否使功勋从 19 到 20。 |

## 转阶段与持续条件复查

以下补测沿用本表的图鉴编号。原表保留第一次审计的观察结果。

### 临时状态和来源撤销

- 020 砂金。赢家通吃的分组只作用于本轮攻击。阶段切换保留普通状态时，原先的分组也会保留，导致下一次兑奖重复命中。攻击结束按来源撤销分组。用四敌、种子 9 和 19 检查下一次兑奖的伤害及原目标的分组标记。
- 025 符玄。本体和玩法前台在阵主死亡时通过死亡事件目标清零生命加成记录和剩余回合，撤销自身及所有队友的阵、鉴知和附属状态。死亡后立即复活只恢复常驻减伤，重新开阵才有生命加成。
- 026 乱破。四魂加速随最后一次强化普攻结束而撤销，受限队友也同步失去加速。玩法后台的常驻强化保持独立。

### 002 翡翠

本体按每个新敌人的入场事件发一张当票。首领清状态转阶段并同时补入一名小怪时，只给新敌人增加一次当票。本体与后台都在实际发动追击时扣 8 点充能。后台在收债人攻击完成后受限、请求取消时仍保留 8 点，解除限制后可以继续追击。积攒 17 点时连续发动两次并保留 1 点。

### 012 寒鸦

4.7 快照 `dfdfe3337` 中，`Avatar_Hanya_00_Ability` 与 `BattleEvent_GridFight_S2_Hanya_00_Ability` 的 `OnListenAfterSkillUse` 检查本招主、副目标交集，双方的 `AliveOnly` 均为假。普通命中名单会漏掉弹射候选，重新选敌会漏掉已经零血、尚未进入下一阶段的敌人。

`BeforeAttackHit` 保留首段前的增伤。`ActionTargetResolved` 在同一施放的直接攻击全部结束后，按首次预告顺序逐目标结算一次。它保留等待转阶段的实例，排除已经退场的敌人，实际击杀仍由击杀行迹处理。承负附伤只打仍然存活的原目标。转阶段清状态也清除该印的剩余额度，后续击杀不再凭旧额度回点。覆盖跨阶段回点、最后一次耗尽、多个攻击实例、后台附伤与后续击杀。

### 007 丹恒·饮月、015 千冶·刃和 018 刃

- 饮月超限追击保留战技点支付和开波时的请求顺序。持续监听在限制解除时复查累计消耗。一次支付 10 点，解控后连续追击两次，各扣 5 点。
- 千冶·刃的本体与玩法前台需要结界生效且生命高于 1，后台单独读取常驻结界的充能。三处共用 9 点、二魂起 7 点的消耗。用前台攻击打入下一阶段及后台解控覆盖这两条路径，保留追击自身贡献的一点充能。
- 后台刃共用前台满充能监听。开波等事件保留免费终结技、低血回复、追击的先后次序。队友耗血使其满充能时若受限，行动结束解控后即可追击。

### 020 砂金与 022 昔涟

- 砂金的 7 点盲注与赢家通吃独立排队。后者优先扣 10 点筹码，再使用中奖次数。前后台以 11 点筹码加一次中奖开局，解控后分别检查第一次和第二次实际兑奖，最终剩 1 点筹码。
- 昔涟的魔灵完成第二次行动时，唯一目标可能已进入转阶段流程。开波攻击仍先入队，记录释放在敌人可选后补上。进度和记录保留至实际施放，包含先执行的开波攻击，释放自身的伤害不计入下一轮。分别覆盖转阶段保留和清除状态。此处的插入顺序按现有事件与 4.7 的 `Avatar_GridFight_S2_Cyrene_00_Ability` 推定，待实机核对。

### 019 藿藿与 025 符玄的后台救援

4.7 的 `BattleEvent_GridFight_S2_Huohuo_00_Ability` 和 `BattleEvent_GridFight_S2_FuXuan_00_Ability` 都用 `ByHaveEnemyAlive`，并包含暂不可选的存活敌人。普通攻击追击继续要求可选敌人。两项救援都检查前台阵容角色，排除忆灵与独立战斗事件。当前战斗状态尚未单列原始配置中的 `DisableHealHP` 禁疗标记。

- 藿藿在前台有人生命至多 30% 时扣一张护灵符，按已损生命群疗，受限但仍在前台的角色也参与检查和治疗。致命伤即时锁血。群疗在完整动作结束后复查低血条件。主动耗血和转阶段由持续监听补查。
- 符玄在可选前台角色生命低于 40% 时，按生命比例从低到高申请回天。插入时复核绑定的患者，失效时重新申请。治疗时消耗回天点，行动次数保持不变。用 40%、39%、可选性恢复和解除控制覆盖边界。

### 029 罗刹的结界

复测急救时发现敌方前排攻击也能触发后台结界。复现中我方前台从 4900 被错误抬到 5101.6，越过急救线，受伤的攻击者还会获得治疗。4.7 的 `BattleEvent_GridFight_S2_Luocha_00_Ability` 在 `HealHPArea` 里把攻击后治疗授予己方前台。修正后先检查攻击者属于己方，再按形态检查阵位。对照覆盖受伤敌人攻击和己方群攻。

### 029 罗刹的急救

4.7 本体和 S2 都以损血启动检查，沿用原有开启条件。S2 前台的 `Luocha_TryEmergency` 和 `Luocha_ContinueEmergency` 以及后台的 `Luocha_TryFirstAidScan` 区分首次锁定与后续重选。技能描述见[货币战争图鉴](https://wiki.biligame.com/sr/货币战争/罗刹)。

- 本体采用冷却，S2 采用急救次数。开场已有残血时保留次数。群攻按阵位从左到右、弹射按实际落点登记候选。选人参照[游民星空的本体攻略](https://www.gamersky.com/handbook/202306/1612061.shtml)。本项目将这一顺序用于 S2 连续治疗和解控补发，仍待实机核对。生命上限均为 10000 时，先受伤的甲剩 4900、乙剩 4100，解控后先救甲。
- 多段攻击中先到半血再损失 100，若行动结束监听回复 200，最终 5100，保留次数和冷却。若甲、乙依次受伤，甲被直接设为 51% 后再损血至 41%，先救一直符合条件的乙。直接设血不触发治疗事件。
- 冷却生效、次数用完、患者恢复或罗刹阵亡时清除复查状态。其他治疗抢先将全队抬过半血时跳过急救并保留次数。急救共用插入队列，仍然只执行效果，保留行动次数和战技点。
- 解除限制后的具体补发时点按本项目结算边界处理，仍待实机确认。引擎沿用同一行动值的结算计数，测试覆盖直接效果、两类追击和急救的超限诊断。

急救的保留条件与出手条件分开判断。前台仍有存活的低血角色或忆灵时，短暂不可选也保留本次检查，可选后再治疗。罗刹本人阵亡时，队列只移除他发起的旧急救。测试在同一次攻击内先使甲损血，再击倒罗刹并复活，最后使乙损血。复活后获得的一次急救锁定乙，阵亡前已排队的普通追击照常执行。

### 暂时不可选的单位

- 002 翡翠。4.7 的 `Avatar_Jade_00_Ability` 在 `OnEnterBattle` 对 `AllEnemyWithUnSelectable` 发放契约，后续按角色创建事件处理。首次入场就不可选的敌人也计一张当票，后续补位只处理新入场者。
- 015 千冶·刃。结界自然结束或保命提前结束时，按自己的来源撤销全队增伤和一魂减抗。分别确认两个状态在开大后存在，结界关闭后从受限队友和受限敌人身上消失。
- 025 符玄。阵主死亡时仍从全队撤销减伤，复活后对所有在场队友恢复常驻减伤，覆盖暂不可选的角色与忆灵。验证受限队友解控后遭到 100 点基础伤害时实际损失 82 点。阵与鉴知保持关闭。开阵同样覆盖仍在场但暂不可选的单位，包括阵主本人。测试在战技施放时限制阵主被选中，四次普攻后计时归零，队友生命上限从 1060 恢复至 1000。

`TargetArea::AllIncludingUnselectable` 明确用于这类按入场实例、持续光环处理的效果。排除界外和已退场者，主动攻击的选敌规则保持原状。

### 混编结算顺序

[阵容组合测试](../../../core/battle/tests/currency_wars/lineup.rs)固定两组会改变后续战斗结果的时点。

- 藿藿与刃。4.7 后台藿藿的 `OnListenHPChange` 和 `OnListenAfterAction` 都会尝试扫描患者。队友最后一个行动结束监听治疗刃，经由刃转成耗血，若生命刚好降至 30%，当前动作结算后就消耗护灵符。符的治疗也沿用刃的耗血转换规则。首次复查先于下一自然回合，可能改变后续追击顺序。
- 寒鸦与帕姆王。4.7 的 `BattleEvent_GridFight_Origin_100502_00_Ability` 中，帕姆王终结技先取记录快照，再在 `DamagePerformFinish` 后清零记录。寒鸦在 `OnListenAfterSkillUse` 结算承负，附伤应计入新一轮。旧实现在快照和清零之间发出附伤，导致这笔伤害两轮都没记入。测试中附伤为 320 × 1.3，下一轮记录 124.8。

两处按快照和现有调度顺序实现，尚无逐帧实机对照。

### 急救的两次检查

- 全队恢复到半血以上时，罗刹结束本次检查并取消尚未出手的急救。治疗事件内立即撤销旧请求，调度边界继续补查。若排在前面的普通追击或紧随行动结束的转阶段监听再次打伤队员，新急救按本次损血顺序锁定。测试中先救起甲，随后追击依次攻击乙、甲，最终甲为 4900，乙从 4100 回复至 4906。
- 本体冷却归零和后台自动战技结束时，暂不可选的低血前台队友也能开启检查。测试让同一位患者在罗刹的回合结束后恢复可选，本体和后台分别治疗 806 和 406.4。

### 连续转阶段与入场顺序

- 012 寒鸦。阶段恢复时若更早的监听立即打空新生命条，仍按本人的承负实例判断是否清除额度。击杀行迹也核对印记，避免清印后沿用旧额度。对照覆盖监听先后顺序、清印或保留、继续转阶段或真正击杀的八种组合。
- 002 翡翠。本体监听 `EnemyEntered`，取消敌人身上的 `jade.seen` 记录。即使开波和阶段回调连续击杀同一敌人，三人入场仍得三张当票。两波同名的三人各发一次，共六张。契约结束按翡翠来源撤销收债人，即使到期时暂不可选，恢复后速度也从 31 回到 1。

### 018 后台刃的免费终结技

4.7 的 `BattleEvent_GridFight_S2_Ren_00_Ability` 在回满后以 `Character_ChainSkill` 插入终结技，追击走 `AvatarInsertAttackSelf`。保留模拟器中终结技先于普通追击的顺序。目标重新可选时，两个请求都从当前资源复查。对照交换恢复可选与镜像耗血的监听顺序，终结技都按 750 点失血结算，追击消耗的 100 点留给下一次。终结技权限在入队前或出队前被禁用时，恢复权限后再免费施放。

## 4.7 插入时序核对

本轮基线为 `fa585815`。对照 `TurnBasedGameData@dfdfe3337` 的 4.7 配置。优先级名称和所属队列查 `Config/GlobalConfig/PriorityConfig.json`，施放目标、触发条件、控制限制和效果顺序查 `Config/ConfigAbility` 下本体、GridFight 前台和 S2 后台各自的能力。公开资料仅辅助核对可见行为，例如[镜流转魄后的行动提前](https://hsr.keqingmains.com/e/jingliu/)和[藿藿的后台技能](https://wiki.biligame.com/sr/货币战争/藿藿)。这些资料无法确认同一帧的内部队列顺序。

### 角色行为和数值变化

下列数值使用测试中的合成面板。测试覆盖模拟器行为。实机待核对项见本节末尾。

| 角色与测试 | 此前的问题 | 当前结果 |
| --- | --- | --- |
| [罗刹](../../../core/battle/tests/currency_wars/luocha.rs) | 急救和先到的敌方追击按登记顺序出手。本体白花叠满时在获得层数的回调里直接开结界。 | 急救在当前完整动作结束后优先于默认敌方追击。乙被救后再受追击，剩 706 生命。把追击改成与急救同级，早到的追击仍会击倒乙。本体受控时保留两层白花，解控后开结界。S2 开场常驻结界沿用原规则。 |
| [镜流](../../../core/battle/tests/currency_wars/jingliu.rs) | 立即转魄会在当前施放中改变形态。改为插入后，选招中开大会先恢复普通选招。 | 本体先完成终结技和转魄，再恢复选招。以一层朔望插大，恢复时有三层，只能选免费强化战技。解控及阶段恢复后复查。S2 形态规则单独保留。 |
| [符玄](../../../core/battle/tests/currency_wars/fu_xuan.rs) | 后台回天占一次追击行动，且会在执行时换掉仍合格的患者。前台反转原先即时执行。 | 前台反转进入插入能力队列的 `HealSelf` 档。后台回天在首次成功申请时绑定患者。甲先降到 35%，随后丁降到 10%，回天仍救甲和甲的邻位。若甲先回到 40%，旧请求失效，再申请救丁。两种情况都只扣一点。已锁定的患者后来受到指定限制时，回天仍能治疗此人和相邻队员。邻位忆灵不接受这次治疗。 |
| [藿藿](../../../core/battle/tests/currency_wars/huohuo.rs) | 每次攻击收尾就扣符，可能赶在行动结束的其他治疗之前。后台二魂错误沿用了前台驱散顺序。 | 锁血即时生效。患者在行动结束时从 250 恢复到 350，护灵符保留。前后台二魂在濒死阶段优先处理，前台先驱散，后台先治疗。挂受治疗量降低 50% 时，后台二魂将千血队员救至 250 后驱散。 |
| [风堇](../../../core/battle/tests/currency_wars/hyacine.rs) | 逐次失血直接扣虹，群攻可能消耗多层。 | 生命变化时扫描可选前台并合并重复申请。两个目标同时低血、起手两层虹，行动后两人各剩 550 生命，剩一层虹。配置没有显式的第二次低血检查。测试在行动结束时直接把生命设为 50%，原请求仍执行群疗。 |
| [后台刃](../../../core/battle/tests/currency_wars/blade_lineup.rs) | 追击耗血触发的回满与增伤提前作用于这次追击，连续耗血还能重复消耗刚恢复的生命。 | 先锁血，追击三段结束后再直接回满和增伤，随后申请免费终结技。直接恢复绕过治疗修正，受可回复生命上限限制。四次普攻加一次追击的合成总伤害从 32077.5 调整为 31605，追击使用 1.4 倍，新增的 0.1 留给后续伤害。连续耗血用例累计实际损血 999。 |
| [乱破](../../../core/battle/tests/currency_wars/rappa.rs)、银狼 LV.999、姬子·启行、小伊卡 | 同一位角色的多个未选招回合可能共用角色技能的优先级。 | 乱破开大后的回合、[银狼跨波续射](../../../core/battle/tests/currency_wars/silver_wolf_999.rs)使用连携档。银狼二魂达分奖励和货币战争通用连击保留默认顺序。乱破在 120 能量时普攻触发连击，再提交终结技，先进行普通连击选招。姬子·启行的助战和小伊卡的指定回合按各自动作登记。 |

[千冶·刃](../../../core/battle/tests/currency_wars/blade_sp.rs)和[白厄变身](../../../core/battle/tests/currency_wars/phainon.rs)的濒死自救按配置登记在 -80，藿藿二魂在 -70。让藿藿先入场，第一次致命伤由千冶·刃消耗结界自救，恢复到 500 生命。第二次致命伤才分别消耗一次藿藿二魂和一回合禳命。白厄变身的探针同时核对致命伤和自然耗尽的处理路径。

[符玄和藿藿的混编](../../../core/battle/tests/currency_wars/lineup.rs)同时交换队员和对应面板，并断言实际监听注册顺序。符玄从 200 生命反转至 920 后，藿藿复查时已没有低血患者，两种顺序都保留一张符。

### 绑定目标的有效期

- [后台符玄](../../../core/battle/tests/currency_wars/fu_xuan.rs)先锁定 35% 的甲，丁随后降至 10%。甲死亡并立即恢复至 30% 时，旧实现把甲治到 70%，丁仍是 10%。现在死亡清理会释放等待中的绑定，开始通知中的死亡也能中止旧请求。回天重新选中丁，丁恢复至 50%，只消耗一点。满血复活后再次损血、免罚与扣除行动值的复活都使用同一规则。
- [普通插入治疗](../../../core/battle/tests/effects/lifecycle.rs)通过事件目标申请时先检查能否指定。目标在申请前已禁选时保持 350 生命。先锁定再禁选时，声明 `keep_unselectable_target` 的治疗仍可将目标恢复至 450。显式自用效果沿用原有自用权限。

### 调度和决策边界

- [有序监听与插入生命周期](../../../core/battle/tests/effects/lifecycle.rs)覆盖同级稳定排序、不同队列的比较范围、诊断场景往返、仅封锁追击、开始时被控制和死亡后立即复活。入队、开始、完成和中止有各自的通知。
- [战场与动作上限](../../../core/battle/tests/session/boundary_cases.rs)覆盖入队回调清场、转阶段、补位和最后一次行动的纯效果。动作额度耗尽时，本轮仍允许插入才执行队首纯效果，排在追击之后的纯效果等待。复活罚时与轮次截止同刻时，[两种动作上限的结果](../../../core/battle/tests/session/extra_turn.rs)均服从相同的轮次策略。原先跳过追击会多得 10 点能量。
- [分步决策](../../../core/battle/tests/session/stepping.rs)覆盖无效请求和纯效果后继续沿用已回答的插入窗口。回能解锁新终结技时仍可选择。两条原有回放各去掉一次多余跳过，保留攻击、费用和随机目标断言。
- 引擎规则和配置入口见[插入动作与回合优先级](design.md#22-插入动作与回合优先级)、[纯插入效果](design.md#纯插入效果)及[目标顺序与急救](design.md#目标顺序与急救)。

### 实机待核对项

1. 同级按成功入队顺序、普通窗口先检查插入行动、同一角色同一纯效果合并重复申请，是当前模拟器采用的顺序。两个优先级表的数值各自在表内比较。
2. 需要逐帧对照藿藿同一行动内连续两次攻击的护灵符消耗、风堇同刻多目标的虹消耗和后台刃本次追击是否得到新增伤。符玄也需要对照先后两位低血患者及其邻位。配置区分未执行请求数和插入次数，缺少计数重置时点的实机依据。符玄和藿藿允许救援完成后重查，风堇当前按生命变化扫描。
3. 当前未单列 `DisableHealHP` 禁疗标记。未接入角色和特殊模式的队列优先级，需要在对应规则落地时另行核对。持续跟踪见[清理清单](cleanup.md#待处理清单)。
