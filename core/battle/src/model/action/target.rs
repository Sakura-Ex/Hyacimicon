//! 效果的接收者与上下文引用。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(rename_all = "snake_case"))]
/// 效果选择接收者的规则。
///
/// [`Self::AbilityTarget`] 沿用技能主目标。[`crate::model::Effect::WithTargets`] 依次把选区成员绑定到
/// [`Self::ContextTarget`]，同一人的所有子效果共享该绑定。两个效果分别使用随机选择器时会各自选人。
///
/// 在队友命中的回调里，[`Self::EventSource`] 可指这次出手的队友，
/// [`Self::EventTarget`] 指本击受击者，[`Self::SelfUnit`] 指执行回调的单位。
/// 连携攻击期间，可用 [`Self::ActionCaster`] 引用发起完整动作的单位。
///
/// # 示例
///
/// 给两名敌人各扣除一次当前生命的四分之一。将子效果移出选人范围后，模拟返回错误。
///
/// ```
/// use battle_core::{engine::simulate, model::*};
/// # let unit = |id: battle_core::model::UnitId, speed: f64| Unit {
/// #     id, initial_hp: 1000., initial_energy: 0., max_energy: 100., revival: None,
/// #     stats: Stats {
/// #         level: 1, max_hp: 1000., attack: 10., defense: 0., speed, taunt: 1.,
/// #         crit_rate: 0., crit_damage: 1., damage_bonus: 0., defense_reduction: 0.,
/// #         defense_ignore: 0., resistance: 0., resistance_penetration: 0.,
/// #         vulnerability: 0., damage_reduction: 0., independent_multiplier: 1.,
/// #         toughness_broken: true, healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// #     },
/// #     actions: vec![Action {
/// #         id: "basic".into(), kind: ActionKind::Basic, sp_cost: 0, sp_gain: 0,
/// #         energy_cost: 0., energy_gain: 0., preselection: None, effects: vec![],
/// #     }],
/// # };
/// # let mut scene = Scenario {
/// #     mechanics: Mechanics::default(), max_av: 125., max_actions: 10,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![unit(battle_core::model::UnitId(0), 100.)], waves: vec![vec![unit(battle_core::model::UnitId(1), 50.)]],
/// # };
/// # scene.waves[0].push(unit(battle_core::model::UnitId(2), 50.));
/// let cost = Effect::ConsumeHp {
///     cost: HpCost::Current { ratio: 0.25 }, minimum_hp: 1., target: Target::ContextTarget,
/// };
/// scene.allies[0].actions[0].effects = vec![Effect::WithEnemyTargets {
///     selection: EnemyTargetSelection::All, effects: vec![cost.clone()],
/// }];
/// let result = simulate(&scene, 7).unwrap();
/// assert_eq!(result.units.iter().filter(|u| u.hp == 750.).count(), 2);
///
/// scene.allies[0].actions[0].effects = vec![cost];
/// assert!(simulate(&scene, 7).unwrap_err().contains("context target"));
/// ```
pub enum Target {
    /// 主人当前在场的存活忆灵。
    OwnedMemosprite,
    /// 动作主目标当前在场的存活忆灵。施加状态时只选取这一次召唤的实例。
    AbilityTargetMemosprite,
    /// 当前忆灵所属的存活初始队员。
    MemospriteOwner,
    /// 当前敌方预留单位在本波的存活召唤者。取直接召唤者，与共享生命或是否继承弱点无关。
    /// 普通敌人、我方单位和已失去召唤者的部下没有对应目标。
    EnemySummoner,
    /// 事件来源对应的单位。可控召唤物攻击时取当前主人，忆灵攻击时取忆灵自身。
    /// 一次性召唤物的攻击来源是独立轴。它与计时条、倒计时一样，没有对应的战斗单位。
    /// 来源缺失或已倒下时，普通效果选不到目标。
    EventSource,
    /// 事件实际影响的单位。普通效果要求目标存活，退场清理按状态效果的约定处理。
    EventTarget,
    /// 当前完整动作的施放者。连携攻击切换实际出手者时仍指向原实例。
    ActionCaster,
    /// 当前技能快照的触发者。默认绑定插入发起者或施放者的原生命，显式快照可以改写。
    SkillTrigger,
    /// 技能快照所属的原攻击者。按首次攻击绑定生命，换命后失效。
    SkillAttacker,
    /// 技能快照的原主目标。名单排除中心时仍保留原生命绑定。后续重选沿用 [Self::AbilityTarget] 读取当前中心。
    SkillPrimary,
    /// 插入请求的发起者。代队友排队时仍指向登记请求的单位。
    InsertRequester,
    /// 引起当前插入的攻击者。独立追击执行时仍保留这次来源。
    InsertAttacker,
    /// 入队时记录的原主目标。执行时重新选择的落点用 [Self::AbilityTarget]。
    InsertPrimary,
    /// 逐目标执行时当前绑定的单位。离开选人范围后恢复外层绑定，普通效果缺少绑定时返回错误。
    ContextTarget,
    /// 读取动作或插入请求绑定的主目标。由 [`crate::model::Effect::SelectNextEnemy`] 更新，
    /// [`crate::model::Effect::ChoosePartyMember`] 只在子效果内绑定 [`Self::ContextTarget`]。
    /// 在扩散选区内仍指主目标，逐一作用于中心和邻位时用 [`Self::ContextTarget`]。
    AbilityTarget,
    /// 优先选择强制嘲讽来源，否则选择生命比例最低的可选敌人。
    EnemyLowestHp,
    /// 优先选择强制嘲讽来源，否则按嘲讽权重随机选敌。
    EnemyRandomTaunt,
    /// 优先选择强制嘲讽来源，否则等概率选择可选敌人。
    EnemyRandomUniform,
    /// 按阵位选择全部可选敌人，同排从左到右。状态条件检查其中任意一个。
    AllEnemies,
    /// 选择生命比例最低的存活友方，包含自身。
    AllyLowestHp,
    /// 按阵位选择全部可选友方，包含自身。同排从左到右。
    AllAllies,
    /// 仅用于添加和移除状态，覆盖初始参战队员，包含不可选及倒下者。
    ParticipantRoster,
    /// 仅用于施加我方全队光环。覆盖初始参战队员和在场友方实体，含界外忆灵，排除战斗事件。
    /// 光环结束时用 RevokeModifier 按来源撤销，避免遗漏暂离或倒下的持有者。
    TeamAuraRecipients,
    /// 仅用于写入敌方状态变量，包含当前在场的不可选敌人和等待转阶段的实例。
    EnemyField,
    /// 查询和施加时覆盖在场存活的敌人，包含不可选者。移除时还覆盖等待转阶段的敌人。
    EnemyAuraRecipients,
    /// 仅用于移除死亡事件目标自身的状态。
    DefeatedSelf,
    /// 选择当前效果执行者自身。
    SelfUnit,
}
