//! 欢愉技持有者在建场时绑定。计数槽位仅对应本监听者声明的键。
use crate::{
    elements::Element,
    mechanics::attributes::Attribute,
    model::{ActionKind, BreakDamage, Effect, StatusKind, Target},
};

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
    fn applies(&self, _own: bool, enemy: bool, alive: bool) -> bool {
        alive && !enemy
    }
    fn bonus(&self, stat: Attribute, panel: Panel, values: &dyn Values) -> f64;
    fn unit_rules(&self) -> Option<crate::model::UnitRules<'_>> {
        None
    }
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

/// 带持久变量的动作规则。事件来源、存活门槛与写入对象由引擎绑定。
#[derive(Clone, Copy)]
pub(crate) enum UnitEvent {
    Cast(ActionKind),
    Punchlines(f64),
    Banger(f64),
    Spent(u8),
    Control {
        source_ally: bool,
        target_ally: bool,
    },
}

pub(crate) trait SkillRules: Sync {
    fn allows_action(&self, id: &str, values: &dyn Values) -> bool;
    fn damage_bonus(&self, value: f64) -> f64;
    fn crit(
        &self,
        stat: Attribute,
        value: f64,
        values: &dyn Values,
        raw_rate: &dyn Fn() -> Result<f64, String>,
    ) -> Result<f64, String>;
    fn immune(&self, kind: StatusKind, values: &dyn Values) -> bool;
    fn moment_points(&self, points: f64, own_moment: bool, values: &dyn Values) -> f64;
    fn merrymaking(&self, kind: Option<ActionKind>, values: &dyn Values) -> f64;
    fn react(&self, event: UnitEvent, ctx: &mut dyn UnitContext) -> Result<(), String>;
    fn continuation(&self, values: &dyn Values) -> Option<(usize, f64)>;
    fn attack(
        &self,
        ctx: &mut dyn AttackContext,
        action: &str,
        attack: SkillAttack,
    ) -> Result<(), String>;
}

pub(crate) enum SkillAttack {
    Area { technique: bool },
    Sequence,
}

pub(crate) trait UnitContext: Values {
    fn own(&self) -> bool;
    fn write(&mut self, slot: usize, value: f64) -> Result<(), String>;
    fn promoted(&self) -> bool;
    fn points(&self) -> f64;
    fn effects(&mut self, effects: &[Effect]) -> Result<(), String>;
}

/// 当前动作的受限操作。随机落点和目标作用域始终由引擎维护。
pub(crate) trait AttackContext: UnitContext {
    fn alive(&self) -> bool;
    fn extra_turn(&self) -> bool;
    fn enemy_count(&mut self) -> Result<usize, String>;
    fn banger(&self) -> f64;
    fn skill_points(&self) -> f64;
    fn multiplier(&self, points: f64) -> f64;
    fn attack_power(&self) -> Result<f64, String>;
    fn damage_total(&self) -> f64;
    fn draw(&mut self, min: u32, max: u32) -> Result<u32, String>;
    fn extend_buffs(&mut self);
    fn random_segment(
        &mut self,
        hit: &mut dyn FnMut(&mut dyn AttackContext) -> Result<(), String>,
    ) -> Result<(), String>;
    fn direct_hit(&mut self, element: Element, base: f64, target: Target) -> Result<(), String>;
    fn elation_hit(&mut self, element: Element, ratio: f64, target: Target) -> Result<(), String>;
    fn toughness(
        &mut self,
        element: Element,
        amount: f64,
        break_damage: BreakDamage,
        target: Target,
    ) -> Result<(), String>;
    fn true_damage_highest_hp(&mut self, amount: f64) -> Result<(), String>;
}
