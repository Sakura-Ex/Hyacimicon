//! 定义砂金·戏浪、爻光和银狼 LV.999 的专属战斗规则接口。
//!
//! 建场时引擎按参战实例绑定 [`Performer`]，银狼另绑定 [`SkillRules`]。
//! 事件可来自队友，所有资源编号始终指向规则持有者的动态变量。
use crate::{
    elements::Element,
    mechanics::attributes::Attribute,
    model::{ActionKind, BreakDamage, Effect, StatusKind, Target},
};

/// 计算属性加成时的目标面板。`own` 表示目标是持有者，升格和结界状态取自持有者。
pub(crate) struct Panel {
    pub own: bool,
    pub enemy: bool,
    pub field_active: bool,
    pub grants_team_speed: bool,
    pub front: bool,
    pub speed: f64,
    pub base_speed: f64,
    pub promoted: bool,
    pub enhanced: bool,
}

/// 派给存活持有者的我方动作事件。施放只通知本人，攻击组和行动结束也通知队友。
#[derive(Clone, Copy)]
pub(crate) enum Event {
    Cast(ActionKind),
    /// 一组攻击结束，`insert_hit` 表示本组有计作追加攻击的命中。
    AttackEnd {
        insert_hit: bool,
    },
    ActionEnd(ActionKind),
}

/// 持有者内部的资源编号。角色按登记顺序定义编号，同一编号可在不同实例中复用。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ResourceId(u8);

impl ResourceId {
    pub(crate) const fn new(index: u8) -> Self {
        Self(index)
    }

    pub(crate) const fn index(self) -> usize {
        self.0 as usize
    }

    /// 将场景中的变量名解析到当前持有者的资源表。
    pub(crate) fn resolve(keys: &[&str], key: &str) -> Option<Self> {
        let index = keys.iter().position(|&name| name == key)?;
        u8::try_from(index).ok().map(Self)
    }
}

/// 每个参演实例独享一份资源与角色状态。字段的含义和场景数值的转换由角色定义。
#[derive(Clone)]
pub(crate) enum Counters {
    Wolf(super::silver_wolf_999::WolfState),
    Wave(super::aventurine_sp::WaveState),
}

impl Counters {
    pub(crate) fn keys(&self) -> &'static [&'static str] {
        match self {
            Self::Wolf(_) => super::silver_wolf_999::WolfState::KEYS,
            Self::Wave(_) => super::aventurine_sp::WaveState::KEYS,
        }
    }

    pub(crate) fn get(&self, id: ResourceId) -> &f64 {
        match self {
            Self::Wolf(s) => s.get(id),
            Self::Wave(s) => s.get(id),
        }
    }

    pub(crate) fn set(&mut self, id: ResourceId, value: f64) {
        match self {
            Self::Wolf(s) => s.set(id, value),
            Self::Wave(s) => s.set(id, value),
        }
    }
}

/// 场景通常用 0 和 1 表示开关。自定义效果写入的其他数值原样保留，判定阈值由角色决定。
#[derive(Clone, Copy, Default)]
pub(super) enum Flag {
    #[default]
    Off,
    On,
    Custom(f64),
}

impl Flag {
    pub(super) fn from_value(value: f64) -> Self {
        match value {
            0. if value.is_sign_positive() => Self::Off,
            1. => Self::On,
            _ => Self::Custom(value),
        }
    }

    pub(super) fn value(&self) -> &f64 {
        match self {
            Self::Off => &0.,
            Self::On => &1.,
            Self::Custom(v) => v,
        }
    }
}

/// 按持有者读取当前资源。未登记资源的参演者返回空。
pub(crate) trait Values {
    fn counters(&self) -> Option<&Counters>;

    fn value(&self, id: ResourceId) -> f64 {
        *self.counters().expect("bound performer").get(id)
    }
}

