//! 手写场景和整队装配共用的战斗实例编号约束。
use super::*;

// 列出以实例为键的配置。场景入口检查这些编号，装配时按同一份清单处理非参战成员与附加实体。
// 变身实体随主人单独分配。动作、状态、传统召唤轴与计时条沿用各自的键。
macro_rules! unit_rule_fields {
    ($visit:ident) => {
        $visit!(
            map,
            battle_profiles,
            charge_sequences,
            combo_sequences,
            assist_skills,
            challenge_weights,
            basic_enhancements,
            skill_point_substitutes,
            free_skill_modifiers,
            skill_overrides,
            enemy_phases,
            detached_formations,
            mind_control_hits,
            support_costs,
            shield_bonuses,
            memosprite_lethal_guards,
            front_lethal_guards,
            breath_sequences,
            memosprite_inheritance,
            elation_skills,
            banger_guards,
            reporter_photos,
            natural_weaknesses,
            element_profiles,
            base_hp,
            base_attack,
            base_speed,
            base_defense,
            dynamic_values,
            resource_limits,
            variable_keys,
            ally_target_actions,
            self_target_actions,
            request_only_actions,
            ally_preferences,
            ally_action_rules,
            action_input_permissions,
            ally_target_weights,
            target_scores,
            strong_enemy_targets,
            break_blast_targets,
            enemy_scores,
            required_enemy_marks,
            enemy_target_modifiers,
            auto_skip_with_modifier,
            auto_skip_below_sp,
            auto_marked_attacks,
            auto_blast_attacks,
            auto_healing,
            automatic_actions,
            phase_members,
            action_modifier_requirements,
            insert_abilities,
            insert_action_priorities,
            toughness,
            toughness_bars,
            max_toughness,
            resources,
            resource_forms,
            resource_overflow,
            ultimate_priority,
        );
        $visit!(
            set,
            mind_control_resistant,
            mind_control_fallback,
            mind_control_excluded,
            supply_only_memosprites,
            inactive_turns,
            trigger_only_ultimates,
            uninterruptible_extra_turns,
            turn_ticks_on_actor,
            auto_wait_for_team_action,
            automatic_allies,
            elite_enemies,
            boss_enemies,
            shared_hp_reserves,
            toughness_recovery,
        );
    };
}
pub(crate) use unit_rule_fields;

impl Scenario {
    /// 按声明编号读取参战队员的开战身份。仅上阵成员、敌人、附加实体、
    /// 下标与声明编号不一致或尚未登记身份时返回空值。阵亡和暂离不影响查询。
    pub fn participant_profile(&self, id: UnitId) -> Option<&BattleProfile> {
        if !self.is_participant(id.index()) || self.allies[id.index()].id != id {
            return None;
        }
        self.mechanics.battle_profiles.get(&id)
    }

    /// 普通波次和队列共用的初始名单，排除尾部的召唤预留位。
    pub(crate) fn regular_wave(&self, index: usize) -> &[Unit] {
        let wave = &self.waves[index];
        if self.mechanics.enemy_reserves.is_empty() {
            return wave;
        }
        let end = wave.partition_point(|u| !self.mechanics.enemy_reserves.contains_key(&u.id));
        &wave[..end]
    }
    pub(crate) fn validate_reserves(&self) -> Result<(), String> {
        let reserves = &self.mechanics.enemy_reserves;
        for (owner, group) in &self.mechanics.detached_formations {
            if group.members.is_empty()
                || !self
                    .mechanics
                    .modifier_definitions
                    .contains_key(&group.participant_status)
                || group.members.iter().any(|id| {
                    reserves.get(id) != Some(owner)
                        || self.mechanics.shared_hp_reserves.contains(id)
                })
            {
                return Err(format!("invalid detached formation of {owner}"));
            }
        }
        if self
            .mechanics
            .shared_hp_reserves
            .iter()
            .any(|id| !reserves.contains_key(id) || self.mechanics.enemy_phases.contains_key(id))
        {
            return Err("shared HP requires an enemy reserve without independent phases".into());
        }
        if reserves.is_empty() {
            return Ok(());
        }
        let mut count = 0;
        for (i, wave) in self.waves.iter().enumerate() {
            let normal = self.regular_wave(i);
            for child in &wave[normal.len()..] {
                if !reserves
                    .get(&child.id)
                    .is_some_and(|id| normal.iter().any(|u| u.id == *id))
                {
                    return Err(format!("invalid enemy reserve {}", child.id));
                }
                count += 1;
            }
            if normal.iter().any(|u| reserves.contains_key(&u.id)) {
                return Err("enemy reserves must follow regular enemies".into());
            }
        }
        if count != reserves.len() {
            return Err("unknown enemy reserve".into());
        }
        Ok(())
    }
    /// 在场景声明的所有波次中查询一个敌方实例，含有限队列的后备。
    pub(crate) fn enemy(&self, id: UnitId) -> Option<&Unit> {
        self.waves.iter().flatten().find(|unit| unit.id == id)
    }

