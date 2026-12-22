//! 局面运营层组装的单场配置与显式战斗规则。
use super::*;
use crate::characters::elation::runtime::Values;
use std::collections::BTreeMap;

/// 终结技内部反复选择充能或释放。子动作借用原动作的事件、费用和执行者。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ChargeSequence {
    pub ultimate: String,
    pub charge: String,
    pub release: String,
    pub remaining: String,
    pub resource: String,
    pub release_at: u8,
    pub finish: Vec<Effect>,
}

/// 一次终结技锁定首选敌人，两种子动作各消耗一段，耗尽后自动执行尾击。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ComboSequence {
    pub ultimate: String,
    /// 自动操作按每段开始时的击破状态选择子动作。
    pub broken: String,
    pub intact: String,
    pub remaining: String,
    pub finish: Vec<Effect>,
}

/// 回合所有者交出本次行动，登记者以自身属性施放指定战技。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct AssistSkill {
    pub action: String,
    pub refresh_action: String,
    /// 以下键均指向登记者的动态变量。
    pub charges: String,
    pub flag_turns: String,
    pub self_use: String,
    /// 名单下标从 1 开始，0 表示未匹配。
    pub partner_index: String,
    pub partners: Vec<String>,
    pub self_free: bool,
    pub extra_turn: bool,
    pub all_extra: bool,
    pub user_energy: f64,
    pub self_effects: Vec<Effect>,
    pub other_effects: Vec<Effect>,
    pub partner_effects: Vec<Effect>,
}

/// 终结技展开的独立回合序列，最后一次固定执行收尾动作。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct Transformation {
    pub entity_id: String,
    pub entity_actions: Vec<Action>,
    pub enter_effects: Vec<Effect>,
    /// 归队时写回原主的变量。
    pub returned_values: Vec<String>,
    pub turns: u8,
    /// 速度、击杀增量和上限使用行动轴的绝对单位。
    pub speed: f64,
    pub speed_increment: f64,
    pub speed_cap: f64,
    pub speed_bonus_ratio: f64,
    pub weakness: crate::elements::Element,
    /// 顺序及条件控制自动选招。
    pub actions: Vec<(String, Vec<Condition>)>,
    /// 手动和自动共同检查的动作条件。
    pub required: std::collections::BTreeMap<String, Vec<Condition>>,
    pub finisher: String,
    pub end_effects: Vec<Effect>,
    /// 自然耗尽时，最终一击结算后由在场实体判断是否续期。
    pub renew_after_finisher: Option<Condition>,
    pub remaining_resource: String,
}

/// 按普攻的战技点费用逐档选择。两个操作仅用于选招，不能作为技能执行。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct BasicEnhancement {
    /// 预览下一档。
    pub enhance: String,
    /// 恢复零费普攻。
    pub cancel: String,
}

impl BasicEnhancement {
    pub(crate) fn is_control(&self, action: &Action) -> bool {
        action.id == self.enhance || action.id == self.cancel
    }

    // 动作顺序也是默认策略的优先级。强化排在所有普攻前，取消排在所有普攻后。
    fn valid_for(&self, actions: &[Action]) -> bool {
        let mut ids = std::collections::BTreeSet::new();
        let mut tiers = std::collections::BTreeSet::new();
        let mut enhanced = false;
        let mut cancelled = false;
        for a in actions {
            if a.id.trim().is_empty() || !ids.insert(&a.id) {
                return false;
            }
            if self.is_control(a) {
                if a.kind != ActionKind::Skill
                    || a.sp_cost != 0
                    || a.sp_gain != 0
                    || a.energy_cost != 0.
                    || a.energy_gain != 0.
                    || !a.effects.is_empty()
                {
                    return false;
                }
                if a.id == self.enhance {
                    enhanced = true;
                } else {
                    cancelled = true;
                }
            } else if a.kind == ActionKind::Basic
                && (!enhanced || cancelled || !tiers.insert(a.sp_cost))
            {
                return false;
            }
        }
        cancelled && tiers.len() >= 2 && tiers.iter().copied().map(usize::from).eq(0..tiers.len())
    }
}

/// 互妨替换受控者的动作，自妨在回合开始时对自身结算同一组效果。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct MindControl {
    pub owner: String,
    pub mutual: String,
    pub self_harm: String,
    pub action: Action,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 局面运营层组装完成的单场配置，调用方保证静态数据与引用完整。
