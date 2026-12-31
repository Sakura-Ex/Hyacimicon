//! 星徽随在场实例生效。普通角色和佩佩共用穿戴记录，额外羁绊仍按角色登记。
use super::update_count;
use crate::{
    CharacterId, EquipmentLocation, FieldOccupant, RunState, TraitId,
    generated_run_catalog::star_emblem,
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
            || self.extra_traits(character).contains(&id)
            || self.imbibitor_contributes(character, id)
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

    // 观测和投影仪可指向备战席、溢出格的同名卡。只有上阵实例参与人数统计。
    pub(crate) fn card_trait_ids(&self, unit: crate::UnitId) -> Vec<u32> {
        let character = self.unit(unit).character;
        if self.field().contains(&Some(unit)) {
            return self.battle_trait_ids(character);
        }
        let numbers = self.equipped_emblems(FieldOccupant::Unit(unit));
        self.trait_ids_with_emblems(character, numbers.into_iter().flatten())
    }

    fn equipped_emblems(&self, owner: FieldOccupant) -> Numbers {
        let equipment = match owner {
            FieldOccupant::Npc(id) => self.board.npc_equipment(id),
            FieldOccupant::Unit(unit) => {
                if self.equipment().is_empty() {
                    return [None; 3];
                }
                let mut slots = [None; 3];
                for piece in self.equipment() {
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
        let next = match owner {
            FieldOccupant::Unit(unit) if !self.field().contains(&Some(unit)) => [None; 3],
            _ => self.equipped_emblems(owner),
        };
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
    fn apprentice_choice(
        &self,
        members: impl Fn(TraitId) -> usize,
    ) -> Option<(&crate::Npc, Option<u32>)> {
        if self.companion.effect() != 103001 {
            return None;
        }
        let npc = self.npcs().iter().find(|n| n.npc_id == 201)?;
        let previous = npc.equipment[0];
        let best = (0..self.catalog.trait_count())
            .filter_map(|i| {
                let id = TraitId::from_index(i);
                let def = self.catalog.trait_definition(id);
                let item = def.emblem()?;
                let members = members(id) - usize::from(previous == Some(item));
                let layer = def.active_threshold(members, self.effects.trait_cap());
                // 暂以门槛、人数、较小编号依次决定最高层级。
                (layer > 0).then_some((layer, members, std::cmp::Reverse(item)))
            })
            .max()
            .map(|(_, _, item)| item.0);
        Some((npc, best))
    }

    // 试算时也要从所有候选中择徽。保留真实的 NPC 装备和人数变更记录。
    pub(super) fn members_after_apprentice_choice(
        &self,
        id: TraitId,
        members: impl Fn(TraitId) -> usize,
    ) -> usize {
        let count = members(id);
        if let Some(item) = self.catalog.trait_definition(id).emblem()
            && let Some((npc, next)) = self.apprentice_choice(members)
        {
            return count - usize::from(npc.equipment[0] == Some(item))
                + usize::from(next == Some(item));
        }
        count
    }

    pub(super) fn sync_apprentice(&mut self) {
        let Some((&npc, best)) = self.apprentice_choice(|id| self.trait_status(id).members) else {
            return;
        };
        if best != npc.equipment[0] {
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
}

#[cfg(test)]
mod tests {
    use crate::{
        CharacterCatalog, CharacterSpec, EquipmentLocation, Layout, Position::*, RunState,
        TraitKind, Unit,
    };

    #[test]
    fn emblems_follow_the_equipped_copy_and_do_not_duplicate_a_trait() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 2],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        catalog.bind_s2_roles(&[100402, 122502]).unwrap();
        let break_trait = catalog
            .define_s2_trait(200502, TraitKind::Style, [2])
            .unwrap();
        let traveler = catalog
            .define_s2_trait(100402, TraitKind::Faction, [1])
            .unwrap();
        let welt = catalog.character_id(1, 0);
        let fugue = catalog.character_id(1, 1);
        catalog.set_innate_traits(fugue, [break_trait]);
        let mut run = RunState::empty(
            Layout {
                field: 4,
                bench: 3,
                offers: 1,
            },
            catalog.into(),
        );
        run.set_shop_progress(2, 0);
        let [active, copy, native] = [welt, welt, fugue].map(|character| {
            run.insert_unit(Unit {
                character,
                stars: 1,
            })
        });
        run.set_position(Field(0), Some(active)).unwrap();
        run.set_position(Bench(0), Some(copy)).unwrap();
        run.set_position(Field(1), Some(native)).unwrap();
        let [first, duplicate, other] =
            [355200502, 355200502, 355100402].map(|item| run.add_equipment(item));
        assert!(!run.equip_from_bag(first, native));
        assert!(!run.equip_from_bag(other, native));
        assert!(run.equip_from_bag(first, copy));
        assert!(!run.equip_from_bag(duplicate, copy));
        assert!(run.equip_from_bag(other, copy));
        assert_eq!(run.trait_status(break_trait).members, 1);
        assert!(run.battle_trait_ids(welt).is_empty());
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(run.trait_status(break_trait).active_threshold, 2);
        assert_eq!(run.trait_status(traveler).members, 1);
        assert_eq!(run.battle_trait_ids(welt), [200502, 100402]);
        let mut merged = run.clone();
        assert!(merged.equip_from_bag(duplicate, active));
        merged.grant_reward_character(welt);
        assert_eq!(merged.unit(copy).stars, 2);
        assert_eq!(merged.trait_status(break_trait).members, 2);
        assert!(
            merged.equipment().iter().any(
                |item| item.instance_id == duplicate && item.location == EquipmentLocation::Bag
            )
        );
        merged.grant_consumable(crate::Consumable::RemovalWrench);
        assert!(merged.use_removal_wrench(copy));
        assert_eq!(merged.trait_status(break_trait).members, 1);
        assert_eq!(merged.trait_status(traveler).members, 0);
        assert!(merged.equip_from_bag(first, copy));
        merged.grant_consumable(crate::Consumable::Furnace);
        assert!(merged.use_furnace(crate::ReforgeTarget::Character(copy), |_| unreachable!()));
        assert_eq!(merged.trait_status(break_trait).members, 1);

        assert!(run.equip_from_bag(duplicate, active));
        run.add_extra_trait(welt, break_trait);
        for id in [first, duplicate] {
            assert!(
                run.equipment().iter().any(
                    |piece| piece.instance_id == id && piece.location == EquipmentLocation::Bag
                )
            );
        }
        assert_eq!(run.trait_status(traveler).members, 1);
        assert_eq!(run.trait_status(break_trait).members, 2);
        assert!(!run.equip_from_bag(first, copy));
        run.remove_extra_trait(welt, break_trait);
        assert_eq!(run.trait_status(break_trait).members, 1);
        run.sell_unit(copy);
        assert_eq!(run.trait_status(traveler).members, 0);
        assert_eq!(run.drain_trait_changes().count(), 0);

        // 先消耗下标更小的材料，成品仍沿用身上材料的实例。
        let [b, a] = [350602, 350207].map(|item| run.add_equipment(item));
        let mut repeated = run.clone();
        assert!(repeated.equip_from_bag(first, active));
        for (state, unit) in [(&mut run, native), (&mut repeated, active)] {
            assert!(state.equip_from_bag(a, unit));
            assert!(state.equip_from_bag(b, unit));
            assert!(!state.equipment().iter().any(|piece| piece.instance_id == b));
            let result = state
                .equipment()
                .iter()
                .find(|piece| piece.instance_id == a)
                .unwrap();
            assert_eq!(result.definition_id, 355200502);
            assert_eq!(result.location, EquipmentLocation::Bag);
            assert_eq!(state.trait_status(break_trait).members, 1);
        }
        assert!(run.equip_from_bag(a, active));
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(run.trait_status(break_trait).members, 2);
    }
}
