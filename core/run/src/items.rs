use crate::{RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentLocation {
    Bag,
    Equipped { unit: UnitId, slot: usize },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    pub instance_id: u32,
    pub definition_id: u32,
    pub location: EquipmentLocation,
}

#[derive(Clone, Debug)]
pub(crate) struct Items {
    equipment: Vec<Equipment>,
    crystals: Box<[u32]>,
}

impl Items {
    pub(crate) fn return_to_bag(&mut self, owner: UnitId) {
        let mut returned = Vec::new();
        self.equipment.retain(|item| {
            if let EquipmentLocation::Equipped { unit, slot } = item.location {
                if unit == owner {
                    returned.push((slot, *item));
                    return false;
                }
            }
            true
        });
        returned.sort_unstable_by_key(|(slot, _)| *slot);
        for (_, mut item) in returned {
            item.location = EquipmentLocation::Bag;
            self.equipment.push(item);
        }
    }

    pub(crate) fn empty(kinds: usize) -> Self {
        Self {
            equipment: Vec::new(),
            crystals: vec![0; kinds].into(),
        }
    }
}

impl RunState {
    pub fn crystals(&self) -> &[u32] {
        &self.items.crystals
    }
    pub fn set_crystals(&mut self, kind: usize, count: u32) {
        self.items.crystals[kind] = count;
    }
    pub fn equipment(&self) -> &[Equipment] {
        &self.items.equipment
    }

    pub fn add_equipment(&mut self, item: Equipment) {
        debug_assert!(
            self.equipment()
                .iter()
                .all(|held| held.instance_id != item.instance_id),
            "duplicate equipment instance ID: {}",
            item.instance_id
        );
        debug_assert!(self.location_available(item.location, item.instance_id));
        self.items.equipment.push(item);
    }

    /// index 是 equipment() 切片中的位置。
    pub fn set_equipment_location(&mut self, index: usize, location: EquipmentLocation) {
        debug_assert!(self.location_available(location, self.equipment()[index].instance_id));
        self.items.equipment[index].location = location;
    }

    pub fn remove_equipment(&mut self, index: usize) -> Equipment {
        self.items.equipment.remove(index)
    }

    /// 依角色与原装备槽排序；产物占用较早材料的位置，再将前三件装回角色。
    pub(crate) fn merge_equipment(
        &mut self,
        keep: UnitId,
        consumed: &[UnitId],
        recipe: &impl Fn(u32, u32) -> Option<u32>,
    ) {
        let equipment = &mut self.items.equipment;
        let mut ordered = Vec::new();
        for (index, item) in equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit, slot } = item.location {
                let rank = if unit == keep {
                    0
                } else if let Some(i) = consumed.iter().position(|&id| id == unit) {
                    i + 1
                } else {
                    continue;
                };
                ordered.push((rank, slot, index));
            }
        }
        ordered.sort_unstable();
        let mut kept: Vec<usize> = Vec::new();
        let mut used = Vec::new();
        for (_, _, index) in ordered {
            let definition = equipment[index].definition_id;
            if let Some((earlier, product)) = kept.iter().find_map(|&previous| {
                recipe(equipment[previous].definition_id, definition)
                    .map(|product| (previous, product))
            }) {
                equipment[earlier].definition_id = product;
                used.push(index);
            } else {
                kept.push(index);
            }
        }
        for (slot, index) in kept.into_iter().enumerate() {
            equipment[index].location = if slot < 3 {
                EquipmentLocation::Equipped { unit: keep, slot }
            } else {
                EquipmentLocation::Bag
            };
        }
        used.sort_unstable();
        for index in used.into_iter().rev() {
            equipment.remove(index);
        }
    }

    fn location_available(&self, location: EquipmentLocation, instance: u32) -> bool {
        match location {
            EquipmentLocation::Bag => true,
            EquipmentLocation::Equipped { unit, .. } => {
                self.has_unit(unit)
                    && self
                        .equipment()
                        .iter()
                        .all(|e| e.instance_id == instance || e.location != location)
            }
        }
    }
}

#[cfg(all(test, debug_assertions))]
mod tests {
    use super::*;
    #[test]
    #[should_panic(expected = "duplicate equipment instance ID: 7")]
    fn duplicate_equipment_id_trips_debug_assertion() {
        let mut run = crate::tests::state();
        let item = Equipment {
            instance_id: 7,
            definition_id: 13,
            location: EquipmentLocation::Bag,
        };
        run.add_equipment(item);
        run.add_equipment(item);
    }
}
