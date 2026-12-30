//! 忆灵状态传递按入场实例绑定，原状态由原持有者维护。
use super::*;
use crate::engine::{effects::StatusBatch, resolution_batch::BatchEntries};
use crate::{
    entries::Entries,
    modifiers::{ModifierDefinition, ModifierInstance, StackGain, StackMode},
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
    // 仅已撤镜的同一接收者、同一原件槽可以交接。换源前先定位外层传递。
    takeover: Option<DeliveryId>,
}

#[derive(Clone, Copy)]
pub(in crate::engine) struct PendingMirror {
    original: ModifierRef,
    target: UnitId,
    pub(in crate::engine) basic_speed: f64,
}

/// 槽号在本层传递结束前不复用。重入接手会终结旧槽，外层返回后跳过它。
#[derive(Clone, Copy)]
struct DeliveryId(usize);

#[derive(Clone, Copy)]
enum Decision {
    Accepted,
    Rejected,
    Cancelled,
    Superseded,
}

#[derive(Clone, Copy)]
struct Delivery {
    panel: PendingMirror,
    decision: Option<Decision>,
}

/// 只有已撤镜且仍待决定的接收者保留旧读数。每一层只收回自己追加的槽。
#[derive(Clone, Default)]
pub(super) struct MirrorQueue(Vec<Delivery>);

impl MirrorQueue {
    fn waiting(&self) -> impl DoubleEndedIterator<Item = (DeliveryId, &PendingMirror)> {
        self.0.iter().enumerate().filter_map(|(index, entry)| {
            entry
                .decision
                .is_none()
                .then_some((DeliveryId(index), &entry.panel))
        })
    }

    fn open(&mut self, panel: PendingMirror) -> DeliveryId {
        let id = DeliveryId(self.0.len());
        self.0.push(Delivery {
            panel,
            decision: None,
        });
        id
    }

    fn finish(&mut self, id: Option<DeliveryId>, decision: Decision, hp: &mut Vec<UnitId>) {
        let Some(DeliveryId(index)) = id else { return };
        let entry = &mut self.0[index];
        if entry.decision.is_none() {
            entry.decision = Some(decision);
            hp.record_once(entry.panel.target);
        }
    }
}

impl PendingMirror {
    fn interruption<F: DamageFormula>(self, state: &State<'_, F>) -> Option<Decision> {
        let Some(m) = self
            .original
            .get(state)
            .filter(|_| state.units[self.target].position.is_some())
        else {
            return Some(Decision::Cancelled);
        };
        let control = state.modifier_index[m.state.id]
            .status
            .is_some_and(|rule| rule.kind == StatusKind::Control);
        (control
            && state
                .resisted_controls
                .contains(&(m.state.source, self.target)))
        .then_some(Decision::Rejected)
    }
}

impl<'a> ActiveLink<'a> {
    fn endpoints(self) -> (UnitId, UnitId) {
        match self.rule.direction {
            StatusLinkDirection::OwnerToSprite => (self.owner, self.sprite),
            StatusLinkDirection::SpriteToOwner => (self.sprite, self.owner),
        }
    }

    // 同组换件或全局换源会撤下旧共享镜像。嵌套重施时，旧镜像可能已在外层撤下，
    // 只有替换同一原件的传递才接手它的面板。
    fn replacement<F: DamageFormula>(
        self,
        state: &State<'a, F>,
        source: UnitId,
    ) -> (bool, Option<DeliveryId>) {
        let (holder, target) = self.endpoints();
        let mode = self.definition.stack_mode;
        let same_slot = |m: &ModifierInstance<'_>| match mode {
            StackMode::ReplaceGroup(_) => m.definition.stack_mode == mode,
            _ => mode.global() && m.state.id == self.key,
        };
        let withdrawn = state.units[target]
            .modifiers
            .instances
            .iter()
            .any(|m| m.shared() && !m.is_from(self.key, source) && same_slot(m));
        let takeover = state
            .pending_mirrors
            .waiting()
            .rev()
            .find_map(|(id, pending)| {
                (pending.target == target
                    && pending.original.id().holder == holder
                    && pending.original.get(state).is_some_and(same_slot))
                .then_some(id)
            });
        (withdrawn, takeover)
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
        delivery: Option<DeliveryId>,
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
                        // 先释放当前接收者，再允许保护移除和回能回调重入。
                        s.pending_mirrors
                            .finish(delivery, Decision::Rejected, &mut batch.hp);
                        s.remove_protection(guard.source, guard.id, holders, batch)
                    },
                )?;
                if outcome.blocked() {
                    state
                        .pending_mirrors
                        .finish(delivery, Decision::Rejected, &mut batch.hp);
                    continue;
                }
            }
            let displaced = state.units[target].modifiers.receive(self.rule, &instance);
            state
                .pending_mirrors
                .finish(delivery, Decision::Accepted, &mut batch.hp);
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
                state.sync_status_batch(batch)?;
                state.finish_replacement(target, displaced)?;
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

    pub(in crate::engine) fn pending_mirror(&self, target: UnitId) -> Option<&PendingMirror> {
        self.pending_mirrors
            .waiting()
            .rev()
            .find_map(|(_, p)| (p.target == target).then_some(p))
    }

    /// 撤销原件、整组拒收和退场都可能先于轮到该接收者。当前提交立刻结清它。
    pub(super) fn collect_cancelled_mirrors(&mut self, hp: &mut Vec<UnitId>) {
        for index in 0..self.pending_mirrors.0.len() {
            let entry = self.pending_mirrors.0[index];
            if entry.decision.is_none() {
                if let Some(decision) = entry.panel.interruption(self) {
                    self.pending_mirrors
                        .finish(Some(DeliveryId(index)), decision, hp);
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
            link.transfer(self, None, &mut batch, None)?;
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
            let (withdrawn, takeover) = link.replacement(self, source);
            // 第一个接收者会立即决定，只有后续接收者可能跨越回调。
            let replacing = !links.0.as_slice().is_empty() && (withdrawn || takeover.is_some());
            links.0.push(Recipient {
                link,
                takeover,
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
        let start = self.pending_mirrors.0.len();
        let mut transfers: Entries<_> = Entries::Empty;
        for &Recipient {
            link,
            basic_speed,
            takeover,
        } in &links.0
        {
            self.pending_mirrors
                .finish(takeover, Decision::Superseded, &mut batch.hp);
            let delivery = basic_speed.map(|basic_speed| {
                self.pending_mirrors.open(PendingMirror {
                    original: reference,
                    target: link.endpoints().1,
                    basic_speed,
                })
            });
            transfers.push((link, delivery));
        }
        let result = transfers.iter().try_for_each(|&(link, delivery)| {
            if delivery.is_some_and(|id| self.pending_mirrors.0[id.0].decision.is_some()) {
                return Ok(());
            }
            link.transfer(self, Some(reference), batch, delivery)?;
            // 未找到原件或接收者时也交还旧面板。已完成的槽保持第一次决定。
            self.pending_mirrors
                .finish(delivery, Decision::Cancelled, &mut batch.hp);
            Ok(())
        });
        self.pending_mirrors.0.truncate(start);
        result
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
