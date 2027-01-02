//! 星徽随在场实例生效。普通角色和佩佩共用穿戴记录，额外羁绊仍按角色登记。
use super::update_count;
use crate::{
    CharacterId, RunState, board::FieldOccupant, generated_run_catalog::star_emblem,
    items::EquipmentLocation, traits::TraitId,
};

type Numbers = [Option<u32>; 3];

#[derive(Clone, Debug)]
pub(super) struct WornEmblems {
    owner: FieldOccupant,
    numbers: Numbers,
}

impl RunState {
    pub(crate) fn has_non_emblem_trait(&self, character: CharacterId, id: TraitId) -> bool {
        self.catalog.get(character).innate_traits.contains(&id)
            || self.traits.extra_traits(character).contains(&id)
            || self.traits.imbibitor_contributes(character, id)
    }

    pub(super) fn worn_emblems(&self, character: CharacterId) -> impl Iterator<Item = u32> + '_ {
        self.traits.emblems.iter()
            .find(|set| matches!(set.owner, FieldOccupant::Unit(unit) if self.unit(unit).character == character))
            .into_iter()
            .flat_map(|set| set.numbers.into_iter().flatten())
    }

    pub(super) fn wears_trait(&self, character: CharacterId, id: TraitId) -> bool {
        self.catalog
            .trait_definition(id)
            .s2_id
            .is_some_and(|number| self.worn_emblems(character).any(|n| n == number))
    }

    fn equipped_emblems(&self, owner: FieldOccupant) -> Numbers {
        let equipment = match owner {
            FieldOccupant::Npc(id) => self.board.npc_equipment(id),
            FieldOccupant::Unit(unit) => {
                if self.items.equipment().is_empty() || !self.board.field().contains(&Some(unit)) {
                    return [None; 3];
                }
                let mut slots = [None; 3];
                for piece in self.items.equipment() {
                    if let EquipmentLocation::Equipped { unit: who, slot } = piece.location
                        && who == unit
                    {
                        slots[slot] = Some(piece.definition_id);
                    }
                }
                slots
            }
        };
        let mut numbers = [None; 3];
        for (slot, item) in equipment.into_iter().enumerate() {
            if let Some(emblem) = item.and_then(star_emblem)
                && !numbers[..slot].contains(&Some(emblem.trait_number))
            {
                numbers[slot] = Some(emblem.trait_number);
            }
        }
        numbers
    }

    // 上下阵和装备变动都只核对本次变化的成员。换槽或移走一枚重复星徽时保留原有贡献。
    pub(super) fn update_emblems(&mut self, owner: FieldOccupant) -> bool {
        let next = self.equipped_emblems(owner);
        let sets = &mut self.traits.emblems;
        let previous = if let Some(index) = sets.iter().position(|set| set.owner == owner) {
            if next == [None; 3] {
                sets.swap_remove(index).numbers
            } else {
                std::mem::replace(&mut sets[index].numbers, next)
            }
        } else {
            if next == [None; 3] {
                return false;
            }
            sets.push(WornEmblems {
                owner,
                numbers: next,
            });
            [None; 3]
        };
        if previous == next {
            return false;
        }
        let contribution = match owner {
            FieldOccupant::Unit(unit) => self.trait_contribution(self.unit(unit).character),
            FieldOccupant::Npc(_) => super::Contribution::Normal,
        };
        let mut changed = false;
        for (current, other, add) in [(previous, next, false), (next, previous, true)] {
            for number in current.into_iter().flatten() {
                if other.contains(&Some(number)) {
                    continue;
                }
                let Some(id) = self.catalog.s2_trait(number) else {
                    continue;
                };
                if let FieldOccupant::Unit(unit) = owner
                    && self.has_non_emblem_trait(self.unit(unit).character, id)
                {
                    continue;
                }
                if !add && let FieldOccupant::Unit(unit) = owner {
                    self.return_incompatible_implant(unit);
                }
                update_count(
                    &mut self.traits.counts,
                    &mut self.traits.changes,
                    self.effects.trait_cap(),
                    &self.catalog,
                    id,
                    add,
                    contribution.members(&self.catalog, id),
                );
                changed = true;
            }
        }
        changed
    }

    pub(crate) fn start_apprentice(&mut self) {
        if self.companion.effect() == 103001 {
            self.add_npc(201, [None; 3]);
            self.sync_trait_effects();
        }
    }

    // 4.8 103001 和 GridFightNpcConfig 201。先扣掉自己上一次的贡献，
    // 否则星徽能自行维持高档，其他羁绊追平后也无法切换。
    pub(super) fn sync_apprentice(&mut self) {
        if self.companion.effect() != 103001 {
            return;
        }
        let Some(&npc) = self.board.npcs().iter().find(|n| n.npc_id == 201) else {
            return;
        };
        let previous = npc.equipment[0];
        let best = (0..self.catalog.trait_count())
            .filter_map(|i| {
                let id = TraitId::from_index(i);
                let def = self.catalog.trait_definition(id);
                let item = def.emblem()?;
                let members = self.traits.status(id).members - usize::from(previous == Some(item));
                let layer = def.active_threshold(members, self.effects.trait_cap());
                // 暂以门槛、人数、较小编号依次决定最高层级。只调用一次 update_emblems。
                (layer > 0).then_some((layer, members, std::cmp::Reverse(item)))
            })
            .max()
            .map(|(_, _, item)| item.0);
        if best != previous {
            self.board.set_apprentice_emblem(npc.id, best);
            self.update_emblems(FieldOccupant::Npc(npc.id));
        }
    }

    pub(crate) fn sync_emblems(&mut self, owner: FieldOccupant) {
        if self.update_emblems(owner) {
            self.sync_trait_effects();
        }
    }

    pub(crate) fn move_emblem(&mut self, from: EquipmentLocation, to: EquipmentLocation) {
        let mut changed = false;
        for location in [from, to] {
            if let EquipmentLocation::Equipped { unit, .. } = location {
                changed |= self.update_emblems(FieldOccupant::Unit(unit));
            }
        }
        if changed {
            self.sync_trait_effects();
        }
    }

    pub(crate) fn sync_equipped_emblems(&mut self, unit: crate::UnitId) {
        self.sync_emblems(FieldOccupant::Unit(unit));
    }

    // 仅在光环生效或失效时遍历当前角色的原始归属。换位和穿戴仍沿用逐项增减。
    pub(crate) fn change_contribution(
        &mut self,
        ch: CharacterId,
        rule: super::Contribution,
        active: bool,
    ) {
        if rule == super::Contribution::Normal
            || !self.character_is_fielded(ch)
            || self
                .twin_dragons()
                .is_some_and(|(_, back)| self.unit(back).character == ch)
        {
            return;
        }
        for i in 0..self.catalog.trait_count() {
            let id = TraitId::from_index(i);
            let amount = rule.members(&self.catalog, id);
            if amount == 1 || (!self.has_non_emblem_trait(ch, id) && !self.wears_trait(ch, id)) {
                continue;
            }
            super::update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                active == (amount > 1),
                1,
            );
        }
        self.sync_trait_effects();
    }
}

#[cfg(test)]
mod tests;
