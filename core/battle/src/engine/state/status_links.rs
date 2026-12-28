//! 忆灵状态传递按入场实例绑定，原状态由原持有者维护。
use super::*;
use crate::{
    entries::Entries,
    modifiers::{ModifierDefinition, StackGain},
};

#[derive(Clone, Copy)]
pub(super) struct ActiveLink<'a> {
    owner: UnitId,
    sprite: UnitId,
    key: ModifierId,
    rule: &'a MemospriteStatusLink,
    definition: &'a ModifierDefinition,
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
        serial: Option<u64>,
        mut deferred_hp: Option<&mut Entries<UnitId>>,
        remaining: &[Self],
    ) -> Result<bool, String> {
        // 原持有者已通过施加判定。接收方按当前免疫决定是否接收，不重复抽取概率。
        let (from, target) = self.endpoints();
        let rule = state.modifier_index[self.key].status;
        let mut changed = false;
        let mut displaced = None;
        // 免控消耗保护时，回调可能撤销、重施或刷新后续原件。固定序号，轮到时再读快照。
        let pending = match serial {
            Some(id) => Entries::One(id),
            None => state.units[from.index()]
                .modifiers
                .instances
                .iter()
                .filter(|m| m.link.is_none() && m.state.id == self.key)
                .map(|m| m.serial)
                .collect(),
        };
        for &serial in &pending {
            if state.units[self.sprite.index()].position.is_none() {
                break;
            }
            let Some(instance) = state.units[from.index()]
                .modifiers
                .instances
                .iter()
                .find(|m| m.serial == serial && m.link.is_none() && m.state.id == self.key)
                .cloned()
            else {
                continue;
            };
            if let Some(rule) = rule {
                let start = state.pending_mirrors.len();
                let blocked = state.block_status_before_resist(
                    instance.state.source,
                    target,
                    rule.kind,
                    |s| {
                        if let Some(hp) = deferred_hp.as_deref_mut() {
                            // 回调也能改变主人的上限。尚未判定的镜像在整个回调期间延后截断。
                            for link in remaining {
                                let next = link.endpoints().1;
                                if !hp.as_slice().contains(&next) {
                                    if !link.definition.tracks_hp() {
                                        continue;
                                    }
                                    hp.push(next);
                                }
                                s.pending_mirrors.push((from, serial, next));
                            }
                            s.sync_replacement_limits(hp.as_slice())?;
                        }
                        Ok(())
                    },
                );
                state.pending_mirrors.truncate(start);
                if blocked? {
                    if self.withdraw_stale_mirror(&mut state.units) {
                        changed = true;
                        if state.modifier_index.promotion == Some(self.key) {
                            state.sync_banger_caps();
                        }
                    }
                    continue;
                }
            }
            // 只有 ReplaceGlobal 会换掉独立副本，每条链接至多有一个这样的原件。
            displaced = state.units[target.index()]
                .modifiers
                .receive(self.rule, &instance);
            changed = true;
        }
        if !changed {
            return Ok(false);
        }
        if self.definition.tracks_speed() && state.units[self.sprite.index()].position.is_some() {
            state.prepare_speed(target, self.definition.uses_base_speed())?;
        }
        if self.definition.tracks_hp() {
            if displaced.is_some() {
                // 回能按换源后的上限判定，主人与继承其生命的忆灵都已写入新状态。
                state.refresh_expired_hp(self.sprite)?;
                state.refresh_modified_hp(self.owner)?;
            } else if let Some(hp) = deferred_hp {
                if !hp.as_slice().contains(&target) {
                    hp.push(target);
                }
            } else if serial.is_some() {
                // 入场时由 bind_status_links 在接收完全部状态后统一更新。
                state.refresh_expired_hp(target)?;
            }
        }
        state.finish_replacement(target, None, displaced)?;
        Ok(true)
    }

    /// 免控回调可能重施或重召。按当前原件核对旧链接，拒收同源刷新时保留已接收的层数。
    fn withdraw_stale_mirror(self, units: &mut [CombatUnit<'a>]) -> bool {
        if self.rule.mode != StatusLinkMode::Shared
            || !self.definition.stack_mode.global()
            || units[self.sprite.index()].position.is_none()
        {
            return false;
        }
        let (original, recipient) = self.books(units);
        let source = original
            .instances
            .iter()
            .find(|m| m.link.is_none() && m.state.id == self.key)
            .map(|m| m.state.source);
        // 全局状态在每条链接上至多有一个镜像，来源被替换后原镜像随之失效。
        let stale = recipient.instances.iter().any(|m| {
            m.link.is_some_and(|link| std::ptr::eq(link, self.rule))
                && Some(m.state.source) != source
        });
        stale && recipient.sync_shared(self.rule, None, &[])
    }

    /// 只更新或移除已接收的共享实例，免疫期间拒绝的实例不会随时钟补发。
    fn sync(self, units: &mut [CombatUnit<'a>], gains: &[StackGain]) -> bool {
        let (original, recipient) = self.books(units);
        recipient.sync_shared(self.rule, Some(original), gains)
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn has_status_links(&self) -> bool {
        !self.status_links.is_empty()
    }

    /// 同源免控一经登记，整组接收者就已拒收。重入换掉原件时，旧投射也随之失效。
    pub(super) fn awaiting_mirror(&self, target: UnitId) -> bool {
        self.pending_mirrors.iter().any(|&(holder, serial, next)| {
            next == target
                && self.units[holder.index()]
                    .modifiers
                    .instances
                    .iter()
                    .any(|m| {
                        m.serial == serial
                            && !self.resisted_controls.contains(&(m.state.source, target))
                    })
        })
    }

    pub(super) fn validate_status_links(m: &Mechanics) -> Result<(), String> {
        for (i, link) in m.memosprite_status_links.iter().enumerate() {
            if !m
                .memosprites
                .iter()
                .any(|sprite| sprite.unit.id == link.memosprite)
            {
                return Err(format!(
                    "unknown memosprite {:?} in status link",
                    link.memosprite
                ));
            }
            let definition = m.modifier_definitions.get(&link.modifier).ok_or_else(|| {
                format!(
                    "unknown modifier {:?} in memosprite status link",
                    link.modifier
                )
            })?;
            if definition.dot_spec(&link.modifier)?.is_some() {
                return Err(format!(
                    "memosprite status link cannot transfer DOT {:?}",
                    link.modifier
                ));
            }
            if m.memosprite_status_links[..i].iter().any(|other| {
                other.memosprite == link.memosprite
                    && other.modifier == link.modifier
                    && other.direction == link.direction
            }) {
                return Err(format!(
                    "duplicate memosprite status link for {} and {}",
                    link.memosprite, link.modifier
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
        let m = &self.input.mechanics;
        let id = self.units[sprite.index()].spec.rule_id;
        let mut hp = false;
        for rule in &m.memosprite_status_links {
            if rule.memosprite != id {
                continue;
            }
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
            let changed = link.transfer(self, None, None, &[])?;
            hp |= changed && definition.tracks_hp();
            if self.units[sprite.index()].position.is_none() {
                break;
            }
        }
        // 退场会撤销共享状态，先前接收的复制状态仍影响历史实例的生命上限。
        if hp {
            self.refresh_modified_hp(sprite)?;
        }
        Ok(())
    }

    pub(super) fn unbind_status_links(&mut self, sprite: UnitId) -> Result<(), String> {
        let mut refresh = None;
        let mut speed = false;
        let mut promotion = false;
        self.status_links.retain(|link| {
            if link.sprite != sprite {
                return true;
            }
            let (_, target) = link.endpoints();
            if link.rule.mode == StatusLinkMode::Shared
                && self.units[target.index()]
                    .modifiers
                    .sync_shared(link.rule, None, &[])
                && target != sprite
            {
                if link.definition.tracks_hp() {
                    refresh = Some(target);
                }
                speed |= link.definition.tracks_speed();
                promotion |= self.modifier_index.promotion == Some(link.key);
            }
            false
        });
        if promotion {
            self.sync_banger_caps();
        }
        if let Some(owner) = refresh {
            self.refresh_modified_hp(owner)?;
        }
        if speed {
            self.sync_speeds()?;
        }
        Ok(())
    }

    /// 施加或转移成功时，按原持有者的实例号传递状态。
    pub(in crate::engine) fn transfer_status_links(
        &mut self,
        holder: UnitId,
        id: ModifierId,
        serial: u64,
        mut deferred_hp: Option<&mut Entries<UnitId>>,
    ) -> Result<(), String> {
        // 抵抗或副本换源的回调可能收回、重召忆灵或重施原件。每条链接复查原实例。
        let links: Entries<_> = self
            .status_links
            .iter()
            .copied()
            .filter(|link| link.key == id && link.endpoints().0 == holder)
            .collect();
        for (index, &link) in links.iter().enumerate() {
            if self.units[link.sprite.index()].position.is_none() {
                continue;
            }
            let remaining = &links.as_slice()[index + 1..];
            link.transfer(self, Some(serial), deferred_hp.as_deref_mut(), remaining)?;
        }
        Ok(())
    }

    /// 共享实例跟随原件移除和计时。直接加层时传入各原件的实际增量。
    pub(in crate::engine) fn sync_shared_links(
        &mut self,
        holder: UnitId,
        id: ModifierId,
        gains: &[StackGain],
    ) -> Result<(), String> {
        let mut hp = Entries::Empty;
        self.update_shared_links(holder, id, gains, &mut hp);
        for &target in &hp {
            self.refresh_expired_hp(target)?;
        }
        Ok(())
    }

    /// 同组替换或转移时先更新镜像，等新链接生效后再统一截断生命。
    pub(in crate::engine) fn update_shared_links(
        &mut self,
        holder: UnitId,
        id: ModifierId,
        gains: &[StackGain],
        hp: &mut Entries<UnitId>,
    ) {
        for &link in &self.status_links {
            if link.key == id
                && link.endpoints().0 == holder
                && link.rule.mode == StatusLinkMode::Shared
                && self.units[link.sprite.index()].position.is_some()
                && link.sync(&mut self.units, gains)
                && link.definition.tracks_hp()
                && !hp.as_slice().contains(&link.endpoints().1)
            {
                hp.push(link.endpoints().1);
            }
        }
    }

    pub(in crate::engine) fn sync_status_clocks(
        &mut self,
        event: BattleEvent,
        deferred_hp: &mut Vec<UnitId>,
    ) {
        for link in &self.status_links {
            if link.rule.mode == StatusLinkMode::Shared
                && link
                    .definition
                    .lifetime
                    .as_ref()
                    .is_some_and(|life| life.event == event)
                && link.sync(&mut self.units, &[])
                && link.definition.tracks_hp()
            {
                let target = link.endpoints().1;
                if !deferred_hp.contains(&target) {
                    deferred_hp.push(target);
                }
            }
        }
    }
}