/// 砂金·戏浪响应动作时更新自己的状态，再向持有者或队伍发放奖励。
///
/// [`Self::own`] 判断行动者是否为持有者，[`Self::front`] 判断行动者是否在前台。
/// 升格和「好活当赏」归持有者，笑点和阿哈时刻的速度由全队共享。
/// 增加「好活当赏」、笑点或时刻速度时，传入的增量须为有限非负数。
pub(crate) trait Context: Values {
    fn counters_mut(&mut self) -> &mut Counters;
    fn own(&self) -> bool;
    fn front(&self) -> bool;
    fn in_moment(&self) -> bool;
    fn promoted(&self) -> bool;
    /// 返回星神阿哈的 `extended_manifold` 配置，未配置星神时为 `false`。
    fn enhanced(&self) -> bool;
    /// 给持有者增加「好活当赏」，新增点数按剩余回合数分批到期。
    fn gain_banger(&mut self, amount: f64) -> Result<(), String>;
    /// 临时提高阿哈时刻的轴速，常规时刻结束后恢复。
    fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String>;
    /// 增加全队笑点并派发 [`UnitEvent::Punchlines`]。
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String>;
    /// 以持有者为来源施加 [`Performer::team_modifier`] 声明的效果，未声明时返回错误。
    fn add_team_modifier(&mut self) -> Result<(), String>;
}

/// 一次完整攻击触发的附伤配置。每次重复从原命中名单中选取仍存活的敌人。
pub(crate) struct Additional {
    pub action: &'static str,
    pub element: Element,
    pub repeats: u8,
    pub all_targets: bool,
    pub ratio: f64,
}

/// 爻光的「大吉大利」附伤规则。伤害来源沿用原攻击者。
pub(crate) trait AttackBonus: Sync {
    /// 根据攻击者的阵容实例 ID、爻光的「好活当赏」、本次耗点情况和爻光的升格状态决定附伤。
    fn additional(
        &self,
        attacker: &str,
        points: f64,
        spent_sp: bool,
        promoted: &dyn Fn() -> bool,
    ) -> Option<Additional>;

    /// 计算附伤基础量。每次触发前重新读取攻击者和持有者的欢愉度，分别传入 `attacker` 和 `owner`。
    fn damage(
        &self,
        hit: &Additional,
        level: f64,
        multiplier: f64,
        attacker: f64,
        owner: f64,
    ) -> f64;
}

/// 建场时按持有者保存的支援参数。
///
/// 时刻后回能和团队伤害加成要求持有者存活。银狼的全弱点修正随配置常驻。
#[derive(Clone, Copy)]
pub(crate) struct Support {
    pub basic_borrow: f64,
    /// 对敌方常驻附加全部弱点，并按同一规则修正基础抗性。
    pub all_weaknesses: Option<fn(f64) -> f64>,
    pub after_moment_energy: Option<f64>,
    pub grants_team_speed: bool,
    pub elation_defense_ignore: f64,
    pub extra_moment_multiplier: f64,
    pub team_merrymaking: f64,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            basic_borrow: 0.,
            all_weaknesses: None,
            after_moment_energy: None,
            grants_team_speed: false,
            elation_defense_ignore: 0.,
            extra_moment_multiplier: 1.,
            team_merrymaking: 0.,
        }
    }
}

/// 仅供砂金·戏浪、爻光和银狼 LV.999 使用的属性、事件和欢愉技替换规则。
///
/// 引擎为已安装专属规则的参战者核对基础欢愉技、参演记录和变量键。
/// 其他欢愉角色通过 [`crate::model::CharacterSetup::register_elation_skill`] 登记技能参数，
/// 通过 [`crate::model::CharacterSetup::register_performer`] 登记参演动作。
#[deprecated(
    note = "仅维护砂金·戏浪、爻光和银狼 LV.999。新欢愉技用 register_elation_skill 和 register_performer 登记"
)]
pub(crate) trait Performer: Sync {
    /// 返回持有者动作表和阿哈时刻参演记录共用的基础欢愉技 ID。
    fn base(&self) -> &'static str;
    /// 创建持有者的资源与私有状态。建场时缺少任一键都会报错。
    fn counters(&self) -> Option<Counters> {
        None
    }
    /// 返回持有者身上的结界修饰器 ID。声明结界后，引擎仅在持有者存活时计算我方加成。
    fn field(&self) -> Option<&'static str> {
        None
    }
    /// 返回结界分享的属性比例。引擎以持有者计入自身加成、尚未分享的属性值为基数。
    fn field_share(&self, _stat: Attribute, _active: bool) -> f64 {
        0.
    }
    /// 提供完整攻击结束时的附伤规则，多个攻击组共用一次触发判定。
    fn attack_bonus(&self) -> Option<&dyn AttackBonus> {
        None
    }
    fn support(&self) -> Support {
        Support::default()
    }
    /// 声明 [`Context::add_team_modifier`] 使用的效果，须向全体我方添加一层已登记的修饰器。
    fn team_modifier(&self) -> Option<&'static Effect> {
        None
    }
    /// 判断该属性是否需要计算本规则的加成。
    fn affects(&self, stat: Attribute) -> bool;
    /// 为未声明结界的规则筛选目标。前两项表示目标是否为本人、是否为敌方，`alive` 表示持有者存活。
    fn applies(&self, _own: bool, enemy: bool, alive: bool) -> bool {
        alive && !enemy
    }
    /// 用目标面板和持有者变量计算属性增量，结界分享由引擎另行叠加。
    fn bonus(&self, stat: Attribute, panel: Panel, values: &dyn Values) -> f64;
    /// 为银狼 LV.999 绑定同一实例的 [`SkillRules`] 和动态变量写入规则。
    fn unit_rules(&self) -> Option<crate::model::UnitRules<'_>> {
        None
    }
    /// 响应我方动作事件，动作 ID 属于触发事件的行动者。
    fn on_event(&self, _ctx: &mut dyn Context, _action: &str, _event: Event) -> Result<(), String> {
        Ok(())
    }
    /// 施放前按当前状态选择替代欢愉技。返回的 ID 须指向本人动作表中的欢愉技。
    fn replacement(
        &self,
        _action: &str,
        _values: &dyn Values,
        _in_moment: bool,
    ) -> Option<&'static str> {
        None
    }
    /// 判断是否有待施放的欢愉技。引擎复核行动权限，砂金·戏浪在时刻外实际施放时扣次。
    fn pending(&self, _values: &dyn Values) -> bool {
        false
    }
}

