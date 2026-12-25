//! 角色声明本人使用的规则。建场时引擎补入持有者并验证资源与效果。
//! 角色只能取得当前回调对应的上下文，不能指定其他实例的变量或修改分发表。
use super::*;
use crate::{
    mechanics::attributes::Attribute,
    model::{ActionKind, DynamicValueRule, StatusKind},
};

/// 基础欢愉技用于校验参演身份，也是无动作来源时的默认动作。
pub(crate) struct Registration<'a> {
    pub base: &'static str,
    pub counters: Option<Counters>,
    pub rules: Vec<Rule<'a>>,
}

/// 当前动作的施放、攻击组结束、行动结束分别登记，追加命中标志按组重置。
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) struct Cast(pub ActionKind);
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心分派事件，角色实现启用后读取载荷")
)]
pub(crate) struct AttackEnd(pub bool);
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心分派事件，角色实现启用后读取载荷")
)]
pub(crate) struct ActionEnd(pub ActionKind);
/// 本次获得量或消耗量，保持引擎原始精度。
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) struct Punchlines(pub f64);
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心分派事件，角色实现启用后读取载荷")
)]
pub(crate) struct Banger(pub f64);
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心分派事件，角色实现启用后读取载荷")
)]
pub(crate) struct Spent(pub u8);
/// 控制来源和目标的阵营。
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) struct Control {
    pub source_ally: bool,
    pub target_ally: bool,
}

/// 响应我方非开场动作。只允许存活的持有者修改自己的计数和发放奖励。
pub(crate) trait OnAction<E>: Sync {
    fn handle(&self, ctx: &mut dyn Context, action: &str, event: E) -> Result<(), String>;
}
/// 按事件来源写入本人资源或施放效果。施放和控制允许持有者已退场。
pub(crate) trait OnUnit<E>: Sync {
    fn handle(&self, ctx: &mut dyn UnitContext, event: E) -> Result<(), String>;
}
/// 计算已登记属性的增量，结界分享由引擎在自身增量之后计算。
pub(crate) trait Bonus: Sync {
    fn bonus(&self, stat: Attribute, panel: Panel, values: &dyn Values) -> f64;
}
/// 读取隐藏分生效前的暴击率，避免溢出转换递归。
pub(crate) trait Critical: Sync {
    fn adjust(
        &self,
        stat: Attribute,
        value: f64,
        values: &dyn Values,
        raw_rate: &dyn Fn() -> Result<f64, String>,
    ) -> Result<f64, String>;
}
/// 按当前变量值计算货币战争面板增伤。
pub(crate) trait Amplification: Sync {
    fn damage_bonus(&self, value: f64) -> f64;
}
/// 在当前攻击内结算各段，清场时可记录下一波的剩余进度。
pub(crate) trait SpecialAttack: Sync {
    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        action: &str,
        attack: SkillAttack,
    ) -> Result<(), String>;
}
/// 自身常驻加成与要求来源存活的团队加成分别筛选。
#[derive(Clone, Copy)]
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) enum Scope {
    Allies,
    Personal,
    Enemies,
}
/// 施放前读取持有者状态，替换后的动作仍需通过引擎权限检查。
pub(crate) trait Replacement: Sync {
    fn replacement(
        &self,
        action: &str,
        values: &dyn Values,
        in_moment: bool,
    ) -> Option<&'static str>;
}
/// 修正本人施放欢愉技时的计分。
pub(crate) trait MomentPoints: Sync {
    fn points(&self, points: f64, own: bool, values: &dyn Values) -> f64;
}
/// 按本人当前动作和形态计算增笑。
pub(crate) trait Merrymaking: Sync {
    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64;
}
pub(crate) type Continuation = fn(&dyn Values) -> Result<Option<(ResourceId, f64)>, String>;

/// 建场声明按顺序消费。事件参数类型决定处理器能读取的内容。
#[cfg_attr(
    not(feature = "roster"),
    expect(dead_code, reason = "核心保留事件分派接口，角色实现启用后读取")
)]
pub(crate) enum Rule<'a> {
    Attribute(Attribute, Scope, &'a dyn Bonus),
    /// 持有者的结界存在时，先应用可选的团队增量，再按比例分享来源属性。
    Field(&'static str, Attribute, f64, Option<&'a dyn Bonus>),
    AttackBonus(&'a dyn AttackBonus),
    TeamModifier(&'static Effect),
    Cast(&'a dyn OnAction<Cast>),
    AttackEnd(&'a dyn OnAction<AttackEnd>),
    ActionEnd(&'a dyn OnAction<ActionEnd>),
    Pending(fn(&dyn Values) -> bool),
    Replace(&'a dyn Replacement),
    AfterMoment(f64),
    TeamSpeed,
    DefenseIgnore(f64),
    ExtraMultiplier(f64),
    TeamMerrymaking(f64),
    BasicBorrow(f64),
    Weakness(fn(f64) -> f64),
    Values(&'static [DynamicValueRule]),
    Allows(fn(&str, &dyn Values) -> bool),
    Immune(fn(StatusKind, &dyn Values) -> bool),
    Critical(&'a dyn Critical),
    Amplification(&'a dyn Amplification),
    MomentPoints(&'a dyn MomentPoints),
    Merrymaking(&'a dyn Merrymaking),
    UnitCast(&'a dyn OnUnit<Cast>),
    Punchlines(&'a dyn OnUnit<Punchlines>),
    Banger(&'a dyn OnUnit<Banger>),
    Spent(&'a dyn OnUnit<Spent>),
    Control(&'a dyn OnUnit<Control>),
    /// 敌方补位或换波后，用连携行动接续尚未打完的攻击。
    Continue(Continuation),
    Attack(&'a dyn SpecialAttack),
}
