//! 光锥运行时注册表与装配入口。
//!
//! 静态白值与 `EquipmentSkillConfig.AbilityProperty` 常驻面板加成由 `core/account` 处理，
//! 本模块仅装配 `TurnBasedGameData@dfdfe3337`（4.7.0）`Config/ConfigAbility/Equip/*.json` 中的动态战斗被动。

mod abundance;
mod destruction;
mod elation;
mod erudition;
mod harmony;
mod hunt;
mod nihility;
mod preservation;
mod remembrance;

use super::assembly::{
    CharacterBuild, CharacterPath, CharacterRegistration, CharacterSetup, LightConeId, Team,
};
use crate::expression::Expression;
use crate::model::{
    priority, BattleEvent, BattleRow, Condition, Effect, StatusRule, Target, Trigger,
};
use crate::modifiers::ModifierDefinition;

pub(crate) type LightConeInstaller = fn(&mut LightConeInstall<'_, '_>) -> Result<(), String>;

/// 单个已实现光锥的命途与动态被动装配入口。
#[derive(Clone, Copy, Debug)]
pub struct LightConeRegistration {
    pub id: LightConeId,
    pub path: CharacterPath,
    pub(crate) install: LightConeInstaller,
}

/// 装队端为单个前台角色挂载光锥动态被动时提供的隔离上下文。
pub(crate) struct LightConeInstall<'a, 'b> {
    setup: &'a mut CharacterSetup<'b>,
    reg: &'a CharacterRegistration,
    team: &'a Team,
    cone_id: LightConeId,
    superimposition: u8,
}

/// 沿用光锥编号限定局部名，光锥变量不占用角色的私有槽。
impl crate::variables::VariableRegistrar for LightConeInstall<'_, '_> {
    fn variable(&mut self, name: &'static str, initial: f64) -> Result<String, String> {
        let key = self.var_key(name);
        if self.setup.value(&key).is_some() {
            return Err(format!("duplicate variable {:?}/{key}", self.owner()));
        }
        self.setup.set_value(key.clone(), initial);
        Ok(key)
    }
}

impl<'a, 'b> LightConeInstall<'a, 'b> {
    pub(crate) fn rank_index(&self) -> usize {
        usize::from(self.superimposition - 1)
    }

    pub(crate) fn pick(&self, table: [f64; 5]) -> f64 {
        table[self.rank_index()]
    }

    pub(crate) fn owner(&self) -> &str {
        self.setup.owner()
    }

    pub(crate) fn reg(&self) -> &CharacterRegistration {
        self.reg
    }

    pub(crate) fn team(&self) -> &Team {
        self.team
    }

    pub(crate) fn setup(&self) -> &CharacterSetup<'b> {
        self.setup
    }

    pub(crate) fn setup_mut(&mut self) -> &mut CharacterSetup<'b> {
        self.setup
    }

    pub(crate) fn mod_id(&self, slot: &str) -> String {
        format!("lc/{}/{}/{slot}", self.owner(), self.cone_id.raw())
    }

    pub(crate) fn global_mod_id(&self, slot: &str) -> String {
        format!("lc/global/{}/{slot}", self.cone_id.raw())
    }

    pub(crate) fn var_key(&self, name: &str) -> String {
        format!("lc.{}.{name}", self.cone_id.raw())
    }

    /// 以字符串键写入动态变量，避免与角色私有 `VariableKey` 数值槽位冲突。
    pub(crate) fn set_value(&mut self, name: &str, value: f64) -> String {
        let key = self.var_key(name);
        self.setup.set_value(key.clone(), value);
        key
    }

    pub(crate) fn register_modifier(
        &mut self,
        slot: &str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<String, String> {
        let id = self.mod_id(slot);
        self.setup
            .register_modifier(&id, definition, status)
            .map_err(|dup| format!("duplicate light cone modifier {dup:?}"))?;
        Ok(id)
    }

    /// 注册跨来源全局唯一修饰器，同队多张同名光锥复用同一 ID 并按各自变量求值。
    pub(crate) fn register_global_modifier(
        &mut self,
        slot: &str,
        definition: ModifierDefinition,
        status: Option<StatusRule>,
    ) -> Result<String, String> {
        let id = self.global_mod_id(slot);
        if !self.setup.modifier_id_in_use(&id) {
            self.setup
                .register_modifier(&id, definition, status)
                .map_err(|dup| format!("duplicate global light cone modifier {dup:?}"))?;
        }
        Ok(id)
    }

    /// 光锥开场效果统一对齐 `PriorityConfig.json` 中 `OnEnterBattle = -80`。
    pub(crate) fn add_opening(&mut self, effects: Vec<Effect>) {
        self.setup
            .add_opening(priority::EnterBattle::CharacterBuff, effects);
    }

    pub(crate) fn add_trigger(&mut self, trigger: Trigger) {
        self.setup.add_trigger(trigger);
    }

    pub(crate) fn add_trigger_at(&mut self, priority: i32, trigger: Trigger) {
        self.setup.add_trigger_at(priority, trigger);
    }
}

