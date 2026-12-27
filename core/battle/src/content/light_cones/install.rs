//! 从装备编号装配动态效果。账号静态属性由调用方计入面板。
use super::{registry::*, support::*};
use std::collections::BTreeSet;

impl Scenario {
    /// 为已加入场景的前台角色装配一件光锥，叠影取 1 至 5。
    ///
    /// 先填写 [Mechanics::battle_profiles] 和角色面板。命途一致时注册状态、监听和优先级，
    /// 返回 `true`。命途不符时记录装备并返回 `false`，被动不生效。
    /// 缺少角色资料、非前台、编号或叠影无效、重复装配或状态冲突时返回错误，场景保持原样。
    ///
    /// ```no_run
    /// use battle_core::model::LightConeId;
    /// use battle_core::model::{Scenario,UnitId,BattlePath,BattleProfile};
    /// use battle_core::elements::Element;
    /// fn equip(scene: &mut Scenario, owner: UnitId) -> Result<(), String> {
    ///     scene.mechanics.battle_profiles.insert(owner,
    ///         BattleProfile::new(1102, Some(BattlePath::Hunt), Element::Quantum));
    ///     assert!(scene.install_light_cone(owner, LightConeId::SWORDPLAY, 1)?);
    ///     Ok(())
    /// }
    /// ```
    ///
    /// 原始数字需要先通过 [LightConeId::new] 校验。
    /// ```compile_fail
    /// use battle_core::model::{Scenario, UnitId};
    /// fn equip(scene: &mut Scenario, owner: UnitId) {
    ///     let _ = scene.install_light_cone(owner, 21010, 1);
    /// }
    /// ```
    pub fn install_light_cone(
        &mut self,
        owner: UnitId,
        id: LightConeId,
        rank: u8,
    ) -> Result<bool, String> {
        let index = self
            .allies
            .iter()
            .position(|u| u.id == owner)
            .ok_or("missing light cone owner")?;
        let m = &mut self.mechanics;
        if m.line_row(index) != Some(BattleRow::Front) {
            return Err("light cone requires a front row character".into());
        }
        if m.equipped_light_cones.contains_key(&owner) {
            return Err("light cone already equipped".into());
        }
        let profile = m
            .battle_profiles
            .get(&owner)
            .ok_or("missing light cone owner profile")?;
        let entry = LIGHT_CONES
            .binary_search_by_key(&id, |c| c.id)
            .map(|i| LIGHT_CONES[i])
            .map_err(|_| format!("unknown light cone {id}"))?;
        rank_index(rank).ok_or("invalid superimposition")?;
        if profile.path != Some(entry.path) {
            m.equipped_light_cones.insert(owner, (id, rank));
            return Ok(false);
        }
        let effects =
            cone_effects(id, rank).ok_or_else(|| format!("invalid light cone {id} rank {rank}"))?;
        let mut states = Vec::new();
        // 附加伤害和治疗转伤害读取装备者本属性，持续伤害还可能指定其他属性。
        let mut elements = BTreeSet::from([profile.element]);
        let hooks = bind_with_status(effects, owner, |local, definition, status| {
            let key = format!("unit.{index}.cone.{local}");
            if m.modifier_definitions.contains_key(&key) || m.status_rules.contains_key(&key) {
                return Err(format!("duplicate light cone status {key}"));
            }
            for change in &definition.properties {
                if let Property::Dot(e) | Property::FormulaDot(e) | Property::UnscaledDot(e) =
                    change.property
                {
                    elements.insert(e);
                }
            }
            states.push((key.clone(), definition, status));
            Ok(key)
        })?;
        // 先完整构造，再一次写入。保留显式增伤与抗性。新建敌方面板时为其他属性击破保留基础抗性。
        for element in elements {
            let blank = || crate::elements::ElementProfile {
                damage_bonus: Default::default(),
                resistance: Default::default(),
            };
            m.element_profiles
                .entry(owner)
                .or_insert_with(blank)
                .damage_bonus
                .entry(element)
                .or_insert(0.);
            for enemy in self.waves.iter().flatten() {
                let resistance = enemy.stats.resistance;
                let panel = m.element_profiles.entry(enemy.id).or_insert_with(|| {
                    crate::elements::ElementProfile {
                        resistance: Element::ALL.map(|e| (e, resistance)).into(),
                        ..blank()
                    }
                });
                panel.resistance.entry(element).or_insert(resistance);
            }
        }
        for (key, definition, status) in states {
            if let Some(rule) = status {
                m.status_rules.insert(key.clone(), rule);
            }
            m.modifier_definitions.insert(key, definition);
        }
        for (priority, trigger) in hooks {
            m.register_trigger_at(priority, trigger);
        }
        m.equipped_light_cones.insert(owner, (id, rank));
        Ok(true)
    }
}
