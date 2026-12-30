//! 忆灵状态传递按入场实例绑定，原状态由原持有者维护。
use super::*;
use crate::engine::{effects::StatusBatch, resolution_batch::BatchEntries};
use crate::{
    entries::Entries,
    modifiers::{ModifierDefinition, StackGain, StackMode},
};

#[derive(Clone, Copy)]
pub(super) struct ActiveLink<'a> {
    owner: UnitId,
    sprite: UnitId,
    key: ModifierId,
    rule: &'a MemospriteStatusLink,
    definition: &'a ModifierDefinition,
}

#[derive(Default)]
pub(in crate::engine) struct StatusLinks<'a>(Entries<Recipient<'a>>);

#[derive(Clone, Copy)]
struct Recipient<'a> {
    link: ActiveLink<'a>,
    // 写入原件前的基本区速度。总速度仍保存在行动轴上。
    basic_speed: Option<f64>,
}

#[derive(Clone, Copy)]
pub(super) struct PendingMirror {
    original: ModifierRef,
    target: UnitId,
    basic_speed: Option<f64>,
}

impl PendingMirror {
    // 同源保护已拒收整组控制。退场或重入换掉原件时，旧传递也随之取消。
    fn waiting<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        state.units[self.target].position.is_some()
            && self.original.get(state).is_some_and(|m| {
                let control = state.modifier_index[m.state.id]
                    .status
                    .is_some_and(|rule| rule.kind == StatusKind::Control);
                !control
                    || !state
                        .resisted_controls
                        .contains(&(m.state.source, self.target))
            })
    }
}

impl<'a> ActiveLink<'a> {
    fn endpoints(self) -> (UnitId, UnitId) {
        match self.rule.direction {
            StatusLinkDirection::OwnerToSprite => (self.owner, self.sprite),
            StatusLinkDirection::SpriteToOwner => (self.sprite, self.owner),
        }
    }

