//! 忆灵联动入口。规则保留各自的实例状态，角色仅通过 Battle 请求战斗操作。
//! 会触发嵌套结算的操作不能持有联动状态的借用，返回后重新读取当前绑定。
pub(crate) use super::registry::Links;
use crate::{mechanics::attributes::Attribute, model::*};

/// 由开场监听向对应的主人发送，使用执行时的面板和能量。
#[derive(Clone, Copy, Debug)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(rename_all = "snake_case")
)]
pub enum LinkSignal {
    OpeningEnergy,
    Technique,
}

/// 联动规则可读取的战况及可提交的操作。计时、伤害和行动轴始终由引擎维护。
pub(crate) trait Battle<'a> {
    fn links(&self) -> &Links<'a>;
    fn links_mut(&mut self) -> &mut Links<'a>;
    fn alive(&self, i: usize) -> bool;
    fn energy(&self, i: usize) -> (f64, f64);
    fn max_hp(&self, i: usize) -> f64;
    fn recharge(
        &mut self,
        actor: usize,
        to: usize,
        id: &str,
        amount: f64,
        fixed: bool,
    ) -> Result<(), String>;
    fn apply(
        &mut self,
        actor: usize,
        id: &str,
        target: Option<usize>,
        effect: Effect,
    ) -> Result<(), String>;
    fn first(&mut self, actor: usize, id: &str, target: Target) -> Result<Option<usize>, String>;
    fn summon(&mut self, owner: usize, id: &str) -> Result<(), String>;
    fn advance(&mut self, i: usize);
    fn invalidate_speed(&mut self, i: usize);
    fn refresh(&mut self, actors: &[usize]) -> Result<(), String>;
    fn timer(&mut self, owner: usize, key: &str, speed: f64, expiry: Effect) -> Result<(), String>;
    fn cancel(&mut self, owner: usize, key: &str);
    fn current_source(&self, actor: usize) -> Option<usize>;
    fn form(&self, owner: usize) -> Option<&UltimateForm>;
    fn value(&self, i: usize, key: &str) -> Option<f64>;
    fn clear(&mut self, i: usize, key: &str);
    fn applied(&self, actor: usize, to: usize, key: &str) -> bool;
    fn true_hit(
        &mut self,
        actor: usize,
        target: usize,
        action: &str,
        amount: f64,
    ) -> Result<(), String>;
    fn attacked(&self) -> &[usize];
    fn target(&self) -> Option<usize>;
}

pub(crate) enum Event<'e> {
    Signal(usize, LinkSignal),
    Exit(usize),
    Cast(usize, &'e Action),
    GroupEnd(usize, &'e str),
    End(usize, &'e Action, bool),
}

/// 只读查询。加成累加，限制条件取交集，免疫取并集。
pub(super) enum Query<'q> {
    Allows(usize, &'q str, &'q mut bool),
    Combo(usize, &'q mut f64),
    Project(usize, &'q dyn Fn(usize) -> bool, &'q mut UnitResult),
    Preferred(usize, &'q str, &'q mut Option<usize>),
    Auto(
        usize,
        &'q str,
        &'q dyn Fn(usize) -> (f64, f64),
        &'q mut bool,
    ),
    Immune(usize, StatusKind, &'q mut bool),
    Attribute {
        actor: usize,
        stat: Attribute,
        alive: &'q dyn Fn(usize) -> bool,
        base: &'q dyn Fn(usize) -> f64,
        speed: &'q dyn Fn(usize) -> f64,
        bonus: &'q mut f64,
    },
    Hit(
        usize,
        &'q str,
        &'q dyn Fn() -> f64,
        &'q mut f64,
        &'q mut Option<usize>,
    ),
}

/// 仅更新联动自身状态，不发起嵌套战斗结算。
pub(super) enum Notice<'e> {
    Before(Option<usize>, bool),
    After,
    Attack(usize, &'e str, Option<usize>),
    Record(usize, usize, f64),
}

impl Links<'_> {
    pub(crate) fn allows(&self, i: usize, id: &str) -> bool {
        let mut v = true;
        self.query(Query::Allows(i, id, &mut v));
        v
    }
    pub(crate) fn before(&mut self, i: Option<usize>, ally: bool) {
        self.notify(Notice::Before(i, ally))
    }
    pub(crate) fn after_action(&mut self) {
        self.notify(Notice::After)
    }
    pub(crate) fn combo_rate(&self, i: usize) -> f64 {
        let mut v = 0.;
        self.query(Query::Combo(i, &mut v));
        v
    }
    pub(crate) fn project(&self, i: usize, alive: impl Fn(usize) -> bool, out: &mut UnitResult) {
        self.query(Query::Project(i, &alive, out))
    }
    pub(crate) fn preferred(&self, i: usize, id: &str) -> Option<usize> {
        let mut v = None;
        self.query(Query::Preferred(i, id, &mut v));
        v
    }
    pub(crate) fn auto(&self, i: usize, id: &str, hp: impl Fn(usize) -> (f64, f64)) -> bool {
        let mut v = true;
        self.query(Query::Auto(i, id, &hp, &mut v));
        v
    }
    pub(crate) fn immune(&self, i: usize, kind: StatusKind) -> bool {
        let mut v = false;
        self.query(Query::Immune(i, kind, &mut v));
        v
    }
    pub(crate) fn attribute(
        &self,
        i: usize,
        stat: Attribute,
        alive: impl Fn(usize) -> bool,
        base: impl Fn(usize) -> f64,
        speed: impl Fn(usize) -> f64,
    ) -> f64 {
        let mut v = 0.;
        self.query(Query::Attribute {
            actor: i,
            stat,
            alive: &alive,
            base: &base,
            speed: &speed,
            bonus: &mut v,
        });
        v
    }
    pub(crate) fn attack_start(&mut self, i: usize, id: &str, target: Option<usize>) {
        self.notify(Notice::Attack(i, id, target))
    }
    pub(crate) fn before_hit(
        &self,
        i: usize,
        id: &str,
        speed: impl Fn() -> f64,
        bonus: &mut f64,
    ) -> Option<usize> {
        let mut v = None;
        self.query(Query::Hit(i, id, &speed, bonus, &mut v));
        v
    }
    pub(crate) fn record(&mut self, index: usize, target: usize, amount: f64) {
        self.notify(Notice::Record(index, target, amount))
    }
}