///
/// 账号面板经局面运营和战斗准备后传入；货币战争乘区按我方阵容顺序传入。
pub struct Scenario {
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 本场选用的机制配置。
    pub mechanics: Mechanics,
    /// Sum of cycle allowances; current-cycle-capped revival charges consume it.
    /// Exhaustion yields
    /// [`Outcome::Defeat`] / [`Termination::AvBudgetExhausted`], unless terminal
    /// elimination has already settled. Equal-time order is an explicit mechanics policy.
    pub max_av: f64,
    /// Maximum executed actions, including ultimates, shared across waves.
    /// Reaching this safety limit yields [`Outcome::Incomplete`] /
    /// [`Termination::ActionLimit`] after terminal, elapsed-budget and cancellation checks.
    pub max_actions: u32,
    /// 我方共享战技点的初值和上限。
    pub ally_skill_points: SkillPoints,
    /// 敌方共享战技点的初值和上限。
    pub enemy_skill_points: SkillPoints,
    /// 我方参战单位。
    pub allies: Vec<Unit>,
    /// 敌方波次，队列模式只使用第一项。
    pub waves: Vec<Vec<Unit>>,
}

/// 同一敌人后续的一条生命。省略韧性或动作时沿用上一阶段的配置。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct EnemyPhase {
    /// 应用生命占据前的生命上限。
    pub max_hp: f64,
    /// 重置后的当前韧性与上限。
    pub toughness: Option<f64>,
    /// 当前阶段的完整动作列表。
    pub actions: Option<Vec<Action>>,
    /// 进入本阶段时清除状态，默认保留。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub clear_modifiers: bool,
}

type GainEffects = fn(&dyn Values, f64, f64) -> Vec<Effect>;

/// 旧场景分别以实例名和队员下标保存持有者，建场时统一解析。
pub(crate) enum RuleOwner<'a> {
    Id(&'a str),
    Index(usize),
}