    /// 初始友方的下标始终小于忆灵下标。
    fn books<'u>(
        self,
        units: &'u mut [CombatUnit<'a>],
    ) -> (&'u ModifierBook<'a>, &'u mut ModifierBook<'a>) {
        let (before, after) = units.split_at_mut(self.sprite.index());
        let owner = &mut before[self.owner.index()].modifiers;
        let sprite = &mut after[0].modifiers;
        match self.rule.direction {
            StatusLinkDirection::OwnerToSprite => (owner, sprite),
            StatusLinkDirection::SpriteToOwner => (sprite, owner),
        }
    }

    fn transfer<F: DamageFormula>(
        self,
        state: &mut State<'a, F>,
        applied: Option<ModifierRef>,
        batch: &mut StatusBatch,
        remaining: &[Recipient<'a>],
    ) -> Result<(), String> {
        // 原持有者已通过施加判定。接收方按当前免疫决定是否接收，不重复抽取概率。
        let (from, target) = self.endpoints();
        let rule = state.modifier_index[self.key].status;
        // 免控回调可能撤销、重施或刷新后续原件。固定实例，轮到时再读快照。
        let pending: Entries<_> = match applied {
            Some(reference) => Entries::One(reference),
            None => state.units[from]
                .modifiers
                .instances
                .iter()
                .filter(|m| m.link.is_none() && m.state.id == self.key)
                .map(|m| ModifierRef::capture(from, None, m))
                .collect(),
        };
        for &reference in &pending {
            if state.units[self.sprite].position.is_none() {
                break;
            }
            let Some(instance) = reference
                .get(state)
                .filter(|m| m.link.is_none() && m.state.id == self.key)
                .cloned()
            else {
                continue;
            };
            if let Some(rule) = rule {
                let outcome = state.check_status(
                    instance.state.source,
                    target,
                    rule.kind,
                    |s, guard, holders| {
                        s.with_pending_mirrors(reference, remaining, batch, |s, batch| {
                            s.remove_protection(guard.source, guard.id, holders, batch)
                        })
                    },
                )?;
                if outcome.blocked() {
                    continue;
                }
            }
            let displaced = state.units[target].modifiers.receive(self.rule, &instance);
            if self.definition.tracks_speed() {
                state.prepare_speed(target, self.definition.uses_base_speed())?;
            }
            if self.definition.tracks_hp() {
                batch.hp.record_once(target);
            }
            if displaced.is_some_and(|old| {
                old.energy > 0 || state.listeners.observes(BattleEvent::ModifierRemoved)
            }) {
                // 只有回能或移除事件会打断本批传递，此时先固定原件和副本的资格。
                state.with_pending_mirrors(reference, remaining, batch, |s, batch| {
                    s.sync_status_batch(batch)?;
                    s.finish_replacement(target, displaced)
                })?;
            }
        }
        Ok(())
    }

    /// 只更新或移除已接收的共享实例，免疫期间拒绝的实例不会随时钟补发。
    /// 返回本次同步是否需要刷新接收者的生命上限。
    fn sync_and_check_hp(self, units: &mut [CombatUnit<'a>], gains: &[StackGain]) -> bool {
        if self.rule.mode != StatusLinkMode::Shared {
            return false;
        }
        let (original, recipient) = self.books(units);
        recipient.sync_shared(self.rule, Some(original), gains) && self.definition.tracks_hp()
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn has_status_links(&self) -> bool {
        !self.status_links.is_empty()
    }

    // 保留尚未判定的面板。回调中的嵌套写入单独结算，返回后继续按原顺序传递。
    fn with_pending_mirrors(
        &mut self,
        original: ModifierRef,
        remaining: &[Recipient<'a>],
        batch: &mut StatusBatch,
        settle: impl FnOnce(&mut Self, &mut StatusBatch) -> Result<(), String>,
    ) -> Result<(), String> {
        let start = self.pending_mirrors.len();
        for &Recipient { link, basic_speed } in remaining {
            let target = link.endpoints().1;
            if basic_speed.is_some()
                || batch.hp.contains(&target)
                || link.definition.tracks_hp()
                || link.definition.tracks_speed()
            {
                self.pending_mirrors.push(Some(PendingMirror {
                    original,
                    target,
                    basic_speed,
                }));
            }
        }
        let result = settle(self, batch);
        for pending in self.pending_mirrors.drain(start..).flatten() {
            batch.hp.record_once(pending.target);
        }
        result
    }

    pub(super) fn pending_mirror(&self, target: UnitId) -> Option<&PendingMirror> {
        self.pending_mirrors
            .iter()
            .rev()
            .flatten()
            .find(|p| p.target == target)
    }

    pub(in crate::engine) fn pending_mirror_speed(
        &self,
        target: UnitId,
        read: Read,
    ) -> Option<f64> {
        let basic = self.pending_mirror(target)?.basic_speed?;
        Some(match read {
            Read::Basic => basic,
            Read::Total => self.panel_speed(target),
        })
    }

    // 撤镜后再取消传递时，移除路径已找不到旧镜像。把接收者交给当前批次，
    // 留空的位置等外层回调返回时一起收回，保持嵌套批次的起点不变。
    pub(super) fn collect_cancelled_mirrors(&mut self, hp: &mut Vec<UnitId>) {
        for i in 0..self.pending_mirrors.len() {
            if let Some(pending) = self.pending_mirrors[i] {
                if !pending.waiting(self) {
                    self.pending_mirrors[i] = None;
                    hp.record_once(pending.target);
                }
            }
        }
    }

    pub(super) fn validate_status_links(m: &Mechanics) -> Result<(), String> {
        for (i, link) in m.memosprite_status_links.iter().enumerate() {
            let id = link.memosprite;
            let name = &link.modifier;
            if memosprites::template(m, id).is_none() {
                return Err(format!("unknown memosprite {id:?} in status link"));
            }
            let definition = m
                .modifier_definitions
                .get(name)
                .ok_or_else(|| format!("unknown modifier {name:?} in memosprite status link"))?;
            if definition.dot_spec(name)?.is_some() {
                return Err(format!(
                    "memosprite status link cannot transfer DOT {name:?}"
                ));
            }
            if m.memosprite_status_links[..i].iter().any(|other| {
                other.memosprite == id
                    && other.modifier == *name
                    && other.direction == link.direction
            }) {
                return Err(format!(
                    "duplicate memosprite status link for {id} and {name}"
                ));
            }
        }
        Ok(())
    }

    /// 按声明顺序传递已有状态，原实例被收回时停止登记后续链接。
    pub(super) fn bind_status_links(
        &mut self,
        sprite: UnitId,
        owner: UnitId,
    ) -> Result<(), String> {
        let m = self.rules();
        let id = self.rule_id(sprite);
        let mut batch = StatusBatch::default();
        for rule in m
            .memosprite_status_links
            .iter()
            .filter(|r| r.memosprite == id)
        {
            let key = self.modifier_index.known(&rule.modifier);
            let definition = &m.modifier_definitions[&rule.modifier];
            let link = ActiveLink {
                key,
                owner,
                sprite,
                rule,
                definition,
            };
            self.status_links.push(link);
            if rule.direction != StatusLinkDirection::OwnerToSprite {
                continue;
            }
            link.transfer(self, None, &mut batch, &[])?;
            if self.units[sprite].position.is_none() {
                break;
            }
        }
        // 退场会撤销共享状态，先前接收的复制状态仍影响历史实例的生命上限。
        self.sync_status_batch(&mut batch)
    }

    pub(super) fn unbind_status_links(&mut self, sprite: UnitId) -> Result<(), String> {
        let mut batch = StatusBatch::default();
        self.status_links.retain(|link| {
            if link.sprite != sprite {
                return true;
            }
            let (_, target) = link.endpoints();
            if link.rule.mode == StatusLinkMode::Shared
                && self.units[target]
                    .modifiers
                    .sync_shared(link.rule, None, &[])
                && link.definition.tracks_hp()
            {
                batch.hp.record_once(target);
            }
            false
        });
        self.sync_status_batch(&mut batch)
    }

    // 忆灵可能实时继承主人速度，必须在改写主人状态前取值。
    pub(in crate::engine) fn prepare_status_links(
        &self,
        holder: UnitId,
        summon: Option<SummonId>,
        id: ModifierId,
        source: UnitId,
    ) -> Result<StatusLinks<'a>, String> {
        let mut links = StatusLinks::default();
        if summon.is_some() {
            return Ok(links);
        }
        for &link in &self.status_links {
            let (from, target) = link.endpoints();
            if link.key != id || from != holder {
                continue;
            }
            // 只有后续接收者在撤镜与接收之间可能遇到前一项的回调。
            let mode = link.definition.stack_mode;
            let replacing = !links.0.as_slice().is_empty()
                && (self.pending_mirror(target).is_some()
                    || self.units[target].modifiers.instances.iter().any(|m| {
                        m.shared()
                            && !m.is_from(id, source)
                            && match mode {
                                StackMode::ReplaceGroup(_) => m.definition.stack_mode == mode,
                                _ => mode.global() && m.state.id == id,
                            }
                    }));
            links.0.push(Recipient {
                link,
                basic_speed: replacing.then(|| self.basic_speed(target)).transpose()?,
            });
        }
        Ok(links)
    }

    // 抵抗或副本换源的回调可能收回、重召忆灵或重施原件。每条链接复查原实例。
    pub(in crate::engine) fn transfer_status_links(
        &mut self,
        reference: ModifierRef,
        links: StatusLinks<'a>,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        let mut pending = links.0.as_slice();
        while let Some((next, remaining)) = pending.split_first() {
            next.link
                .transfer(self, Some(reference), batch, remaining)?;
            pending = remaining;
        }
        Ok(())
    }

    /// 共享实例跟随原件移除和计时。收集受影响的持有者，等本批完成后一起刷新。
    /// 直接加层时传入各原件的实际增量。
    pub(in crate::engine) fn update_shared_links(
        &mut self,
        holder: UnitId,
        id: ModifierId,
        gains: &[StackGain],
        hp: &mut Vec<UnitId>,
    ) {
        for &link in &self.status_links {
            if link.key == id
                && link.endpoints().0 == holder
                && self.units[link.sprite].position.is_some()
                && link.sync_and_check_hp(&mut self.units, gains)
            {
                hp.record_once(link.endpoints().1);
            }
        }
    }

    /// 主动调整寿命时只复制计数。自然到期和显式移除另需撤销镜像、刷新上限。
    pub(in crate::engine) fn sync_changed_lifetimes(
        &mut self,
        holder: UnitId,
        key: Option<ModifierId>,
    ) {
        for &link in &self.status_links {
            if link.rule.mode == StatusLinkMode::Shared
                && link.endpoints().0 == holder
                && key.is_none_or(|id| id == link.key)
                && self.units[link.sprite].position.is_some()
            {
                let (original, recipient) = link.books(&mut self.units);
                recipient.sync_lifetimes(link.rule, original);
            }
        }
    }

    pub(in crate::engine) fn sync_status_clocks(
        &mut self,
        event: BattleEvent,
        deferred_hp: &mut Vec<UnitId>,
    ) {
        for link in &self.status_links {
            if link
                .definition
                .lifetime
                .as_ref()
                .is_some_and(|life| life.event == event)
                && link.sync_and_check_hp(&mut self.units, &[])
            {
                deferred_hp.record_once(link.endpoints().1);
            }
        }
    }
}

#[cfg(all(test, feature = "diagnostics"))]
#[test]
fn native_buff_extension_follows_the_original_clock_only() -> Result<(), String> {
    use crate::modifiers::{Lifetime, StackMode, TickUnit};

    let owner = UnitId(0);
    let sprite = UnitId(2);
    for mode in [StatusLinkMode::Shared, StatusLinkMode::Copy] {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        let position = |slot| BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        };
        scene.mechanics.ally_positions = vec![position(0)];
        scene.mechanics.memosprites.push(Memosprite {
            owner,
            unit: Unit {
                id: sprite,
                ..scene.allies[0].clone()
            },
            position: position(1),
            dismiss_on_owner_death: true,
            currency_wars: None,
        });
        scene.mechanics.modifier_definitions.insert(
            "mark".into(),
            ModifierDefinition {
                stack_mode: StackMode::Independent,
                max_stacks: 1,
                lifetime: Some(Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks: 2,
                }),
                properties: vec![],
            },
        );
        scene
            .mechanics
            .memosprite_status_links
            .push(MemospriteStatusLink {
                memosprite: sprite,
                modifier: "mark".into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode,
            });
        let mut state = State::new(State::prepare(&scene, StandardDamage)?, 1, false);
        state.summon_memosprite(owner, sprite, None)?;
        let sprite = state.owned_memosprite(owner).unwrap();
        let key = state.modifier_index.known("mark");
        state.apply_bound_modifier(owner, key, Target::SelfUnit)?;
        let ticks = |s: &State<'_, StandardDamage>, id: UnitId| {
            s.units[id].modifiers.instances[0].state.remaining_ticks
        };
        state.extend_buffs(owner);
        assert_eq!(ticks(&state, owner), Some(3));
        assert_eq!(
            ticks(&state, sprite),
            Some(if mode == StatusLinkMode::Shared { 3 } else { 2 })
        );
        state.extend_buffs(sprite);
        assert_eq!(ticks(&state, sprite), Some(3));
        state.extend_buff_clocks(owner, Some(BattleEvent::TurnStart));
        assert_eq!(ticks(&state, owner), Some(3));
        state.extend_buff_clocks(owner, Some(BattleEvent::TurnEnd));
        assert_eq!(ticks(&state, owner), Some(4));
        assert_eq!(
            ticks(&state, sprite),
            Some(if mode == StatusLinkMode::Shared { 4 } else { 3 })
        );
        state.dispatch(BattleEvent::TurnEnd, Some(owner), None)?;
        assert_eq!(ticks(&state, owner), Some(3));
        assert_eq!(ticks(&state, sprite), Some(3));

        // 同源同名的另一份独立状态沿用自己的槽位。较短的一份先到期。
        state.apply_bound_modifier(owner, key, Target::SelfUnit)?;
        state.extend_buffs(owner);
        let clocks = |s: &State<'_, StandardDamage>| {
            s.units[sprite]
                .modifiers
                .instances
                .iter()
                .map(|m| m.state.remaining_ticks.unwrap())
                .collect::<Vec<_>>()
        };
        match mode {
            StatusLinkMode::Shared => {
                assert_eq!(clocks(&state), [4, 3]);
                for _ in 0..3 {
                    state.dispatch(BattleEvent::TurnEnd, Some(owner), None)?;
                }
                assert_eq!(clocks(&state), [1]);
            }
            StatusLinkMode::Copy => assert_eq!(clocks(&state), [3, 2]),
        }
    }
    Ok(())
}
