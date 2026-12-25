//! 固定阵容的只读实例表。下标仅在同一场景及其分支中有效，不是账号物品编号。
use super::{BattleRow, Scenario};

/// 角色与光锥共用的命途。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BattlePath {
    Abundance,
    Destruction,
    Hunt,
    Erudition,
    Harmony,
    Nihility,
    Preservation,
    Remembrance,
    Elation,
}

/// 已解析的角色身份。玩法专属单位可以没有命途。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Identity {
    pub base_id: u32,
    pub path: Option<BattlePath>,
}

impl Identity {
    /// 后台的光锥加成由玩法面板提供，常规动态被动只对前台同命途生效。
    pub(crate) fn activates(self, path: BattlePath, row: BattleRow) -> bool {
        row == BattleRow::Front && self.path == Some(path)
    }
}

/// 参战角色表的下标，不是会随召唤和换波扩展的运行时单位下标。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterInstanceId(pub(crate) usize);

/// 本场光锥表的下标。同一光锥定义可以产生多个实例。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LightConeInstanceId(pub(crate) usize);

/// 登记规则的内容来源。与事件实际施放者、效果接收者分别记录。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstanceSource {
    Character(CharacterInstanceId),
    LightCone(LightConeInstanceId),
}

/// 手写单位没有注册编号。owner 沿用场景单位 ID。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct CharacterInstance {
    pub owner: String,
    pub definition_id: Option<u32>,
    pub identity: Identity,
}

/// 主人是角色表下标，装备归属只在此处记录。未激活的光锥仍保留实例。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct LightConeInstance {
    pub owner: CharacterInstanceId,
    pub definition_id: u16,
    pub superimposition: u8,
    pub path: BattlePath,
    pub active: bool,
}

/// 仅在本场及其分支中使用。局部编号和来源用于拒绝错误的槽位访问。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BoundVariable {
    pub(crate) source: InstanceSource,
    pub(crate) local: u8,
    pub(crate) slot: usize,
}

impl BoundVariable {
    /// 在当前单位上读取，来源不符时返回错误。
    pub fn read(self) -> crate::expression::Expression {
        self.read_from(super::Target::SelfUnit)
    }

    /// 在指定目标上读取，目标必须是登记此变量的实例。
    pub fn read_from(self, target: super::Target) -> crate::expression::Expression {
        crate::expression::Expression::BoundVariable { key: self, target }
    }

    /// 只写入当前内容所属的单位。
    pub fn set(self, value: crate::expression::Expression) -> super::Effect {
        super::Effect::SetBoundVariable { key: self, value }
    }
}

#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct VariableBinding {
    pub key: BoundVariable,
    pub name: String,
}

pub(crate) type VariableLayout = std::collections::BTreeMap<String, Vec<VariableBinding>>;

/// 按场景参战顺序生成。只保存装配事实，变量、层数和计时仍由战斗状态维护。
#[cfg_attr(feature = "diagnostics", derive(serde::Deserialize, serde::Serialize))]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", serde(deny_unknown_fields))]
pub struct InstanceTable {
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub(crate) variables: VariableLayout,
    pub(crate) characters: Vec<CharacterInstance>,
    pub(crate) light_cones: Vec<LightConeInstance>,
}

impl InstanceTable {
    /// 未经注册表装配的手写场景没有实例记录。
    pub fn is_empty(&self) -> bool {
        self.variables.is_empty() && self.characters.is_empty() && self.light_cones.is_empty()
    }

    /// 按初始参战顺序列出角色，排除只占名册的单位。
    pub fn characters(&self) -> impl Iterator<Item = (CharacterInstanceId, &CharacterInstance)> {
        self.characters
            .iter()
            .enumerate()
            .map(|(i, c)| (CharacterInstanceId(i), c))
    }

    /// 同一编号的不同持有者占用独立行。
    pub fn light_cones(&self) -> impl Iterator<Item = (LightConeInstanceId, &LightConeInstance)> {
        self.light_cones
            .iter()
            .enumerate()
            .map(|(i, c)| (LightConeInstanceId(i), c))
    }

    /// 按本场角色实例编号读取身份。
    pub fn character(&self, id: CharacterInstanceId) -> Option<&CharacterInstance> {
        self.characters.get(id.0)
    }

    /// 按本场光锥实例编号读取装备与归属。
    pub fn light_cone(&self, id: LightConeInstanceId) -> Option<&LightConeInstance> {
        self.light_cones.get(id.0)
    }

