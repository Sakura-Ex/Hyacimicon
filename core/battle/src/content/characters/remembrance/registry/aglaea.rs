//! 阿格莱雅联动。此处组合本体、昔涟祝福和可选的货币战争剑舞。
//! 同一场战斗可有多位主人，每位主人独立持有衣匠绑定、织线和连携命中。
use crate::content::prelude::*;

use super::super::aglaea::{weaving_keys as key, Aglaea};
use super::super::cyrene::blessings;
use super::super::links::Weaving;
use crate::content::currency_wars::characters::remembrance::aglaea::{PairHits, SwordDance};
use crate::model::links::{Battle, Event, Notice, OnEnter, Query};
use crate::variables::ValueKey;
use std::sync::{Arc, LazyLock};
static THREAD: LazyLock<ValueKey> = LazyLock::new(|| key::THREAD.into());
static SPEED_STACKS: LazyLock<ValueKey> = LazyLock::new(|| key::SPEED_STACKS.into());
static EDGE: LazyLock<ValueKey> = LazyLock::new(|| key::EDGE.into());
static LAYERS: LazyLock<ValueKey> = LazyLock::new(|| key::LAYERS.into());
static COUNTDOWN: LazyLock<ValueKey> = LazyLock::new(|| key::COUNTDOWN.name().into());
static WEAVE: LazyLock<ValueKey> = LazyLock::new(|| blessings::WEAVE.into());

/// 把一位主人的本体、衣匠和可选剑舞绑定在一起。连携伤害按目标累计至主人收招。
#[derive(Clone)]
pub(in super::super) struct Weaver {
    base: Aglaea,
    dance: Option<SwordDance>,
    pair_hits: PairHits,
    /// 分支只共享不可变的模板名称，召唤期间可释放联动借用。
    sprite_id: Arc<str>,
}

