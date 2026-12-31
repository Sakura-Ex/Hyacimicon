//! 合成、战果与正式入场的光环监听。
use super::catalog::Rule;
use crate::{EffectHandle, MemberTarget, RunState, UnitId};
impl RunState {
    pub(crate) fn record_spotlight_acquisition(
        &mut self,
        character: crate::CharacterId,
        count: u32,
    ) {
        if self.spotlights.is_some()
            && self.active_lights().any(|r| {
                r.rule() == Rule::Overload && r.target == MemberTarget::Character(character)
            })
        {
            self.effects
                .enqueue_shop(crate::effect::ShopReward::CopyRolls {
                    character,
                    count,
                    percent: 30,
                });
        }
    }

    pub(crate) fn spotlight_promoted(&mut self, id: UnitId) {
        if self.spotlights.is_none() {
            return;
        }
        let unit = self.unit(id);
        if unit.stars != 3 || self.character_cost(unit.character) != 2 {
            return;
        }
        let Some(handle) = self
            .active_lights()
            .find(|r| r.rule() == Rule::Leap && r.target.matches(id, self))
            .map(|r| r.handle)
        else {
            return;
        };
        let book = self.spotlights.as_mut().unwrap();
        if !book.pending.contains(&handle) {
            book.pending.push(handle);
        }
    }

    /// 合成三星或战败触发的额外重选。独立于第二位面的主动重选。
    pub fn pending_spotlight_reselection(&self) -> Option<EffectHandle> {
        self.spotlights
            .as_ref()?
            .pending
            .iter()
            .copied()
            .find(|&h| self.effect_active(h))
    }

    pub(crate) fn triggered_spotlight_mode(&self, handle: EffectHandle) -> super::SpotlightMode {
        if self
            .active_lights()
            .any(|r| r.handle == handle && matches!(r.rule(), Rule::Hunter | Rule::Scapegoat))
        {
            super::SpotlightMode::Defeat(handle)
        } else {
            super::SpotlightMode::Promotion(handle)
        }
    }

    pub(crate) fn has_spotlight_target(&self) -> bool {
        self.field()
            .iter()
            .flatten()
            .any(|&id| !self.is_summoned(id))
    }

    pub(crate) fn scapegoat(&self) -> Option<(EffectHandle, UnitId)> {
        self.active_lights()
            .filter(|r| r.rule() == Rule::Scapegoat)
            .find_map(|r| {
                let holder = self.field_holder(r.target)?;
                self.can_sell_after_battle(holder)
                    .then_some((r.handle, holder))
            })
    }

    pub(crate) fn sacrifice_scapegoat(&mut self, handle: EffectHandle, unit: UnitId) {
        self.sell_unit(unit);
        let pending = &mut self.spotlights.as_mut().unwrap().pending;
        if !pending.contains(&handle) {
            pending.push(handle);
        }
    }

    pub(crate) fn spotlight_encounter_multiplier(&self) -> u8 {
        self.active_lights()
            .filter(|r| r.rule() == Rule::Treasure && self.field_character(r.target).is_some())
            .fold(1u8, |factor, _| factor.saturating_mul(2))
    }

    pub(crate) fn finish_spotlight_battle(
        &mut self,
        perfect: bool,
        lost: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        for i in self.listeners(Event::Battle) {
            let r = self.spotlight_history()[i];

            let Some(holder) = self.field_character(r.target) else {
                continue;
            };
            let book = self.spotlights.as_mut().unwrap();
            match r.rule() {
                Rule::Streak => {
                    book.history[i].progress = if perfect {
                        r.progress.saturating_add(1)
                    } else {
                        r.progress / 2
                    }
                }
                Rule::Hunter if lost => {
                    if !book.pending.contains(&r.handle) {
                        book.pending.push(r.handle);
                    }
                }
                Rule::Hunter if perfect => {
                    let cost = self.character_cost(holder);
                    for _ in 0..2 {
                        if let Some(ch) = crate::sampling::pick(self.recruitable(cost, 1), below) {
                            self.grant_reward_character(ch);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub(crate) fn enter_spotlight_node(&mut self) {
        let mut issued_book = false;
        for i in self.listeners(Event::Entry) {
            let r = self.spotlight_history()[i];
            if r.rule() == Rule::Retreat {
                self.advance_retreat(i);
                continue;
            }
            if r.rule() == Rule::Alchemy && r.progress < 3 {
                self.spotlights.as_mut().unwrap().history[i].progress += 1;
                if r.progress == 2 {
                    self.credit(40);
                }
            }
            if r.rule() == Rule::FourD
                && !issued_book
                && self.spotlight_tier(Rule::FourD) >= 2
                && self
                    .field_character(r.target)
                    .is_some_and(|ch| self.character_cost(ch) == 4)
            {
                self.grant_reward_box(crate::EquipmentBoxKind::Hiring(4));
                issued_book = true;
            }
            if !matches!(r.rule(), Rule::Copy | Rule::Overload) {
                continue;
            }
            let MemberTarget::Character(ch) = r.target else {
                continue;
            };
            let cost = self.character_cost(ch);
            let progress = &mut self.spotlights.as_mut().unwrap().history[i].progress;
            *progress += 1;
            if *progress >= cost {
                *progress = 0;
                self.grant_reward_character(ch);
            }
        }
    }
}
#[derive(Clone, Copy)]
pub(super) enum Event {
    ManualRefresh,
    Dealt,
    Battle,
    Entry,
}
impl Rule {
    fn listens(self, event: Event) -> bool {
        match event {
            Event::ManualRefresh => matches!(
                self,
                Self::Refresh | Self::Advanced | Self::Social | Self::SocialMaster
            ),
            Event::Dealt => matches!(self, Self::Social | Self::SocialMaster),
            Event::Battle => matches!(self, Self::Streak | Self::Hunter),
            Event::Entry => matches!(
                self,
                Self::Alchemy | Self::Copy | Self::Retreat | Self::FourD | Self::Overload
            ),
        }
    }
}

impl RunState {
    pub(super) fn listeners(&self, event: Event) -> impl Iterator<Item = usize> + use<> {
        let mut indices = [None; 3];
        for (slot, i) in self.current_indices().enumerate() {
            let record = &self.spotlight_history()[i];
            if record.rule().listens(event) && self.effect_active(record.handle) {
                indices[slot] = Some(i);
            }
        }
        indices.into_iter().flatten()
    }
}
