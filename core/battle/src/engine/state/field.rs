//! 场上单位、行动轴、终结技和有限队列的索引。退场保留历史实例。
use super::*;
use crate::model::EnemyPlacement;

/// 排序键依次为优先级、入场下标、技能下标。可用性在每个决策点重新检查。
#[derive(Clone, PartialEq, Eq, PartialOrd, Ord)]
pub(in crate::engine) struct Ultimate {
    priority: i64,
    entry: usize,
    pub(in crate::engine) actor: UnitId,
    pub(in crate::engine) action: ActionId,
}

impl Ultimate {
    fn for_unit<'a>(
        actor: UnitId,
        entry: usize,
        unit: &'a UnitSpec<'_>,
        rules: &'a Mechanics,
    ) -> impl Iterator<Item = Self> + 'a {
        let id = unit.rule_id;
        let triggered = rules.trigger_only_ultimates.contains(&id);
        // 先扩宽到 i64，反向排列时也能容纳 i32::MIN 的相反数。
        let mut priority = i64::from(rules.ultimate_priority.get(&id).copied().unwrap_or(0));
        if rules.larger_priority_first {
            priority = -priority;
        }
        unit.actions.entries().filter_map(move |(action, a)| {
            (!triggered && a.kind == ActionKind::Ultimate).then_some(Self {
                priority,
                entry,
                actor,
                action,
            })
        })
    }
}

/// 只有入场、退场与补位流程修改这些索引。动作结算中仍需单独检查存活。
#[derive(Clone)]
pub(in crate::engine) struct FieldIndex {
    members: Vec<UnitId>,
    ally_count: usize,
    axes: Vec<usize>,
    ultimates: Vec<Ultimate>,
    queue_next: usize,
    queue_slots: Vec<Option<UnitId>>,
}

impl FieldIndex {
    pub(super) fn initial<'a>(
        s: &'a Scenario,
        units: &mut [CombatUnit<'a>],
        countdown: Axis,
        initial_count: usize,
    ) -> Result<(Self, Vec<Axis>), String> {
        let mut axes = Vec::with_capacity(
            1 + units.len() + s.mechanics.traditional_summons.len() + Independents::capacity_for(s),
        );
        axes.push(countdown);
        let first_wave = s.regular_wave(0);
        let capacity = s.mechanics.queue_capacity.unwrap_or(0);
        let mut queue_slots = Vec::new();
        queue_slots
            .try_reserve_exact(capacity)
            .map_err(|_| "queue_capacity is too large")?;
        queue_slots.extend((0..capacity).map(|i| first_wave.get(i).map(|unit| unit.id)));
        let mut field = Self {
            members: Vec::with_capacity(units.len()),
            ally_count: 0,
            axes: vec![0],
            ultimates: Vec::new(),
            queue_next: initial_count,
            queue_slots,
        };
        for unit in units.iter_mut() {
            let owner = unit.spec.rule_id;
            let Some(entry) = unit.entry else { continue };
            if unit.absent {
                continue;
            }
            field.register(owner, unit, &mut axes, &s.mechanics);
            field
                .ultimates
                .extend(Ultimate::for_unit(owner, entry, &unit.spec, &s.mechanics));
        }
        field.ultimates.sort_unstable();
        Ok((field, axes))
    }

    fn register(
        &mut self,
        actor: UnitId,
        unit: &mut CombatUnit<'_>,
        axes: &mut Vec<Axis>,
        rules: &Mechanics,
    ) {
        let axis = Axis::new(actor.into(), unit.spec.stats.speed, AxisKind::Normal(actor))
            .initially_dormant(rules.inactive_turns.contains(&unit.spec.rule_id));
        unit.axis = Some(self.append_axis(axes, axis));
        if unit.ally {
            self.members.insert(self.ally_count, actor);
            self.ally_count += 1;
        } else {
            self.members.push(actor);
        }
    }

    fn append_axis(&mut self, axes: &mut Vec<Axis>, axis: Axis) -> usize {
        let index = axes.len();
        self.axes.push(index);
        axes.push(axis);
        index
    }

