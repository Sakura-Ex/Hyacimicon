//! 角色、光锥和遗器套装共用的单位装配接口。
//! 装配方为每次安装提供 [`UnitSetup`]。回调通过 [`UnitSource`]
//! 识别来源，登记本场变量和监听器。完整装备示例见 [`crate::content::UnitCatalog`]。

use super::*;
use crate::modifiers::ModifierDefinition;
use crate::variables::{VariableId, VariableRegistrar};

/// 同一单位的效果来源。同一套装的各件数效果共用一个来源。
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum UnitSource {
    /// 当前角色及其玩法形态。
    Character,
    /// 当前单位装备的光锥。
    LightCone,
    /// 当前单位穿戴的指定遗器套装。
    RelicSet(RelicSetId),
}

impl UnitSource {
    fn prefix(self) -> String {
        match self {
            Self::Character => "character.".into(),
            Self::LightCone => "cone.".into(),
            Self::RelicSet(id) => format!("relic.{}.", id.raw()),
        }
    }

    fn scoped_name(self, local: &str) -> Result<String, String> {
        if local.trim().is_empty() {
            return Err("empty unit source local name".into());
        }
        Ok(format!("{}{local}", self.prefix()))
    }
}

pub(super) fn register_modifier_trigger(
    mechanics: &mut Mechanics,
    id: &str,
    trigger: ModifierTrigger,
) -> Result<(), String> {
    if !mechanics.modifier_definitions.contains_key(id) {
        return Err(format!("unknown trigger modifier {id}"));
    }
    if trigger.event.is_global() {
        return Err(format!("modifier {id} requires a unit event"));
    }
    mechanics
        .modifier_triggers
        .entry(id.into())
        .or_default()
        .push(trigger);
    Ok(())
}

/// 在安装回调中只读访问持有者，按当前来源登记变量、修饰器和触发器。
///
/// 装配方借出本次安装的场景副本。用 [`crate::variables::VariableRegistrar::variable`]
/// 登记有限初值，局部名须包含非空白字符且在该持有者的同一来源内唯一。
/// 将登记错误用 `?` 返回给装配方，整队修改会随副本一起丢弃。
///
/// 各来源共用持有者的变量布局，登记名分别加上 `character.`、`cone.`
/// 或 `relic.<套装编号>.` 前缀。绑定变量时传入局部名即可。
///
/// # 跨单位访问
///
/// 局部槽号只在持有者的布局内有效。读取跟随当前求值单位，写入跟随施放者。
/// 例如在队友身上求值时，持有者的槽号可能读到队友的同号变量。
/// 跨单位访问应明确指定目标，并使用带来源前缀的具名表达式或效果。
/// 重新装配时应重新绑定槽号。
///
/// # 示例
///
/// 监听器归属错误时，连同回调先前登记的变量一起回滚。更正回调后可在原场景重试。
///
/// ```
/// use battle_core::content::*;
/// use battle_core::model::{BattleEvent, Trigger};
/// use battle_core::variables::VariableRegistrar;
/// # use battle_core::model::{Scenario, SkillPoints, Stats};
/// # let stats = Stats {
/// #     level: 80, max_hp: 3000., attack: 1500., defense: 900., speed: 100., taunt: 1.,
/// #     crit_rate: 0., crit_damage: 0., damage_bonus: 0., defense_reduction: 0.,
/// #     defense_ignore: 0., resistance: 0., resistance_penetration: 0., vulnerability: 0.,
/// #     damage_reduction: 0., independent_multiplier: 1., toughness_broken: false,
/// #     healing_bonus: 0., incoming_healing_bonus: 0., shield_bonus: 0.,
/// # };
/// # let mut scene = Scenario {
/// #     mechanics: Default::default(), max_av: 1000., max_actions: 100,
/// #     ally_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     enemy_skill_points: SkillPoints { initial: 0, maximum: 5 },
/// #     allies: vec![], waves: vec![],
/// # };
/// let id = LightConeId::new(1).unwrap();
/// let mut clara = UnitDefinition::new(1107, stats);
/// clara.light_cone = Some(LightConeBuild { id, superimposition: 1 });
/// let units = [clara];
/// let mut rule = LightConeRule {
///     #[cfg(feature = "diagnostics")]
///     name: "示例光锥",
///     id,
///     target: LightConeTarget::Front(CharacterPath::Destruction),
///     install: |setup, _| {
///         setup.variable("charge", 1.)?;
///         setup.add_trigger_at(0, Trigger::new(battle_core::model::UnitId(1), BattleEvent::BattleStart, vec![]))
///     },
/// };
/// let catalog = UnitCatalog { light_cones: &[rule], relic_sets: &[] };
/// let err = scene.install_units(&units, TeamBuild::default(), catalog).unwrap_err();
/// assert!(err.contains("trigger owner"));
/// assert!(scene.allies.is_empty());
/// assert!(scene.mechanics.dynamic_values.is_empty());
///
/// rule.install = |setup, _| {
///     assert_eq!(setup.index(), 0);
///     assert_eq!(setup.owner(), battle_core::model::UnitId(0));
///     setup.variable("charge", 1.)?;
///     Ok(())
/// };
/// let fixed = UnitCatalog { light_cones: &[rule], relic_sets: &[] };
/// scene.install_units(&units, TeamBuild::default(), fixed).unwrap();
/// assert_eq!(scene.mechanics.dynamic_values[&battle_core::model::UnitId(0)][&"cone.charge".into()], 1.);
/// ```
pub struct UnitSetup<'a> {
    source: UnitSource,
    registered_modifiers: Vec<String>,
    unit: &'a Unit,
    mechanics: &'a mut Mechanics,
    after_install: &'a mut setup::AfterInstall,
}

