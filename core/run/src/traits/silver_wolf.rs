use super::{TraitId, update_count};
use crate::{
    CharacterId, RunState, UnitId,
    route::{NodeKind, RouteNode},
};

const ROLE: u32 = 150602;

/// GridFightSPSilverWolfChoose.EquipID，银狼 LV.999 的独立控制台改件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsoleId(u32);

impl ConsoleId {
    /// 对应装备表中的编号。
    pub fn number(self) -> u32 {
        self.0
    }
}

const GLOVE: ConsoleId = ConsoleId(353601);

fn draw_console(star: u8, below: crate::effect::Draw<'_>) -> [ConsoleId; 2] {
    // 三星手套的左右格各占百分之一，两个事件互斥。普通改件等概率无放回。
    let (first, count) = match star {
        1 => (353301, 4),
        2 => (353401, 8),
        3 => (353501, 8),
        _ => unreachable!("only three console slots"),
    };
    let mut pair =
        crate::sampling::distinct_indices(count, &mut *below).map(|i| ConsoleId(first + i as u32));
    if star == 3
        && let Some(slot) = pair.get_mut(below(100))
    {
        *slot = GLOVE;
    }
    pair
}

impl RunState {
    pub(crate) fn open_console_offer(&mut self, below: crate::effect::Draw<'_>) {
        if let Some(star) = self.pending_silver_wolf_star()
            && self.traits.console.offer.is_none()
        {
            self.traits.console.offer = Some(draw_console(star, below));
        }
    }

    pub(crate) fn console_offer(&self) -> Option<(u8, [ConsoleId; 2])> {
        Some((self.pending_silver_wolf_star()?, self.traits.console.offer?))
    }

    pub(crate) fn pick_console(&mut self, index: usize) -> bool {
        let Some(id) = self
            .console_offer()
            .and_then(|(_, pair)| pair.get(index).copied())
        else {
            return false;
        };
        self.choose_silver_wolf_console(id.number()).is_ok()
    }
}

#[derive(Clone, Debug, Default)]
pub(super) struct Console {
    choices: Vec<u32>,
    offer: Option<[ConsoleId; 2]>,
    battles: [usize; 3],
    bonus: Option<TraitId>,
    rolls: Vec<u8>,
    weakened: Vec<(crate::route::NodeId, u8)>,
}

impl RunState {
    pub fn silver_wolf_console(&self) -> &[u32] {
        &self.traits.console.choices
    }

    pub(crate) fn console_for(&self, unit: UnitId) -> &[u32] {
        if self.catalog.s2_role(self.unit(unit).character) == Some(ROLE) {
            let choices = self.silver_wolf_console();
            &choices[..choices.len().min(usize::from(self.unit(unit).stars))]
        } else {
            &[]
        }
    }

    fn console_owner(&self) -> Option<UnitId> {
        self.field()
            .iter()
            .flatten()
            .copied()
            .find(|&id| self.catalog.s2_role(self.unit(id).character) == Some(ROLE))
    }

    fn active_console(&self) -> &[u32] {
        self.console_owner().map_or(&[], |id| self.console_for(id))
    }

    pub fn pending_silver_wolf_star(&self) -> Option<u8> {
        let unit = self.console_owner()?;
        let next = self.silver_wolf_console().len() as u8 + 1;
        (next <= self.unit(unit).stars && next <= 3).then_some(next)
    }

    /// 按 GridFightSPSilverWolfChoose 接收已选改件。连升时依次补选。
    pub fn choose_silver_wolf_console(&mut self, id: u32) -> Result<(), String> {
        let unit = self
            .console_owner()
            .ok_or("Silver Wolf LV.999 is off field")?;
        let star = self.silver_wolf_console().len() + 1;
        if star > usize::from(self.unit(unit).stars)
            || currency_wars_rules::silver_wolf_console_star(id) != Some(star as u8)
        {
            return Err(format!(
                "invalid Silver Wolf console choice {id} for star {star}"
            ));
        }
        if self
            .traits
            .console
            .offer
            .is_some_and(|options| !options.contains(&ConsoleId(id)))
        {
            return Err("Silver Wolf console choice not offered".into());
        }
        self.traits.console.offer = None;
        self.traits.console.choices.push(id);
        self.sync_console_trait();
        self.sync_trait_effects();
        Ok(())
    }

    pub(super) fn sync_console_trait(&mut self) {
        let bonus = self.console_owner().and_then(|unit| {
            let target = match self.console_for(unit).last()? {
                353506 => 200702,
                353507 => 100302,
                353508 => 100802,
                _ => return None,
            };
            (0..self.catalog.trait_count())
                .map(TraitId::from_index)
                .find(|&id| self.catalog.trait_definition(id).s2_id == Some(target))
        });
        let previous = self.traits.console.bonus;
        if previous == bonus {
            return;
        }
        for (id, add) in [(previous, false), (bonus, true)] {
            if let Some(id) = id {
                update_count(
                    &mut self.traits.counts,
                    &mut self.traits.changes,
                    self.effects.trait_cap(),
                    &self.catalog,
                    id,
                    add,
                    1,
                );
            }
        }
        self.traits.console.bonus = bonus;
    }

    pub(crate) fn record_console_acquisition(&mut self, character: CharacterId, count: u32) {
        if self.silver_wolf_console().is_empty() || self.catalog.s2_role(character) != Some(ROLE) {
            return;
        }
        for (id, chance) in [(353301, 30), (353401, 45)] {
            if self.active_console().contains(&id) {
                self.traits
                    .console
                    .rolls
                    .extend(std::iter::repeat_n(chance, count as usize));
            }
        }
    }

