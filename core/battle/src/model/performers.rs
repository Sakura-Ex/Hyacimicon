//! 定义欢愉参演者的战斗规则接口。
//!
//! 建场时按参战实例收集 [`registration::Rule`]，按属性和事件分别登记。
//! 事件可来自队友，所有资源编号始终指向规则持有者的动态变量。
use crate::{
    elements::Element,
    model::{BreakDamage, Effect, Target},
};

/// 计算属性加成时的目标面板。`own` 表示目标是持有者，升格状态取自持有者。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) struct Panel {
    pub own: bool,
    pub enemy: bool,
    pub front: bool,
    pub speed: f64,
    pub base_speed: f64,
    pub promoted: bool,
    pub enhanced: bool,
}

pub(crate) mod registration;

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

/// 参演实例各自持有一组连续数值。场景名称按角色声明的顺序对应本地编号。
#[derive(Clone)]
pub(crate) struct Counters {
    keys: &'static [&'static str],
    values: Box<[f64]>,
}

impl Counters {
    #[cfg(any(feature = "roster", test))]
    pub(crate) fn new(keys: &'static [&'static str]) -> Self {
        Self {
            keys,
            values: vec![0.; keys.len()].into_boxed_slice(),
        }
    }
    pub(crate) fn keys(&self) -> &'static [&'static str] {
        self.keys
    }
}

impl std::ops::Index<ResourceId> for Counters {
    type Output = f64;

    fn index(&self, id: ResourceId) -> &Self::Output {
        &self.values[id.index()]
    }
}

impl std::ops::IndexMut<ResourceId> for Counters {
    fn index_mut(&mut self, id: ResourceId) -> &mut Self::Output {
        &mut self.values[id.index()]
    }
}

/// 按持有者读取当前资源。未登记资源的参演者返回空。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) trait Values {
    fn counters(&self) -> Option<&Counters>;

    fn value(&self, id: ResourceId) -> f64 {
        self.counters().expect("bound performer")[id]
    }
}

/// 参演者响应动作时更新自己的状态，再向持有者或队伍发放奖励。
///
/// [`Self::own`] 判断行动者是否为持有者，[`Self::front`] 判断行动者是否在前台。
/// 升格和「好活当赏」归持有者，笑点和阿哈时刻的速度由全队共享。
/// 增加「好活当赏」、笑点或时刻速度时，传入的增量须为有限非负数。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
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
    /// 增加全队笑点并派发 笑点获得事件。
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String>;
    /// 以持有者为来源施加 [`registration::Rule::TeamModifier`] 声明的效果，未声明时返回错误。
    fn add_team_modifier(&mut self) -> Result<(), String>;
}

/// 一次完整攻击触发的附伤配置。每次重复从原命中名单中选取仍存活的敌人。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) struct Additional {
    pub action: &'static str,
    pub element: Element,
    pub repeats: u8,
    pub all_targets: bool,
    pub ratio: f64,
}

/// 攻击后附伤规则。伤害来源沿用原攻击者。
pub(crate) trait AttackBonus: Sync {
    /// 根据攻击者的阵容实例 ID、持有者的「好活当赏」、本次耗点情况和持有者的升格状态决定附伤。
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

/// 参演者的攻击效果。`Area` 结算盲盒群攻，`Sequence` 结算强化普攻的弹幕。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) enum SkillAttack {
    Area { technique: bool },
    Sequence,
}

/// 参演者处理事件和攻击时共用的变量与效果操作。
///
/// 引擎固定持有者和动作 ID。事件来自队友时，变量读写和效果施放仍归持有者。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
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
    /// 返回本次欢愉伤害采用的点数，已计入 [`registration::MomentPoints`] 的修正。
    fn points(&self) -> f64;
    /// 以本人为施放者，沿用当前动作 ID 顺序执行效果。未指定动作时使用基础欢愉技 ID。
    fn effects(&mut self, effects: &[Effect]) -> Result<(), String>;
}

/// 供参演者在一次攻击中查询实时状态、抽取落点并逐段结算命中。
///
/// 角色决定各段顺序，引擎维护随机流、目标作用域和伤害累计值。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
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
