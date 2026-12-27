use super::*;
use crate::content::prelude::ActionKey;
use crate::elements::Element;
use std::collections::BTreeMap;

impl CharacterSetup<'_> {
    /// 手动和自动选敌都要求主目标带有本人施加的标记。没有合格目标时隐藏该动作。
    pub(crate) fn require_enemy_mark(&mut self, action: ActionKey, mark: ModifierKey) {
        let owner = self.owner();
        self.mechanics
            .required_enemy_marks
            .entry(owner)
            .or_default()
            .insert(action.into(), mark.into());
    }

    /// 将角色的自动选敌曲线绑定到单个动作，手动选敌沿用玩家指定的目标。
    pub(crate) fn set_enemy_score(
        &mut self,
        action: ActionKey,
        score: crate::content::prelude::EnemyScore,
    ) {
        let owner = self.owner();
        self.mechanics
            .enemy_scores
            .entry(owner)
            .or_default()
            .insert(action.into(), score);
    }

    /// 仅在该动作需要额外选友规则时创建配置。
    fn ally_action_rule(
        &mut self,
        action: ActionKey,
    ) -> &mut crate::content::prelude::AllyActionRule {
        self.mechanics
            .ally_action_rules
            .entry(self.allies[self.index].id)
            .or_default()
            .entry(action.into())
            .or_default()
    }

    /// 自动施放该辅助动作时同时检查自身状态和当前可用战技点。
    pub(crate) fn auto_support(
        &mut self,
        action: ActionKey,
        required: ModifierKey,
        minimum_sp: u8,
    ) {
        self.ally_action_rule(action).required_status = Some((required.into(), minimum_sp));
    }

    /// 声明由其他参战角色接受该动作。前台限制同时作用于手动选人和自动候选。
    pub(crate) fn target_other_character(&mut self, action: ActionKey, front_only: bool) {
        self.set_ally_target(action.name(), None);
        let rule = self.ally_action_rule(action);
        rule.other_character = true;
        rule.front_only = front_only;
    }

    /// 主人可选时隐藏所属忆灵，主人不可选时允许单独选择忆灵。
    pub(crate) fn merge_memosprite_target(&mut self, action: ActionKey) {
        self.ally_action_rule(action).merge_memosprite = true;
    }

    /// 自动回能只考虑仍可充能的其他队友。手动选人沿用动作本身的限制。
    pub(crate) fn auto_energy_target(&mut self, action: ActionKey) {
        self.ally_action_rule(action).needs_energy = true;
    }

    /// 登记拉条回能的自动评分。S2 传入队员战力权重，本体传入输出定位分。
    /// 可选等待状态仅对本人施加的实例生效，手动仍可选中该队友。
    pub(crate) fn auto_charge_advance(
        &mut self,
        action: ActionKey,
        is_s2: bool,
        target_lock: Option<ModifierKey>,
    ) {
        use crate::model::ChargeAdvance;
        let rule = self.ally_action_rule(action);
        rule.auto_target_lock = target_lock.map(Into::into);
        rule.charge_advance = Some(if is_s2 {
            ChargeAdvance::TeamPower
        } else {
            ChargeAdvance::DamageCarry
        });
    }

    /// 目标带有本人施加的状态时，按登记顺序对当前分数先加后乘。
    pub(crate) fn ally_score_modifier(
        &mut self,
        action: ActionKey,
        modifier: ModifierKey,
        add: f64,
        multiply: f64,
    ) {
        self.ally_action_rule(action)
            .score_modifiers
            .push((modifier.into(), add, multiply));
    }

    /// 让战技的可用性检查和实际扣费遵循同一免耗条件。
    pub(crate) fn free_skill_while(&mut self, key: ModifierKey) {
        self.mechanics
            .free_skill_modifiers
            .insert(self.allies[self.index].id, key.into());
    }

    /// 在自然回合和额外回合结束时，用当前角色的储备补足共享战技点。
    ///
    /// 执行时按回合来源核对参战身份，排除召唤物行动轴、忆灵和敌方回合。
    pub(crate) fn refill_skill_points_on_turn_end(&mut self, reserve: VariableKey) {
        for event in [BattleEvent::TurnEnd, BattleEvent::ExtraTurnEnd] {
            self.add_trigger(Trigger::new(
                self.owner(),
                event,
                vec![Effect::RefillSkillPoints {
                    reserve: reserve.into(),
                }],
            ));
        }
    }

    /// 将逐段选招绑定到当前实例的终结技。子动作只在连续操作中开放。
    pub(crate) fn set_combo_sequence(&mut self, rule: ComboSequence) {
        self.mechanics
            .combo_sequences
            .insert(self.allies[self.index].id, rule);
    }

    pub(crate) fn has_ultimate_resource(&self) -> bool {
        self.mechanics.resources.contains_key(&self.owner())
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
            .insert(self.allies[self.index].id, rule);
        Ok(())
    }

    /// 为已登记的终结技余额配置额外容量。指定修饰存在时提高上限，施放门槛保持原值。
    pub(crate) fn set_resource_overflow(
        &mut self,
        modifier: ModifierKey,
        maximum: f64,
    ) -> Result<(), String> {
        let owner = self.owner();
        let m = &mut self.mechanics;
        if !maximum.is_finite()
            || !m.resources.get(&owner).is_some_and(|r| maximum > r.maximum)
            || m.resource_overflow.contains_key(&owner)
        {
            return Err(format!(
                "invalid or duplicate resource overflow for {owner:?}"
            ));
        }
        m.resource_overflow
            .insert(owner, (modifier.into(), maximum));
        Ok(())
    }

    pub(crate) fn set_initial_energy(&mut self, energy: f64) {
        self.allies[self.index].initial_energy = energy;
    }

    /// 形态替换能量条时同时设置上限和开场值，保留调用方显式指定的零能量。
    pub(crate) fn set_energy_pool(&mut self, maximum: f64, initial: f64) -> Result<(), String> {
        if !maximum.is_finite() || !(0.0..=maximum).contains(&initial) {
            return Err(format!("invalid energy pool for {:?}", self.owner()));
        }
        let unit = &mut self.allies[self.index];
        unit.max_energy = maximum;
        unit.initial_energy = initial;
        Ok(())
    }

    pub(crate) fn disable_energy(&mut self) {
        let unit = &mut self.allies[self.index];
        unit.max_energy = 0.;
        unit.initial_energy = 0.;
    }

    pub(crate) fn set_inactive_turns(&mut self) {
        self.mechanics
            .inactive_turns
            .insert(self.allies[self.index].id);
    }

    /// 设置自动选友评分，保留手动指定本人或其他站位队友的能力。
    pub(crate) fn set_ally_preference(
        &mut self,
        action: ActionKey,
        weights: BTreeMap<UnitId, f64>,
        promoted: Option<(UnitId, f64)>,
    ) {
        self.set_ally_target(action.name(), None);
        self.mechanics
            .ally_preferences
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(
                action.name().into(),
                crate::content::prelude::AllyPreference {
                    weights,
                    promoted,
                    random_bonus: None,
                },
            );
    }

    /// 选人评分由施放者和目标共同确定，多个角色可以独立评价同一位队友。
    pub(crate) fn set_target_score(&mut self, target: UnitId, score: f64) -> Option<f64> {
        self.mechanics
            .target_scores
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(target, score)
    }

    /// 在已有友方评分上改用输出权重抽选加分者。输入为运营合并忆灵后的最终抽样权重。
    /// 沿用前台限制，自动选人时只在仍可选的实例中抽取。
    pub(crate) fn set_ally_random_bonus(
        &mut self,
        action: ActionKey,
        scores: BTreeMap<UnitId, f64>,
        bonus: f64,
    ) -> Result<(), String> {
        for (id, weight) in scores {
            if !weight.is_finite() || weight < 0. || self.set_target_score(id, weight).is_some() {
                return Err(format!("invalid or duplicate ally score {id}"));
            }
        }
        let owner = self.allies[self.index].id;
        let entry = self.mechanics.ally_preferences.entry(owner).or_default();
        let p = entry.entry(action.name().into()).or_insert_with(|| {
            crate::content::prelude::AllyPreference {
                weights: BTreeMap::new(),
                promoted: None,
                random_bonus: None,
            }
        });
        p.promoted = None;
        p.random_bonus = Some(bonus);
        Ok(())
    }

    /// 登记本人终结技的自动施放顺序，优先级的排序方向由场景决定。
    pub(crate) fn set_auto_ultimate_priority(
        &mut self,
        priority: crate::content::prelude::priority::AutoUltimate,
    ) {
        self.mechanics
            .ultimate_priority
            .insert(self.allies[self.index].id, priority as i32);
    }

    /// 登记扩散战技与普攻的选招比较，保留手动战斗的全部合法操作。
    pub(crate) fn auto_blast_attack(&mut self, action: ActionKey, rule: AutoBlastAttack) {
        self.mechanics
            .auto_blast_attacks
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), rule);
    }

    /// 登记群攻与单攻的比较规则，分值由角色按技能配置提供。
    pub(crate) fn auto_marked_attack(&mut self, action: ActionKey, rule: AutoMarkedAttack) {
        self.mechanics
            .auto_marked_attacks
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), rule);
    }

    /// 每次自动决策时比较可选队友的当前生命比例，包括回合间的终结技窗口。
    pub(crate) fn auto_heal(&mut self, action: ActionKey, rule: AutoHeal) {
        self.mechanics
            .auto_healing
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), rule);
    }

    pub(crate) fn set_ally_target(&mut self, action: &str, weights: Option<BTreeMap<UnitId, f64>>) {
        let owner = self.owner();
        self.mechanics
            .ally_target_actions
            .entry(owner)
            .or_default()
            .insert(action.into());
        if let Some(weights) = weights {
            self.mechanics
                .ally_action_rules
                .entry(owner)
                .or_default()
                .entry(action.into())
                .or_default()
                .front_only = true;
            self.mechanics
                .ally_target_weights
                .entry(owner)
                .or_default()
                .insert(action.into(), weights);
        }
    }

    pub(crate) fn prefer_enemy(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .enemy_target_modifiers
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), modifier.into());
    }

    pub(crate) fn prefer_strong_enemy(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .strong_enemy_targets
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), modifier.into());
    }

    /// 按单攻和邻位评分选择击破扩散中心。
    pub(crate) fn prefer_break_blast(&mut self, action: ActionKey, element: Element) {
        self.prefer_weighted_blast(action, element, BlastScoring::BREAK);
    }

    /// 按属性弱点、击破状态和邻位评分。后台可启用最低生命加分。
    pub(crate) fn prefer_weak_break_blast(
        &mut self,
        action: ActionKey,
        element: Element,
        prefer_lowest_hp: bool,
    ) {
        self.register_blast(
            action,
            element,
            BlastScoring::WEAK_BREAK,
            prefer_lowest_hp,
            SingleAttackScoring::Toughness,
        );
    }

    /// 按单攻、弱点击破、邻位三项百分比配置评分，剩余份额为固定分。
    pub(crate) fn prefer_weighted_blast(
        &mut self,
        action: ActionKey,
        element: Element,
        weights: [u8; 3],
    ) {
        self.register_blast(
            action,
            element,
            weights,
            false,
            SingleAttackScoring::Toughness,
        );
    }

    /// 在相同权重评分上叠加后台最低生命加分。
    pub(crate) fn prefer_weighted_blast_with_lowest_hp(
        &mut self,
        action: ActionKey,
        element: Element,
        weights: [u8; 3],
    ) {
        self.register_blast(
            action,
            element,
            weights,
            true,
            SingleAttackScoring::Toughness,
        );
    }

    /// 普通单攻按生命比例和弱点击破评分。有可选的优先标记时先取标记目标。
    pub(crate) fn prefer_common_attack(
        &mut self,
        action: ActionKey,
        element: Element,
        [single, weakness]: [u8; 2],
        prefer_lowest_hp: bool,
    ) {
        self.register_blast(
            action,
            element,
            [single, weakness, 0],
            prefer_lowest_hp,
            SingleAttackScoring::Health,
        );
    }

    /// 按普通单攻和邻位评分，目标带任意来源的持续伤害时加五十分。
    pub(crate) fn prefer_dot_blast(
        &mut self,
        action: ActionKey,
        element: Element,
        weights: [u8; 3],
    ) {
        self.register_blast(
            action,
            element,
            weights,
            false,
            SingleAttackScoring::HealthWithDotBonus,
        );
    }

    /// 按已生成的动作登记自动选敌规则，适用于组装时按资源上限展开的多档动作。
    pub(crate) fn score_enemy_attack(
        &mut self,
        action: &Action,
        element: Element,
        weights: [u8; 3],
        single: SingleAttackScoring,
    ) {
        self.register_blast(action.id.as_str(), element, weights, false, single);
    }

    /// 各类评分共用一个动作绑定，手动指定目标时沿用玩家选择。
    pub(crate) fn register_blast(
        &mut self,
        action: impl Into<String>,
        element: Element,
        weights: [u8; 3],
        prefer_lowest_hp: bool,
        single: SingleAttackScoring,
    ) {
        self.mechanics
            .break_blast_targets
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(
                action.into(),
                BlastScoring {
                    element,
                    single,
                    weights,
                    prefer_lowest_hp,
                },
            );
    }

    pub(crate) fn has_enemy_targets(&self) -> bool {
        self.mechanics
            .enemy_target_modifiers
            .contains_key(&self.owner())
    }

    /// 自动终结技等待友方行动结束，以便行动提前覆盖刚行动的队友。
    pub(crate) fn defer_ultimate_during_team_action(&mut self) {
        self.mechanics
            .auto_wait_for_team_action
            .insert(self.allies[self.index].id);
    }

    pub(crate) fn auto_skip_with_modifier(&mut self, action: &str, modifier: &str) {
        self.mechanics
            .auto_skip_with_modifier
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), modifier.into());
    }

    /// 为同一动作的状态跳过规则设置战技点阈值。点数低于阈值且状态生效时才跳过。
    pub(crate) fn auto_skip_below_sp(&mut self, action: ActionKey, threshold: u8) {
        self.mechanics
            .auto_skip_below_sp
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), threshold);
    }

    pub(crate) fn require_action_modifier(
        &mut self,
        action: &str,
        modifier: &str,
        active: bool,
    ) -> bool {
        self.mechanics
            .action_modifier_requirements
            .entry(self.allies[self.index].id)
            .or_default()
            .insert(action.into(), (modifier.into(), active))
            .is_none()
    }

    pub(crate) fn ensure_base_speed(&mut self, speed: f64) -> f64 {
        *self
            .mechanics
            .base_speed
            .entry(self.allies[self.index].id)
            .or_insert(speed)
    }

    /// 后台速度倍率同时作用于入场速度和后续速度加成采用的白值。
    pub(crate) fn scale_speed(&mut self, factor: f64) {
        let unit = &mut self.allies[self.index];
        unit.stats.speed *= factor;
        if let Some(base) = self.mechanics.base_speed.get_mut(&unit.id) {
            *base *= factor;
        } else if unit.stats.speed > 0. {
            // 停用自然回合的队员可以是零速。只为正速度推算白值。
            self.mechanics.base_speed.insert(unit.id, unit.stats.speed);
        }
    }

    /// 本人可能马上按白值计算后台倍率。队友先按各自的规则确定白值，最后统一补缺。
    pub(crate) fn prepare_ally_speeds(&mut self) {
        let speed = self.unit().stats.speed;
        if speed > 0. {
            self.ensure_base_speed(speed);
        }
        self.after_install(|links| {
            links.fill_ally_speeds();
            Ok(())
        });
    }

    /// 按队员区分本人和其余成员的独立增幅，保留每项来源的加算顺序。
    pub(crate) fn add_team_multiplier(&mut self, own: f64, others: f64) {
        let owner = self.owner();
        for (id, panel) in participant_panels_mut(self.allies, self.mechanics) {
            panel.independent_multiplier += if id == owner { own } else { others };
        }
    }

    pub(crate) fn add_team_damage_bonus(&mut self, bonus: f64) {
        for (_, panel) in participant_panels_mut(self.allies, self.mechanics) {
            panel.damage_bonus += bonus;
        }
    }

    /// 给与当前角色至少共享一个羁绊的队员追加增伤。忆灵在组装结束时继承主人面板。
    pub(crate) fn add_shared_trait_damage_bonus(&mut self, team: &Team, bonus: f64) {
        let traits = &team.input.member_traits;
        let Some(own) = traits.get(&self.owner()) else {
            return;
        };
        for (id, panel) in participant_panels_mut(self.allies, self.mechanics) {
            if traits
                .get(&id)
                .is_some_and(|ids| ids.iter().any(|id| own.contains(id)))
            {
                panel.damage_bonus += bonus;
            }
        }
    }

    /// 传统召唤物与独立行动轴共用名称，单位和计时条由事件类型区分。
    fn check_axis_id(&self, id: &str) -> Result<(), String> {
        let m = &self.mechanics;
        if id.trim().is_empty()
            || m.traditional_summons.iter().any(|s| s.id == id)
            || m.opening_battle_event.iter().any(|event| event.id == id)
            || m.starskiff.iter().any(|axis| axis.id == id)
            || ((m.aha_moment.is_some() || self.moment.is_some()) && id == MOMENT_AXIS)
        {
            return Err(format!(
                "invalid or duplicate traditional summon ID: {id:?}"
            ));
        }
        Ok(())
    }

    /// 校验并安装召唤物后再登记监听，避免失败时留下无主规则。
    pub(crate) fn add_summon_with_listener(
        &mut self,
        summon: TraditionalSummon,
        event: BattleEvent,
        effects: Vec<Effect>,
    ) -> Result<(), String> {
        let listener = Trigger {
            owner: EventId::Axis(summon.id.clone()),
            event,
            subject: None,
            action: None,
            uses: 0,
            expires_on: None,
            duration: 0,
            effects,
        };
        self.add_summon(summon)?;
        self.mechanics.register_trigger(listener);
        Ok(())
    }

    pub(crate) fn add_summon(&mut self, summon: TraditionalSummon) -> Result<(), String> {
        if summon.owner != self.owner() {
            return Err(format!("unexpected summon owner {:?}", summon.owner));
        }
        self.check_axis_id(&summon.id)?;
        self.mechanics.traditional_summons.push(summon);
        Ok(())
    }
}
