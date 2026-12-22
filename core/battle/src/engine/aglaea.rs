//! 仅处理场景已登记的阿格莱雅和她当前的衣匠实例。
use super::*;
use crate::characters::remembrance::aglaea::Aglaea;
use crate::currency_wars::characters::remembrance::aglaea::SwordDance;
use resources::ResourceOrigin::{FixedEffect, RegularEffect};

pub(crate) struct Weaving {
    pub(super) base: Aglaea,
    pub(super) dance: Option<SwordDance>,
    pair_hits: Vec<(usize, f64)>,
}

impl Weaving {
    /// 反序列化的场景可以绕过组装入口，建场时核对角色、衣匠和动作绑定。
    pub(super) fn prepare(scene: &Scenario) -> Result<Vec<Self>, String> {
        let m = &scene.mechanics;
        for unit in &scene.allies {
            if !m.aglaea.contains_key(&unit.id)
                && unit.actions.iter().any(|a| {
                    matches!(
                        a.id.as_str(),
                        AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC | AGLAEA_SKILL | AGLAEA_ULTIMATE
                    )
                })
            {
                return Err(format!("missing Aglaea build for {:?}", unit.id));
            }
        }
        for sprite in &m.memosprites {
            if sprite
                .unit
                .actions
                .iter()
                .any(|a| a.id == GARMENTMAKER_SKILL)
                && !m.aglaea.contains_key(&sprite.owner)
            {
                return Err(format!("missing Aglaea build for {:?}", sprite.owner));
            }
        }
        m.aglaea
            .iter()
            .map(|(id, &(build, stars))| {
                build.validate()?;
                let mut owners = scene.allies.iter().enumerate().filter(|(_, u)| u.id == *id);
                let (index, unit) = owners
                    .next()
                    .filter(|_| owners.next().is_none())
                    .ok_or_else(|| format!("Aglaea requires a unique owner {id:?}"))?;
                if id.is_empty()
                    || m.line_row(index) != Some(BattleRow::Front)
                    || unit.max_energy != 350.
                    || m.ultimate_resources.contains_key(id)
                    || (stars.is_some()
                        && m.currency_wars
                            .get(index)
                            .is_none_or(|p| p.eidolons != build.eidolons))
                {
                    return Err(format!("invalid Aglaea owner {id:?}"));
                }
                let expected = format!("{id}/garmentmaker");
                for source in [id, &expected] {
                    if !m.element_profiles.get(source).is_some_and(|p| {
                        p.damage_bonus
                            .get(&Element::Thunder)
                            .is_some_and(|v| v.is_finite())
                    }) {
                        return Err(format!("missing or invalid Thunder panel for {source:?}"));
                    }
                }
                let mut partners = m.memosprites.iter().filter(|s| s.owner == *id);
                let sprite = partners
                    .next()
                    .filter(|s| s.unit.id == expected && partners.next().is_none())
                    .ok_or_else(|| format!("missing or conflicting Garmentmaker {expected:?}"))?;
                let (hp_ratio, hp) = build.sprite_hp();
                if !sprite.dismiss_on_owner_death
                    || !m.automatic_allies.contains(&expected)
                    || !matches!(
                        sprite.position,
                        BattlePosition::Line {
                            row: BattleRow::Front,
                            ..
                        }
                    )
                    || sprite.unit.stats.max_hp != hp
                    || sprite.unit.initial_hp != hp
                    || sprite.unit.stats.attack != 0.
                    || sprite.unit.max_energy != 0.
                    || sprite.currency_wars.is_some() == m.currency_wars.is_empty()
                    || !m
                        .memosprite_inheritance
                        .get(&expected)
                        .is_some_and(|rules| {
                            [
                                (InheritedStat::MaxHp, hp_ratio),
                                (InheritedStat::Attack, 1.),
                            ]
                            .iter()
                            .all(|&(stat, ratio)| {
                                rules.iter().any(|r| {
                                    r.stat == stat
                                        && r.mode == InheritanceMode::Dynamic
                                        && r.ratio == ratio
                                })
                            })
                        })
                {
                    return Err(format!("invalid Garmentmaker template {expected:?}"));
                }
                let required = [
                    (AGLAEA_BASIC, ActionKind::Basic),
                    (AGLAEA_SKILL, ActionKind::Skill),
                    (AGLAEA_ENHANCED_BASIC, ActionKind::Basic),
                    (AGLAEA_ULTIMATE, ActionKind::Ultimate),
                ];
                if unit.actions.len() != required.len()
                    || required.iter().any(|&(id, kind)| {
                        !unit.actions.iter().any(|a| a.id == id && a.kind == kind)
                    })
                    || !matches!(sprite.unit.actions.as_slice(), [a]
                        if a.id == GARMENTMAKER_SKILL && a.kind == ActionKind::Skill)
                {
                    return Err(format!(
                        "Aglaea or Garmentmaker actions disagree with build for {id:?}"
                    ));
                }
                Ok(Self {
                    base: Aglaea::new(index, build),
                    dance: stars.map(SwordDance::new).transpose()?,
                    pair_hits: Vec::new(),
                })
            })
            .collect()
    }