/// 引擎向银狼 LV.999 派发的技能事件。笑点和「好活当赏」传本次获得量，战技点传本次消耗量。
///
/// 施放和获得「好活当赏」只通知本人。除施放和控制外，事件要求持有者存活。
#[derive(Clone, Copy)]
pub(crate) enum UnitEvent {
    Cast(ActionKind),
    Punchlines(f64),
    Banger(f64),
    Spent(u8),
    /// 控制生效时分别标明来源和目标是否属于我方。
    Control {
        source_ally: bool,
        target_ally: bool,
    },
}

/// 仅供银狼 LV.999 使用的动作权限、属性修正和技能结算规则。
///
/// [`Performer::unit_rules`] 将技能和变量绑定到同一名银狼。引擎通过 [`UnitContext`]
/// 派发事件，通过 [`AttackContext`] 结算盲盒和弹幕。
#[deprecated(
    note = "仅维护银狼 LV.999 的技能规则。新角色用 add_trigger 登记事件响应，用 require_action_modifier 限制动作"
)]
pub(crate) trait SkillRules: Sync {
    /// 按变身状态和隐藏分检查动作 ID，引擎另行检查通用的施放条件。
    fn allows_action(&self, id: &str, values: &dyn Values) -> bool;
    /// 返回当前隐藏分对货币战争面板的伤害加成。
    fn damage_bonus(&self, value: f64) -> f64;
    /// 返回修正后的暴击率或暴击伤害。计算溢出转化时，`raw_rate` 读取隐藏分生效前的暴击率。
    fn crit(
        &self,
        stat: Attribute,
        value: f64,
        values: &dyn Values,
        raw_rate: &dyn Fn() -> Result<f64, String>,
    ) -> Result<f64, String>;
    /// 判断当前形态是否免疫指定状态。
    fn immune(&self, kind: StatusKind, values: &dyn Values) -> bool;
    /// 修正本次欢愉伤害采用的点数。`own_moment` 表示当前由本人施放欢愉技，含时刻外施放。
    fn moment_points(&self, points: f64, own_moment: bool, values: &dyn Values) -> f64;
    /// 返回当前动作的额外增笑。动作由其他单位施放时，`kind` 为 `None`。
    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64;
    /// 响应已按来源和存活条件筛选的事件，更新本人变量或执行效果。
    fn react(&self, event: UnitEvent, ctx: &mut dyn UnitContext) -> Result<(), String>;
    /// 若弹幕等待续打，校验剩余进度后返回资源编号和待写入的新值。非法进度返回错误。
    ///
    /// 引擎确认本人能行动且有可选敌人后，先写入新值，再将额外回合入队。
    fn continuation(&self, values: &dyn Values) -> Result<Option<(ResourceId, f64)>, String>;
    /// 在当前攻击内依次结算技能各段，弹幕中途清场时将剩余进度写入本人变量。
    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        action: &str,
        attack: SkillAttack,
    ) -> Result<(), String>;
}