/// 持有者的变量写入规则。伤害加成同时声明该变量是面板缓存的依赖。
#[derive(Clone, Copy)]
pub(crate) struct DynamicValueRule {
    pub id: crate::characters::elation::runtime::ResourceId,
    /// 此键必须绑定到持有者的终结技资源。
    pub ultimate_balance: bool,
    pub on_gain: Option<GainEffects>,
    /// 用写入前后的实际值判断是否延长本人增益。初值绑定不触发写入。
    pub extend_buffs: Option<fn(f64, f64) -> bool>,
    pub damage_bonus: bool,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 本场选择的时序、状态、元素和行动规则。
pub struct Mechanics {
    /// 按施放者实例登记独占操控的终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub charge_sequences: BTreeMap<String, ChargeSequence>,
    /// 以持有者实例登记锁定同一目标的连续攻击。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub combo_sequences: BTreeMap<String, ComboSequence>,
    /// 按实际施放者 ID 登记的共享助战技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub assist_skills: BTreeMap<String, AssistSkill>,
    /// 按完整敌方阵容配置击败权重。空表按每个实例一份计算。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub challenge_weights: std::collections::BTreeMap<String, u32>,
    /// 挑战上限降低的百分点，读取指定队员的持久变量。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub challenge_reduction: Option<(String, String)>,
    /// 由施放者控制出入场的常驻召唤轴，值为开战时是否在场。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub controlled_summons: std::collections::BTreeMap<String, bool>,
    /// 按角色 ID 绑定变身规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub transformations: std::collections::BTreeMap<String, Transformation>,
    /// 本场参战时运营层已确定的羁绊人数和门槛，按运营目录下标排列。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub trait_status: Vec<LineupTrait>,
    /// 按施放者 ID 声明普攻选档操作。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub basic_enhancements: std::collections::BTreeMap<String, BasicEnhancement>,
    /// 按施放者 ID 指定普攻优先消耗的自身状态，每层抵扣一点战技点。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub skill_point_substitutes: std::collections::BTreeMap<String, String>,
    /// 由 add_base_aglaea / add_aglaea 维护。未装配时不写入场景快照。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub aglaea: std::collections::BTreeMap<String, (AglaeaBuild, Option<u8>)>,
    /// Some enables a finite queue in `waves[0]`; remaining waves must be absent.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub queue_capacity: Option<usize>,
    /// 按敌方实例 ID 列出第二阶段起的配置。第一阶段由 waves 提供。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_phases: std::collections::BTreeMap<String, Vec<EnemyPhase>>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub mind_control: Option<MindControl>,
    /// 无法使用魅惑攻击或强制可行动的敌人，只允许自妨。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub mind_control_resistant: std::collections::BTreeSet<String>,
    /// 受控怪魅惑技能的伤害段数。按敌方实例 ID 配置，缺省一段。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub mind_control_hits: std::collections::BTreeMap<String, u8>,
    /// 完全排除于心控和互妨攻击选人的敌方实例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub mind_control_excluded: std::collections::BTreeSet<String>,
    /// 我方单位收到治疗或护盾时，按给定倍率和单次上限改为自身耗血。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub support_costs: std::collections::BTreeMap<String, SupportCost>,
    /// 首批在场敌人直接失去的生命，以各自生命上限的百分比给出。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub opening_enemy_hp_loss_percent: u16,
    /// 按 allies 顺序给出的开场护盾，取各自生命上限的百分比。空表表示无盾。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub opening_ally_shield_percent: Vec<u16>,
    /// 按施加者 ID 与盾编号登记随盾生效的属性和控制抵抗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub shield_bonuses:
        std::collections::BTreeMap<String, std::collections::BTreeMap<u32, ShieldBonuses>>,
    /// 新敌人初始行动距离的可选延迟比例，等概率抽取。空表沿用默认距离。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub enemy_spawn_delay_ratios: Vec<f64>,
    /// 按效果入场的友方忆灵。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub memosprites: Vec<Memosprite>,
    /// 按忆灵、状态和方向配置共享或复制规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub memosprite_status_links: Vec<MemospriteStatusLink>,
    /// 按忆灵 ID 指定额外继承的主人属性，每项属性最多配置一次。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub memosprite_inheritance: std::collections::BTreeMap<String, Vec<MemospriteInheritance>>,
    /// Traditional summons configured for the starting allied roster.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub traditional_summons: Vec<TraditionalSummon>,
    /// 在首波入场事件后登记一次的我方独立战斗事件。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub opening_battle_event: Option<OpeningBattleEvent>,
    /// A fleet assist event with its own action distance and damage ledger.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub starskiff: Option<Starskiff>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub aha_moment: Option<AhaMoment>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub elation_skills: BTreeMap<String, ElationSkillRules>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub aha: Option<AhaStar>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[deprecated(
        note = "仅维护砂金·戏浪的旧绑定。欢愉技用 register_elation_skill 和 register_performer 登记"
    )]
    pub aventurine_sp: Option<(String, AventurineSp)>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[deprecated(
        note = "仅维护爻光的旧绑定。欢愉技用 register_elation_skill 和 register_performer 登记"
    )]
    pub yao_guang: Option<crate::characters::elation::yao_guang::YaoGuang>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    #[deprecated(
        note = "仅维护银狼 LV.999 的旧绑定。欢愉技用 register_elation_skill 和 register_performer 登记"
    )]
    pub silver_wolf_999: Option<(
        usize,
        crate::characters::elation::silver_wolf_999::SilverWolf999,
    )>,
    /// 友方伤害按实际损血占据敌人的可回复生命。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hp_occupation: Option<HpOccupation>,
    /// Reporter IDs mapped to their resource-free photo action IDs.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub reporter_photos: std::collections::BTreeMap<String, String>,
    /// Explicit immutable natural weaknesses. Missing units remain unknown.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub natural_weaknesses: std::collections::BTreeMap<String, Vec<crate::elements::Element>>,
    /// Weakness contributions owned by the corresponding active modifier instance.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub modifier_weaknesses: std::collections::BTreeMap<String, Vec<crate::elements::Element>>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 按单位 ID 关联的七元素面板。
    pub element_profiles: std::collections::BTreeMap<String, crate::elements::ElementProfile>,
    /// 同名敌人的基础抗性不一致时，记录装配中需按入场实例取值的缺省元素。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub(super) instance_resistance_elements:
        BTreeMap<String, std::collections::BTreeSet<crate::elements::Element>>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 本场共用的属性状态规则，按状态 ID 关联。
    pub modifier_definitions:
        std::collections::BTreeMap<String, crate::modifiers::ModifierDefinition>,
    /// 按状态 ID 选择免疫、命中与驱散规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub status_rules: std::collections::BTreeMap<String, StatusRule>,
    /// 由状态施加者承担的伤害比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub damage_shares: std::collections::BTreeMap<String, f64>,
    /// 同源状态持有者均摊伤害，可指定前排首位承担的比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub team_damage_shares: std::collections::BTreeMap<String, Option<f64>>,
    /// 同源持有者共享一次行动的控制抵抗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub control_resists: std::collections::BTreeSet<String>,
    /// 同源持有者共享一次行动的免死及生命恢复比例。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub death_guards: std::collections::BTreeMap<String, f64>,
    /// 先治疗再驱散负面的免死状态。其余免死状态先驱散再治疗。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub heal_first_death_guards: std::collections::BTreeSet<String>,
    /// 按实例 ID 指定攻击白值，缺省使用入场面板 Stats.attack。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_attack: std::collections::BTreeMap<String, f64>,
    /// 速度增幅的计算基数。入场速度仍使用 Stats.speed。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_speed: std::collections::BTreeMap<String, f64>,
    /// Unmodified base defense by unit ID for in-battle defense ratio changes.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub base_defense: std::collections::BTreeMap<String, f64>,
    /// Explicit initial actor variables; missing runtime reads are errors.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub dynamic_values: std::collections::BTreeMap<String, std::collections::BTreeMap<String, f64>>,
    /// Empty uses one cycle of max_av. Otherwise their sum must equal max_av.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub cycles: Vec<f64>,
    #[cfg_attr(feature = "diagnostics", serde(default = "one"))]
    /// 我方直接伤害的可选乘数，默认 1，取有限非负值。每次命中结算一次。
    pub ally_damage_factor: f64,
    /// 按 allies 顺序给出各角色的伤害百分比。空表表示全员使用原伤害。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub ally_damage_percent: Vec<DamagePercent>,
    /// 按 allies 顺序传入开战面板。空表关闭货币战争专属乘区。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub currency_wars: Vec<CurrencyWarsPanel>,
    /// 与 allies 对齐，省略时按面板行内的出场顺序连续排列。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Vec::is_empty")
    )]
    pub ally_positions: Vec<BattlePosition>,
    /// 面板已按苏乐达畅饮升星。预览可继续安装本次配置，不能再次升星。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub(super) soulglad_applied: bool,
    /// 整队组装成功后锁定，包含未安装角色规则的固定队友。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(super) lineup_installed: bool,
    /// 手写场景可连续安装单角色，之后不能再整队组装。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(super) individual_installed: bool,
    /// 不参战的成员保留原阵容下标和面板，仅贡献运营已计入的羁绊。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub roster_only: std::collections::BTreeSet<usize>,
    /// 按我方单位 ID 列出以友方为主目标的招式 ID。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub ally_target_actions: std::collections::BTreeMap<String, std::collections::BTreeSet<String>>,
    /// Basic and Skill actions reserved for explicit requests.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub request_only_actions: BTreeMap<String, std::collections::BTreeSet<String>>,
    /// 指定前台队员的招式。按施放者、招式、队员配置自动权重，同分优先攻击力高者。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub ally_target_weights: BTreeMap<String, BTreeMap<String, BTreeMap<String, f64>>>,
    /// 优先选择首领和精英，同级优先持有指定状态的目标。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "BTreeMap::is_empty")
    )]
    pub strong_enemy_targets: BTreeMap<String, BTreeMap<String, String>>,
    /// 未指定主目标时，按我方单位 ID 和招式 ID 优先选择持有指定状态的敌人。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub enemy_target_modifiers:
        std::collections::BTreeMap<String, std::collections::BTreeMap<String, String>>,
    /// 不参加自然回合，仍可响应插入请求和施放终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub inactive_turns: std::collections::BTreeSet<String>,
    /// 这些单位的终结技由效果请求施放，手动与自动选招均跳过。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub trigger_only_ultimates: std::collections::BTreeSet<String>,
    /// 这些单位取得额外回合时，先执行请求再开放终结技插入窗口。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub uninterruptible_extra_turns: std::collections::BTreeSet<String>,
    /// 全场按动作 ID 匹配。指定动作结束时，施放者按自身自然回合计时的状态也扣一回合。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub turn_ticks_on_action: std::collections::BTreeSet<String>,
    /// 指定单位每次行动结束时也扣自身回合。与动作 ID 同时命中时只扣一次。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub turn_ticks_on_actor: std::collections::BTreeSet<String>,
    /// 自动选招时，持有指定状态的队员跳过对应招式。手动操作仍可刷新。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub auto_skip_with_modifier: BTreeMap<String, BTreeMap<String, String>>,
    /// 按单位和动作指定所需状态。true 要求持有，false 要求未持有。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub action_modifier_requirements: BTreeMap<String, BTreeMap<String, (String, bool)>>,
    /// 这些队员在外部决策模式下也自动行动和插入终结技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub automatic_allies: std::collections::BTreeSet<String>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 按声明顺序执行的规则监听器。
    pub triggers: Vec<Trigger>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 单位当前韧性或按单位关联的初始韧性。
    pub toughness: std::collections::BTreeMap<String, f64>,
    /// 按单位 ID 组装的击破公式用最大韧性，与其 `stance_unit` 同单位。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub max_toughness: std::collections::BTreeMap<String, f64>,
    /// 精英及首领使用对应的裂伤比例和风化层数。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub elite_enemies: std::collections::BTreeSet<String>,
    /// 明确标记的首领，包含没有阶段切换的首领。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub boss_enemies: std::collections::BTreeSet<String>,
    /// Enemies that restore their main gauge during a natural turn opening.
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeSet::is_empty")
    )]
    pub toughness_recovery: std::collections::BTreeSet<String>,
    /// 按单位 ID 指定终结技专属资源。未配置时沿用动作的普通能量费用。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    #[deprecated(
        note = "仅维护白厄、昔涟和阿哈的旧终结技资源。普通能量费用使用 Action::energy_cost"
    )]
    pub ultimate_resources: std::collections::BTreeMap<String, UltimateResource>,
    /// 按实例 ID 绑定终结技资源。每个持有者共用一份余额，所有终结技的普通能量费用须为零。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub resources: std::collections::BTreeMap<String, ResourceDefinition>,
    /// 指定变身前的终结技门槛，变身后替换普攻并停用战技。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    #[deprecated(
        note = "仅维护昔涟的旧终结技形态。按状态限制动作请用 CharacterSetup::require_action_modifier"
    )]
    pub ultimate_forms: std::collections::BTreeMap<String, UltimateForm>,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 按单位 ID 关联的终结技优先级。
    pub ultimate_priority: std::collections::BTreeMap<String, i32>,
    /// Explicit tie policy pending game observation; never inferred from numeric values.
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub larger_priority_first: bool,
    #[cfg_attr(feature = "diagnostics", serde(default))]
    /// 是否先处理同刻的单位行动及即时插入。
    pub unit_before_cycle: bool,
}

