//! 可复用的单角色天赋。编译时解析指令、星级和局部名称，安装时绑定出战实例。
mod compiler;
use super::*;
use crate::modifiers::ModifierDefinition;
use std::collections::BTreeMap;

impl Scenario {
    /// 注册独立状态并返回施加效果。多个动作可复用同一效果。
    pub fn register_status(&mut self, source: &str, target: Target) -> Result<Effect, String> {
        let (id, definition, rule) = compiler::compile_status(source)?;
        if self.mechanics.modifier_definitions.contains_key(&id)
            || self.mechanics.status_rules.contains_key(&id)
        {
            return Err(format!("duplicate status {id}"));
        }
        self.mechanics.status_rules.insert(id.clone(), rule);
        self.mechanics
            .modifier_definitions
            .insert(id.clone(), definition);
        Ok(Effect::AddModifier {
            id,
            target,
            stacks: crate::expression::Expression::Constant { value: 1.0 },
        })
    }
}

/// 编译后的动作与事件定义。各次安装均从相同初值开始。
#[derive(Debug)]
pub struct TalentTemplate {
    name: String,
    version: String,
    row: Option<BattleRow>,
    variables: BTreeMap<String, f64>,
    modifiers: BTreeMap<String, ModifierDefinition>,
    support: Option<SupportCost>,
    actions: Vec<Action>,
    listeners: Vec<(BattleEvent, Vec<Effect>)>,
}

impl TalentTemplate {
    /// 从 UTF-8 文本解析一个星级。错误给出机制文件中的行号。
    pub fn compile(source: &str, stars: u8) -> Result<Self, String> {
        compiler::compile(source, stars)
    }

    pub fn game_version(&self) -> &str {
        &self.version
    }

    /// 将模板安装到一名队员。先检查所有冲突，失败时保留原场景。
    pub fn install(&self, scene: &mut Scenario, owner: &str) -> Result<(), String> {
        let index = scene
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or_else(|| format!("missing talent owner {owner:?}"))?;
        self.validate_owner(scene, index)?;
        self.bind(scene, index);
        Ok(())
    }

    /// 全队词缀先检查全部队员，避免部分安装。
    pub fn install_team(&self, scene: &mut Scenario) -> Result<(), String> {
        if self.row.is_some() || scene.allies.is_empty() {
            return Err("team installation requires an affix and at least one ally".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for (index, unit) in scene.allies.iter().enumerate() {
            if !ids.insert(&unit.id) {
                return Err(format!("duplicate ally {:?}", unit.id));
            }
            self.validate_owner(scene, index)?;
        }
        for index in 0..scene.allies.len() {
            self.bind(scene, index);
        }
        Ok(())
    }

    fn validate_owner(&self, scene: &Scenario, index: usize) -> Result<(), String> {
        let unit = &scene.allies[index];
        let owner = unit.id.as_str();
        let m = &scene.mechanics;
        let prefix = format!("cw/{}/{owner}/", self.name);
        let row = m.ally_row(index);
        if self.row.is_some_and(|required| required != row)
            || (self.support.is_some() && m.support_costs.contains_key(owner))
            || self.modifiers.keys().any(|key| {
                m.modifier_definitions
                    .contains_key(&format!("{prefix}{key}"))
            })
            || m.dynamic_values
                .get(owner)
                .is_some_and(|v| self.variables.keys().any(|k| v.contains_key(k)))
            || unit
                .actions
                .iter()
                .any(|a| self.actions.iter().any(|new| new.id == a.id))
        {
            return Err(format!(
                "incompatible {} talent configuration for {owner:?}",
                self.name
            ));
        }

        Ok(())
    }

    fn bind(&self, scene: &mut Scenario, index: usize) {
        let unit = &mut scene.allies[index];
        let owner = unit.id.as_str();
        let m = &mut scene.mechanics;
        let prefix = format!("cw/{}/{owner}/", self.name);
        if let Some(cost) = self.support {
            m.support_costs.insert(owner.into(), cost);
        }
        if !self.variables.is_empty() {
            m.dynamic_values
                .entry(owner.into())
                .or_default()
                .extend(self.variables.clone());
        }
        for (key, def) in &self.modifiers {
            m.modifier_definitions
                .insert(format!("{prefix}{key}"), def.clone());
        }
        for mut action in self.actions.iter().cloned() {
            bind_modifiers(&mut action.effects, &prefix);
            unit.actions.push(action);
        }
        for (event, effects) in &self.listeners {
            let mut effects = effects.clone();
            bind_modifiers(&mut effects, &prefix);
            m.triggers.push(Trigger {
                owner: owner.into(),
                event: *event,
                subject: Some(owner.into()),
                action: None,
                uses: 0,
                expires_on: None,
                duration: 0,
                effects,
            });
        }
    }
}

// 状态定义全场共享，需要实例前缀。动作和变量本身已按单位分开。
fn bind_modifiers(effects: &mut [Effect], prefix: &str) {
    for effect in effects {
        match effect {
            Effect::AddModifier { id, .. } => id.insert_str(0, prefix),
            Effect::Conditional { then_effects, .. } => bind_modifiers(then_effects, prefix),
            Effect::WithTargets { effects, .. } | Effect::Limited { effects, .. } => {
                bind_modifiers(effects, prefix)
            }
            _ => {}
        }
    }
}