    /// 商店与奖励共用。复制产生的副本不递归抽取。
    pub fn resolve_silver_wolf_copies(&mut self, mut below: impl FnMut(usize) -> usize) {
        let rolls = std::mem::take(&mut self.traits.console.rolls);
        if let Some(owner) = self.catalog.s2_character(ROLE) {
            for chance in rolls {
                if below(100) < usize::from(chance) {
                    self.place_reward_character(owner);
                }
            }
        }
    }

    pub fn silver_wolf_trotter_percent(&self, kind: NodeKind) -> u8 {
        if matches!(kind, NodeKind::Boss | NodeKind::Supply) {
            return 0;
        }
        if self.active_console().contains(&353505) {
            30
        } else if self.active_console().contains(&353405) {
            15
        } else {
            0
        }
    }

    pub fn silver_wolf_weakening(&self, node: &str) -> u8 {
        let key = match node.as_bytes() {
            [plane, b'-', step] if plane.is_ascii_digit() && step.is_ascii_digit() => {
                crate::route::NodeId(plane - b'0', step - b'0')
            }
            _ => crate::route::NodeId(0, 0),
        };
        self.weakening_at(key)
    }
    pub(crate) fn weakening_at(&self, node: crate::route::NodeId) -> u8 {
        if self.active_console().contains(&353503) {
            return 16;
        }
        self.traits
            .console
            .weakened
            .iter()
            .find_map(|&(id, percent)| (id == node).then_some(percent))
            .unwrap_or(0)
    }

    pub(crate) fn settle_console(
        &mut self,
        remaining: impl Iterator<Item = RouteNode> + Clone,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        if self.silver_wolf_console().is_empty() {
            return;
        }
        let Some(owner) = self.console_owner() else {
            self.resolve_silver_wolf_copies(below);
            return;
        };
        let mut rewards = Vec::new();
        for slot in 0..self.console_for(owner).len() {
            let id = self.console_for(owner)[slot];
            self.traits.console.battles[slot] = self.traits.console.battles[slot].saturating_add(1);
            let n = self.traits.console.battles[slot];
            match id {
                353301 | 353401 if n.is_multiple_of(3) => rewards.push(self.unit(owner).character),
                353303 | 353403 if n.is_multiple_of(2) && (id == 353403 || n <= 4) => {
                    let nodes: Vec<_> = remaining
                        .clone()
                        .filter(|node| {
                            matches!(
                                node.kind,
                                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss
                            ) && self.weakening_at(node.key) == 0
                        })
                        .collect();
                    if !nodes.is_empty() {
                        let node = nodes[below(nodes.len())];
                        self.traits
                            .console
                            .weakened
                            .push((node.key, if id == 353303 { 8 } else { 12 }));
                    }
                }
                353501 => {
                    let allies: Vec<_> = self
                        .field()
                        .iter()
                        .flatten()
                        .copied()
                        .filter(|&unit| unit != owner && !self.is_summoned(unit))
                        .map(|unit| self.unit(unit).character)
                        .filter(|&c| self.character_cost(c) <= 4)
                        .collect();
                    if !allies.is_empty() {
                        rewards.push(allies[below(allies.len())]);
                    }
                }
                353407 | 353507 if n.is_multiple_of(2) => {
                    let tiers = if id == 353407 { 3 } else { 5 };
                    let pool: Vec<_> =
                        (0..tiers)
                            .flat_map(|tier| self.catalog.tier_range(tier))
                            .map(|i| self.catalog.id_at(i))
                            .filter(|&c| {
                                self.catalog.get(c).innate_traits.iter().any(|&t| {
                                    self.catalog.trait_definition(t).s2_id == Some(100302)
                                })
                            })
                            .collect();
                    if !pool.is_empty() {
                        rewards.push(pool[below(pool.len())]);
                    }
                }
                _ => {}
            }
        }
        for character in rewards {
            self.grant_reward_character(character);
        }
        self.resolve_silver_wolf_copies(below);
    }
}

#[cfg(test)]
mod offer_tests {
    use super::*;

    #[test]
    fn glove_has_one_percent_in_each_slot_and_cannot_repeat() {
        let mut seen = [0; 2];
        for roll in 0..100 {
            let options = draw_console(3, &mut |n| if n == 100 { roll } else { 0 });
            assert_ne!(options[0], options[1]);
            for (i, id) in options.into_iter().enumerate() {
                seen[i] += usize::from(id == GLOVE);
            }
        }
        assert_eq!(seen, [1, 1]);
    }

    #[test]
    fn every_ordinary_pair_is_reachable_once_in_each_order() {
        for (star, count) in [(1, 4), (2, 8), (3, 8)] {
            let mut all = std::collections::BTreeSet::new();
            for first in 0..count {
                for second in 0..count - 1 {
                    let pair = draw_console(star, &mut |n| {
                        if n == 100 {
                            99
                        } else if n == count {
                            first
                        } else {
                            second
                        }
                    });
                    assert_ne!(pair[0], pair[1]);
                    for id in pair {
                        assert_eq!(
                            currency_wars_rules::silver_wolf_console_star(id.number()),
                            Some(star)
                        );
                    }
                    assert!(all.insert(pair.map(ConsoleId::number)));
                }
            }
        }
    }
}
