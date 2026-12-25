//! 星铁内容装配原型。调用方提供注册表，组装结果保留固定实例表与展开后的场景规则，不持有回调。
//! 角色先生成动作，光锥再登记被动。两个阶段均按场景的参战顺序执行。

use crate::{
    model::{Action, Mechanics, Scenario, StatusRule, Trigger, Unit},
    modifiers::ModifierDefinition,
};
use std::collections::{btree_map::Entry, BTreeMap};

use crate::model::instances::{
    CharacterInstance, CharacterInstanceId, InstanceSource, InstanceTable, LightConeInstance,
    VariableBinding, VariableLayout,
};
pub use crate::model::{
    instances::{BattlePath, BoundVariable, Identity},
    VariableKey,
};

/// 角色定义编号与本体编号可以不同。角色回调独占动作表的生成权。
pub struct CharacterRegistration {
    pub id: u32,
    pub identity: Identity,
    pub install: fn(&mut UnitSetup<'_>) -> Result<Vec<Action>, String>,
}

/// 光锥只提供动态被动，第二个参数是校验后的叠影等级。
pub struct LightConeRegistration {
    pub id: u16,
    pub path: BattlePath,
    pub install: fn(&mut UnitSetup<'_>, u8) -> Result<(), String>,
}

/// 使用注册表中的角色，或沿用手写单位已经提供的动作。
#[derive(Clone, Copy, Debug)]
pub enum CharacterSource {
    Registered(u32),
    Handwritten(Identity),
}

/// 装备输入，基础白值和常驻属性已经计入单位面板。
#[derive(Clone, Copy, Debug)]
pub struct LightConeBuild {
    pub id: u16,
    pub superimposition: u8,
}

/// 按实例 ID 绑定到一个参战单位。未装备光锥的队友同样参与队伍条件计算。
#[derive(Clone, Copy, Debug)]
pub struct UnitBuild<'a> {
    pub owner: &'a str,
    pub character: CharacterSource,
    pub light_cone: Option<LightConeBuild>,
}

/// 只在装配阶段借用注册内容，可以跨场景复用。空切片表示未加载该类内容。
pub struct BattleCatalog<'a> {
    characters: BTreeMap<u32, &'a CharacterRegistration>,
    cones: BTreeMap<u16, &'a LightConeRegistration>,
}

/// 收集配装请求。只有 build 会执行安装回调。
#[must_use]
pub struct BattleBuilder<'a> {
    catalog: &'a BattleCatalog<'a>,
    template: &'a Scenario,
    builds: Vec<UnitBuild<'a>>,
}

impl<'a> BattleBuilder<'a> {
    /// 收集一份配装，顺序不影响安装顺序。
    pub fn unit(mut self, build: UnitBuild<'a>) -> Self {
        self.builds.push(build);
        self
    }

    /// 消费已收集的配装，一次性生成场景。
    pub fn build(self) -> Result<Scenario, String> {
        self.catalog.assemble(self.template, &self.builds)
    }
}

impl<'a> BattleCatalog<'a> {
    /// 从原模板开始收集本场配装。
    pub fn builder<'b>(&'b self, template: &'b Scenario) -> BattleBuilder<'b> {
        BattleBuilder {
            catalog: self,
            template,
            builds: Vec::new(),
        }
    }

    /// 重复定义必须在第一次组装前报错，避免注册顺序影响选取结果。
    pub fn new(
        characters: &'a [CharacterRegistration],
        cones: &'a [LightConeRegistration],
    ) -> Result<Self, String> {
        let mut catalog = Self {
            characters: BTreeMap::new(),
            cones: BTreeMap::new(),
        };
        for entry in characters {
            if entry.id == 0
                || entry.identity.base_id == 0
                || catalog.characters.insert(entry.id, entry).is_some()
            {
                return Err(format!("invalid or duplicate character {}", entry.id));
            }
        }
        for entry in cones {
            if entry.id == 0 || catalog.cones.insert(entry.id, entry).is_some() {
                return Err(format!("invalid or duplicate light cone {}", entry.id));
            }
        }
        Ok(catalog)
    }