impl Mechanics {
    pub(crate) fn modifier_id_in_use(&self, id: &str) -> bool {
        self.modifier_definitions.contains_key(id) || self.status_rules.contains_key(id)
    }

    /// 定义与可选的状态规则共用一个 ID。重名时保留原配置，由调用方报告冲突。
    pub(crate) fn register_modifier<'a>(
        &mut self,
        id: &'a str,
        definition: crate::modifiers::ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<(), &'a str> {
        if self.modifier_id_in_use(id) {
            return Err(id);
        }
        self.modifier_definitions.insert(id.into(), definition);
        if let Some(rule) = status {
            self.status_rules.insert(id.into(), rule);
        }
        Ok(())
    }

    /// 按砂金·戏浪、爻光、银狼的顺序读取旧场景配置，生成各实例的规则声明。
    /// 货币战争的时刻后回能在此追加，基础角色保持独立。
    #[expect(deprecated, reason = "绑定砂金·戏浪、爻光和银狼的旧监听器")]
    pub(crate) fn performer_listeners(
        &self,
    ) -> impl Iterator<
        Item = (
            RuleOwner<'_>,
            crate::characters::elation::runtime::registration::Registration<'_>,
        ),
    > {
        self.aventurine_sp
            .iter()
            .map(|(id, kit)| (RuleOwner::Id(id), kit.register()))
            .chain(self.yao_guang.iter().map(|kit| {
                use crate::characters::elation::runtime::registration::Rule;
                use crate::currency_wars::characters::elation::yao_guang::AFTER_MOMENT_ENERGY;
                let mut registration = kit.register();
                if kit.war {
                    registration
                        .rules
                        .push(Rule::AfterMoment(AFTER_MOMENT_ENERGY));
                }
                (RuleOwner::Id(&kit.owner), registration)
            }))
            .chain(
                self.silver_wolf_999
                    .iter()
                    .map(|(i, kit)| (RuleOwner::Index(*i), kit.register())),
            )
    }
}

