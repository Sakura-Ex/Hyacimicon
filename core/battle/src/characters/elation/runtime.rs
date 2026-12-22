//! 欢愉技持有者在建场时绑定。计数槽位仅对应本监听者声明的键。
use crate::{
    elements::Element,
    mechanics::attributes::Attribute,
    model::{ActionKind, Effect},
};

pub(crate) struct Panel {
    pub own: bool,
    pub field_active: bool,
    pub grants_team_speed: bool,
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

/// 完整攻击结束后确定附伤。每次触发前重新读取攻击者和持有者的欢愉度。
pub(crate) struct Additional {
    pub action: &'static str,
    pub element: Element,
    pub repeats: u8,
    pub all_targets: bool,
    pub ratio: f64,
}

pub(crate) trait AttackBonus: Sync {
    fn additional(
        &self,
        attacker: &str,
        points: f64,
        spent_sp: bool,
        promoted: &dyn Fn() -> bool,
    ) -> Option<Additional>;

    fn damage(
        &self,
        hit: &Additional,
        level: f64,
        multiplier: f64,
        attacker: f64,
        owner: f64,
    ) -> f64;
}

/// 建场时按来源保存。生效时再检查持有者是否存活。
#[derive(Clone, Copy)]
pub(crate) struct Support {
    pub after_moment_energy: Option<f64>,
    pub grants_team_speed: bool,
    pub elation_defense_ignore: f64,
    pub extra_moment_multiplier: f64,
    pub team_merrymaking: f64,
}

impl Default for Support {
    fn default() -> Self {
        Self {
            after_moment_energy: None,
            grants_team_speed: false,
            elation_defense_ignore: 0.,
            extra_moment_multiplier: 1.,
            team_merrymaking: 0.,
        }
    }
}

pub(crate) trait Performer: Sync {
    fn base(&self) -> &'static str;
    fn counters(&self) -> &'static [&'static str] {
        &[]
    }
    fn field(&self) -> Option<&'static str> {
        None
    }
    fn field_share(&self, _stat: Attribute, _active: bool) -> f64 {
        0.
    }
    fn attack_bonus(&self) -> Option<&dyn AttackBonus> {
        None
    }
    fn support(&self) -> Support {
        Support::default()
    }
    fn team_modifier(&self) -> Option<&'static Effect> {
        None
    }
    fn affects(&self, stat: Attribute) -> bool;
    fn bonus(&self, stat: Attribute, panel: Panel) -> f64;
    fn on_event(&self, _ctx: &mut dyn Context, _action: &str, _event: Event) -> Result<(), String> {
        Ok(())
    }
    fn replacement(
        &self,
        _action: &str,
        _values: &dyn Values,
        _in_moment: bool,
    ) -> Option<&'static str> {
        None
    }
    fn pending(&self, _values: &dyn Values) -> bool {
        false
    }
}
