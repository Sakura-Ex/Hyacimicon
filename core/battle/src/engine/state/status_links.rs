//! 安装和忆灵入场按原件、接收者登记传递。回调中重施同一原件时由内层接管。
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
pub(super) struct StatusLinks<'a>(Entries<Recipient<'a>>);

#[derive(Clone, Copy)]
struct Recipient<'a> {
    link: ActiveLink<'a>,
    panel: Option<PendingMirror>,
    // 换源或换组员前，按旧原件定位要接管的传递。
    takeover: Option<DeliveryId>,
}

/// 只有旧镜像已撤下的接收者暂留批前读数。总速度仍保存在行动轴上。
#[derive(Clone, Copy)]
pub(in crate::engine) struct PendingMirror {
    pub(in crate::engine) basic_speed: f64,
}

/// 槽号在本层传递结束前不复用。重入接手会终结旧槽，外层返回后跳过它。
#[derive(Clone, Copy)]
struct DeliveryId(usize);

#[derive(Clone, Copy)]
struct Delivery {
    original: ModifierRef,
    target: UnitId,
    panel: Option<PendingMirror>,
}

/// 共享镜像、首次接收和独立副本都要登记，只有尚未被取走的传递可以执行。
#[derive(Clone, Default)]
pub(super) struct MirrorQueue(Vec<Option<Delivery>>);

impl MirrorQueue {
    fn waiting(&self) -> impl DoubleEndedIterator<Item = (DeliveryId, &Delivery)> {
        self.0
            .iter()
            .enumerate()
            .filter_map(|(index, slot)| Some((DeliveryId(index), slot.as_ref()?)))
    }

    /// 接收、接管和中断共用一次取出。释放旧面板的这一批负责重算上限。
    fn take(&mut self, id: DeliveryId, hp: &mut Vec<UnitId>) -> Option<Delivery> {
        let delivery = self.0[id.0].take()?;
        if delivery.panel.is_some() {
            hp.record_once(delivery.target);
        }
        Some(delivery)
    }
}

impl Delivery {
    fn interrupted<F: DamageFormula>(self, state: &State<'_, F>) -> bool {
        let Some(m) = self
            .original
            .get(state)
            .filter(|_| state.units[self.target].position.is_some())
        else {
            return true;
        };
        let control = state.modifier_index[m.state.id]
            .status
            .is_some_and(|rule| rule.kind == StatusKind::Control);
        control
            && state
                .resisted_controls
                .contains(&(m.state.source, self.target))
    }
}

impl<'a> ActiveLink<'a> {
    fn endpoints(self) -> (UnitId, UnitId) {
        match self.rule.direction {
            StatusLinkDirection::OwnerToSprite => (self.owner, self.sprite),
            StatusLinkDirection::SpriteToOwner => (self.sprite, self.owner),
        }
    }