impl Weaver {
    /// 反序列化的场景可以绕过组装入口，建场时核对角色、衣匠和动作绑定。
    pub(super) fn prepare(scene: &Scenario, rules: &CharacterRules) -> Result<Vec<Self>, String> {
        // 织线投影到敌人，速度层数投影到主人和衣匠。建场时解析快照与联动回调共用的键。
        for key in [&COUNTDOWN, &WEAVE, &THREAD, &SPEED_STACKS, &EDGE, &LAYERS] {
            LazyLock::force(key);
        }
        let m = &scene.mechanics;
        for unit in &scene.allies {
            if !rules.links.contains_key(&unit.id) && unit.actions.iter().any(Aglaea::owner_action)
            {
                return Err(format!("missing Aglaea build for {:?}", unit.id));
            }
        }
        for sprite in &m.memosprites {
            if sprite.unit.actions.iter().any(Aglaea::sprite_action)
                && !rules.links.contains_key(&sprite.owner)
            {
                return Err(format!("missing Aglaea build for {:?}", sprite.owner));
            }
        }
        rules
            .links
            .iter()
            .map(|(id, &LinkBuild::Weaver(build, stars))| {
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
                    sprite_id: Arc::from(sprite.unit.id.as_str()),
                })
            })
            .collect()
    }

    fn before(&mut self, actor: Option<usize>, ally: bool) {
        self.base.before_action(actor);
        if let Some(dance) = &mut self.dance {
            let own = actor == Some(self.base.owner());
            dance.before_action(self.base.supreme(), own, ally && actor.is_some() && !own);
        }
    }

    fn before_hit(
        &self,
        actor: usize,
        action: ActionKey,
        speed: impl FnOnce() -> f64,
    ) -> Option<(f64, bool)> {
        let bonus = self.base.pair_bonus(actor, action, speed, || {
            self.dance.as_ref().map_or(0., SwordDance::pair_bonus)
        })?;
        Some((bonus, self.dance.is_some()))
    }
    fn record_hit(&mut self, target: usize, amount: f64) {
        self.pair_hits.record(target, amount);
    }
    fn combo_rate(&self) -> f64 {
        self.dance.as_ref().map_or(0., SwordDance::combo_rate)
    }

    /// 昔涟的祝福必须同时命中主人、来自当前忆灵并带有本次写入的标记和状态。
    fn accepts_blessing(
        &self,
        action: &Action,
        form: Option<&UltimateForm>,
        has_marker: impl FnOnce(&ValueKey) -> bool,
        has_modifier: impl FnOnce(&str) -> bool,
    ) -> Option<&'static ValueKey> {
        (has_marker(&WEAVE)
            && blessings::grants_weaving(action, form)
            && has_modifier(blessings::WEAVING))
        .then_some(&WEAVE)
    }
    fn apply_blessing(&mut self) {
        self.base.maximize_stacks();
    }
    /// 保留首次命中顺序。先按当前层数和剑锋计算伤害，全部结算后再消耗强化。
    fn true_damage(&mut self, action: ActionKey) -> Option<(u8, Vec<(usize, f64)>)> {
        let dance = self.dance.as_mut()?;
        let mut hits = dance.owner_action_end(action, &mut self.pair_hits)?;
        for (_, amount) in &mut hits {
            *amount = dance.true_damage(*amount);
        }
        Some((dance.layers(), hits))
    }
    fn finish_hits(&mut self) {
        if let Some(dance) = &mut self.dance {
            dance.finish_pair();
        }
    }
    fn after_action(&mut self) {
        if let Some(dance) = &mut self.dance {
            dance.after_action();
        }
    }
    /// 将联动状态投影到结果。敌方织线合并所有存活主人，剑舞只写入对应的 S2 主人。
    /// 衣匠离场后保留的速度层数仍从主人读取，旧实例不再接收更新。
    fn project(all: &[Self], actor: usize, alive: impl Fn(usize) -> bool, out: &mut UnitResult) {
        let values = &mut out.dynamic_values;
        if !out.ally {
            let marked = out.alive
                && all
                    .iter()
                    .any(|w| w.base.marked(actor) && alive(w.base.owner()));
            values.insert(THREAD.clone(), f64::from(u8::from(marked)));
        } else if let Some(w) = all.iter().find(|w| w.base.member(actor)) {
            values.insert(SPEED_STACKS.clone(), f64::from(w.base.speed_stacks()));
            if actor == w.base.owner() {
                if let Some(d) = &w.dance {
                    values.insert(EDGE.clone(), f64::from(d.edge()));
                    values.insert(LAYERS.clone(), f64::from(d.layers()));
                }
            }
        }
    }
}

impl Weaver {
    fn event(b: &mut dyn Battle, owner: usize, event: LinkSignal) -> Result<(), String> {
        let index = b
            .weavers()?
            .iter()
            .position(|w| w.base.owner() == owner)
            .ok_or_else(|| format!("missing link for {owner}"))?;
        let link = &b.weavers()?[index];
        match event {
            LinkSignal::OpeningEnergy => {
                let (current, max) = b.energy(owner);
                let energy = link.base.opening_energy(current, max);
                if energy > 0. {
                    b.recharge(owner, owner, key::TRACE.name(), energy, true)?;
                }
            }
            LinkSignal::Technique => {
                if let Some((energy, attack, target)) = link.base.technique() {
                    let name = key::TECHNIQUE.name();
                    b.recharge(owner, owner, name, energy, false)?;
                    b.apply(owner, name, None, attack)?;
                    let mark = b.first(owner, name, target)?;
                    b.weavers_mut()?[index].base.mark_after_technique(mark);
                }
            }
        }
        Ok(())
    }
    /// 绑定衣匠后立即拉条，并让行动轴重新计算衣匠的速度。
    pub(super) fn enter_sprite(all: &mut [Self], owner: usize, actor: usize) -> Option<OnEnter> {
        let w = all.iter_mut().find(|w| w.base.owner() == owner)?;
        w.base.enter(actor);
        Some(|b, i| {
            b.advance(i);
            b.invalidate_speed(i);
        })
    }

