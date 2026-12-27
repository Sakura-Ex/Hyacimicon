use super::*;

impl CharacterSetup<'_> {
    /// 变身角色使用自身的攻击动作表与自动预检。
    pub(crate) fn form_attack(
        &mut self,
        entity: UnitId,
        action: ActionKey,
        score: BlastScoring,
    ) -> &mut AutoProfile {
        self.mechanics
            .break_blast_targets
            .entry(entity)
            .or_default()
            .insert(action.into(), score);
        let profile = self.mechanics.auto_profiles.entry(entity).or_default();
        profile.priority_attacks.insert(action.into());
        profile
    }

    pub(crate) fn set_trigger_only_ultimate(&mut self) {
        self.mechanics
            .trigger_only_ultimates
            .insert(self.allies[self.index].id);
    }

    pub(crate) fn register_basic_enhancement(
        &mut self,
        substitute: &str,
        selection: BasicEnhancement,
    ) -> bool {
        let owner = self.owner();
        if self.mechanics.skill_point_substitutes.contains_key(&owner)
            || self.mechanics.basic_enhancements.contains_key(&owner)
        {
            return false;
        }
        self.mechanics
            .skill_point_substitutes
            .insert(owner, substitute.into());
        self.mechanics.basic_enhancements.insert(owner, selection);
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
                .entry(sprite.unit.id)
                .or_insert(sprite.unit.stats.speed);
        }
    }

    pub(crate) fn has_transformation(&self) -> bool {
        self.mechanics.transformations.contains_key(&self.owner())
    }

    /// 变身实体按最终主人排序，组装时已为全部忆灵留出位置。
    pub(crate) fn next_transformation_id(&self) -> UnitId {
        self.entities.transformations[&self.owner()]
    }

    /// 变身监听由卡厄斯兰那执行，入场与归队时保留原主人的身份。
    pub(crate) fn register_khaslana(
        &mut self,
        form: Transformation,
        self_target: crate::content::prelude::ActionKey,
        listeners: Vec<(i32, Trigger)>,
        inserts: &[(&str, InsertAbilityPriority)],
    ) -> Result<(), String> {
        if form.entity_id != self.next_transformation_id()
            || self.has_transformation()
            || listeners
                .iter()
                .any(|(_, t)| t.owner != form.entity_id.into())
        {
            return Err(format!(
                "conflicting Phainon transformation for {:?}",
                self.owner()
            ));
        }
        self.mechanics
            .self_target_actions
            .entry(form.entity_id)
            .or_default()
            .insert(self_target.into());
        for &(action, at) in inserts {
            self.mechanics
                .set_insert_ability_priority(form.entity_id, action, at);
        }
        for (priority, trigger) in listeners {
            self.mechanics.register_trigger_at(priority, trigger);
        }
        self.mechanics
            .transformations
            .insert(self.allies[self.index].id, form);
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
            .register_variable_key(self.next_transformation_id(), key)
    }

    pub(crate) fn add_fire_thief(
        &mut self,
        key: &str,
        active: bool,
        speed: f64,
        action: Action,
    ) -> Result<String, String> {
        let owner = self.owner();
        let id = String::from("fire_thief");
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
            owner,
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