    /// 查询实际形态的注册定义。手写角色没有注册编号。
    pub fn character(&self, id: u32) -> Option<&'a CharacterRegistration> {
        self.characters.get(&id).copied()
    }

    /// 查询光锥定义。叠影与持有者由场景实例表提供。
    pub fn light_cone(&self, id: u16) -> Option<&'a LightConeRegistration> {
        self.cones.get(&id).copied()
    }

    /// 从未装配模板生成独立场景。先校验完整输入，任何回调失败都不会修改模板。
    /// 仅占名册的单位不传入。已装备但未登记的光锥会报错，命途不符和后台跳过被动。
    pub fn assemble(
        &self,
        template: &Scenario,
        builds: &[UnitBuild<'_>],
    ) -> Result<Scenario, String> {
        template
            .mechanics
            .validate_positions(template.allies.len())?;
        if !template.instances().is_empty() {
            return Err("already configured instances; use the original template".into());
        }
        let mut pending = BTreeMap::new();
        for build in builds {
            if build.owner.trim().is_empty() || pending.insert(build.owner, build).is_some() {
                return Err(format!("invalid or duplicate owner {:?}", build.owner));
            }
        }
        let mut instances = InstanceTable::default();
        let mut positions = Vec::with_capacity(builds.len());
        for (index, unit) in template.participants() {
            let build = pending
                .remove(unit.id.as_str())
                .ok_or_else(|| format!("missing build for {:?}", unit.id))?;
            let (identity, definition_id) = match build.character {
                CharacterSource::Registered(id) => {
                    let entry = self
                        .character(id)
                        .ok_or_else(|| format!("unknown character {id}"))?;
                    if !unit.actions.is_empty() {
                        return Err(format!("already configured actions for {:?}", unit.id));
                    }
                    (entry.identity, Some(entry.id))
                }
                CharacterSource::Handwritten(identity) => {
                    if identity.base_id == 0 || unit.actions.is_empty() {
                        return Err(format!("invalid handwritten unit {:?}", unit.id));
                    }
                    (identity, None)
                }
            };
            let owner = CharacterInstanceId(positions.len());
            positions.push(index);
            instances.characters.push(CharacterInstance {
                owner: unit.id.clone(),
                definition_id,
                identity,
            });
            if let Some(equipped) = build.light_cone {
                if !(1..=5).contains(&equipped.superimposition) {
                    return Err(format!("invalid superimposition for {:?}", unit.id));
                }
                let entry = self
                    .light_cone(equipped.id)
                    .ok_or_else(|| format!("unknown light cone {}", equipped.id))?;
                instances.light_cones.push(LightConeInstance {
                    owner,
                    definition_id: entry.id,
                    path: entry.path,
                    superimposition: equipped.superimposition,
                    active: identity.activates(entry.path, template.mechanics.ally_row(index)),
                });
            }
        }
        if let Some(owner) = pending.keys().next() {
            return Err(format!("unexpected owner {owner:?}"));
        }

        let mut scene = template.clone();
        let mut variables = VariableLayout::default();
        for (id, character) in instances.characters() {
            if let Some(definition_id) = character.definition_id {
                let index = positions[id.0];
                let mut setup = UnitSetup::new(
                    &mut scene,
                    &mut variables,
                    index,
                    character,
                    &instances,
                    InstanceSource::Character(id),
                );
                let actions = (self.characters[&definition_id].install)(&mut setup)?;
                if actions.is_empty() {
                    return Err(format!("no actions for {:?}", setup.owner()));
                }
                scene.allies[index].actions = actions;
            }
        }
        for (id, cone) in instances.light_cones() {
            if cone.active {
                let index = positions[cone.owner.0];
                let mut setup = UnitSetup::new(
                    &mut scene,
                    &mut variables,
                    index,
                    &instances.characters[cone.owner.0],
                    &instances,
                    InstanceSource::LightCone(id),
                );
                (self.cones[&cone.definition_id].install)(&mut setup, cone.superimposition)?;
            }
        }
        instances.variables = variables;
        instances.validate(&scene)?;
        scene.mechanics.instances = instances;
        Ok(scene)
    }
}