/// 银狼 LV.999 的攻击效果。`Area` 结算盲盒群攻，`Sequence` 结算强化普攻的弹幕。
pub(crate) enum SkillAttack {
    Area { technique: bool },
    Sequence,
}

/// 银狼 LV.999 处理事件和攻击时共用的变量与效果操作。
///
/// 引擎固定持有者和动作 ID。事件来自队友时，变量读写和效果施放仍归银狼本人。
pub(crate) trait UnitContext: Values {
    /// 判断引擎指定的行动者是否为本人。团队笑点和控制事件未指定行动者，返回 `false`。
    fn own(&self) -> bool;
    /// 将 `value` 作为持有者指定资源编号的新值写入，非有限值会在写入前返回错误。
    ///
    /// 引擎先按变量规则限幅再写入。实际值变化时，按规则使伤害面板缓存失效，
    /// 或在变量从零转正时延长增益。持有者存活且数值增加时，最后结算已登记的奖励。
    /// 奖励执行失败会返回错误，之前的写入保留。
    fn write(&mut self, slot: ResourceId, value: f64) -> Result<(), String>;
    fn promoted(&self) -> bool;
    /// 返回本次欢愉伤害采用的点数，已计入 [`SkillRules::moment_points`] 的修正。
    fn points(&self) -> f64;
    /// 以本人为施放者，沿用当前动作 ID 顺序执行效果。未指定动作时使用基础欢愉技 ID。
    fn effects(&mut self, effects: &[Effect]) -> Result<(), String>;
}

/// 供银狼 LV.999 在一次攻击中查询实时状态、抽取落点并逐段结算命中。
///
/// 角色决定各段顺序，引擎维护随机流、目标作用域和伤害累计值。
pub(crate) trait AttackContext: UnitContext {
    fn alive(&self) -> bool;
    /// 判断当前是否为额外回合。弹幕续打时，原施放回合的类型保存在进度变量中。
    fn extra_turn(&self) -> bool;
    /// 按当前动作的 [`Target::AllEnemies`] 选取规则统计敌人数。
    fn enemy_count(&mut self) -> Result<usize, String>;
    /// 返回本人各批尚未到期的「好活当赏」总量。
    fn banger(&self) -> f64;
    fn skill_points(&self) -> f64;
    /// 用指定点数计算包含团队与当前动作增笑的欢愉伤害倍率。
    fn multiplier(&self, points: f64) -> f64;
    fn attack_power(&self) -> Result<f64, String>;
    /// 返回当前攻击累计的伤害，排除持续伤害和派生真实伤害。两次读数之差可用于计算盲盒附伤。
    fn damage_total(&self) -> f64;
    /// 从效果随机流等概率抽取闭区间整数。上下限相等时直接返回该值，逆序时返回错误。
    fn draw(&mut self, min: u32, max: u32) -> Result<u32, String>;
    /// 将本人有剩余时长的增益延长一个计时单位。
    fn extend_buffs(&mut self);
    /// 等概率选取一名敌人，在回调内将 [`Target::ContextTarget`] 绑定到该敌人。
    ///
    /// 无可选目标时返回错误。回调返回后恢复外层目标，成功时结算本段的收尾事件。
    fn random_segment(
        &mut self,
        hit: &mut dyn FnMut(&mut dyn AttackContext) -> Result<(), String>,
    ) -> Result<(), String>;
    /// 以已算好的基础伤害量结算一次直伤。
    fn direct_hit(&mut self, element: Element, base: f64, target: Target) -> Result<(), String>;
    /// 以技能倍率结算一次欢愉伤害，由引擎读取等级基础伤害、当前点数和欢愉度。
    fn elation_hit(&mut self, element: Element, ratio: f64, target: Target) -> Result<(), String>;
    /// 在当前命中内按指定元素削韧，击破时使用传入的击破伤害配置。
    fn toughness(
        &mut self,
        element: Element,
        amount: f64,
        break_damage: BreakDamage,
        target: Target,
    ) -> Result<(), String>;
    /// 对当前生命值最高的敌人造成真实伤害。生命值相同取下标较小者，无目标时跳过。
    fn true_damage_highest_hp(&mut self, amount: f64) -> Result<(), String>;
}