/// 按命途分片汇总的全部已实现光锥注册表。
pub(crate) const REGISTRY: &[&[LightConeRegistration]] = &[
    destruction::ENTRIES,
    erudition::ENTRIES,
    remembrance::ENTRIES,
    hunt::ENTRIES,
    nihility::ENTRIES,
    preservation::ENTRIES,
    harmony::ENTRIES,
    abundance::ENTRIES,
    elation::ENTRIES,
];

/// 按光锥编号查找已注册的动态被动实现。
pub fn light_cone_registration(id: LightConeId) -> Option<&'static LightConeRegistration> {
    REGISTRY
        .iter()
        .flat_map(|entries| entries.iter())
        .find(|entry| entry.id == id)
}

/// 为单个参战角色挂载光锥动态战斗被动。
///
/// 规则边界：
/// - 未装备光锥、未实现光锥、命途不匹配或缺少命途（如玩法专属单位）时静默跳过；
/// - 货币战争后台角色使用独立面板乘区（`GridFightBackEquipment`），不挂载前台动态光锥被动；
/// - 非法叠影等级（不在 `1..=5` 内）显式报错。
pub(crate) fn install_for_character(
    setup: &mut CharacterSetup<'_>,
    build: &CharacterBuild,
    reg: &CharacterRegistration,
    team: &Team,
) -> Result<(), String> {
    let Some(cone) = build.light_cone else {
        return Ok(());
    };
    if !(1..=5).contains(&cone.superimposition) {
        return Err(format!(
            "invalid light cone superimposition {} for {:?}",
            cone.superimposition, build.owner
        ));
    }
    if setup.row() != BattleRow::Front {
        return Ok(());
    }
    let Some(entry) = light_cone_registration(cone.id) else {
        return Ok(());
    };
    if reg.path != Some(entry.path) {
        return Ok(());
    }
    let mut ctx = LightConeInstall {
        setup,
        reg,
        team,
        cone_id: cone.id,
        superimposition: cone.superimposition,
    };
    (entry.install)(&mut ctx)
}

pub(crate) fn num(value: f64) -> Expression {
    Expression::Constant { value }
}

pub(crate) fn add_mod(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        stacks: num(1.0),
        target,
    }
}

pub(crate) fn remove_mod(id: &str, target: Target) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        from_any_source: false,
        target,
    }
}

pub(crate) fn revoke_mod(id: &str) -> Effect {
    Effect::RevokeModifier { id: id.into() }
}

pub(crate) fn has_mod(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}

pub(crate) fn on_self(owner: &str, event: BattleEvent, effects: Vec<Effect>) -> Trigger {
    on_event(owner, event, Some(owner), effects)
}

pub(crate) fn on_event(
    owner: &str,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) -> Trigger {
    Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        uses: 0,
        expires_on: None,
        duration: 0,
        effects,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn registry_has_19_unique_entries_covering_all_paths() {
        let mut ids = BTreeSet::new();
        let mut paths = Vec::new();
        for entry in REGISTRY.iter().flat_map(|slice| slice.iter()) {
            assert!(
                ids.insert(entry.id.raw()),
                "duplicate light cone id {}",
                entry.id.raw()
            );
            let looked_up = light_cone_registration(entry.id).expect("lookup must succeed");
            assert_eq!(looked_up.id, entry.id);
            assert_eq!(looked_up.path, entry.path);
            if !paths.contains(&entry.path) {
                paths.push(entry.path);
            }
        }
        assert_eq!(ids.len(), 19);
        for path in [
            CharacterPath::Destruction,
            CharacterPath::Erudition,
            CharacterPath::Remembrance,
            CharacterPath::Hunt,
            CharacterPath::Nihility,
            CharacterPath::Preservation,
            CharacterPath::Harmony,
            CharacterPath::Abundance,
            CharacterPath::Elation,
        ] {
            assert!(paths.contains(&path), "missing path {path:?}");
        }
    }
}