#[cfg(feature = "diagnostics")]
/// 返回诊断文件中伤害系数的默认值一。
fn one() -> f64 {
    1.0
}

/// 终结技资源的初值、写入上限和施放条件。
///
/// 激活仅补足门槛，保留超额部分。普通施放在行动开始前扣费一次。
/// 资源增减按点数结算，独立于普通能量回复效率。
#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct ResourceDefinition {
    /// 独立余额的入场值，范围为零至普通上限。绑定动态变量时填零，初值取该变量。
    pub initial: f64,
    /// 普通写入上限，须为有限正数。
    pub maximum: f64,
    /// 受欢愉提拔时使用的写入上限，须大于或等于普通上限。
    pub promoted_maximum: Option<f64>,
    /// 施放所需余额，须为正数且不超过普通上限。
    pub threshold: f64,
    /// 施放时支付的点数，须为正数且不超过门槛。无费用时免费施放仍须达到门槛。
    pub cost: Option<f64>,
    /// 绑定持有者已声明的动态变量。变量初值须在零至普通上限之间。
    /// 绑定时 `cost` 须为 `None`，扣减由角色效果结算，所有读写共用该变量。
    pub dynamic_key: Option<String>,
}

/// 一个单位的全部终结技共用这一份余额。战技点和普通动作的能量费用独立结算。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct UltimateResource {
    pub initial: f64,
    pub maximum: f64,
    pub cost: f64,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct UltimateForm {
    pub modifier: String,
    /// 变身前所需余额，变身后按 UltimateResource.cost 判断。两种形态实付相同。
    pub initial_threshold: f64,
    pub enhanced_basic: String,
}

