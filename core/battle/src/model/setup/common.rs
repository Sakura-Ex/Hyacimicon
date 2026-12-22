use super::*;
use std::collections::BTreeMap;

impl CharacterSetup<'_> {
    /// 将逐段选招绑定到当前实例的终结技。子动作只在连续操作中开放。
    pub(crate) fn set_combo_sequence(&mut self, rule: ComboSequence) {
        self.mechanics
            .combo_sequences
            .insert(self.allies[self.index].id.clone(), rule);
    }

    #[expect(deprecated, reason = "检查已有专属余额以避免重复登记")]
    pub(crate) fn has_ultimate_resource(&self) -> bool {
        self.mechanics.resources.contains_key(self.owner())
            || self.mechanics.ultimate_resources.contains_key(self.owner())
    }

    /// 为当前实例登记共享余额。已有专属资源时保留原配置并返回错误。
    pub(crate) fn register_resource(&mut self, rule: ResourceDefinition) -> Result<(), String> {
        if self.has_ultimate_resource() {
            return Err(format!(
                "conflicting ultimate resource for {:?}",
                self.owner()
            ));
        }
        self.mechanics
            .resources
            .insert(self.allies[self.index].id.clone(), rule);
        Ok(())
    }

    #[deprecated(
        note = "仅维护白厄、昔涟和阿哈的旧终结技资源。普通能量费用使用 Action::energy_cost"
    )]
    #[expect(deprecated, reason = "旧终结技资源写入口只登记当前持有者")]
    pub(crate) fn set_ultimate_resource(&mut self, resource: UltimateResource) {
        self.mechanics
            .ultimate_resources
            .insert(self.allies[self.index].id.clone(), resource);
    }

    pub(crate) fn set_initial_energy(&mut self, energy: f64) {
        self.allies[self.index].initial_energy = energy;
    }

    pub(crate) fn disable_energy(&mut self) {
        let unit = &mut self.allies[self.index];
        unit.max_energy = 0.;
        unit.initial_energy = 0.;
    }

    pub(crate) fn set_inactive_turns(&mut self) {
        self.mechanics
            .inactive_turns
            .insert(self.allies[self.index].id.clone());
    }

    pub(crate) fn set_ally_target(&mut self, action: &str, weights: Option<BTreeMap<String, f64>>) {
        let owner = &self.allies[self.index].id;
        self.mechanics
            .ally_target_actions
            .entry(owner.clone())
            .or_default()
            .insert(action.into());
        if let Some(weights) = weights {
            self.mechanics
                .ally_target_weights
                .entry(owner.clone())
                .or_default()
                .insert(action.into(), weights);
        }
    }

    pub(crate) fn prefer_enemy(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .enemy_target_modifiers
            .entry(self.allies[self.index].id.clone())
            .or_default()
            .insert(action.into(), modifier.into());
    }

    pub(crate) fn prefer_strong_enemy(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .strong_enemy_targets
            .entry(self.allies[self.index].id.clone())
            .or_default()
            .insert(action.into(), modifier.into());
    }

    pub(crate) fn has_enemy_targets(&self) -> bool {
        self.mechanics
            .enemy_target_modifiers
            .contains_key(self.owner())
    }

    pub(crate) fn auto_skip_with_modifier(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .auto_skip_with_modifier
            .entry(self.allies[self.index].id.clone())
            .or_default()
            .insert(action.into(), modifier.into());
    }

    pub(crate) fn require_action_modifier(
        &mut self,
        action: &str,
        modifier: &str,
        active: bool,
    ) -> bool {
        self.mechanics
            .action_modifier_requirements
            .entry(self.allies[self.index].id.clone())
            .or_default()
            .insert(action.into(), (modifier.into(), active))
            .is_none()
    }

    pub(crate) fn ensure_base_speed(&mut self, speed: f64) -> f64 {
        *self
            .mechanics
            .base_speed
            .entry(self.allies[self.index].id.clone())
            .or_insert(speed)
    }

    /// 后台速度倍率同时作用于入场速度和后续速度加成采用的白值。
    pub(crate) fn scale_speed(&mut self, factor: f64) {
        let unit = &mut self.allies[self.index];
        *self
            .mechanics
            .base_speed
            .entry(unit.id.clone())
            .or_insert(unit.stats.speed) *= factor;
        unit.stats.speed *= factor;
    }

    /// 本人可能马上按白值计算后台倍率。队友先按各自的规则确定白值，最后统一补缺。
    pub(crate) fn prepare_ally_speeds(&mut self, positive_only: bool) {
        let speed = self.unit().stats.speed;
        if !positive_only || speed > 0. {
            self.ensure_base_speed(speed);
        }
        self.after_install.push(if positive_only {
            |links| {
                links.fill_ally_speeds(true);
                Ok(())
            }
        } else {
            |links| {
                links.fill_ally_speeds(false);
                Ok(())
            }
        });
    }

    /// 按队员区分本人和其余成员的独立增幅，保留每项来源的加算顺序。
    pub(crate) fn add_team_multiplier(&mut self, own: f64, others: f64) {
        for (index, panel) in self.mechanics.currency_wars.iter_mut().enumerate() {
            panel.independent_multiplier += if index == self.index { own } else { others };
        }
    }

    pub(crate) fn add_team_damage_bonus(&mut self, bonus: f64) {
        for panel in &mut self.mechanics.currency_wars {
            panel.damage_bonus += bonus;
        }
    }

    // 监听按实例名绑定，新增实体不能借用现有队员、敌人或其他行动轴的名字。
    pub(super) fn check_entity_id(&self, id: &str) -> Result<(), String> {
        let m = &self.mechanics;
        if self.has_unit_id(id)
            || m.memosprites.iter().any(|s| s.unit.id == id)
            || m.traditional_summons.iter().any(|s| s.id == id)
            || m.transformations.values().any(|rule| rule.entity_id == id)
            || m.opening_battle_event.iter().any(|event| event.id == id)
            || m.starskiff.iter().any(|axis| axis.id == id)
            || (m.aha_moment.is_some() && id == MOMENT_AXIS)
        {
            return Err(format!("conflicting entity id {id:?}"));
        }
        Ok(())
    }

    pub(crate) fn add_summon(&mut self, mut summon: TraditionalSummon) -> Result<(), String> {
        if summon.id.trim().is_empty() {
            return Err(format!(
                "invalid or duplicate traditional summon ID: {:?}",
                summon.id
            ));
        }
        self.check_entity_id(&summon.id)?;
        summon.owner.clone_from(&self.allies[self.index].id);
        self.mechanics.traditional_summons.push(summon);
        Ok(())
    }
}
