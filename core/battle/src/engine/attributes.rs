//! 战斗属性沿当前生效的状态读取。只在匹配的动态贡献上追溯来源。
use super::*;
use crate::expression::Expression;

struct Path<'a> {
    key: (usize, Attribute, Read),
    parent: Option<&'a Path<'a>>,
}

impl<F: DamageFormula> State<'_, F> {
    /// 施加时把增幅换算成持有者的每层速度，后续读取不再查找基础速度。
    pub(super) fn prepare_speed(
        &mut self,
        recipient: usize,
        contributions: &mut [(Property, f64)],
    ) -> Result<(), String> {
        let unit = &mut self.units[recipient];
        for (property, value) in contributions {
            if *property == Property::SpeedAddedRatio {
                let base = self
                    .input
                    .mechanics
                    .base_speed
                    .get(unit.spec.id)
                    .ok_or_else(|| format!("missing base_speed for {:?}", unit.spec.id))?;
                *value = finite(*value * base, "speed bonus")?;
                *property = Property::Bonus(Attribute::Speed);
            }
        }
        unit.modifiers.speed_dirty = true;
        if !self.speed_targets.contains(&recipient) {
            self.speed_targets.push(recipient);
        }
        Ok(())
    }

    /// 保留已走距离。跨单位实时转化可能依赖另一名角色的状态。
    pub(super) fn sync_speeds(&mut self) -> Result<(), String> {
        for i in (0..self.speed_targets.len()).rev() {
            let actor = self.speed_targets[i];
            let book = &self.units[actor].modifiers;
            if !book.needs_speed_update() {
                continue;
            }
            if book.speed_dirty && !book.instances.iter().any(|m| m.definition.tracks_speed()) {
                self.speed_targets.swap_remove(i);
            }
            let speed = self.total(actor, Attribute::Speed)?;
            let Some(axis) = self.units[actor].axis else {
                continue;
            };
            self.check_enemy_spawn_axis(actor, self.axes[axis].remaining, speed)?;
            if !speed.is_finite() || speed <= 0.0 || !(DISTANCE / speed).is_finite() {
                return Err(format!(
                    "invalid modified speed for {:?}",
                    self.units[actor].spec.id
                ));
            }
            self.axes[axis].speed = speed;
            self.units[actor].modifiers.update_speed_steps(speed);
        }
        Ok(())
    }

    pub(super) fn total(&self, actor: usize, stat: Attribute) -> Result<f64, String> {
        self.attribute(actor, stat, Read::Total, None)
    }

    pub(super) fn evaluate(&self, owner: usize, value: &Expression) -> Result<f64, String> {
        self.formula(owner, value, None)
    }

    fn formula(
        &self,
        owner: usize,
        value: &Expression,
        path: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        value.evaluate_in(
            &|key| self.units[owner].dynamic_values.get(key).copied(),
            &|scope, key| self.dynamic_scopes.get(owner, scope, key),
            &|stat, read| self.attribute(owner, stat, read, path),
            Some(self.units[owner].health),
            &|field| self.event.value(field),
        )
    }

    fn attribute(
        &self,
        actor: usize,
        stat: Attribute,
        read: Read,
        parent: Option<&Path<'_>>,
    ) -> Result<f64, String> {
        let unit = &self.units[actor];
        let stats = unit.spec.stats;
        let base = match stat {
            Attribute::Speed => unit.unmodified_speed,
            Attribute::Attack => stats.attack,
            Attribute::Defense => stats.defense,
            Attribute::CritRate => stats.crit_rate,
            Attribute::CritDamage => stats.crit_damage,
            Attribute::DamageBonus => stats.damage_bonus,
            Attribute::HealingBonus => stats.healing_bonus,
            Attribute::EnergyRegenRate => 1.0,
            Attribute::BreakEffect => 0.0,
        };
        if !unit.modifiers.touches(stat) {
            return Ok(base);
        }
        let key = (actor, stat, read);
        let mut ancestor = parent;
        let mut depth = 0;
        while let Some(step) = ancestor {
            if step.key == key {
                return Err(format!(
                    "cyclic attribute conversion on {} {stat:?}",
                    unit.spec.id
                ));
            }
            depth += 1;
            if depth > 32 {
                return Err("attribute conversion chain exceeds 32 links".into());
            }
            ancestor = step.parent;
        }
        let path = Path { key, parent };
        // 继承计入忆灵基本区。主人按总值读取，共用转化路径以检测反向依赖。
        let mut delta = match unit.modifiers.inherited(stat) {
            Some(InheritedValue::Snapshot(value)) => *value,
            Some(InheritedValue::Dynamic { owner, ratio }) => {
                self.attribute(*owner, stat, Read::Total, Some(&path))? * ratio
            }
            None => 0.0,
        };
        let mut defense_ratio = 0.0;
        for instance in &unit.modifiers.instances {
            let stacks = f64::from(instance.state.stacks);
            for &(property, value) in &instance.values {
                if property.attribute() == Some(stat)
                    && !matches!(property, Property::Snapshot {layer, ..} if !layer.included(read))
                {
                    if property == Property::DefenseAddedRatio {
                        defense_ratio += value * stacks;
                    } else {
                        delta += value * stacks;
                    }
                }
            }
            // 只有实时转化不进入施加时的快照列表。
            if instance.values.len() == instance.definition.properties.len() {
                continue;
            }
            for change in &instance.definition.properties {
                if let Property::Conversion { target, layer } = change.property {
                    if stat == target && layer.included(read) {
                        delta += self.formula(instance.source_index, &change.value, Some(&path))?
                            * stacks;
                    }
                }
            }
        }
        if stat == Attribute::Defense {
            return self.modified_defense(actor, base + delta, defense_ratio);
        }
        finite(base + delta, "modified attribute")
    }
}
