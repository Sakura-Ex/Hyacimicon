//! 状态簿和共享镜像完成写入后，统一结算速度、生命上限与继承。
use super::*;
use crate::engine::resolution_batch::BatchEntries;

impl CombatUnit<'_> {
    /// 占据与其他回复限制分别计算，取较低的可回复上限。
    pub(super) fn apply_occupation_cap(&mut self) {
        let cap = self.health.max_hp * (1. - self.occupied_hp);
        self.balances.health.recoverable_hp_cap = self.health.recoverable_hp_cap.min(cap);
        self.balances.hp = ValueChange::assign(
            self.hp,
            self.hp,
            Some(self.health.recoverable_hp_cap),
            ChangeReason::Capacity,
        )
        .after;
    }

    /// 总倍率作用于包含队伍转化的固定值区。计算转化来源总和时显式传入零。
    fn modified_max_hp(&self, converted: f64) -> Result<f64, String> {
        let base = self.hp_basis;
        let initial = self.health.initial_max_hp;
        let ratio = self.modifiers.delta(Property::MaxHpRatio)?;
        let flat = self.modifiers.delta(Property::MaxHpFlat)? + converted;
        // 自身百分比和可回复上限扣减始终以入场上限为基数。
        let mut maximum = if base == initial {
            initial * (1.0 + ratio) + flat
        } else {
            base + initial * ratio + flat
        };
        let base_ratio = self.modifiers.delta(Property::BaseHpRatio)?;
        if base_ratio != 0. {
            let white = self
                .base_hp
                .ok_or_else(|| format!("missing base_hp for {:?}", self.spec.rule_id))?;
            maximum += white * base_ratio;
        }
        maximum *= 1. + self.modifiers.delta(Property::MaxHpMultiplier)?;
        finite(maximum, "modified max HP")
    }

    /// 上限变化只截断超出部分，不产生耗血、治疗或死亡事件。
    pub(in crate::engine) fn refresh_hp_limits(&mut self) -> Result<(), String> {
        if !self.try_refresh_hp_limits(self.hp)? {
            return Err(self.invalid_max_hp());
        }
        Ok(())
    }

    fn invalid_max_hp(&self) -> String {
        format!("nonpositive modified max HP for {:?}", self.spec.rule_id)
    }

    /// 速度门槛待定时，暂时非正的上限保留上一次有效读数。最终上限必须为正。
    pub(super) fn try_refresh_hp_limits(&mut self, before: f64) -> Result<bool, String> {
        let maximum = self.modified_max_hp(self.converted_hp)?;
        if maximum <= 0.0 {
            return Ok(false);
        }
        self.refresh_toughness_limit()?;
        let initial = self.health.initial_max_hp;
        let reduction = self.modifiers.delta(Property::RecoverableHpReduction)?;
        self.balances.health.max_hp = maximum;
        self.balances.health.recoverable_hp_cap =
            finite(maximum - initial * reduction, "recoverable HP cap")?.max(1.0);
        self.balances.hp = before;
        self.apply_occupation_cap();
        Ok(true)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 保留已走距离，收集待校验的轴。返回是否跨过会改变生命上限的速度门槛。
    fn update_speeds(
        &mut self,
        hp: &mut Vec<UnitId>,
        changed_axes: &mut Vec<usize>,
    ) -> Result<bool, String> {
        let mut crossed = false;
        for summon in &mut self.summons {
            if summon.speed_links.is_empty() {
                continue;
            }
            let axis = &mut self.axes[summon.axis];
            let book = &self.units[axis.unit()].modifiers;
            let mut bonus = 0.;
            summon.speed_links.retain(|&(key, source)| {
                let Some(status) = book
                    .instances
                    .iter()
                    .find(|m| m.is_from(key, source) && m.link.is_none())
                else {
                    return false;
                };
                for &(property, value) in &status.values {
                    if property == Property::SummonSpeedAddedRatio {
                        bonus += value * f64::from(status.state.stacks);
                    }
                }
                true
            });
            let speed = summon.base_speed * (1. + bonus);
            if !has_finite_wait(DISTANCE, speed) {
                return Err(format!("invalid modified speed for summon {:?}", axis.id()));
            }
            axis.speed = speed;
        }
        for i in (0..self.speed_targets.len()).rev() {
            let actor = self.speed_targets[i];
            // 旧镜像已摘下，接收结果尚未确定。保留原轴和待更新标记。
            if self.pending_mirror(actor).is_some() {
                continue;
            }
            let unit = &self.units[actor];
            let book = &unit.modifiers;
            let elation_speed = self.tracks_elation_speed(actor);
            if !elation_speed && !book.needs_speed_update() {
                continue;
            }
            if !elation_speed
                && book.speed_dirty
                && book.inherited(Attribute::Speed).is_none()
                && !book.instances.iter().any(|m| m.definition.tracks_speed())
            {
                self.speed_targets.swap_remove(i);
            }
            let speed = self.total(actor, Attribute::Speed)?;
            let Some(axis) = unit.axis else {
                continue;
            };
            if self.axes[axis].dormant() && unit.spec.stats.speed == 0. {
                self.units[actor].modifiers.book.speed_dirty = false;
                continue;
            }
            if self.axes[axis].speed != speed {
                self.axes[axis].speed = speed;
                changed_axes.record_once(axis);
            }
            if self.units[actor].modifiers.book.update_speed_steps(speed) {
                hp.record_once(actor);
                crossed = true;
            }
        }
        Ok(crossed)
    }

    /// 同批的生命上限变化可能继续改变实时速度。排期只使用最终速度。
    fn validate_speeds(&self, changed_axes: &[usize]) -> Result<(), String> {
        for &index in changed_axes {
            let axis = &self.axes[index];
            let actor = axis.unit();
            self.check_enemy_spawn_axis(actor, axis.remaining(), axis.speed)?;
            if !has_finite_wait(DISTANCE, axis.speed) {
                return Err(format!(
                    "invalid modified speed for {:?}",
                    self.units[actor].spec.rule_id
                ));
            }
        }
        Ok(())
    }

    /// 在同一份写入后生命上试算。每轮先解开速度与上限的依赖，再同步采样所有峰值。
    /// 峰值变化可以反过来改变速度和上限，排期及非正上限只校验最终一轮。
    pub(super) fn resolve_limits(&mut self, mut hp: Vec<UnitId>) -> Result<(), String> {
        self.collect_cancelled_mirrors(&mut hp);
        let mut changed_axes = Vec::new();
        let mut peaks = commit::PeakSamples::default();
        let mut initial = Vec::new();
        loop {
            self.update_speeds(&mut hp, &mut changed_axes)?;
            let invalid = if hp.is_empty() {
                None
            } else {
                let live = self.speed_targets.iter().any(|&i| {
                    self.units[i].modifiers.needs_speed_update() || self.tracks_elation_speed(i)
                });
                if initial.is_empty() && (live || !self.attribute_peaks.is_empty()) {
                    initial.extend(self.units.iter().map(|unit| unit.hp));
                }
                self.resolve_hp_chain(&mut hp, &mut changed_axes, &initial, live)?
            };
            if !peaks.update(self)? {
                if let Some(actor) = invalid {
                    return Err(self.units[actor].invalid_max_hp());
                }
                return self.validate_speeds(&changed_axes);
            }
        }
    }

    /// 固定本轮峰值后，只有跨越速度门槛才会再次改变生命上限。
    fn resolve_hp_chain(
        &mut self,
        hp: &mut Vec<UnitId>,
        changed_axes: &mut Vec<usize>,
        initial: &[f64],
        live: bool,
    ) -> Result<Option<UnitId>, String> {
        let before = |id: UnitId, current: f64| initial.get(id.index()).copied().unwrap_or(current);
        let mut seen = Vec::new();
        loop {
            if self.modifier_index.has_team_hp_conversion {
                self.update_team_hp(hp)?;
            }
            let mut invalid = None;
            for &actor in hp.iter() {
                if self.pending_mirror(actor).is_some()
                    || self.hp_inheritance.iter().any(|link| link.sprite == actor)
                {
                    continue;
                }
                let unit = &mut self.units[actor];
                // 共享部位保留独立韧性，生命只由主体写入。部位自己的状态不能覆盖共享读数。
                if !matches!(unit.hp_binding, vitals::HpBinding::Independent) {
                    unit.refresh_toughness_limit()?;
                } else if unit.try_refresh_hp_limits(before(actor, unit.hp))? {
                    self.sync_shared_hp(actor);
                } else {
                    invalid.get_or_insert(actor);
                }
            }
            for link in &self.hp_inheritance {
                if self.pending_mirror(link.sprite).is_some() {
                    continue;
                }
                let value = before(link.sprite, self.units[link.sprite].hp);
                if !link.refresh(&mut self.units, value)? {
                    invalid.get_or_insert(link.sprite);
                }
            }
            if !live || !self.update_speeds(hp, changed_axes)? {
                return Ok(invalid);
            }
            // 不同峰值轮次可以有相同门槛组合，循环检测只比较当前这一轮。
            let ratios = self
                .speed_targets
                .iter()
                .map(|&i| self.units[i].modifiers.delta(Property::MaxHpRatio))
                .collect::<Result<Vec<_>, _>>()?;
            if seen.contains(&ratios) {
                return Err("cyclic conversion between speed and max HP".into());
            }
            seen.push(ratios);
        }
    }

    /// 先对全队未计入转化的生命上限求和，再将各自的转化量计入固定值区。
    fn update_team_hp(&mut self, hp: &mut Vec<UnitId>) -> Result<(), String> {
        let mut total = 0.;
        for (i, _) in self.input.participants() {
            total += self.units[i].modified_max_hp(0.)?;
        }
        for (i, _) in self.input.participants() {
            let unit = &mut self.units[i];
            let converted = total * unit.modifiers.delta(Property::TeamMaxHpConversion)?;
            if unit.converted_hp != converted {
                unit.converted_hp = converted;
                hp.record_once(UnitId(i));
            }
        }
        Ok(())
    }
}