    /// 友方在前，各阵营内部保持入场顺序。
    pub(in crate::engine) fn members(&self) -> &[UnitId] {
        &self.members
    }

    pub(in crate::engine) fn side(&self, ally: bool) -> &[UnitId] {
        let (allies, enemies) = self.members.split_at(self.ally_count);
        if ally {
            allies
        } else {
            enemies
        }
    }

    /// 调度顺序独立于阵营，首项始终为倒计时。
    pub(in crate::engine) fn axes(&self) -> &[usize] {
        &self.axes
    }

    pub(in crate::engine) fn ultimates(&self) -> &[Ultimate] {
        &self.ultimates
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    /// 当前仍有敌方单位或本波有限队列中的替补。
    pub(in crate::engine) fn enemies_present(&self) -> bool {
        let queued = self.rules().queue_capacity.is_some()
            && self.field.queue_next < self.input.regular_wave(0).len();
        queued || self.living_side(false).next().is_some()
    }

    pub(in crate::engine) fn queue_result(&self) -> Option<QueueResult> {
        Some(QueueResult {
            capacity: self.rules().queue_capacity?,
            active_slots: self
                .field
                .queue_slots
                .iter()
                .map(|i| {
                    i.filter(|&i| self.units[i].alive())
                        .map(|id| self.public_ids.unit(id))
                })
                .collect(),
            remaining_ids: self.input.regular_wave(0)[self.field.queue_next..]
                .iter()
                .map(|u| u.id)
                .collect(),
        })
    }

    /// 在入场效果前初始化敌人的行动距离。
    pub(in crate::engine) fn initialize_enemy_distance(
        &mut self,
        actor: UnitId,
    ) -> Result<(), String> {
        let ratios = &self.rules().enemy_spawn_delay_ratios;
        if ratios.is_empty()
            || (self.units[actor].spec.stats.speed == 0.
                && self.axes[self.primary(actor)].dormant())
        {
            return Ok(());
        }
        let choice = if ratios.len() == 1 {
            0
        } else {
            self.draw_enemy_spawn_delay(actor, ratios.len())?
        };
        let distance = DISTANCE * (1.0 + ratios[choice]);
        self.place_enemy_axis(actor, distance);
        trace!(self, "enemy_spawn_delay", actor, None, None, distance);
        Ok(())
    }

    /// 运行时变速或改变距离后，仍须能计算有限的等待时间。
    pub(in crate::engine) fn check_enemy_spawn_axis(
        &self,
        actor: UnitId,
        distance: f64,
        speed: f64,
    ) -> Result<(), String> {
        let unit = &self.units[actor];
        if unit.ally {
            return Ok(());
        }
        validate_enemy_wait(
            self.rules(),
            unit.spec.rule_id,
            unit.spec.stats,
            speed,
            distance,
        )
    }

    /// 新轴追加到调度顺序末尾，历史轴下标始终有效。
    pub(in crate::engine) fn append_axis(&mut self, axis: Axis) -> usize {
        self.field.append_axis(&mut self.axes, axis)
    }

    /// 先检查整组，再绑定现有实例。生命归属始终直接指向主体，防止重复扣血和循环。
    pub(in crate::engine) fn share_hp(
        &mut self,
        owner: UnitId,
        members: &[UnitId],
    ) -> Result<(), String> {
        let field = self.field.side(false);
        let main = &self.units[owner];
        if !main.alive() {
            return Ok(());
        }
        if !field.contains(&owner) || main.hp_owner().is_some() {
            return Err("shared HP requires an active enemy owner outside other groups".into());
        }
        for &id in members {
            let unit = &self.units[id];
            if id == owner || unit.hp_owner() == Some(owner) {
                continue;
            }
            if !field.contains(&id)
                || unit.hp_owner().is_some()
                || self.reserve_formation(unit.spec.rule_id).is_some()
                || self.rules().enemy_phases.contains_key(&unit.spec.rule_id)
                || field.iter().any(|i| self.units[*i].hp_owner() == Some(id))
            {
                return Err(format!("invalid shared HP member {}", unit.spec.rule_id));
            }
        }
        self.write_values(|write| {
            for &id in members {
                if id != owner {
                    write.state.units[id].balances.hp_binding = vitals::HpBinding::Shared(owner);
                }
            }
            write.changed_pool(owner);
            Ok(())
        })
    }

    /// 部位保存同一时点的读数，供原有生命表达式、选敌与战斗观测读取。
    pub(super) fn sync_shared_hp(&mut self, id: UnitId) {
        if self.units[id].ally {
            return;
        }
        let owner = &self.units[id];
        let hp = owner.hp;
        let max = owner.health.max_hp;
        let cap = owner.health.recoverable_hp_cap;
        for &member in self.field.side(false) {
            let u = &mut self.units[member];
            if u.hp_owner() == Some(id) {
                u.balances.hp = hp;
                u.hp_basis = max;
                u.balances.health.initial_max_hp = max;
                u.balances.health.max_hp = max;
                u.balances.health.recoverable_hp_cap = cap;
            }
        }
    }
    pub(in crate::engine) fn reserve_formation(&self, id: UnitId) -> Option<UnitId> {
        let rules = self.rules();
        if rules.detached_formations.is_empty() {
            return None;
        }
        let owner = *rules.enemy_reserves.get(&id)?;
        rules
            .detached_formations
            .get(&owner)?
            .members
            .contains(&id)
            .then_some(owner)
    }

    fn occupies_enemy_slot(&self, id: UnitId) -> bool {
        self.units[id].return_slot.is_none() && self.holds_enemy_instance(id)
    }
    fn holds_enemy_instance(&self, id: UnitId) -> bool {
        // 共生部位随主体等待死亡判定、转阶段或复活，部位自身的复活次数不保留空位。
        let id = self.hp_recipient(id);
        let u = &self.units[id];
        // Death 回调先于复活扣次，仍有次数的实例继续占位。
        u.alive() || u.pending_zero || u.revivals_left > 0 || self.pending_phases.contains(&id)
    }

    pub(in crate::engine) fn enemy_reserve(
        &self,
        actor: UnitId,
        capacity: usize,
        requested: Option<usize>,
    ) -> Result<Option<&'a Unit>, String> {
        let side = self.field.side(false);
        let owner = &self.units[actor];
        let rules = self.rules();
        let cap = rules.queue_capacity.map_or(capacity, |c| c.min(capacity));
        if owner.ally || !owner.alive() {
            return Ok(None);
        }
        let mut owned = self.input.waves[self.wave]
            .iter()
            .filter(|child| rules.enemy_reserves.get(&child.id) == Some(&owner.spec.rule_id));
        let vacant = |child: &&Unit| {
            let group = self.reserve_formation(child.id);
            (side.len() < cap || self.enemies_in_formation(group).take(cap).count() < cap)
                && !side
                    .iter()
                    .any(|i| self.rule_id(*i) == child.id && self.holds_enemy_instance(*i))
        };
        if let Some(index) = requested {
            let child = owned
                .nth(index)
                .ok_or_else(|| format!("unknown enemy reserve {index} for summoner {actor}"))?;
            Ok(Some(child).filter(vacant))
        } else {
            Ok(owned.find(vacant))
        }
    }