    /// 编号依次覆盖阵容、各波敌人、忆灵和变身实体。入场顺序和场上位置可以不同。
    /// 成功时返回已声明的实例数。外部组装和战果核对可据此验证场景的编号约定。
    pub fn validate_declared_order(&self) -> Result<usize, String> {
        let mut next = 0;
        let mut check = |id: UnitId, location: std::fmt::Arguments<'_>| {
            if id.index() != next {
                return Err(format!(
                    "unit IDs follow scenario order: expected {next}, got {id} in {location}"
                ));
            }
            next += 1;
            Ok(())
        };
        for (slot, unit) in self.roster() {
            check(unit.id, format_args!("ally slot {slot}"))?;
        }
        for (i, wave) in self.waves.iter().enumerate() {
            for (slot, unit) in wave.iter().enumerate() {
                check(unit.id, format_args!("wave {} slot {slot}", i + 1))?;
            }
        }
        for sprite in &self.mechanics.memosprites {
            check(
                sprite.unit.id,
                format_args!("memosprite of {}", sprite.owner),
            )?;
        }
        for (owner, rule) in &self.mechanics.transformations {
            check(rule.entity_id, format_args!("transformation of {owner}"))?;
        }
        Ok(next)
    }

    /// 组装队伍前按波次顺序替换预定敌人。回调接收从零开始的跨波次序号和原敌人。
    /// 返回 `Some` 时沿用该位置的编号与挑战权重，移除原敌人的实例规则和关联监听。
    /// 召唤预留位沿用原召唤者编号。替换召唤者时清除其副阵列，替换成员时移除该成员。
    /// 返回 `None` 时保留原敌人。场景编号校验通过后才会调用回调。
    pub fn replace_planned_enemies(
        &mut self,
        mut replacement: impl FnMut(usize, &Unit) -> Option<Unit>,
    ) -> Result<(), String> {
        self.validate_declared_order()?;
        for (slot, enemy) in self.waves.iter_mut().flatten().enumerate() {
            if let Some(mut new) = replacement(slot, enemy) {
                self.mechanics.clear_enemy_rules(enemy.id);
                new.id = enemy.id;
                *enemy = new;
            }
        }
        Ok(())
    }

    /// 在角色装配后校验全部引用，返回含忆灵和变身实体的声明数量。
    pub(crate) fn validate_lineup_ids(&self) -> Result<usize, String> {
        self.validate_reserves()?;
        let count = self.validate_declared_order()?;
        for (&owner, skill) in &self.mechanics.assist_skills {
            for (i, &partner) in skill.partners.iter().enumerate() {
                if !self.is_participant(partner.index()) || skill.partners[..i].contains(&partner) {
                    return Err(format!("invalid assist partner {partner} for {owner}"));
                }
            }
        }
        if let Some((id, _)) = &self.mechanics.challenge_reduction {
            if !self.is_participant(id.index()) {
                return Err(format!(
                    "unknown ally {id} in mechanics.challenge_reduction"
                ));
            }
        }
        if let Some(rule) = &self.mechanics.hp_occupation {
            rule.validate(self)?;
        }
        let weights = &self.mechanics.challenge_weights;
        if !weights.is_empty() {
            if weights.len() != self.waves.iter().map(Vec::len).sum::<usize>()
                || weights.values().all(|&w| w == 0)
            {
                return Err(
                    "challenge weights require the full roster and a positive total".into(),
                );
            }
            for enemy in self.waves.iter().flatten() {
                if !weights.get(&enemy.id).is_some_and(|&weight| {
                    weight == 0 || (enemy.initial_hp.is_finite() && enemy.initial_hp > 0.)
                }) {
                    return Err(format!("invalid challenge weight roster at {}", enemy.id));
                }
            }
        }
        self.mechanics.validate_unit_references(count)?;
        Ok(count)
    }
}