impl Scenario {
    pub(crate) fn validate_basic_enhancements(&self) -> Result<(), String> {
        for (owner, rule) in &self.mechanics.basic_enhancements {
            let mut units = self.allies.iter().filter(|unit| unit.id == *owner);
            if !units
                .next()
                .is_some_and(|unit| rule.valid_for(&unit.actions))
                || units.next().is_some()
            {
                return Err(format!("invalid basic enhancement for {owner:?}"));
            }
        }
        Ok(())
    }

    #[expect(deprecated, reason = "校验终结技资源与旧余额、形态的互斥条件")]
    pub(crate) fn validate_ultimate_resources(&self) -> Result<(), String> {
        for (id, rule) in &self.mechanics.resources {
            if id.trim().is_empty()
                || self.mechanics.ultimate_resources.contains_key(id)
                || !rule.maximum.is_finite()
                || !(0.0..=rule.maximum).contains(&rule.initial)
                || !(rule.threshold > 0. && rule.threshold <= rule.maximum)
                || rule
                    .cost
                    .is_some_and(|cost| !(cost > 0. && cost <= rule.threshold))
                || rule
                    .promoted_maximum
                    .is_some_and(|max| !max.is_finite() || max < rule.maximum)
            {
                return Err(format!("invalid ultimate resource for {id:?}"));
            }
            if let Some(key) = &rule.dynamic_key {
                if key.trim().is_empty()
                    || rule.initial != 0.
                    || rule.cost.is_some()
                    || !self
                        .mechanics
                        .dynamic_values
                        .get(id)
                        .and_then(|values| values.get(key))
                        .is_some_and(|value| (0.0..=rule.maximum).contains(value))
                {
                    return Err(format!(
                        "invalid dynamic ultimate threshold for {id:?} ({key:?})"
                    ));
                }
            }
        }
        for (id, form) in &self.mechanics.ultimate_forms {
            if form.modifier.trim().is_empty()
                || form.enhanced_basic.trim().is_empty()
                || !self
                    .mechanics
                    .ultimate_resources
                    .get(id)
                    .is_some_and(|r| (r.cost..=r.maximum).contains(&form.initial_threshold))
                || !self.allies.iter().any(|u| {
                    u.id == *id
                        && u.actions
                            .iter()
                            .any(|a| a.kind == ActionKind::Basic && a.id == form.enhanced_basic)
                })
            {
                return Err(format!("invalid ultimate form for {id:?}"));
            }
        }
        for (id, resource) in &self.mechanics.ultimate_resources {
            if id.is_empty()
                || !resource.maximum.is_finite()
                || !(0.0..=resource.maximum).contains(&resource.initial)
                || !(resource.cost > 0.0 && resource.cost <= resource.maximum)
            {
                return Err(format!("invalid ultimate resource for {id:?}"));
            }
        }
        for id in self
            .mechanics
            .resources
            .keys()
            .chain(self.mechanics.ultimate_resources.keys())
        {
            let mut matching = self
                .allies
                .iter()
                .chain(self.waves.iter().flatten())
                .chain(self.mechanics.memosprites.iter().map(|s| &s.unit))
                .filter(|u| u.id == *id);
            let Some(unit) = matching.next().filter(|_| matching.next().is_none()) else {
                return Err(format!("ultimate resource needs a unique unit {id:?}"));
            };
            let mut ultimates = unit
                .actions
                .iter()
                .filter(|a| a.kind == ActionKind::Ultimate)
                .peekable();
            if ultimates.peek().is_none() {
                return Err(format!("ultimate resource for {id:?} requires an ultimate"));
            }
            if let Some(action) = ultimates.find(|a| a.energy_cost != 0.0) {
                return Err(format!(
                    "ultimate resource for {id:?} requires zero energy_cost on {:?}",
                    action.id
                ));
            }
        }
        Ok(())
    }
}

