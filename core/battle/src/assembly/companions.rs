//! 组合主人与忆灵的规则。建场时选择玩法增量，战斗中按实际命中和行动顺序结算。
use super::*;
use crate::characters::remembrance::{
    aglaea::{Aglaea, AttackGroupOutcome},
    cyrene::blessings,
};
use crate::currency_wars::characters::remembrance::aglaea::{PairHits, SwordDance};
use crate::mechanics::attributes::Attribute;

#[derive(Clone)]
pub(crate) struct Companion<'a> {
    base: Aglaea,
    dance: Option<SwordDance>,
    pair_hits: PairHits,
    sprite_id: &'a str,
}

impl<'a> Companion<'a> {
    /// 反序列化的场景可以绕过组装入口，建场时核对角色、衣匠和动作绑定。
    pub(crate) fn prepare(scene: &'a Scenario) -> Result<Vec<Self>, String> {
        let m = &scene.mechanics;
        for unit in &scene.allies {
            if !m.characters.aglaea.contains_key(&unit.id)
                && unit.actions.iter().any(Aglaea::owner_action)
            {
                return Err(format!("missing Aglaea build for {:?}", unit.id));
            }
        }
        for sprite in &m.memosprites {
            if sprite.unit.actions.iter().any(Aglaea::sprite_action)
                && !m.characters.aglaea.contains_key(&sprite.owner)
            {
                return Err(format!("missing Aglaea build for {:?}", sprite.owner));
            }
        }
        m.characters
            .aglaea
            .iter()
            .map(|(id, &(build, stars))| {
                build.validate()?;
                let mut owners = scene.allies.iter().enumerate().filter(|(_, u)| u.id == *id);
                let (index, unit) = owners
                    .next()
                    .filter(|_| owners.next().is_none())
                    .ok_or_else(|| format!("Aglaea requires a unique owner {id:?}"))?;
                if id.is_empty()
                    || !Aglaea::valid_owner(
                        m.line_row(index),
                        unit.max_energy,
                        m.resources.contains_key(id),
                    )
                    || (stars.is_some()
                        && m.currency_wars
                            .get(index)
                            .is_none_or(|p| p.eidolons != build.eidolons))
                {
                    return Err(format!("invalid Aglaea owner {id:?}"));
                }
                let expected = Aglaea::sprite_id(id);
                for source in [id, &expected] {
                    if !m.element_profiles.get(source).is_some_and(|p| {
                        p.damage_bonus
                            .get(&Aglaea::ELEMENT)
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
                let base = Aglaea::new(index, build);
                if sprite.currency_wars.is_some() == m.currency_wars.is_empty()
                    || !m
                        .memosprite_inheritance
                        .get(&expected)
                        .is_some_and(|rules| {
                            base.valid_sprite(sprite, m.automatic_allies.contains(&expected), rules)
                        })
                {
                    return Err(format!("invalid Garmentmaker template {expected:?}"));
                }
                if !Aglaea::valid_actions(&unit.actions, &sprite.unit.actions) {
                    return Err(format!(
                        "Aglaea or Garmentmaker actions disagree with build for {id:?}"
                    ));
                }
                Ok(Self {
                    base,
                    dance: stars.map(SwordDance::new).transpose()?,
                    pair_hits: PairHits::default(),
                    sprite_id: &sprite.unit.id,
                })
            })
            .collect()
    }

    pub(crate) fn before(&mut self, actor: Option<usize>, ally: bool) {
        self.base.before_action(actor);
        if let Some(dance) = &mut self.dance {
            let own = actor == Some(self.base.owner());
            dance.before_action(self.base.supreme(), own, ally && actor.is_some() && !own);
        }
    }

    pub(crate) fn owner(&self) -> usize {
        self.base.owner()
    }
    pub(crate) fn sprite(&self) -> Option<usize> {
        self.base.sprite()
    }
    pub(crate) fn sprite_id(&self) -> &'a str {
        self.sprite_id
    }
    pub(crate) fn allows(&self, actor: usize, action: &str) -> bool {
        self.base.allows(actor, action)
    }
    pub(crate) fn preferred_target(&self, actor: usize, action: &str) -> Option<usize> {
        self.base.preferred_target(actor, action)
    }
    pub(crate) fn auto(
        &self,
        actor: usize,
        action: &str,
        hp: impl FnOnce(usize) -> (f64, f64),
    ) -> bool {
        self.base.auto(actor, action, hp)
    }
    pub(crate) fn immune(&self, actor: usize, kind: StatusKind) -> bool {
        self.base.immune(actor, kind)
    }
    pub(crate) fn enter(&mut self, actor: usize, speed: f64) -> f64 {
        self.base.enter(actor, speed)
    }
    pub(crate) fn exit(&mut self) -> (&'static str, f64) {
        (Aglaea::EXIT, self.base.exit())
    }
    pub(crate) fn opening_energy(&self, current: f64, max: f64) -> (&'static str, f64) {
        (Aglaea::TRACE, self.base.opening_energy(current, max))
    }
    pub(crate) fn technique(&self) -> Option<(&'static str, f64, Effect, Target)> {
        let (energy, attack, target) = self.base.technique()?;
        Some((Aglaea::TECHNIQUE, energy, attack, target))
    }
    pub(crate) fn mark_after_technique(&mut self, target: Option<usize>) {
        self.base.mark_after_technique(target);
    }
    pub(crate) fn heal_ratio(&self, actor: usize, action: &str) -> Option<f64> {
        self.base.heal_ratio(actor, action)
    }
    pub(crate) fn heal(&self, ratio: f64, max_hp: f64) -> Effect {
        Aglaea::heal(ratio, max_hp)
    }
    /// 返回是否提前行动、是否重算速度。
    pub(crate) fn after_cast(&mut self, action: &str, summoned: bool, now: f64) -> (bool, bool) {
        (
            self.base.after_cast(action, summoned, now),
            self.base.supreme(),
        )
    }
    pub(crate) fn sprite_energy(&self, actor: usize, action: &str) -> Option<f64> {
        self.base.sprite_energy(actor, action)
    }
    pub(crate) fn attribute(
        &self,
        actor: usize,
        stat: Attribute,
        owner_alive: bool,
        base_speed: impl FnOnce() -> f64,
        speed: impl Fn(usize) -> f64,
    ) -> f64 {
        self.base
            .attribute(actor, stat, owner_alive, base_speed, speed)
    }
    pub(crate) fn mark_on_attack(&mut self, actor: usize, action: &str, target: Option<usize>) {
        self.base.mark_on_attack(actor, action, target);
    }
    pub(crate) fn after_attack_group(
        &self,
        actor: usize,
        action: &str,
        targets: &[usize],
    ) -> Option<AttackGroupOutcome> {
        self.base.after_attack_group(actor, action, targets)
    }
    pub(crate) fn follow_up(&self) -> Effect {
        self.base.thread()
    }
    pub(crate) fn stack_after_group(&mut self, outcome: &AttackGroupOutcome) -> Option<usize> {
        self.base.stack_after_group(outcome)
    }
    pub(crate) fn before_hit(
        &self,
        actor: usize,
        action: &str,
        speed: impl FnOnce() -> f64,
    ) -> Option<(f64, bool)> {
        let bonus = self.base.pair_bonus(actor, action, speed, || {
            self.dance.as_ref().map_or(0., SwordDance::pair_bonus)
        })?;
        Some((bonus, self.dance.is_some()))
    }
    pub(crate) fn record_hit(&mut self, target: usize, amount: f64) {
        self.pair_hits.record(target, amount);
    }
    pub(crate) fn combo_rate(&self) -> f64 {
        self.dance.as_ref().map_or(0., SwordDance::combo_rate)
    }

    /// 昔涟的祝福必须同时命中主人、来自当前忆灵并带有本次写入的标记和状态。
    pub(crate) fn accepts_blessing(
        &self,
        action: &Action,
        form: Option<&UltimateForm>,
        has_marker: impl FnOnce(&str) -> bool,
        has_modifier: impl FnOnce(&str) -> bool,
    ) -> Option<&'static str> {
        (has_marker(blessings::WEAVE)
            && blessings::grants_weaving(action, form)
            && has_modifier(blessings::WEAVING))
        .then_some(blessings::WEAVE)
    }
    pub(crate) fn apply_blessing(&mut self) {
        self.base.maximize_stacks();
    }
    /// 保留首次命中顺序。先按当前层数和剑锋计算伤害，全部结算后再消耗强化。
    pub(crate) fn true_damage(&mut self, action: &str) -> Option<(u8, Vec<(usize, f64)>)> {
        let dance = self.dance.as_mut()?;
        let mut hits = dance.owner_action_end(action, &mut self.pair_hits)?;
        for (_, amount) in &mut hits {
            *amount = dance.true_damage(*amount);
        }
        Some((dance.layers(), hits))
    }
    pub(crate) fn finish_hits(&mut self) {
        if let Some(dance) = &mut self.dance {
            dance.finish_pair();
        }
    }
    pub(crate) fn after_action(&mut self) {
        if let Some(dance) = &mut self.dance {
            dance.after_action();
        }
    }
    pub(crate) fn resume_countdown(&mut self, elapsed: f64) {
        self.base.resume_countdown(elapsed);
    }
    pub(crate) fn countdown(&self, now: f64) -> Option<(f64, f64)> {
        self.base.countdown(now)
    }
    pub(crate) fn expired_sprite(&self, now: f64) -> Option<usize> {
        self.base.expired_sprite(now)
    }

    /// 多个主人共享一个敌方标记字段。任一有效来源即可点亮。
    pub(crate) fn project(
        all: &[Self],
        actor: usize,
        alive: impl Fn(usize) -> bool,
        out: &mut UnitResult,
    ) {
        let values = &mut out.dynamic_values;
        if !out.ally {
            let marked = out.alive && all.iter().any(|w| w.base.marked(actor) && alive(w.owner()));
            values.insert(AGLAEA_THREAD.into(), f64::from(u8::from(marked)));
        } else if let Some(w) = all.iter().find(|w| w.base.member(actor)) {
            values.insert(AGLAEA_SPEED_STACKS.into(), f64::from(w.base.speed_stacks()));
            if actor == w.owner() {
                if let Some(d) = &w.dance {
                    values.insert(AGLAEA_EDGE.into(), f64::from(d.edge()));
                    values.insert(AGLAEA_LAYERS.into(), f64::from(d.layers()));
                }
            }
        }
    }
}