impl Mechanics {
    fn clear_enemy_rules(&mut self, id: UnitId) {
        // 挑战权重跟随关卡位置，其余逐实例配置跟随原敌人。
        let weight = self.challenge_weights.get(&id).copied();
        macro_rules! clear {
            ($kind:ident, $($field:ident,)+) => {$( self.$field.remove(&id); )+};
        }
        self::unit_rule_fields!(clear);
        // 预留位置属于关卡，副阵列成员资格属于被替换的实例。
        if let Some(owner) = self.enemy_reserves.get(&id) {
            if let Some(group) = self.detached_formations.get_mut(owner) {
                group.members.remove(&id);
                if group.members.is_empty() {
                    self.detached_formations.remove(owner);
                }
            }
        }
        if let Some(weight) = weight {
            self.challenge_weights.insert(id, weight);
        }
        let belongs_to_enemy = |event: &EventId| match event {
            EventId::Unit(owner) | EventId::Timer { owner, .. } => *owner == id,
            EventId::Axis(_) => false,
        };
        self.axis_visibility
            .retain(|rule| !belongs_to_enemy(&rule.id));
        for triggers in
            std::iter::once(&mut self.triggers).chain(self.priority_triggers.values_mut())
        {
            triggers.retain(|rule| {
                !belongs_to_enemy(&rule.owner)
                    && !rule.subject.as_ref().is_some_and(belongs_to_enemy)
            });
        }
        self.persistent_listeners.retain(|rule| rule.owner != id);
        if let Some(rule) = &mut self.hp_occupation {
            rule.excluded.remove(&id);
        }
        for weights in self.target_scores.values_mut() {
            weights.remove(&id);
        }
        for rules in self.action_input_permissions.values_mut() {
            for permission in rules.values_mut() {
                if let InputPermission::HideCustom { registrant } = permission {
                    if *registrant == Some(id) {
                        *registrant = None;
                    }
                }
            }
        }
        for skills in self.ally_target_weights.values_mut() {
            for weights in skills.values_mut() {
                weights.remove(&id);
            }
        }
        for skills in self.ally_preferences.values_mut() {
            for rule in skills.values_mut() {
                rule.weights.remove(&id);
                if rule.promoted.is_some_and(|(target, _)| target == id) {
                    rule.promoted = None;
                }
            }
        }
    }

    fn validate_unit_references(&self, count: usize) -> Result<(), String> {
        let first_invalid = UnitId(count);
        let check = |field: &str, id: UnitId| {
            if id >= first_invalid {
                return Err(format!("unknown unit {id} in mechanics.{field}"));
            }
            Ok(())
        };
        macro_rules! validate {
            (map, $($field:ident,)+) => {$(
                if let Some((&id, _)) = self.$field.last_key_value() {
                    check(stringify!($field), id)?;
                }
            )+};
            (set, $($field:ident,)+) => {$(
                if let Some(&id) = self.$field.last() {
                    check(stringify!($field), id)?;
                }
            )+};
        }
        self::unit_rule_fields!(validate);
        for (index, rule) in self.axis_visibility.iter().enumerate() {
            match &rule.id {
                EventId::Unit(id) | EventId::Timer { owner: id, .. } => {
                    check("axis_visibility", *id)?
                }
                EventId::Axis(name) if name.trim().is_empty() => {
                    return Err("empty axis_visibility name".into())
                }
                _ => {}
            }
            if self.axis_visibility[..index]
                .iter()
                .any(|other| other.id == rule.id)
            {
                return Err(format!("duplicate axis_visibility: {:?}", rule.id));
            }
        }
        for (&owner, targets) in &self.target_scores {
            for (&target, &score) in targets {
                check("target_scores", target)?;
                if !score.is_finite() || score < 0. {
                    return Err(format!(
                        "invalid target_scores weight for {owner} -> {target}"
                    ));
                }
            }
        }
        for rules in self.action_input_permissions.values() {
            for permission in rules.values() {
                if let InputPermission::HideCustom {
                    registrant: Some(actor),
                } = permission
                {
                    check("action_input_permissions", *actor)?;
                }
            }
        }
        for skills in self.ally_target_weights.values() {
            for weights in skills.values() {
                for &target in weights.keys() {
                    check("ally_target_weights", target)?;
                }
            }
        }
        for skills in self.ally_preferences.values() {
            for rule in skills.values() {
                for &target in rule.weights.keys() {
                    check("ally_preferences", target)?;
                }
                if let Some((target, _)) = rule.promoted {
                    check("ally_preferences", target)?;
                }
            }
        }
        for name in self.controlled_summons.keys() {
            if !self
                .traditional_summons
                .iter()
                .any(|summon| &summon.id == name)
            {
                return Err(format!(
                    "unknown summon {name:?} in mechanics.controlled_summons"
                ));
            }
        }
        Ok(())
    }
}
