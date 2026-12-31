//! 节点内保留骰子点数。客制化服务按实际穿戴者和前后台站位解释点数。
use super::{Equipment, EquipmentKind, EquipmentLocation};
use crate::{
    RunState, UnitId,
    catalog::S2RoleId,
    generated_run_catalog::{DICE, PRIVILEGE_DICE, recommended_equipment},
};

#[derive(Clone, Debug)]
pub(super) struct DiceRoll {
    owner: u32,
    definition: u32,
    instances: [u32; 2],
    result: Roll,
}

#[derive(Clone, Debug)]
enum Roll {
    Gear([u32; 2]),
    Recommended([usize; 2]),
}

impl RunState {
    pub(super) fn recommendations(&self, unit: UnitId, back: bool) -> Option<&'static [u32; 6]> {
        let role = self.catalog.s2_role(self.unit(unit).character)?;
        recommended_equipment(S2RoleId(role), back)
    }

    pub(crate) fn roll_dice_gear(&mut self, draw: impl FnMut(usize) -> usize) {
        self.items.dice.clear();
        self.roll_new_dice(draw);
    }

    pub(super) fn roll_new_dice(&mut self, mut draw: impl FnMut(usize) -> usize) {
        let custom = self.effects.recommended_dice();
        let items = &mut self.items;
        for i in 0..items.equipment.len() {
            let item = items.equipment[i];
            let definition = item.definition_id;
            let kind = match definition {
                DICE => EquipmentKind::Advanced,
                PRIVILEGE_DICE => EquipmentKind::Privilege,
                _ => continue,
            };
            if items
                .dice
                .iter()
                .any(|r| r.owner == item.instance_id && r.definition == definition)
            {
                continue;
            }
            let result = if custom && definition == DICE {
                Roll::Recommended(crate::sampling::distinct_indices(6, &mut draw))
            } else {
                let pool = items.catalog.reforge_pool.definitions(kind);
                let excluded = pool.iter().position(|&id| id == definition);
                let eligible = pool.len() - usize::from(excluded.is_some());
                if eligible == 0 {
                    continue;
                }
                Roll::Gear(std::array::from_fn(|_| {
                    let n = draw(eligible);
                    pool[n + usize::from(excluded.is_some_and(|index| n >= index))]
                }))
            };
            let instances = std::array::from_fn(|_| items.next_equipment_id());
            items.dice.push(DiceRoll {
                owner: item.instance_id,
                definition,
                instances,
                result,
            });
        }
    }

    pub(crate) fn append_dice_gear(&self, ordered: &mut Vec<Equipment>) {
        for roll in &self.items.dice {
            let Some(EquipmentLocation::Equipped { unit, .. }) = ordered
                .iter()
                .find(|item| {
                    item.instance_id == roll.owner && item.definition_id == roll.definition
                })
                .map(|item| item.location)
            else {
                continue;
            };
            let gear = match roll.result {
                Roll::Gear(items) => items,
                Roll::Recommended(indices) => {
                    let Some(list) = self.recommendations(unit, self.back().contains(&Some(unit)))
                    else {
                        continue;
                    };
                    indices.map(|index| list[index])
                }
            };
            for (index, definition_id) in gear.into_iter().enumerate() {
                ordered.push(Equipment {
                    instance_id: roll.instances[index],
                    definition_id,
                    location: EquipmentLocation::Equipped {
                        unit,
                        slot: index + 1,
                    },
                });
            }
        }
    }
}