/// 替换常规治疗与护盾发放，倍率按加成后的理论量计算。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct SupportCost {
    pub ratio: f64,
    pub max_hp_fraction: f64,
    /// 以当前生命上限为准，同时增加转化率和易伤。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub hp_steps: Option<HpStepBonus>,
}

#[derive(Clone, Copy, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct HpStepBonus {
    pub threshold: f64,
    pub step: f64,
    pub bonus: f64,
}

impl SupportCost {
    pub(crate) fn is_valid(&self) -> bool {
        self.ratio.is_finite()
            && self.ratio > 0.0
            && self.max_hp_fraction > 0.0
            && self.max_hp_fraction <= 1.0
            && self.hp_steps.is_none_or(|s| {
                s.threshold.is_finite()
                    && s.threshold >= 0.0
                    && s.step.is_finite()
                    && s.step > 0.0
                    && s.bonus.is_finite()
                    && s.bonus >= 0.0
            })
    }

    pub(crate) fn extra(&self, max_hp: f64) -> f64 {
        self.hp_steps.map_or(0.0, |s| {
            ((max_hp - s.threshold).max(0.0) / s.step).floor() * s.bonus
        })
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct HpOccupation {
    pub owner: String,
    pub loss_ratio: f64,
    pub minimum: f64,
    pub phase_retention: f64,
    pub phase_limit: f64,
    /// 新阶段 ID 对应上一阶段 ID。空表时换波和补位均为独立敌人。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub previous_phase: std::collections::BTreeMap<String, String>,
    /// 禁止占据生命的目标，包括仍由共享生命主单位承受损血的从属单位。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub excluded: std::collections::BTreeSet<String>,
}

impl HpOccupation {
    pub(crate) fn validate(&self, scene: &Scenario) -> Result<usize, String> {
        let index = scene
            .allies
            .iter()
            .position(|u| u.id == self.owner)
            .ok_or("missing HP occupation owner")?;
        if !scene.is_participant(index)
            || self.owner.trim().is_empty()
            || scene.allies[index + 1..].iter().any(|u| u.id == self.owner)
            || !(0.0..=1.0).contains(&self.loss_ratio)
            || !(0.0..=1.0).contains(&self.phase_retention)
            || !(0.0..1.0).contains(&self.phase_limit)
            || !(0.0..=self.phase_limit).contains(&self.minimum)
        {
            return Err("invalid HP occupation rule".into());
        }
        let phase = |id: &str| {
            let mut matches = scene
                .waves
                .iter()
                .enumerate()
                .flat_map(|(wave, units)| {
                    units
                        .iter()
                        .enumerate()
                        .map(move |(slot, u)| ((wave, slot), u))
                })
                .filter(|(_, unit)| unit.id == id);
            match (matches.next(), matches.next()) {
                (Some((i, _)), None) => Ok(i),
                _ => Err(format!("expected unique enemy phase {id:?}")),
            }
        };
        let mut used = std::collections::BTreeSet::new();
        for (next, previous) in &self.previous_phase {
            let (wave, slot) = phase(next)?;
            let (prior_wave, prior_slot) = phase(previous)?;
            let ordered = match scene.mechanics.queue_capacity {
                Some(capacity) => slot >= capacity && slot > prior_slot,
                None => wave > prior_wave,
            };
            if !ordered || !used.insert(previous) {
                return Err(format!("invalid enemy phase link {previous:?} -> {next:?}"));
            }
        }
        Ok(index)
    }
}

#[expect(deprecated, reason = "初始化旧场景的空角色配置与终结技资源")]
impl Default for Mechanics {
    /// 创建所属类型的默认配置或空运行集合。
    fn default() -> Self {
        Self {
            queue_capacity: None,
            enemy_phases: Default::default(),
            mind_control: None,
            mind_control_resistant: Default::default(),
            mind_control_hits: Default::default(),
            mind_control_excluded: Default::default(),
            skill_point_substitutes: Default::default(),
            basic_enhancements: Default::default(),
            trait_status: Vec::new(),
            charge_sequences: BTreeMap::new(),
            combo_sequences: BTreeMap::new(),
            challenge_weights: Default::default(),
            challenge_reduction: None,
            controlled_summons: Default::default(),
            transformations: Default::default(),
            aglaea: Default::default(),
            support_costs: Default::default(),
            opening_enemy_hp_loss_percent: 0,
            opening_ally_shield_percent: Vec::new(),
            shield_bonuses: Default::default(),
            enemy_spawn_delay_ratios: Vec::new(),
            memosprites: vec![],
            memosprite_status_links: vec![],
            memosprite_inheritance: Default::default(),
            traditional_summons: vec![],
            opening_battle_event: None,
            starskiff: None,
            aha_moment: None,
            elation_skills: BTreeMap::new(),
            aha: None,
            aventurine_sp: None,
            yao_guang: None,
            silver_wolf_999: None,
            hp_occupation: None,
            reporter_photos: Default::default(),
            natural_weaknesses: Default::default(),
            modifier_weaknesses: Default::default(),
            element_profiles: Default::default(),
            instance_resistance_elements: Default::default(),
            modifier_definitions: Default::default(),
            status_rules: Default::default(),
            damage_shares: Default::default(),
            team_damage_shares: Default::default(),
            control_resists: Default::default(),
            death_guards: Default::default(),
            heal_first_death_guards: Default::default(),
            base_attack: Default::default(),
            base_speed: Default::default(),
            base_defense: Default::default(),
            dynamic_values: Default::default(),
            cycles: vec![],
            ally_damage_factor: 1.0,
            ally_damage_percent: Vec::new(),
            currency_wars: Vec::new(),
            ally_positions: Vec::new(),
            soulglad_applied: false,
            lineup_installed: false,
            individual_installed: false,
            roster_only: Default::default(),
            ally_target_actions: Default::default(),
            request_only_actions: Default::default(),
            ally_target_weights: Default::default(),
            strong_enemy_targets: Default::default(),
            enemy_target_modifiers: Default::default(),
            inactive_turns: Default::default(),
            trigger_only_ultimates: Default::default(),
            uninterruptible_extra_turns: Default::default(),
            turn_ticks_on_action: Default::default(),
            turn_ticks_on_actor: Default::default(),
            auto_skip_with_modifier: Default::default(),
            action_modifier_requirements: Default::default(),
            assist_skills: Default::default(),
            automatic_allies: Default::default(),
            triggers: vec![],
            toughness: Default::default(),
            max_toughness: Default::default(),
            elite_enemies: Default::default(),
            boss_enemies: Default::default(),
            toughness_recovery: Default::default(),
            ultimate_resources: Default::default(),
            resources: Default::default(),
            ultimate_forms: Default::default(),
            ultimate_priority: Default::default(),
            larger_priority_first: false,
            unit_before_cycle: false,
        }
    }
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// 单次首波插入动作的独立来源。
pub struct OpeningBattleEvent {
    /// 本场唯一的来源 ID，用于事件和伤害归属。
    pub id: String,
    /// 已组装的伤害来源面板。
    pub stats: Stats,
    /// 以资源费用与收益均为零的 follow_up 动作承载顺序效果。
    pub action: Action,
}

#[derive(Clone, Debug)]
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
/// Assembled S2 fleet event inputs for the battle.
pub struct Starskiff {
    /// Unique event identity, normally the source-config ID.
    pub id: String,
    /// Effective panel, including the event's final speed.
    pub stats: Stats,
    /// IDs of eligible starting allies. Their traditional summons also contribute.
    pub members: Vec<String>,
    /// Assembled base damage per opponent for the Fire portion.
    pub fire_base_damage: f64,
    /// Raw fleet trait level. The extra split is enabled from level two.
    pub trait_level: u8,
    /// Fraction of the recorded damage used as the total of the extra split.
    pub true_damage_ratio: f64,
}