    /// 同一接收者的同一原件槽只传递一次。独立叠层和分来源的其他原件各自传递。
    fn replacement<F: DamageFormula>(
        self,
        state: &State<'a, F>,
        source: UnitId,
    ) -> (bool, Option<DeliveryId>) {
        let (holder, target) = self.endpoints();
        let mode = self.definition.stack_mode;
        let same_slot = |m: &ModifierInstance<'_>| match mode {
            StackMode::Independent => false,
            StackMode::ReplaceGroup(_) => m.definition.stack_mode == mode,
            _ => m.state.id == self.key && (mode.global() || m.state.source == source),
        };
        let withdrawn = state.units[target]
            .modifiers
            .instances
            .iter()
            .any(|m| m.shared() && !m.is_from(self.key, source) && same_slot(m));
        let takeover = state.pending_mirrors.waiting().rev().find(|(_, pending)| {
            pending.target == target
                && pending.original.id().holder == holder
                && pending.original.get(state).is_some_and(same_slot)
        });
        let hold = withdrawn || takeover.is_some_and(|(_, pending)| pending.panel.is_some());
        (hold, takeover.map(|(id, _)| id))
    }

    /// 初始友方的下标始终小于忆灵下标。
    fn books<'u>(
        self,
        units: &'u mut [CombatUnit<'a>],
    ) -> (&'u ModifierBook<'a>, &'u mut ModifierBook<'a>) {
        let (before, after) = units.split_at_mut(self.sprite.index());
        let owner = &mut before[self.owner.index()].modifiers.book;
        let sprite = &mut after[0].modifiers.book;
        match self.rule.direction {
            StatusLinkDirection::OwnerToSprite => (owner, sprite),
            StatusLinkDirection::SpriteToOwner => (sprite, owner),
        }
    }

    /// 轮到接收者时复查入场实例和原件。保护消耗与副本换源都可在本次传递内重入。
    fn transfer<F: DamageFormula>(
        self,
        state: &mut State<'a, F>,
        original: ModifierRef,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        if state.units[self.sprite].position.is_none() {
            return Ok(());
        }
        let Some(instance) = original.get(state).cloned() else {
            return Ok(());
        };
        // 原持有者已通过施加判定。接收方按当前免疫决定是否接收，不重复抽取概率。
        let (_, target) = self.endpoints();
        if let Some(rule) = state.modifier_index[self.key].status {
            let outcome = state.check_status(
                instance.state.source,
                target,
                rule.kind,
                |s, guard, holders| s.remove_protection(guard.source, guard.id, holders, batch),
            )?;
            if outcome.blocked() {
                return Ok(());
            }
        }
        let displaced = state.units[target]
            .modifiers
            .book
            .receive(self.rule, &instance);
        if self.definition.tracks_speed() {
            state.prepare_speed(target, self.definition.uses_base_speed())?;
        }
        if self.definition.tracks_hp() {
            batch.hp.record_once(target);
        }
        batch.finish_copy(state, target, displaced)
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
    pub(super) fn has_status_links(&self) -> bool {
        !self.status_links.is_empty()
    }

    pub(in crate::engine) fn pending_mirror(&self, target: UnitId) -> Option<&PendingMirror> {
        self.pending_mirrors
            .waiting()
            .rev()
            .filter(|(_, delivery)| delivery.target == target)
            .find_map(|(_, delivery)| delivery.panel.as_ref())
    }

    /// 撤销原件、整组拒收和退场都可能先于轮到该接收者。当前提交立刻结清它。
    pub(super) fn collect_cancelled_mirrors(&mut self, hp: &mut Vec<UnitId>) {
        for index in 0..self.pending_mirrors.0.len() {
            if self.pending_mirrors.0[index].is_some_and(|delivery| delivery.interrupted(self)) {
                self.pending_mirrors.take(DeliveryId(index), hp);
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
            // 同一条链接可能接收多个来源。先固定原件，轮到各件时再读当前快照。
            let originals: Entries<_> = self.units[owner]
                .modifiers
                .instances
                .iter()
                .filter(|m| m.link.is_none() && m.state.id == key)
                .map(|m| ModifierRef::capture(owner, None, m))
                .collect();
            let recipient = Recipient {
                link,
                panel: None,
                takeover: None,
            };
            self.deliver_links(
                originals.iter().map(|&original| (recipient, original)),
                &mut batch,
            )?;
            if self.units[sprite].position.is_none() {
                break;
            }
        }
        // 退场会撤销共享状态，先前接收的复制状态仍影响历史实例的生命上限。
        batch.commit(self).map(|_| ())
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
                    .book
                    .sync_shared(link.rule, None, &[])
                && link.definition.tracks_hp()
            {
                batch.hp.record_once(target);
            }
            false
        });
        batch.commit(self).map(|_| ())
    }

    // 忆灵可能实时继承主人速度，必须在改写主人状态前取值。
    pub(super) fn prepare_status_links(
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
            let (hold, takeover) = link.replacement(self, source);
            // 第一名接收者立即决定，后续接收者才可能跨越回调。
            let panel = if hold && !links.0.as_slice().is_empty() {
                Some(PendingMirror {
                    basic_speed: self.basic_speed(target)?,
                })
            } else {
                None
            };
            links.0.push(Recipient {
                link,
                panel,
                takeover,
            });
        }
        Ok(links)
    }

    pub(super) fn transfer_status_links(
        &mut self,
        reference: ModifierRef,
        links: StatusLinks<'a>,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        self.deliver_links(
            links.0.iter().map(|&recipient| (recipient, reference)),
            batch,
        )
    }

    /// 先交接整批，再按顺序取走各自的传递。取走后才允许免控或副本移除回调重入。
    /// 返回时收回本层的槽。出错时保留已写入的状态，放弃余下传递。
    fn deliver_links(
        &mut self,
        deliveries: impl Iterator<Item = (Recipient<'a>, ModifierRef)> + Clone,
        batch: &mut StatusBatch,
    ) -> Result<(), String> {
        let start = self.pending_mirrors.0.len();
        for (recipient, original) in deliveries.clone() {
            if let Some(id) = recipient.takeover {
                self.pending_mirrors.take(id, &mut batch.hp);
            }
            self.pending_mirrors.0.push(Some(Delivery {
                original,
                target: recipient.link.endpoints().1,
                panel: recipient.panel,
            }));
        }
        let result = deliveries
            .enumerate()
            .try_for_each(|(offset, (recipient, _))| {
                let id = DeliveryId(start + offset);
                if let Some(delivery) = self.pending_mirrors.take(id, &mut batch.hp) {
                    recipient.link.transfer(self, delivery.original, batch)?;
                }
                Ok(())
            });
        self.pending_mirrors.0.truncate(start);
        result
    }

    /// 共享实例跟随原件移除和计时。收集受影响的持有者，等本批完成后一起刷新。
    /// 直接加层时传入各原件的实际增量。
    pub(super) fn update_shared_links(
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
    pub(super) fn sync_changed_lifetimes(&mut self, holder: UnitId, key: Option<ModifierId>) {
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

    pub(super) fn sync_status_clocks(&mut self, event: BattleEvent, deferred_hp: &mut Vec<UnitId>) {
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