impl<'a> UnitSetup<'a> {
    /// 使用已确认参战的友方实例。
    pub(super) fn new(
        source: UnitSource,
        unit: &'a Unit,
        mechanics: &'a mut Mechanics,
        after_install: &'a mut setup::AfterInstall,
    ) -> Self {
        Self {
            source,
            registered_modifiers: Vec::new(),
            unit,
            mechanics,
            after_install,
        }
    }

    /// 持有者在友方阵容中的位置，与输入下标一致。
    pub fn index(&self) -> usize {
        self.owner().index()
    }

    /// 本次安装的效果来源。
    pub fn source(&self) -> UnitSource {
        self.source
    }

    /// 持有者在本场战斗中的单位 ID。
    pub fn owner(&self) -> UnitId {
        self.unit.id
    }

    /// 读取安装到当前步骤的面板和动作。光锥和套装回调可见已安装的角色动作。
    pub fn unit(&self) -> &Unit {
        self.unit
    }

    /// 按单位下标和来源登记修饰器定义及可选状态规则，返回效果引用的完整 ID。
    /// 实际施加对象由效果指定。返回的 `unit.<最终下标>.<来源限定名>` 供本场效果引用。
    ///
    /// # 错误
    ///
    /// 局部名为空白或完整 ID 重复时返回错误。
    pub fn register_modifier(
        &mut self,
        local: &str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<String, String> {
        let name = self.source.scoped_name(local)?;
        let id = format!("unit.{}.{name}", self.index());
        self.mechanics
            .register_modifier(&id, definition, status)
            .map_err(|id| format!("duplicate modifier {id}"))?;
        self.registered_modifiers.push(id.clone());
        Ok(id)
    }

    /// 为本次安装登记的状态追加响应，按登记顺序执行。模板中已有的同前缀定义不属于本次安装。
    ///
    /// `id` 使用 [Self::register_modifier] 返回的完整名称。状态的直接持有者
    /// 收到单位事件时，以原施加者为效果来源，叠层不会额外增加响应次数。
    ///
    /// # 错误
    ///
    /// 名称不属于当前单位及来源、状态尚未登记或事件为全局事件时返回错误。
    /// 错误不会追加响应，向上返回错误可回滚本次整队组装。
    ///
    /// # 示例
    ///
    /// 让已登记的状态在持有者回合开始时为施加者恢复能量。
    ///
    /// ```
    /// use battle_core::content::UnitSetup;
    /// use battle_core::model::{BattleEvent, Effect, ModifierTrigger, Target};
    ///
    /// fn on_turn(setup: &mut UnitSetup<'_>, id: &str) -> Result<(), String> {
    ///     setup.add_modifier_trigger(id, ModifierTrigger {
    ///         event: BattleEvent::TurnStart,
    ///         effects: vec![Effect::Energy { amount: 5., target: Target::SelfUnit }],
    ///     })
    /// }
    /// ```
    pub fn add_modifier_trigger(
        &mut self,
        id: &str,
        trigger: ModifierTrigger,
    ) -> Result<(), String> {
        if !self.registered_modifiers.iter().any(|name| name == id) {
            let prefix = format!("unit.{}.{}", self.index(), self.source.prefix());
            return Err(format!("modifier {id} does not belong to {prefix}"));
        }
        register_modifier_trigger(self.mechanics, id, trigger)
    }

    /// 以优先级零登记复活时施加的队伍加速。
    ///
    /// 装配结束时，已暂存的同档速度快照会排到该加速之后。普通监听用 [`Self::add_trigger_at`]。
    ///
    /// # 错误
    ///
    /// 事件须为 [`crate::model::BattleEvent::Revive`]，持有者须为空或与当前单位一致。
    /// 校验失败时保留原监听顺序。
    pub fn add_speed_aura(&mut self, trigger: Trigger) -> Result<(), String> {
        if trigger.event != BattleEvent::Revive {
            return Err("speed aura requires revive event".into());
        }
        self.add_trigger_at(0, trigger)?;
        self.after_install
            .after_speed_aura(self.mechanics.triggers.len());
        Ok(())
    }

    /// 按指定优先级登记持有者的触发器。
    ///
    /// 优先级从小到大分派，零为普通档，同档按登记顺序追加。
    /// 使用 `Trigger::new(setup.owner(), event, effects)` 绑定当前单位 ID，指定其他持有者会在加入队列前报错。
    /// `subject` 保留调用方的事件主体筛选，因此可以监听队友的事件。
    pub fn add_trigger_at(&mut self, priority: i32, trigger: Trigger) -> Result<(), String> {
        if trigger.owner != self.unit.id.into() {
            return Err(format!(
                "trigger owner {:?} does not match {:?}",
                trigger.owner,
                self.owner()
            ));
        }
        self.mechanics.register_trigger_at(priority, trigger);
        Ok(())
    }
}

impl VariableRegistrar for UnitSetup<'_> {
    fn variable(&mut self, name: &str, initial: f64) -> Result<VariableId, String> {
        let name = self.source.scoped_name(name)?;
        self.mechanics
            .variables_for(self.unit.id)
            .variable(&name, initial)
    }
}
