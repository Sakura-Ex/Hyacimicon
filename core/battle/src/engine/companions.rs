//! 主人与忆灵的行动、命中、进退场和倒计时。具体数值和施放条件由组装的规则提供。
use super::*;
use resources::ResourceOrigin::{FixedEffect, RegularEffect};

impl<F: DamageFormula> State<'_, F> {
    // 在复用或移交变量表之后投影，避免策略字段反向进入效果表达式。
    pub(super) fn companion_snapshot(&self, units: &mut [UnitResult]) {
        if self.companions.is_empty() {
            return;
        }
        for (visible, out) in units.iter_mut().enumerate() {
            let i = self.runtime_actor_index(visible);
            Companion::project(&self.companions, i, |owner| self.units[owner].alive(), out);
        }
    }

    pub(super) fn companion_open(&mut self) -> Result<(), String> {
        for index in 0..self.companions.len() {
            let owner = self.companions[index].owner();
            let unit = &self.units[owner];
            if !unit.alive() {
                continue;
            }
            let link = &self.companions[index];
            let (source, energy) = link.opening_energy(unit.energy, unit.spec.max_energy);
            let technique = link.technique();
            if energy > 0. {
                self.change_energy(owner, owner, source, energy, FixedEffect)?;
            }
            if let Some((name, energy, attack, target)) = technique {
                let id = self.companions[index].sprite_id();
                self.summon_memosprite(owner, id)?;
                self.change_energy(owner, owner, name, energy, RegularEffect)?;
                self.apply_effects(owner, name, &[attack])?;
                let mark = self.targets(owner, name, target)?.next();
                self.companions[index].mark_after_technique(mark);
            }
        }
        Ok(())
    }
    pub(super) fn companion_target(&self, actor: usize, action: &Action) -> Option<usize> {
        self.companions
            .iter()
            .find_map(|w| w.preferred_target(actor, &action.id))
            .filter(|&i| self.is_primary_enemy(actor, i))
    }

    pub(super) fn companion_auto(&self, actor: usize, action: &Action) -> bool {
        self.companions.iter().all(|w| {
            w.auto(actor, &action.id, |i| {
                let u = &self.units[i];
                (u.hp, u.health.max_hp)
            })
        })
    }
    pub(super) fn character_sprite_enter(&mut self, owner: usize, actor: usize) {
        if self.companions.is_empty() {
            return;
        }
        let speed = self.axes[self.primary(owner)].speed;
        let Some(w) = self.companions.iter_mut().find(|w| w.owner() == owner) else {
            return;
        };
        self.units[actor].unmodified_speed = w.enter(actor, speed);
        let axis = self.primary(actor);
        self.axes[axis].remaining = 0.;
        self.units[actor].modifiers.speed_dirty = true;
    }
    pub(super) fn character_sprite_exit(&mut self, actor: usize) -> Result<(), String> {
        let Some(w) = self
            .companions
            .iter_mut()
            .find(|w| w.sprite() == Some(actor))
        else {
            return Ok(());
        };
        let owner = w.owner();
        let (name, energy) = w.exit();
        self.prepare_speed(owner, false)?;
        self.sync_speeds()?;
        if self.units[owner].alive() {
            self.change_energy(actor, owner, name, energy, RegularEffect)?;
        }
        Ok(())
    }
    pub(super) fn companion_immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.companions.iter().any(|w| w.immune(actor, kind))
    }

    pub(super) fn companion_cast(&mut self, actor: usize, a: &Action) -> Result<(), String> {
        let Some((index, ratio)) = self
            .companions
            .iter()
            .enumerate()
            .find_map(|(i, w)| w.heal_ratio(actor, &a.id).map(|ratio| (i, ratio)))
        else {
            return Ok(());
        };
        let existing = self.companions[index].sprite();
        if let Some(i) = existing {
            let saved = self.bound_target.replace(i);
            let heal = self.companions[index].heal(ratio, self.units[i].health.max_hp);
            let result = self.apply_effects(actor, &a.id, &[heal]);
            self.bound_target = saved;
            result?;
        } else {
            let id = self.companions[index].sprite_id();
            self.summon_memosprite(actor, id)?;
        }
        let (advance, refresh_speed) =
            self.companions[index].after_cast(&a.id, existing.is_none(), self.timeline.now);
        if refresh_speed {
            self.prepare_speed(actor, false)?;
            self.sync_speeds()?;
        }
        if advance {
            let axis = self.primary(actor);
            if self.turn.map(state::NaturalTurn::axis) == Some(axis) {
                self.axes[axis].next_shift = DISTANCE;
            } else {
                self.axes[axis].remaining = 0.;
            }
        }
        Ok(())
    }
    pub(super) fn companion_attribute(&self, i: usize, stat: Attribute) -> f64 {
        self.companions
            .iter()
            .map(|w| {
                let owner = &self.units[w.owner()];
                w.attribute(
                    i,
                    stat,
                    owner.alive(),
                    || {
                        self.input
                            .mechanics
                            .base_speed
                            .get(owner.spec.id)
                            .copied()
                            .unwrap_or(owner.spec.stats.speed)
                    },
                    |actor| self.axes[self.primary(actor)].speed,
                )
            })
            .sum()
    }
    pub(super) fn character_attack_start(&mut self, actor: usize, action: &str) {
        if self.event_depth == 0 {
            for w in &mut self.companions {
                w.mark_on_attack(actor, action, self.bound_target);
            }
        }
    }

    pub(super) fn character_attack_group_end(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        if self.event_depth != 0 {
            return Ok(());
        }
        let Some((index, outcome)) = self.companions.iter().enumerate().find_map(|(i, w)| {
            w.after_attack_group(actor, action, &self.attack.targets)
                .map(|outcome| (i, outcome))
        }) else {
            return Ok(());
        };
        let owner = self.companions[index].owner();
        if outcome.energy > 0. {
            self.change_energy(actor, owner, action, outcome.energy, RegularEffect)?;
        }
        if let Some(target) = outcome.extra_target.filter(|&i| self.units[i].alive()) {
            let saved = self.bound_target.replace(target);
            let result = self.apply_effects(owner, action, &[self.companions[index].follow_up()]);
            self.bound_target = saved;
            result?;
        }
        if let Some(sprite) = self.companions[index].stack_after_group(&outcome) {
            self.prepare_speed(sprite, false)?;
            self.prepare_speed(owner, false)?;
            self.sync_speeds()?;
        }
        Ok(())
    }
    /// 命中前按当前速度和剑舞强化计算增伤，只有装了剑舞才需要记录本次结果。
    pub(super) fn character_before_hit(
        &self,
        actor: usize,
        action: &str,
        bonus: &mut f64,
    ) -> Option<usize> {
        for (index, w) in self.companions.iter().enumerate() {
            if let Some((extra, record)) =
                w.before_hit(actor, action, || self.axes[self.primary(actor)].speed)
            {
                *bonus += extra;
                return record.then_some(index);
            }
        }
        None
    }

    pub(super) fn character_record_hit(&mut self, index: usize, target: usize, amount: f64) {
        self.companions[index].record_hit(target, amount);
    }

    // 只有当前忆灵施加给主目标的状态才能消费本次标记。
    fn companion_blessing(
        &self,
        index: usize,
        actor: usize,
        action: &Action,
    ) -> Option<&'static str> {
        let link = &self.companions[index];
        let owner = link.owner();
        if self.bound_target != Some(owner) {
            return None;
        }
        let source = self.memosprite_owner(actor)?;
        if self.owned_memosprite(source) != Some(actor) {
            return None;
        }
        let recipient = &self.units[owner];
        let form = self
            .input
            .mechanics
            .resource_forms
            .get(self.units[source].spec.id);
        link.accepts_blessing(
            action,
            form,
            |key| recipient.dynamic_values.get(key) == Some(&1.),
            |name| {
                self.modifier_index.resolve(name).is_some_and(|key| {
                    recipient
                        .modifiers
                        .instances
                        .iter()
                        .any(|m| m.link.is_none() && m.source_index == actor && m.state.id == key)
                })
            },
        )
    }

    pub(super) fn companion_end(
        &mut self,
        actor: usize,
        a: &Action,
        unit_action: bool,
    ) -> Result<(), String> {
        for index in 0..self.companions.len() {
            let w = &self.companions[index];
            let owner = w.owner();
            if unit_action {
                if let Some(energy) = w.sprite_energy(actor, &a.id) {
                    self.change_energy(actor, owner, &a.id, energy, RegularEffect)?;
                }
                if let Some(marker) = self.companion_blessing(index, actor, a) {
                    self.units[owner].dynamic_values.remove(marker);
                    self.companions[index].apply_blessing();
                    if let Some(sprite) = self.companions[index].sprite() {
                        self.prepare_speed(sprite, false)?;
                    }
                    self.prepare_speed(owner, false)?;
                    self.sync_speeds()?;
                }
            }
            if unit_action && owner == actor {
                if let Some((layers, hits)) = self.companions[index].true_damage(&a.id) {
                    let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
                    let result = (|| -> Result<(), String> {
                        for (target, amount) in hits {
                            if amount <= 0. {
                                continue;
                            }
                            for _ in 0..layers {
                                if !self.units[target].alive() {
                                    break;
                                }
                                self.resolve_hit(
                                    actor.into(),
                                    target,
                                    &a.id,
                                    DamageResult::plain(amount),
                                )?;
                            }
                        }
                        Ok(())
                    })();
                    self.damage_attack_type = saved;
                    result?;
                    self.companions[index].finish_hits();
                }
            }
            self.companions[index].after_action();
        }
        Ok(())
    }
    /// 暂离期间的绝对时间不计入队友的角色倒计时。
    pub(super) fn resume_character_countdowns(&mut self, elapsed: f64) {
        for w in &mut self.companions {
            if self.units[w.owner()].absent {
                w.resume_countdown(elapsed);
            }
        }
    }

    pub(super) fn character_wait(&self, delta: f64) -> Option<f64> {
        self.companions
            .iter()
            .filter(|w| !self.units[w.owner()].absent)
            .filter_map(|w| w.countdown(self.timeline.now))
            .map(|(wait, _)| wait)
            .filter(|&wait| wait <= delta)
            .min_by(f64::total_cmp)
    }
    pub(super) fn expire_characters(&mut self) -> Result<(), String> {
        for index in 0..self.companions.len() {
            let w = &self.companions[index];
            let owner = w.owner();
            if !self.units[owner].absent {
                if let Some(sprite) = w.expired_sprite(self.timeline.now) {
                    self.dismiss_memosprite(owner, self.units[sprite].spec.id)?;
                }
            }
        }
        Ok(())
    }
}
