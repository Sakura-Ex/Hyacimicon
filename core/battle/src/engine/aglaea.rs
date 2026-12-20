//! 仅处理场景已登记的阿格莱雅和她当前的衣匠实例。
use super::*;
use crate::currency_wars::characters::remembrance::aglaea::SwordDance;
use resources::ResourceOrigin::{FixedEffect, RegularEffect};

pub(crate) struct Weaving {
    pub owner: usize,
    pub sprite: Option<usize>,
    build: AglaeaBuild,
    pub dance: Option<SwordDance>,
    pub deadline: Option<f64>,
    pub mark: Option<usize>,
    pub speed_stacks: u8,
    pub pierce: u8,
    pub pair_hits: Vec<(usize, f64)>,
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
                Self::new(index, build, stars)
            })
            .collect()
    }
    pub fn new(owner: usize, build: AglaeaBuild, stars: Option<u8>) -> Result<Self, String> {
        Ok(Self {
            owner,
            sprite: None,
            build,
            dance: stars.map(SwordDance::new).transpose()?,
            deadline: None,
            mark: None,
            speed_stacks: 0,
            pierce: 0,
            pair_hits: Vec::new(),
        })
    }
    pub fn supreme(&self) -> bool {
        self.deadline.is_some()
    }
    pub fn member(&self, i: usize) -> bool {
        self.owner == i || self.sprite == Some(i)
    }
    pub(super) fn before(&mut self, actor: Option<usize>, ally: bool) {
        let supreme = self.supreme();
        if let Some(d) = &mut self.dance {
            let own = actor == Some(self.owner);
            d.before_action(supreme, own, ally && actor.is_some() && !own);
        }
        if self.build.eidolons >= 2 {
            self.pierce = if actor.is_some_and(|i| self.member(i)) {
                (self.pierce + 1).min(3)
            } else {
                0
            };
        }
    }
    pub fn stack(&mut self) {
        self.speed_stacks =
            (self.speed_stacks + 1).min(if self.build.eidolons >= 4 { 7 } else { 6 });
    }
    pub fn exit(&mut self) {
        self.deadline = None;
        self.sprite = None;
        self.speed_stacks = if self.build.point_b2 {
            self.speed_stacks.min(1)
        } else {
            0
        };
    }
    pub fn speed(&self, i: usize, base: f64) -> f64 {
        let per = if self.sprite == Some(i) {
            self.build.sprite_speed_per_stack()
        } else if self.owner == i && self.supreme() {
            base * self.build.owner_speed_per_stack()
        } else {
            0.
        };
        per * f64::from(self.speed_stacks)
    }
    pub fn pair_bonus(&self, speed: f64) -> f64 {
        let rank = if self.build.eidolons < 6 {
            0.
        } else if speed > 320. {
            0.6
        } else if speed > 240. {
            0.3
        } else if speed > 160. {
            0.1
        } else {
            0.
        };
        rank + self.dance.as_ref().map_or(0., SwordDance::pair_bonus)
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
                        .any(|w| w.mark == Some(i) && self.units[w.owner].alive());
                values.insert(AGLAEA_THREAD.into(), f64::from(u8::from(marked)));
                continue;
            }
            if let Some(w) = self.weaving.iter().find(|w| w.member(i)) {
                values.insert(AGLAEA_SPEED_STACKS.into(), f64::from(w.speed_stacks));
                if w.owner == i {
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
            let owner = self.weaving[index].owner;
            let unit = &self.units[owner];
            if !unit.alive() {
                continue;
            }
            let floor = unit.spec.max_energy * 0.5;
            let build = self.weaving[index].build;
            if build.point_b3 && unit.energy < floor {
                self.change_energy(
                    owner,
                    owner,
                    "aglaea.trace",
                    floor - unit.energy,
                    FixedEffect,
                )?;
            }
            if build.technique {
                let id = format!("{}/garmentmaker", self.units[owner].spec.id);
                self.summon_memosprite(owner, &id)?;
                let name = "aglaea.technique";
                self.change_energy(owner, owner, name, 30., RegularEffect)?;
                self.apply_effects(
                    owner,
                    name,
                    &[Effect::AttackInstance {
                        effects: build.technique_effects(),
                    }],
                )?;
                let mark = self
                    .targets(owner, name, Target::EnemyRandomUniform)?
                    .next();
                self.weaving[index].mark = mark;
            }
        }
        Ok(())
    }
    pub(super) fn weaving_target(&self, actor: usize, action: &Action) -> Option<usize> {
        if !matches!(
            action.id.as_str(),
            AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC | GARMENTMAKER_SKILL
        ) {
            return None;
        }
        self.weaving
            .iter()
            .find(|w| w.member(actor))?
            .mark
            .filter(|&i| self.is_primary_enemy(actor, i))
    }
    pub(super) fn weaving_auto(&self, actor: usize, action: &Action) -> bool {
        if action.id != AGLAEA_SKILL {
            return true;
        }
        self.weaving
            .iter()
            .find(|w| w.owner == actor)
            .and_then(|w| w.sprite)
            .is_none_or(|i| {
                let u = &self.units[i];
                u.hp < u.health.max_hp * 0.5
            })
    }
    pub(super) fn weaving_enter(&mut self, owner: usize, actor: usize) -> Result<(), String> {
        let Some(w) = self.weaving.iter_mut().find(|w| w.owner == owner) else {
            return Ok(());
        };
        w.sprite = Some(actor);
        let speed = self.axes[self.primary(owner)].speed * 0.35;
        self.units[actor].unmodified_speed = speed;
        let axis = self.primary(actor);
        self.axes[axis].remaining = 0.;
        self.units[actor].modifiers.speed_dirty = true;
        Ok(())
    }
    pub(super) fn weaving_exit(&mut self, actor: usize) -> Result<(), String> {
        let Some(w) = self.weaving.iter_mut().find(|w| w.sprite == Some(actor)) else {
            return Ok(());
        };
        let owner = w.owner;
        w.exit();
        self.prepare_speed(owner, false)?;
        self.sync_speeds()?;
        if self.units[owner].alive() {
            self.change_energy(actor, owner, "garmentmaker.exit", 20., RegularEffect)?;
        }
        Ok(())
    }
    pub(super) fn weaving_immune(&self, actor: usize, kind: StatusKind) -> bool {
        kind == StatusKind::Control
            && self
                .weaving
                .iter()
                .any(|w| w.sprite == Some(actor) && w.supreme())
    }
    pub(super) fn weaving_cast(&mut self, actor: usize, a: &Action) -> Result<(), String> {
        if !matches!(a.id.as_str(), AGLAEA_SKILL | AGLAEA_ULTIMATE) {
            return Ok(());
        }
        let Some(index) = self.weaving.iter().position(|w| w.owner == actor) else {
            return Ok(());
        };
        let ult = a.kind == ActionKind::Ultimate;
        let existing = self.weaving[index].sprite;
        if let Some(i) = existing {
            let ratio = if ult {
                1.
            } else {
                self.weaving[index].build.skill_heal_ratio()
            };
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
        if ult && self.weaving[index].sprite.is_some() {
            self.weaving[index].deadline = Some(self.timeline.now + 100.);
            self.prepare_speed(actor, false)?;
            self.sync_speeds()?;
        }
        if ult || existing.is_none() {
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
        let mut bonus = 0.;
        for w in &self.weaving {
            if stat == Attribute::Vulnerability
                && w.mark == Some(i)
                && w.build.eidolons >= 1
                && self.units[w.owner].alive()
            {
                bonus += 0.15;
            }
            if stat == Attribute::Speed && w.member(i) {
                let owner = &self.units[w.owner].spec;
                bonus += w.speed(
                    i,
                    self.input
                        .mechanics
                        .base_speed
                        .get(owner.id)
                        .copied()
                        .unwrap_or(owner.stats.speed),
                );
            }
            // 衣匠动态继承主人攻击、穿透和无视防御，避免两次结算。
            if i != w.owner {
                continue;
            }
            match stat {
                Attribute::DefenseIgnore => bonus += 0.14 * f64::from(w.pierce),
                Attribute::ResistancePenetration if w.supreme() && w.build.eidolons >= 6 => {
                    bonus += 0.2
                }
                Attribute::Attack if w.build.point_b1 && w.supreme() => {
                    if let Some(sprite) = w.sprite {
                        bonus += 7.2 * self.axes[self.primary(i)].speed
                            + 3.6 * self.axes[self.primary(sprite)].speed;
                    }
                }
                _ => {}
            }
        }
        bonus
    }
    pub(super) fn weaving_mark(&mut self, actor: usize, action: &str) {
        if self.event_depth != 0 || !matches!(action, AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC) {
            return;
        }
        if let Some(w) = self
            .weaving
            .iter_mut()
            .find(|w| w.owner == actor && w.sprite.is_some())
        {
            w.mark = self.bound_target;
        }
    }
    pub(super) fn weaving_attack(&mut self, actor: usize, action: &str) -> Result<(), String> {
        if self.event_depth != 0
            || !matches!(
                action,
                AGLAEA_BASIC | AGLAEA_ENHANCED_BASIC | GARMENTMAKER_SKILL
            )
        {
            return Ok(());
        }
        let Some(index) = self
            .weaving
            .iter()
            .position(|w| w.member(actor) && w.sprite.is_some())
        else {
            return Ok(());
        };
        let w = &self.weaving[index];
        let owner = w.owner;
        let e = w.build.eidolons;
        let marked = w.mark.filter(|v| self.attack.targets.contains(v));
        if let Some(target) = marked {
            if e >= 1 {
                self.change_energy(actor, owner, action, 20., RegularEffect)?;
            }
            if actor == owner && self.units[target].alive() {
                let saved = self.bound_target.replace(target);
                let result =
                    self.apply_effects(owner, action, &[self.weaving[index].build.thread()]);
                self.bound_target = saved;
                result?;
            }
        }
        if (actor != owner && marked.is_some())
            || (actor == owner && e >= 4 && !self.attack.targets.is_empty())
        {
            if let Some(sprite) = self.weaving[index].sprite {
                self.weaving[index].stack();
                self.prepare_speed(sprite, false)?;
                self.prepare_speed(owner, false)?;
                self.sync_speeds()?;
            }
        }
        Ok(())
    }
    pub(super) fn weaving_record(&mut self, actor: usize, target: usize, amount: f64) {
        if let Some(w) = self
            .weaving
            .iter_mut()
            .find(|w| w.member(actor) && w.supreme() && w.dance.is_some())
        {
            if let Some((_, sum)) = w.pair_hits.iter_mut().find(|(i, _)| *i == target) {
                *sum += amount;
            } else {
                w.pair_hits.push((target, amount));
            }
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
            let owner = w.owner;
            if unit_action && w.sprite == Some(actor) && a.id == GARMENTMAKER_SKILL {
                self.change_energy(actor, owner, &a.id, 10., RegularEffect)?;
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
                self.try_currency_wars_combo(actor, a, dance.combo_rate())?;
            }
            dance.after_action();
            self.weaving[index].dance = Some(dance);
        }
        Ok(())
    }
    pub(super) fn weaving_wait(&self, delta: f64) -> Option<f64> {
        self.weaving
            .iter()
            .filter_map(|w| w.deadline)
            .map(|end| (end - self.timeline.now).max(0.))
            .filter(|&wait| wait <= delta)
            .min_by(f64::total_cmp)
    }
    pub(super) fn weaving_expire(&mut self) -> Result<(), String> {
        for index in 0..self.weaving.len() {
            let w = &self.weaving[index];
            if w.deadline.is_some_and(|end| end <= self.timeline.now) {
                if let Some(sprite) = w.sprite {
                    self.dismiss_memosprite(w.owner, self.units[sprite].spec.id)?;
                }
            }
        }
        Ok(())
    }
}