    /// 每个角色至多一件光锥，无需维护可变的反向索引。
    pub fn equipped(
        &self,
        owner: CharacterInstanceId,
    ) -> Option<(LightConeInstanceId, &LightConeInstance)> {
        self.light_cones().find(|(_, cone)| cone.owner == owner)
    }

    /// 根据已登记的来源找到持有者和原型使用的稳定命名空间。
    fn binding(&self, source: InstanceSource) -> Option<(&str, String)> {
        match source {
            InstanceSource::Character(id) => {
                let character = self.character(id)?;
                Some((
                    &character.owner,
                    format!("character/{}", character.definition_id?),
                ))
            }
            InstanceSource::LightCone(id) => {
                let cone = self.light_cone(id)?;
                Some((
                    &self.character(cone.owner)?.owner,
                    format!("lc/{}", cone.definition_id),
                ))
            }
        }
    }

    /// 返回动态变量所属单位和键，用于查询场景初值或 UnitResult.dynamic_values。
    pub fn variable_key(&self, source: InstanceSource, local: &str) -> Option<(&str, String)> {
        let (owner, namespace) = self.binding(source)?;
        Some((owner, format!("{namespace}/{local}")))
    }

    /// 在组装完成后按来源和声明查找句柄，供场景规则引用。
    pub fn bound_variable(
        &self,
        source: InstanceSource,
        local: super::VariableKey,
    ) -> Option<BoundVariable> {
        let (owner, name) = self.variable_key(source, local.name())?;
        self.variables
            .get(owner)?
            .iter()
            .find(|row| {
                row.key.source == source
                    && usize::from(row.key.local) == local.index()
                    && row.name == name
            })
            .map(|row| row.key)
    }

    /// 返回局部修饰的场景编号，可在不同接收者的状态列表中查找。
    pub fn modifier_id(&self, source: InstanceSource, local: &str) -> Option<String> {
        let (owner, namespace) = self.binding(source)?;
        Some(format!("{namespace}/{}:{owner}/{local}", owner.len()))
    }

    /// 仅在建场时检查外部场景的实例引用。历史手写场景可以没有实例表。
    pub(crate) fn validate(&self, scene: &Scenario) -> Result<(), String> {
        if self.is_empty() {
            return Ok(());
        }
        for (owner, rows) in &self.variables {
            for (slot, row) in rows.iter().enumerate() {
                let key = row.key;
                let (expected, prefix) =
                    self.binding(key.source).ok_or("invalid variable source")?;
                let valid_name = row
                    .name
                    .strip_prefix(&prefix)
                    .and_then(|n| n.strip_prefix('/'))
                    .is_some_and(|n| !n.trim().is_empty());
                if expected != owner
                    || slot != key.slot
                    || !valid_name
                    || matches!(key.source, InstanceSource::LightCone(id) if !self.light_cones[id.0].active)
                    || rows[..slot].iter().any(|r| {
                        r.name == row.name
                            || (r.key.source == key.source && r.key.local == key.local)
                    })
                    || scene
                        .mechanics
                        .variable_keys
                        .get(owner)
                        .is_some_and(|keys| keys.iter().any(|k| k.name() == row.name))
                    || !scene
                        .mechanics
                        .dynamic_values
                        .get(owner)
                        .and_then(|v| v.get(&row.name))
                        .is_some_and(|v| v.is_finite())
                {
                    return Err(format!("invalid variable binding {owner:?}/{}", row.name));
                }
            }
        }
        let mut participants = scene.participants();
        let mut cones = self.light_cones.iter().peekable();
        for (id, character) in self.characters() {
            let (index, unit) = participants.next().ok_or("extra character instance")?;
            if unit.id != character.owner
                || character.identity.base_id == 0
                || character.definition_id == Some(0)
            {
                return Err(format!("invalid character instance for {:?}", unit.id));
            }
            if let Some(cone) = cones.next_if(|c| c.owner == id) {
                let active = character
                    .identity
                    .activates(cone.path, scene.mechanics.ally_row(index));
                if cone.definition_id == 0
                    || !(1..=5).contains(&cone.superimposition)
                    || cone.active != active
                {
                    return Err(format!("invalid light cone instance for {:?}", unit.id));
                }
            }
        }
        if participants.next().is_some() || cones.next().is_some() {
            return Err("incomplete roster or invalid light cone ownership".into());
        }
        Ok(())
    }
}

impl Scenario {
    /// 全部战斗分支借用同一份实例表。
    pub fn instances(&self) -> &InstanceTable {
        &self.mechanics.instances
    }
}