    pub(super) fn before(&mut self, actor: Option<usize>, ally: bool) {
        self.base.before_action(actor);
        if let Some(dance) = &mut self.dance {
            let own = actor == Some(self.base.owner);
            dance.before_action(self.base.supreme(), own, ally && actor.is_some() && !own);
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    // 在复用或移交变量表之后投影，避免策略字段反向进入效果表达式。
    pub(super) fn weaving_snapshot(&self, units: &mut [UnitResult]) {
        if self.weaving.is_empty() {
            return;
        }
        for (visible, out) in units.iter_mut().enumerate() {
            let i = self.runtime_actor_index(visible);
            let values = &mut out.dynamic_values;
            if !out.ally {
                let marked = out.alive
                    && self
                        .weaving
                        .iter()
                        .any(|w| w.base.mark == Some(i) && self.units[w.base.owner].alive());
                values.insert(AGLAEA_THREAD.into(), f64::from(u8::from(marked)));
                continue;
            }
            if let Some(w) = self.weaving.iter().find(|w| w.base.member(i)) {
                values.insert(AGLAEA_SPEED_STACKS.into(), f64::from(w.base.speed_stacks));
                if w.base.owner == i {
                    if let Some(d) = &w.dance {
                        values.insert(AGLAEA_EDGE.into(), f64::from(d.edge()));
                        values.insert(AGLAEA_LAYERS.into(), f64::from(d.layers()));
                    }
                }
            }
        }
    }
    pub(super) fn weaving_open(&mut self) -> Result<(), String> {
        for index in 0..self.weaving.len() {
            let owner = self.weaving[index].base.owner;
            let unit = &self.units[owner];
            if !unit.alive() {
                continue;
            }
            let base = &self.weaving[index].base;
            let energy = base.opening_energy(unit.energy, unit.spec.max_energy);
            let technique = base.technique();
            if energy > 0. {
                self.change_energy(owner, owner, "aglaea.trace", energy, FixedEffect)?;
            }
            if let Some((energy, attack)) = technique {
                let id = format!("{}/garmentmaker", self.units[owner].spec.id);
                self.summon_memosprite(owner, &id)?;
                let name = "aglaea.technique";
                self.change_energy(owner, owner, name, energy, RegularEffect)?;
                self.apply_effects(owner, name, &[attack])?;
                let mark = self
                    .targets(owner, name, Target::EnemyRandomUniform)?
                    .next();
                self.weaving[index].base.mark = mark;
            }
        }
        Ok(())
    }
    pub(super) fn weaving_target(&self, actor: usize, action: &Action) -> Option<usize> {
        self.weaving
            .iter()
            .find_map(|w| w.base.preferred_target(actor, &action.id))
            .filter(|&i| self.is_primary_enemy(actor, i))
    }

    pub(super) fn weaving_auto(&self, actor: usize, action: &Action) -> bool {
        self.weaving.iter().all(|w| {
            w.base.auto(actor, &action.id, |i| {
                let u = &self.units[i];
                (u.hp, u.health.max_hp)
            })
        })
    }
    pub(super) fn character_sprite_enter(&mut self, owner: usize, actor: usize) {
        if self.weaving.is_empty() {
            return;
        }
        let speed = self.axes[self.primary(owner)].speed;
        let Some(w) = self.weaving.iter_mut().find(|w| w.base.owner == owner) else {
            return;
        };
        self.units[actor].unmodified_speed = w.base.enter(actor, speed);
        let axis = self.primary(actor);
        self.axes[axis].remaining = 0.;
        self.units[actor].modifiers.speed_dirty = true;
    }
    pub(super) fn character_sprite_exit(&mut self, actor: usize) -> Result<(), String> {
        let Some(w) = self
            .weaving
            .iter_mut()
            .find(|w| w.base.sprite == Some(actor))
        else {
            return Ok(());
        };
        let owner = w.base.owner;
        let energy = w.base.exit();
        self.prepare_speed(owner, false)?;
        self.sync_speeds()?;
        if self.units[owner].alive() {
            self.change_energy(actor, owner, "garmentmaker.exit", energy, RegularEffect)?;
        }
        Ok(())
    }
    pub(super) fn weaving_immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.weaving.iter().any(|w| w.base.immune(actor, kind))
    }

    pub(super) fn weaving_cast(&mut self, actor: usize, a: &Action) -> Result<(), String> {
        let Some((index, ratio)) = self
            .weaving
            .iter()
            .enumerate()
            .find_map(|(i, w)| w.base.heal_ratio(actor, &a.id).map(|ratio| (i, ratio)))
        else {
            return Ok(());
        };
        let existing = self.weaving[index].base.sprite;
        if let Some(i) = existing {
            let saved = self.bound_target.replace(i);
            let result = self.apply_effects(
                actor,
                &a.id,
                &[Effect::DynamicHeal {
                    amount: crate::expression::Expression::Constant {
                        value: ratio * self.units[i].health.max_hp,
                    },
                    target: Target::AbilityTarget,
                }],
            );
            self.bound_target = saved;
            result?;
        } else {
            let id = format!("{}/garmentmaker", self.units[actor].spec.id);
            self.summon_memosprite(actor, &id)?;
        }
        let base = &mut self.weaving[index].base;
        let advance = base.after_cast(&a.id, existing.is_none(), self.timeline.now);
        if base.supreme() {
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
    pub(super) fn weaving_attribute(&self, i: usize, stat: Attribute) -> f64 {
        self.weaving
            .iter()
            .map(|w| {
                let owner = &self.units[w.base.owner];
                w.base.attribute(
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
            for w in &mut self.weaving {
                w.base.mark_on_attack(actor, action, self.bound_target);
            }
        }
    }

    pub(super) fn character_attack_end(
        &mut self,
        actor: usize,
        action: &str,
    ) -> Result<(), String> {
        if self.event_depth != 0 {
            return Ok(());
        }
        let Some((index, outcome)) = self.weaving.iter().enumerate().find_map(|(i, w)| {
            w.base
                .after_attack(actor, action, &self.attack.targets)
                .map(|outcome| (i, outcome))
        }) else {
            return Ok(());
        };
        let owner = self.weaving[index].base.owner;
        if outcome.energy > 0. {
            self.change_energy(actor, owner, action, outcome.energy, RegularEffect)?;
        }
        if let Some(target) = outcome.thread.filter(|&i| self.units[i].alive()) {
            let saved = self.bound_target.replace(target);
            let result = self.apply_effects(owner, action, &[self.weaving[index].base.thread()]);
            self.bound_target = saved;
            result?;
        }
        if outcome.stack {
            if let Some(sprite) = self.weaving[index].base.sprite {
                self.weaving[index].base.stack();
                self.prepare_speed(sprite, false)?;
                self.prepare_speed(owner, false)?;
                self.sync_speeds()?;
            }
        }
        Ok(())
    }
    // 同一次命中只定位一次，结算后用返回的下标累计实际伤害。
    pub(super) fn character_hit_bonus(
        &self,
        actor: usize,
        action: &str,
        bonus: &mut f64,
    ) -> Option<usize> {
        for (index, w) in self.weaving.iter().enumerate() {
            if let Some(extra) = w
                .base
                .pair_bonus(actor, action, || self.axes[self.primary(actor)].speed)
            {
                *bonus += extra + w.dance.as_ref().map_or(0., SwordDance::pair_bonus);
                return w.dance.map(|_| index);
            }
        }
        None
    }

    pub(super) fn character_record_hit(&mut self, index: usize, target: usize, amount: f64) {
        let hits = &mut self.weaving[index].pair_hits;
        if let Some((_, sum)) = hits.iter_mut().find(|(i, _)| *i == target) {
            *sum += amount;
        } else {
            hits.push((target, amount));
        }
    }
    pub(super) fn weaving_end(
        &mut self,
        actor: usize,
        a: &Action,
        unit_action: bool,
    ) -> Result<(), String> {
        for index in 0..self.weaving.len() {
            let w = &self.weaving[index];
            let owner = w.base.owner;
            if unit_action {
                if let Some(energy) = w.base.sprite_energy(actor, &a.id) {
                    self.change_energy(actor, owner, &a.id, energy, RegularEffect)?;
                }
            }
            if self.units[owner]
                .dynamic_values
                .remove("cyrene.weave")
                .is_some()
            {
                self.weaving[index].base.maximize_stacks();
                if let Some(sprite) = self.weaving[index].base.sprite {
                    self.prepare_speed(sprite, false)?;
                }
                self.prepare_speed(owner, false)?;
                self.sync_speeds()?;
            }
            let Some(mut dance) = self.weaving[index].dance else {
                continue;
            };
            if unit_action && owner == actor {
                if a.id == AGLAEA_ULTIMATE {
                    dance.after_ultimate();
                }
                if a.id == AGLAEA_ENHANCED_BASIC && !self.weaving[index].pair_hits.is_empty() {
                    let hits = std::mem::take(&mut self.weaving[index].pair_hits);
                    let saved = self.damage_attack_type.replace(AttackType::TrueDamage);
                    for (target, total) in hits {
                        let amount = dance.true_damage(total);
                        if amount <= 0. {
                            continue;
                        }
                        for _ in 0..dance.layers() {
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
                    self.damage_attack_type = saved;
                    dance.finish_pair();
                }
            }
            dance.after_action();
            self.weaving[index].dance = Some(dance);
        }
        Ok(())
    }
    /// 暂离期间的绝对时间不计入队友的角色倒计时。
    pub(super) fn resume_character_countdowns(&mut self, elapsed: f64) {
        for w in &mut self.weaving {
            if self.units[w.base.owner].absent {
                if let Some(end) = &mut w.base.deadline {
                    *end += elapsed;
                }
            }
        }
    }

    pub(super) fn character_wait(&self, delta: f64) -> Option<f64> {
        self.weaving
            .iter()
            .filter(|w| !self.units[w.base.owner].absent)
            .filter_map(|w| w.base.deadline)
            .map(|end| (end - self.timeline.now).max(0.))
            .filter(|&wait| wait <= delta)
            .min_by(f64::total_cmp)
    }
    pub(super) fn expire_characters(&mut self) -> Result<(), String> {
        for index in 0..self.weaving.len() {
            let w = &self.weaving[index];
            if !self.units[w.base.owner].absent
                && w.base.deadline.is_some_and(|end| end <= self.timeline.now)
            {
                if let Some(sprite) = w.base.sprite {
                    self.dismiss_memosprite(w.base.owner, self.units[sprite].spec.id)?;
                }
            }
        }
        Ok(())
    }
}