/// 当前内容只读单位和队伍身份，通过受限接口登记场景规则。
pub struct UnitSetup<'a> {
    variables: &'a mut VariableLayout,
    unit: &'a Unit,
    mechanics: &'a mut Mechanics,
    member: &'a CharacterInstance,
    instances: &'a InstanceTable,
    source: InstanceSource,
}

impl<'a> UnitSetup<'a> {
    fn new(
        scene: &'a mut Scenario,
        variables: &'a mut VariableLayout,
        index: usize,
        member: &'a CharacterInstance,
        instances: &'a InstanceTable,
        source: InstanceSource,
    ) -> Self {
        Self {
            variables,
            unit: &scene.allies[index],
            mechanics: &mut scene.mechanics,
            member,
            instances,
            source,
        }
    }

    /// 本次回调所属的固定实例。
    pub fn source(&self) -> InstanceSource {
        self.source
    }

    /// 当前参战实例 ID。
    pub fn owner(&self) -> &str {
        &self.unit.id
    }

    /// 光锥装配时可读取已生成的动作，不能改写。
    pub fn unit(&self) -> &Unit {
        self.unit
    }

    /// 获取当前角色的本体编号和命途。
    pub fn identity(&self) -> Identity {
        self.member.identity
    }

    /// 按场景顺序读取参战身份，包含未装备的队友。
    pub fn team(&self) -> impl Iterator<Item = Identity> + '_ {
        self.instances.characters().map(|(_, m)| m.identity)
    }

    /// 空归属自动绑定本人。事件主体可以是队友，监听器归属不能转给队友。
    pub fn add_trigger_at(&mut self, priority: i32, mut trigger: Trigger) -> Result<(), String> {
        if trigger.owner.is_empty() {
            trigger.owner.clone_from(&self.unit.id);
        } else if trigger.owner != self.unit.id {
            return Err(format!(
                "trigger owner {:?} does not match {:?}",
                trigger.owner,
                self.owner()
            ));
        }
        self.mechanics.register_trigger_at(priority, trigger);
        Ok(())
    }

    /// 定义按来源与实例隔离。长度前缀避免带分隔符的实例 ID 与局部名相互混淆。
    pub fn register_modifier(
        &mut self,
        local: &str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<String, String> {
        let id = self
            .instances
            .modifier_id(self.source, local)
            .ok_or("unknown modifier source")?;
        self.mechanics
            .register_modifier(&id, definition, status)
            .map_err(|id| format!("duplicate modifier {id}"))?;
        Ok(id)
    }

    /// 局部编号只在本次安装中唯一，稀疏编号不会为未使用的槽分配空间。
    pub fn bind_variable(
        &mut self,
        local: VariableKey,
        initial: f64,
    ) -> Result<BoundVariable, String> {
        let source = self.source;
        let number = local.index() as u8;
        if local.name().trim().is_empty()
            || self.variables.get(self.owner()).is_some_and(|rows| {
                rows.iter()
                    .any(|r| r.key.source == source && r.key.local == number)
            })
        {
            return Err(format!(
                "invalid or duplicate local variable {source:?}/{number}"
            ));
        }
        let name = self.variable(local.name(), initial)?;
        let rows = self.variables.entry(self.unit.id.clone()).or_default();
        let key = BoundVariable {
            source,
            local: number,
            slot: rows.len(),
        };
        rows.push(VariableBinding { key, name });
        Ok(key)
    }

    /// 动态变量按实例保存。返回表达式和效果所用的实际键，禁止覆盖已有初值。
    pub fn variable(&mut self, local: &str, initial: f64) -> Result<String, String> {
        let (_, key) = self
            .instances
            .variable_key(self.source, local)
            .ok_or("unknown variable source")?;
        let vars = self
            .mechanics
            .dynamic_values
            .entry(self.unit.id.clone())
            .or_default();
        match vars.entry(key.clone()) {
            Entry::Vacant(slot) if initial.is_finite() => {
                slot.insert(initial);
                Ok(key)
            }
            _ => Err(format!("invalid or duplicate variable {key}")),
        }
    }
}
