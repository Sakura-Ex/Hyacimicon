use super::{TraitId, update_count};
use crate::{
    CharacterId, RunState, UnitId,
    route::{NodeKind, ROUTE},
};

const ROLE: u32 = 150602;

#[derive(Clone, Debug, Default)]
pub(super) struct Console {
    choices: Vec<u32>,
    battles: [usize; 3],
    bonus: Option<TraitId>,
    rolls: Vec<u8>,
    weakened: Vec<(&'static str, u8)>,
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
                    &self.catalog,
                    id,
                    add,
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
                    self.grant_reward_character(owner);
                }
            }
        }
        self.traits.console.rolls.clear();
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

    pub(crate) fn settle_console(&mut self, index: usize, below: &mut impl FnMut(usize) -> usize) {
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
            self.traits.console.battles[slot] += 1;
            let n = self.traits.console.battles[slot];
            match id {
                353301 | 353401 if n.is_multiple_of(3) => rewards.push(self.unit(owner).character),
                353303 | 353403 if n.is_multiple_of(2) && (id == 353403 || n <= 4) => {
                    let nodes: Vec<_> = ROUTE[index + 1..]
                        .iter()
                        .filter(|node| {
                            matches!(
                                node.kind,
                                NodeKind::Battle | NodeKind::Encounter | NodeKind::Boss
                            ) && self.silver_wolf_weakening(node.id) == 0
                        })
                        .collect();
                    if !nodes.is_empty() {
                        let node = nodes[below(nodes.len())];
                        self.traits
                            .console
                            .weakened
                            .push((node.id, if id == 353303 { 8 } else { 12 }));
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