    fn exit_sprite(b: &mut dyn Battle, actor: usize) -> Result<(), String> {
        let Some(w) = b
            .weavers_mut()?
            .iter_mut()
            .find(|w| w.base.sprite() == Some(actor))
        else {
            return Ok(());
        };
        let owner = w.base.owner();
        let energy = w.base.exit();
        b.cancel(owner, &COUNTDOWN);
        b.refresh(&[owner])?;
        if b.alive(owner) {
            b.recharge(actor, owner, key::EXIT.name(), energy, false)?;
        }
        Ok(())
    }
    fn cast(b: &mut dyn Battle, actor: usize, a: &Action) -> Result<(), String> {
        let Some(action) = key::action(&a.id) else {
            return Ok(());
        };
        let Some((index, ratio)) = b
            .weavers()?
            .iter()
            .enumerate()
            .find_map(|(i, w)| w.base.heal_ratio(actor, action).map(|ratio| (i, ratio)))
        else {
            return Ok(());
        };
        let link = &b.weavers()?[index];
        let existing = link.base.sprite();
        let id = Arc::clone(&link.sprite_id);
        if let Some(i) = existing {
            b.apply(actor, &a.id, Some(i), Aglaea::heal(ratio, b.max_hp(i)))?;
        } else {
            b.summon(actor, &id)?;
        }
        let (advance, reset) = b.weavers_mut()?[index]
            .base
            .after_cast(action, existing.is_none());
        if let Some(speed) = reset {
            b.timer(
                actor,
                &COUNTDOWN,
                speed,
                Effect::DismissMemosprite { id: id.to_string() },
            )?;
            b.refresh(&[actor])?;
        }
        if advance {
            b.advance(actor);
        }
        Ok(())
    }
    /// 连携的两名攻击者分别收尾。附伤可能导致退场，叠层前须重新读取衣匠绑定。
    fn group_end(b: &mut dyn Battle, actor: usize, name: &str) -> Result<(), String> {
        let Some(action) = key::action(name) else {
            return Ok(());
        };
        let Some((index, outcome)) = b.weavers()?.iter().enumerate().find_map(|(i, w)| {
            w.base
                .after_attack_group(actor, action, b.attacked())
                .map(|outcome| (i, outcome))
        }) else {
            return Ok(());
        };
        let owner = b.weavers()?[index].base.owner();
        if outcome.energy > 0. {
            b.recharge(actor, owner, name, outcome.energy, false)?;
        }
        if let Some(target) = outcome.extra_target.filter(|&i| b.alive(i)) {
            b.apply(owner, name, Some(target), b.weavers()?[index].base.thread())?;
        }
        if let Some(sprite) = b.weavers_mut()?[index].base.stack_after_group(&outcome) {
            b.refresh(&[sprite, owner])?;
        }
        Ok(())
    }
    fn blessing(&self, b: &dyn Battle, actor: usize, a: &Action) -> Option<&'static ValueKey> {
        let owner = self.base.owner();
        if b.target() != Some(owner) {
            return None;
        }
        let source = b.current_source(actor)?;
        self.accepts_blessing(
            a,
            b.form(source),
            |key| b.value(owner, key) == Some(1.),
            |name| b.applied(actor, owner, name),
        )
    }
    fn end(b: &mut dyn Battle, actor: usize, a: &Action, unit: bool) -> Result<(), String> {
        let action = key::action(&a.id);
        for index in 0..b.weavers()?.len() {
            let link = &b.weavers()?[index];
            let owner = link.base.owner();
            if unit {
                if let Some(energy) = action.and_then(|key| link.base.sprite_energy(actor, key)) {
                    b.recharge(actor, owner, &a.id, energy, false)?;
                }
                if let Some(marker) = b.weavers()?[index].blessing(b, actor, a) {
                    b.clear(owner, marker)?;
                    let link = &mut b.weavers_mut()?[index];
                    link.apply_blessing();
                    match link.base.sprite() {
                        Some(sprite) => b.refresh(&[sprite, owner])?,
                        None => b.refresh(&[owner])?,
                    }
                }
            }
            if unit && owner == actor {
                let current = &mut b.weavers_mut()?[index];
                if let Some((layers, hits)) = action.and_then(|key| current.true_damage(key)) {
                    for (target, amount) in hits {
                        if amount <= 0. {
                            continue;
                        }
                        for _ in 0..layers {
                            if !b.alive(target) {
                                break;
                            }
                            b.true_hit(actor, target, &a.id, amount)?;
                        }
                    }
                    b.weavers_mut()?[index].finish_hits();
                }
            }
            b.weavers_mut()?[index].after_action();
        }
        Ok(())
    }
}
impl Weaver {
    pub(super) fn query(all: &[Self], q: &mut Query<'_>) {
        match *q {
            Query::Allows(i, id, ref mut v) => {
                if let Some(action) = key::action(id) {
                    **v &= all.iter().all(|w| w.base.allows(i, action));
                }
            }
            Query::Combo(i, ref mut v) => {
                **v += all
                    .iter()
                    .find(|w| w.base.owner() == i)
                    .map_or(0., Self::combo_rate)
            }
            Query::Project(i, alive, ref mut out) => Self::project(all, i, alive, out),
            Query::Preferred(i, id, ref mut v) => {
                if v.is_none() {
                    **v = key::action(id).and_then(|action| {
                        all.iter().find_map(|w| w.base.preferred_target(i, action))
                    })
                }
            }
            Query::Auto(i, id, hp, ref mut v) => {
                if let Some(action) = key::action(id) {
                    **v &= all.iter().all(|w| w.base.auto(i, action, hp));
                }
            }
            Query::Immune(i, kind, ref mut v) => **v |= all.iter().any(|w| w.base.immune(i, kind)),
            Query::Attribute {
                actor,
                stat,
                alive,
                base,
                speed,
                ref mut bonus,
            } => {
                for w in all {
                    let owner = w.base.owner();
                    **bonus += w
                        .base
                        .attribute(actor, stat, alive(owner), || base(owner), speed);
                }
            }
            Query::Hit(i, id, speed, ref mut bonus, ref mut slot) => {
                let Some(action) = key::action(id) else {
                    return;
                };
                for (index, w) in all.iter().enumerate() {
                    if let Some((extra, record)) = w.before_hit(i, action, speed) {
                        **bonus += extra;
                        if record {
                            **slot = Some(index);
                        }
                        break;
                    }
                }
            }
        }
    }
    pub(super) fn notify(all: &mut [Self], notice: Notice<'_>) {
        match notice {
            Notice::Before(i, ally) => {
                for w in all {
                    w.before(i, ally)
                }
            }
            Notice::After => {
                for w in all {
                    w.after_action()
                }
            }
            Notice::Attack(i, id, target) => {
                let Some(action) = key::action(id) else {
                    return;
                };
                for w in all {
                    w.base.mark_on_attack(i, action, target)
                }
            }
            Notice::Record(index, target, amount) => all[index].record_hit(target, amount),
        }
    }
    pub(super) fn dispatch(b: &mut dyn Battle, event: Event<'_>) -> Result<(), String> {
        match event {
            Event::Signal(owner, event) => Weaver::event(b, owner, event),
            Event::Exit(actor) => Weaver::exit_sprite(b, actor),
            Event::Cast(actor, a) => Weaver::cast(b, actor, a),
            Event::GroupEnd(actor, id) => Weaver::group_end(b, actor, id),
            Event::End(actor, a, unit) => Weaver::end(b, actor, a, unit),
        }
    }
}