    fn enemies_in_formation(&self, group: Option<UnitId>) -> impl Iterator<Item = UnitId> + '_ {
        self.field.side(false).iter().copied().filter(move |&i| {
            self.reserve_formation(self.rule_id(i)) == group && self.occupies_enemy_slot(i)
        })
    }

    fn enemy_lineup(&self, group: Option<UnitId>) -> Vec<UnitId> {
        let mut lineup: Vec<_> = self.enemies_in_formation(group).collect();
        lineup.sort_by_key(|i| match self.units[*i].position {
            Some(BattlePosition::Line { slot, .. }) => slot,
            _ => usize::MAX,
        });
        lineup
    }
    fn place_enemies(&mut self, group: Option<UnitId>, lineup: Vec<UnitId>) {
        for (slot, &i) in lineup.iter().enumerate() {
            self.units[i].position = Some(enemy_position(slot));
        }
        if group.is_none() {
            let mut members = lineup.into_iter();
            self.field.queue_slots.fill_with(|| members.next());
        }
    }
    pub(in crate::engine) fn set_enemy_formation(
        &mut self,
        actor: UnitId,
        present: bool,
    ) -> Result<(), String> {
        let u = &self.units[actor];
        if u.ally || !u.alive() || !self.field.side(false).contains(&actor) {
            return Err("formation change requires a living enemy".into());
        }
        if present == u.return_slot.is_none() {
            return Ok(());
        }
        let group = self.reserve_formation(u.spec.rule_id);
        let mut lineup = self.enemy_lineup(group);
        if let Some(slot) = u.return_slot {
            if self
                .rules()
                .queue_capacity
                .is_some_and(|capacity| lineup.len() >= capacity)
            {
                return Err("enemy formation is full".into());
            }
            lineup.insert(slot.min(lineup.len()), actor);
            self.units[actor].return_slot = None;
        } else {
            let slot = lineup
                .iter()
                .position(|&i| i == actor)
                .ok_or("missing enemy position")?;
            lineup.remove(slot);
            let u = &mut self.units[actor];
            u.return_slot = Some(slot);
            u.position = Some(BattlePosition::Beyond);
        }
        self.place_enemies(group, lineup);
        Ok(())
    }
    pub(in crate::engine) fn summon_enemy(
        &mut self,
        actor: UnitId,
        requested: Option<usize>,
        position: EnemyPlacement,
        inherit: EnemyInheritance,
        delay: f64,
    ) -> Result<Option<UnitId>, String> {
        let Some(spec) = self.enemy_reserve(actor, usize::MAX, requested)? else {
            return Ok(None);
        };
        let distance = DISTANCE * delay;
        if !distance.is_finite() || delay < 0. {
            return Err("invalid summoned enemy distance".into());
        }
        self.check_enemy_spawn_axis(spec.id, distance, spec.stats.speed)?;
        let owner = &self.units[actor];
        let group = self.reserve_formation(spec.id);
        let mut lineup = self.enemy_lineup(group);
        let len = lineup.len();
        let rank = if group.is_some() {
            len / 2
        } else {
            lineup
                .iter()
                .position(|i| *i == actor)
                .or_else(|| owner.return_slot.map(|i| i.min(len)))
                .ok_or("summoner is off field")?
        };
        let nearer_start = rank < len / 2;
        let slot = match position {
            EnemyPlacement::First => 0,
            EnemyPlacement::NearestEnd if nearer_start => 0,
            EnemyPlacement::Last | EnemyPlacement::NearestEnd => len,
            EnemyPlacement::BeforeCaster => rank,
            EnemyPlacement::NearestAdjacent if nearer_start => rank,
            EnemyPlacement::AfterCaster | EnemyPlacement::NearestAdjacent => (rank + 1).min(len),
            EnemyPlacement::KeepOnEdge => {
                // 本体离阵时以返回位置为分界。独立阵列没有本体，从队首开始交替补到两端。
                let (left, right) = if group.is_some() {
                    (len.div_ceil(2), len / 2)
                } else {
                    (rank, len - rank - usize::from(owner.return_slot.is_none()))
                };
                if left <= right {
                    0
                } else {
                    len
                }
            }
            EnemyPlacement::Vacated => {
                let old = self
                    .event
                    .target
                    .filter(|&i| {
                        self.field.side(false).contains(&i)
                            && self.reserve_formation(self.rule_id(i)) == group
                            && !self.occupies_enemy_slot(i)
                    })
                    .ok_or("missing vacated enemy position")?;
                let Some(BattlePosition::Line { slot, .. }) = self.units[old].position else {
                    return Err("missing vacated enemy position".into());
                };
                lineup.partition_point(|i| matches!(self.units[*i].position, Some(BattlePosition::Line { slot: n,.. }) if n < slot))
            }
        };
        let rules = self.rules();
        let actions = self
            .phase_actions
            .as_ref()
            .and_then(|tables| tables.get(&(spec.id, 1)))
            .ok_or("missing initial enemy reserve actions")?;
        let mut unit =
            CombatUnit::with_actions(spec, false, enemy_position(slot), rules, actions.clone());
        if inherit.natural_weaknesses {
            if self.natural_weaknesses(actor).is_none() {
                return Err(format!("missing natural weaknesses for summoner {actor}"));
            }
            unit.natural_weakness_source = owner.natural_weakness_source;
        }
        if rules.shared_hp_reserves.contains(&spec.id) {
            unit.balances.hp_binding = vitals::HpBinding::Shared(self.hp_recipient(actor));
        } else if inherit.hp {
            unit.hp_basis = owner.health.max_hp;
            unit.balances.health.initial_max_hp = owner.health.max_hp;
            unit.balances.hp = owner.hp;
            unit.refresh_hp_limits()?;
        }
        unit.initialize_occupation(self.occupation)?;
        let id = self.enter_unit(unit);
        self.place_enemy_axis(id, distance);
        lineup.insert(slot, id);
        self.place_enemies(group, lineup);
        if let Some(pool) = self.units[id].hp_owner() {
            self.write_values(|write| {
                write.changed_pool(pool);
                Ok(())
            })?;
        }
        #[cfg(feature = "diagnostics")]
        self.record_enemy_entry(id);
        self.dispatch(BattleEvent::EnemyEntered, Some(id), None)?;
        Ok(Some(id))
    }
    /// 后续波次和队列补位沿用建场时为该敌人分配的实例。
    pub(in crate::engine) fn spawn_enemy(
        &mut self,
        spec: &'a Unit,
        slot: usize,
    ) -> Result<UnitId, String> {
        let id = spec.id;
        let unit = &mut self.units[id];
        unit.position = Some(enemy_position(slot));
        unit.initialize_occupation(self.occupation)?;
        self.activate(id);
        self.initialize_enemy_distance(id)?;
        #[cfg(feature = "diagnostics")]
        self.record_enemy_entry(id);
        Ok(id)
    }

    /// 记录完成布阵的运行时实例，先于入场监听器产生的效果。
    #[cfg(feature = "diagnostics")]
    pub(in crate::engine) fn record_enemy_entry(&mut self, id: UnitId) {
        if self.interval_trace {
            trace!(self, "enemy_enter", id, None);
        }
    }

    fn install_ultimates(&mut self, index: UnitId) {
        let entry = self.observed_actor_index(index);
        for ult in Ultimate::for_unit(index, entry, &self.units[index].spec, self.rules()) {
            let at = self.field.ultimates.partition_point(|other| other < &ult);
            self.field.ultimates.insert(at, ult);
        }
    }

    fn replace_enemy_actions(&mut self, index: UnitId, table: ActionTable<'a>) {
        self.pending.replace_actions(index);
        self.field.ultimates.retain(|op| op.actor != index);
        self.units[index].spec.actions = table;

        self.install_ultimates(index);
    }

    /// 动作结束后统一恢复同批归零的敌人，再依次通知阶段事件。
    pub(in crate::engine) fn settle_enemy_phases(&mut self) -> Result<(), String> {
        while !self.pending_phases.is_empty() {
            let batch = std::mem::take(&mut self.pending_phases);
            let rules = self.rules();
            let mut resets = Vec::new();
            let mut removals = Vec::new();

            for &index in &batch {
                let unit = &mut self.units[index];
                let id = unit.spec.rule_id;
                let phase = unit.phase;
                let next = rules
                    .enemy_phases
                    .get(&id)
                    .and_then(|phases| phases.get(phase as usize - 1))
                    .ok_or_else(|| {
                        format!("missing next enemy phase for {id:?} at phase {phase}")
                    })?;

                unit.phase = phase.checked_add(1).ok_or("enemy phase number overflow")?;
                unit.hp_basis = next.max_hp;
                unit.balances.health.initial_max_hp = next.max_hp;

                unit.balances.occupied_hp = self
                    .occupation
                    .filter(|rule| !rule.excluded.contains(&id))
                    .map_or(0., |rule| unit.retained_occupation(rule));

                if next.clear_modifiers {
                    if self.listeners.observes(ModifierMoment::Removed.event()) {
                        removals.extend(
                            unit.modifiers
                                .instances
                                .iter()
                                .filter(|m| !m.shared())
                                .map(|m| (index, m.state.id, m.state.source)),
                        );
                    }
                    unit.modifiers.book.instances.clear();
                    unit.modifiers.invalidate_speed(None);
                    unit.modifiers.invalidate_currency_wars();
                }

                unit.toughness_basis = next.toughness.or(unit.toughness_basis);
                unit.refresh_hp_limits()?;
                unit.balances.hp = unit.health.recoverable_hp_cap.min(unit.health.max_hp);

                unit.exo = Default::default();
                unit.secret_weakness = None;
                if let Some(maximum) = unit
                    .max_toughness
                    .or_else(|| rules.toughness.get(&id).copied())
                {
                    unit.toughness_bars = if maximum > 0. {
                        resets.push((index, unit.toughness_broken));
                        toughness_bars(rules, id)
                    } else {
                        0
                    };
                    unit.toughness = maximum;
                    unit.toughness_broken = maximum == 0.;
                }

                if let Some(table) = self
                    .phase_actions
                    .as_ref()
                    .and_then(|tables| tables.get(&(id, unit.phase as usize)))
                {
                    self.replace_enemy_actions(index, table.clone());
                }
            }

            self.write_values(|write| {
                for &id in &batch {
                    write.changed_pool(id);
                }
                Ok(())
            })?;
            // 同批单位及其生命池全部换阶段后，再绑定本批韧性通知。
            let resets: Vec<_> = resets
                .into_iter()
                .map(|(id, ended)| (self.unit_life(id), ended))
                .collect();
            for (owner, key, source) in removals {
                self.notify_modifier_removed(owner, key, source)?;
            }
            for (life, ended) in resets {
                let id = life.id();
                let current = |s: &Self| life.living(s) && !s.units[id].toughness_broken;
                if ended && current(self) {
                    self.dispatch(BattleEvent::BreakEnded, Some(id), None)?;
                }
                if current(self) {
                    self.notify_toughness_reset(id)?;
                }
            }

            for index in batch {
                trace!(
                    self,
                    "enemy_phase_changed",
                    index,
                    index,
                    None,
                    f64::from(self.units[index].phase)
                );
                self.dispatch_unit_change(
                    BattleEvent::EnemyPhaseChanged,
                    index,
                    index,
                    None,
                    EventResult::None,
                )?;
            }
        }
        Ok(())
    }

    /// 敌人、忆灵和临时形态首次入场使用预留位置，重召时追加独立实例。
    pub(in crate::engine) fn enter_unit(&mut self, mut unit: CombatUnit<'a>) -> UnitId {
        let first = unit.spec.rule_id;
        unit.bind_resource_modifiers(&self.modifier_index, self.rules());
        let index = if self.units[first].entry.is_some() {
            let id = UnitId(self.units.len());
            self.units.push(unit);
            self.listeners.bind_instance(first, id);
            id
        } else {
            self.units[first] = unit;
            first
        };
        self.activate(index);
        index
    }

    fn activate(&mut self, index: UnitId) {
        let rules = self.rules();
        let unit = &mut self.units[index];
        unit.enter(index, &mut self.public_order);
        self.field.register(index, unit, &mut self.axes, rules);
        self.install_ultimates(index);
    }

    pub(super) fn remove_memosprite(&mut self, actor: UnitId) -> Result<(), String> {
        // 退场实例仍会出现在观测和终局结果中，固定此刻来自主人的减伤。
        let stat = Attribute::DamageReduction;
        if let Some(InheritedValue::Live(source)) = self.units[actor].modifiers.inherited(stat) {
            let value = self.inheritance_snapshot(*source, stat)?;
            self.units[actor]
                .modifiers
                .book
                .freeze_inheritance(stat, value);
        }
        self.units[actor].balances.hp = 0.;
        self.remove_ally(actor)?;
        trace!(self, "memosprite_exit", actor, None);
        Ok(())
    }

    pub(in crate::engine) fn remove_ally(&mut self, actor: UnitId) -> Result<(), String> {
        self.clear_team_shields(actor);
        let unit = &mut self.units[actor];
        unit.position = None;
        self.field.members.retain(|&i| i != actor);
        self.field.ally_count -= 1;
        self.hp_inheritance.retain(|link| link.sprite != actor);
        self.pending.remove_actor(actor);
        self.field.ultimates.retain(|op| op.actor != actor);
        self.field.axes.retain(|&i| Some(i) != unit.axis);
        self.timeline.remove_departed_axes(self.field.axes());
        // 先离场，等失效镜像对历史面板的影响结清后，再停止跟踪该实例的速度。
        if unit.form_owner.is_none() {
            self.unbind_status_links(actor)?;
        }
        self.speed_targets.retain(|&i| i != actor);
        Ok(())
    }

    /// 在复活和亡语结算完成后更新索引，保持同刻行动和随机抽取的顺序。
    pub(in crate::engine) fn retire_enemies(&mut self) {
        let mut retired = false;
        for &id in self.field.side(false) {
            if !self.holds_enemy_instance(id) {
                self.units[id].position = None;
                self.listeners.retire_instance(id);
                retired = true;
            }
        }
        if !retired {
            return;
        }

        let present = |id: UnitId| {
            let unit = &self.units[id];
            unit.ally || unit.position.is_some()
        };
        self.field.members.retain(|&id| present(id));
        self.field.ultimates.retain(|op| present(op.actor));
        // 同刻就绪组也能直接参与调度。保留仍在场的休眠轴，清掉退场者的所有轴。
        let keep_axis = |&i: &usize| self.axes[i].owner().is_none_or(present);
        self.field.axes.retain(keep_axis);
        self.timeline.remove_departed_axes(self.field.axes());
    }

    /// 使用装载时固定的实例区间。前一个回调即使打倒后续敌人，也不能抹去其入场事实。
    pub(in crate::engine) fn notify_enemy_entries(&mut self, batch: &[Unit]) -> Result<(), String> {
        if self.listeners.observes(BattleEvent::EnemyEntered) {
            for unit in batch {
                self.dispatch(BattleEvent::EnemyEntered, Some(unit.id), None)?;
            }
        }
        Ok(())
    }

    /// 每次只补一批。补位事件可能再次击倒单位，调用方须先处理转阶段、亡语和全灭。
    pub(in crate::engine) fn refill_queue(&mut self) -> Result<bool, String> {
        // 死亡回调可在原位召唤，旧实例可能已从队列槽消失。先按在场名单清退。
        self.retire_enemies();
        if self.rules().queue_capacity.is_none() {
            return Ok(false);
        }
        let previous = self.field.queue_next;
        let queue = self.input.regular_wave(0);
        for slot in 0..self.field.queue_slots.len() {
            if self.field.queue_slots[slot].is_some_and(|i| self.occupies_enemy_slot(i)) {
                continue;
            }
            self.field.queue_slots[slot] = None;
            if self.field.queue_next == queue.len() {
                continue;
            }
            let spec = &queue[self.field.queue_next];
            let index = self.spawn_enemy(spec, slot)?;
            self.field.queue_slots[slot] = Some(index);
            self.field.queue_next += 1;
            trace!(self, "queue_spawn", index, None, None, slot as f64);
        }
        let reinforced = self.field.queue_next != previous;
        if reinforced {
            self.notify_enemy_entries(&queue[previous..self.field.queue_next])?;
            self.dispatch(BattleEvent::EnemyReinforced, None, None)?;
        }
        Ok(reinforced)
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    #[test]
    fn living_queries_follow_death_and_return_without_changing_eligibility() {
        let mut s = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let mut red = s.allies[0].clone();
        red.id = UnitId(1);
        s.waves[0][0].id = UnitId(2);
        s.allies.push(red);
        s.mechanics.ally_positions = vec![
            BattlePosition::Line {
                row: BattleRow::Front,
                slot: 0,
            },
            BattlePosition::Line {
                row: BattleRow::Back,
                slot: 0,
            },
        ];
        s.mechanics.roster_only.insert(1);
        let mut state = State::new(State::prepare(&s, StandardDamage).unwrap(), 1, false);
        for hp in [0., 1.] {
            state.units[0].balances.hp = hp;
            let expected = if hp > 0. { vec![UnitId(0)] } else { vec![] };
            assert_eq!(state.living_participants().collect::<Vec<_>>(), expected);
            assert_eq!(state.living_allies().collect::<Vec<_>>(), expected);
            assert_eq!(state.allies_present(), hp > 0.);
            assert!(s.is_participant(0));
            assert!(!s.is_participant(1));
        }
    }

    #[test]
    fn later_ally_joins_its_side_without_renumbering_existing_actors_or_axes() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let mut second = scene.allies[0].clone();
        second.id = UnitId(1);
        scene.allies.push(second);
        let mut guest = scene.allies[0].clone();
        guest.id = UnitId(4);
        scene.waves[0][0].id = UnitId(2);
        let mut later = scene.waves[0][0].clone();
        later.id = UnitId(3);
        scene.waves.push(vec![later]);
        scene.mechanics.memosprites.push(Memosprite {
            owner: UnitId(0),
            unit: guest.clone(),
            position: BattlePosition::Line {
                row: BattleRow::Front,
                slot: 2,
            },
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        let enemy = &scene.waves[1][0];
        let actor = state.enter_unit(CombatUnit::new(
            &guest,
            true,
            BattlePosition::Line {
                row: BattleRow::Front,
                slot: 2,
            },
            &scene.mechanics,
        ));
        assert_eq!(actor, UnitId(4));
        assert_eq!(
            state.field.members(),
            &[UnitId(0), UnitId(1), UnitId(4), UnitId(2)]
        );
        assert_eq!(state.field.side(true), &[UnitId(0), UnitId(1), UnitId(4)]);
        assert_eq!(state.field.side(false), &[UnitId(2)]);
        assert_eq!(state.field.axes(), &[0, 1, 2, 3, 4]);
        assert_eq!(state.primary(UnitId(2)), 3);
        assert_eq!(state.primary(actor), 4);
        assert_eq!(
            state
                .targets(UnitId(0), "check".into(), Target::AllEnemies)
                .unwrap()
                .collect::<Vec<_>>(),
            [UnitId(2)]
        );
        assert_eq!(
            state
                .targets(UnitId(2), "check".into(), Target::AllEnemies)
                .unwrap()
                .collect::<Vec<_>>(),
            [UnitId(0), UnitId(1), UnitId(4)]
        );

        for unit in [actor, UnitId(2)] {
            state
                .apply_effects(unit, "check".into(), &[Effect::ActImmediately])
                .unwrap();
        }
        assert_eq!(state.ready_slots().collect::<Vec<_>>(), [3, 4]);
        state.units[2].fixture_hp(0.);
        state.retire_enemies();
        assert_eq!(state.ready_slots().collect::<Vec<_>>(), [4]);
        assert_eq!(state.spawn_enemy(enemy, 0).unwrap(), UnitId(3));
        assert_eq!(
            state.field.members(),
            &[UnitId(0), UnitId(1), UnitId(4), UnitId(3)]
        );
        assert_eq!(state.field.side(false), &[UnitId(3)]);
        assert_eq!(state.field.axes(), &[0, 1, 2, 4, 5]);
        assert_eq!(state.primary(actor), 4);
        assert_eq!(state.units[2].position, None);
        assert_eq!(state.units[3].spec.rule_id, enemy.id);
        assert_eq!(state.observed_actor_index(UnitId(3)), 4);
        assert_eq!(state.runtime_actor_index(3), actor);
    }
}
