use super::*;

impl CharacterSetup<'_> {
    pub(crate) fn has_natural_weaknesses(&self) -> bool {
        !self.mechanics.natural_weaknesses.is_empty()
    }

    pub(crate) fn set_trigger_only_ultimate(&mut self) {
        self.mechanics
            .trigger_only_ultimates
            .insert(self.allies[self.index].id.clone());
    }

    pub(crate) fn register_basic_enhancement(
        &mut self,
        substitute: &str,
        selection: BasicEnhancement,
    ) -> bool {
        let owner = &self.allies[self.index].id;
        if self.mechanics.skill_point_substitutes.contains_key(owner)
            || self.mechanics.basic_enhancements.contains_key(owner)
        {
            return false;
        }
        self.mechanics
            .skill_point_substitutes
            .insert(owner.clone(), substitute.into());
        self.mechanics
            .basic_enhancements
            .insert(owner.clone(), selection);
        true
    }

    pub(crate) fn add_damage_bonus(&mut self, bonus: f64) -> Result<(), String> {
        self.mechanics
            .currency_wars
            .get_mut(self.index)
            .ok_or("missing currency wars panel")?
            .damage_bonus += bonus;
        Ok(())
    }

    pub(crate) fn prepare_memosprite_speeds(&mut self) {
        for sprite in &self.mechanics.memosprites {
            self.mechanics
                .base_speed
                .entry(sprite.unit.id.clone())
                .or_insert(sprite.unit.stats.speed);
        }
    }

    pub(crate) fn has_transformation(&self) -> bool {
        self.mechanics.transformations.contains_key(self.owner())
    }

    pub(crate) fn khaslana_id(&self) -> String {
        format!("{}/khaslana", self.owner())
    }

    /// 监听只随本人的变身登记，禁止单独向同名实例追加。
    pub(crate) fn register_khaslana(
        &mut self,
        form: Transformation,
        listeners: Vec<(i32, Trigger)>,
        inserts: &[(&str, InsertAbilityPriority)],
    ) -> Result<(), String> {
        if form.entity_id != self.khaslana_id() || self.has_transformation() {
            return Err(format!(
                "conflicting Phainon transformation for {:?}",
                self.owner()
            ));
        }
        self.check_entity_id(&form.entity_id)?;
        for &(action, at) in inserts {
            self.mechanics
                .set_insert_ability_priority(&form.entity_id, action, at);
        }
        for (priority, mut trigger) in listeners {
            trigger.owner.clone_from(&form.entity_id);
            self.mechanics.register_trigger_at(priority, trigger);
        }
        self.mechanics
            .transformations
            .insert(self.allies[self.index].id.clone(), form);
        Ok(())
    }

    /// 本体与变身使用同一组技能表达式。双方槽号一致，进入变身时复制初值，离场时仅交还指定字段。
    pub(crate) fn set_form_variable(
        &mut self,
        key: VariableKey,
        initial: f64,
    ) -> Result<(), String> {
        self.set_variable(key, initial)?;
        self.mechanics
            .register_variable_key(&self.khaslana_id(), key)
    }

    pub(crate) fn add_fire_thief(
        &mut self,
        key: &str,
        active: bool,
        speed: f64,
        action: Action,
    ) -> Result<String, String> {
        let owner = self.owner().to_owned();
        let id = format!("{owner}.fire_thief");
        if self
            .mechanics
            .challenge_reduction
            .as_ref()
            .is_some_and(|(source, value)| source != &owner || value != &key.into())
        {
            return Err(format!("conflicting challenge reduction for {owner:?}"));
        }
        self.add_summon(TraditionalSummon {
            id: id.clone(),
            owner: owner.clone(),
            speed,
            action,
        })?;
        self.mechanics.challenge_reduction = Some((owner, key.into()));
        self.mechanics.controlled_summons.insert(id.clone(), active);
        Ok(id)
    }

    pub(crate) fn link_fire_thief(
        &mut self,
        key: &str,
        activate: Effect,
        deactivate: Effect,
    ) -> Result<(), String> {
        let unit = &mut self.allies[self.index];
        let ultimate = unit
            .actions
            .iter_mut()
            .find(|action| action.kind == ActionKind::Ultimate)
            .ok_or("missing Phainon ultimate")?;
        ultimate.effects.push(activate);
        let form = self
            .mechanics
            .transformations
            .get_mut(&unit.id)
            .ok_or("missing Phainon transformation")?;
        form.returned_values.push(key.into());
        form.end_effects.push(deactivate);
        Ok(())
    }
}
