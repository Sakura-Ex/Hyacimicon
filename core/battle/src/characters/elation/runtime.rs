//! 欢愉技持有者在建场时绑定。计数槽位仅对应本监听者声明的键。
use crate::{
    mechanics::attributes::Attribute,
    model::{ActionKind, Effect},
};

pub(crate) struct Panel {
    pub own: bool,
    pub front: bool,
    pub speed: f64,
    pub base_speed: f64,
    pub promoted: bool,
    pub enhanced: bool,
}

#[derive(Clone, Copy)]
pub(crate) enum Event {
    Cast(ActionKind),
    AttackEnd { insert_hit: bool },
    ActionEnd(ActionKind),
}

pub(crate) trait Values {
    fn value(&self, slot: usize) -> f64;
}

/// 引擎固定持有者与动作来源。角色决定各项结算的顺序。
pub(crate) trait Context: Values {
    fn set_value(&mut self, slot: usize, value: f64);
    fn own(&self) -> bool;
    fn front(&self) -> bool;
    fn in_moment(&self) -> bool;
    fn promoted(&self) -> bool;
    fn enhanced(&self) -> bool;
    fn gain_banger(&mut self, amount: f64) -> Result<(), String>;
    fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String>;
    fn gain_punchlines(&mut self, amount: f64) -> Result<(), String>;
    fn add_team_modifier(&mut self) -> Result<(), String>;
}

pub(crate) trait Performer: Sync {
    fn base(&self) -> &'static str;
    fn counters(&self) -> &'static [&'static str];
    fn team_modifier(&self) -> Option<&'static Effect> {
        None
    }
    fn affects(&self, stat: Attribute) -> bool;
    fn bonus(&self, stat: Attribute, panel: Panel) -> f64;
    fn on_event(&self, ctx: &mut dyn Context, action: &str, event: Event) -> Result<(), String>;
    fn replacement(
        &self,
        action: &str,
        values: &dyn Values,
        in_moment: bool,
    ) -> Option<&'static str>;
    fn pending(&self, values: &dyn Values) -> bool;
}
