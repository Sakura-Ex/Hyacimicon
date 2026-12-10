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

    fn location_available(&self, location: EquipmentLocation, instance: u32) -> bool {
        match location {
            EquipmentLocation::Bag => true,
            EquipmentLocation::Equipped { unit, .. } => {
                self.unit(unit).is_some()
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
