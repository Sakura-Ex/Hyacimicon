use super::{Consumable, ConsumableId, Equipment, EquipmentKind, EquipmentLocation, Items};
use crate::RunState;

/// 阿哈专属实例。普通装备的实例编号不能直接传给 equip_aha。
/// ```compile_fail
/// fn equip(run: &mut run_core::RunState, normal: u32) { run.equip_aha(normal); }
/// ```
/// ```compile_fail
/// fn equip(run: &mut run_core::RunState, aha: run_core::AhaEquipmentId, unit: run_core::UnitId) {
///     run.equip_from_bag(aha, unit);
/// }
/// ```
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AhaEquipmentId(u32);

#[cfg(feature = "diagnostics")]
impl AhaEquipmentId {
    pub(crate) fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AhaEquipment {
    pub instance_id: AhaEquipmentId,
    pub definition_id: u32,
}

pub(crate) enum AhaWear {
    Equipped,
    Combined {
        base: AhaEquipment,
        material: AhaEquipment,
    },
}

#[derive(Clone, Debug)]
pub(super) struct Reforge {
    furnace: ConsumableId,
    target: AhaEquipmentId,
    offers: [u32; 4],
}

impl Items {
    pub(super) fn forget_shared_id(&mut self, id: u32) {
        self.shared_aha.retain(|piece| piece.instance_id.0 != id);
    }

    pub(super) fn forget_shared_aha(&mut self, index: usize) {
        if !self.shared_aha.is_empty() {
            self.forget_shared_id(self.equipment[index].instance_id);
        }
    }

    pub(super) fn return_shared_aha(&mut self, piece: Equipment) -> bool {
        let Some(index) = self
            .shared_aha
            .iter()
            .position(|x| x.instance_id.0 == piece.instance_id)
        else {
            return false;
        };
        let original = self.shared_aha.swap_remove(index);
        if original.definition_id != piece.definition_id {
            return false;
        }
        self.aha_bag.push(original);
        true
    }

    pub(crate) fn aha_definitions(&self, kind: EquipmentKind) -> &[u32] {
        self.catalog.reforge_pool.definitions(kind)
    }

    pub(crate) fn upgrade_aha(
        &mut self,
        card: ConsumableId,
        target: AhaEquipmentId,
        slots: &mut [Option<AhaEquipment>],
    ) -> bool {
        let Some(index) = self.consumable_index(card, Consumable::AhaPrivilegeCard) else {
            return false;
        };
        let Some(slot) = slots
            .iter_mut()
            .find(|s| s.is_some_and(|piece| piece.instance_id == target))
        else {
            return false;
        };
        let mut piece = slot.unwrap();
        if self.catalog.kind(piece.definition_id) != Some(EquipmentKind::Advanced) {
            return false;
        }
        let Some(&upgrade) = self.catalog.privilege_upgrades.get(&piece.definition_id) else {
            return false;
        };
        piece.definition_id = upgrade;
        *slot = None;
        self.aha_bag.push(piece);
        self.aha_reforges.retain(|draw| draw.target != target);
        self.consumables.remove(index);
        true
    }

    /// 已查看的熔炉与装备组合，使用或移除时随缓存失效。
    pub(crate) fn revealed_reforges(
        &self,
    ) -> impl Iterator<Item = (ConsumableId, AhaEquipmentId, [u32; 4])> + '_ {
        self.aha_reforges
            .iter()
            .map(|draw| (draw.furnace, draw.target, draw.offers))
    }

    pub(crate) fn view_aha_reforge(
        &mut self,
        furnace: ConsumableId,
        target: AhaEquipment,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; 4]> {
        self.consumable_index(furnace, Consumable::AhaFurnace)?;
        let id = target.instance_id;
        if let Some(draw) = self
            .aha_reforges
            .iter()
            .find(|r| r.furnace == furnace && r.target == id)
        {
            return Some(draw.offers);
        }
        let offers = self
            .catalog
            .reforge_pool
            .replacements(target.definition_id, below)?;
        self.aha_reforges.push(Reforge {
            furnace,
            target: id,
            offers,
        });
        Some(offers)
    }

    pub(crate) fn reforge_aha(
        &mut self,
        furnace: ConsumableId,
        target: &mut AhaEquipment,
        choice: usize,
    ) -> bool {
        let Some(index) = self.consumable_index(furnace, Consumable::AhaFurnace) else {
            return false;
        };
        let Some(&definition) = self
            .aha_reforges
            .iter()
            .find(|r| r.furnace == furnace && r.target == target.instance_id)
            .and_then(|r| r.offers.get(choice))
        else {
            return false;
        };
        target.definition_id = definition;
        self.consumables.remove(index);
        self.aha_reforges
            .retain(|r| r.furnace != furnace && r.target != target.instance_id);
        true
    }

    fn new_aha_piece(&mut self, definition_id: u32) -> AhaEquipment {
        AhaEquipment {
            instance_id: AhaEquipmentId(self.next_equipment_id()),
            definition_id,
        }
    }

    pub(crate) fn initial_aha_gear(
        &mut self,
        mut below: impl FnMut(usize) -> usize,
    ) -> Option<[AhaEquipment; 3]> {
        let pool = self.aha_definitions(EquipmentKind::Basic);
        if pool.is_empty() {
            return None;
        }
        let ids: [u32; 3] = std::array::from_fn(|_| pool[below(pool.len())]);
        Some(ids.map(|id| self.new_aha_piece(id)))
    }

    pub(crate) fn wear_aha(
        &mut self,
        id: AhaEquipmentId,
        slots: &mut [Option<AhaEquipment>],
    ) -> Option<AhaWear> {
        let index = self
            .aha_bag
            .iter()
            .position(|piece| piece.instance_id == id)?;
        let incoming = self.aha_bag[index].definition_id;
        if self.catalog.kind(incoming) == Some(EquipmentKind::Basic) {
            for held in slots.iter_mut().flatten() {
                if self.catalog.kind(held.definition_id) == Some(EquipmentKind::Basic)
                    && let Some(product) = self.catalog.product(held.definition_id, incoming)
                    && self.catalog.kind(product) == Some(EquipmentKind::Advanced)
                {
                    let base = *held;
                    held.definition_id = product;
                    self.aha_reforges
                        .retain(|r| r.target != held.instance_id && r.target != id);
                    return Some(AhaWear::Combined {
                        base,
                        material: self.aha_bag.remove(index),
                    });
                }
            }
        }
        let empty = slots.iter_mut().find(|slot| slot.is_none())?;
        *empty = Some(self.aha_bag.remove(index));
        Some(AhaWear::Equipped)
    }

    // 原件可以位于任一阿哈栏，也可以作为未再加工的借件穿在普通角色身上。
    fn replace_aha_piece(
        &mut self,
        slots: &mut [Option<AhaEquipment>],
        current: AhaEquipmentId,
        replacement: AhaEquipment,
    ) -> bool {
        if let Some(piece) = slots
            .iter_mut()
            .flatten()
            .chain(&mut self.aha_bag)
            .find(|item| item.instance_id == current)
        {
            *piece = replacement;
        } else {
            let Some(loan) = self
                .shared_aha
                .iter_mut()
                .find(|item| item.instance_id == current)
            else {
                return false;
            };
            let Some(worn) = self.equipment.iter_mut().find(|item| {
                item.instance_id == current.0 && item.definition_id == loan.definition_id
            }) else {
                return false;
            };
            *loan = replacement;
            worn.instance_id = replacement.instance_id.0;
            worn.definition_id = replacement.definition_id;
        }
        self.aha_reforges.retain(|r| r.target != current);
        true
    }

    // 先穿的部件保留合成后的编号。初始件后穿时，先按额外部件的编号找回成品，再拆回原实例。
    pub(crate) fn replace_aha_starters(
        &mut self,
        slots: &mut [Option<AhaEquipment>],
        initial: [(AhaEquipmentId, Option<AhaEquipment>); 3],
        definitions: [u32; 3],
    ) {
        for ((instance_id, extra), definition_id) in initial.into_iter().zip(definitions) {
            let replacement = AhaEquipment {
                instance_id,
                definition_id,
            };
            let found = self.replace_aha_piece(slots, instance_id, replacement)
                || extra.is_some_and(|e| self.replace_aha_piece(slots, e.instance_id, replacement));
            if found && let Some(mut material) = extra {
                // 两件初始件互相合成时，被拆回背包的那件也要按自己的模板位置替换。
                if let Some(i) = initial
                    .iter()
                    .position(|&(id, _)| id == material.instance_id)
                {
                    material.definition_id = definitions[i];
                }
                self.aha_bag.push(material);
            }
        }
    }

    pub(crate) fn strip_aha(
        &mut self,
        id: ConsumableId,
        slots: &mut [Option<AhaEquipment>],
    ) -> bool {
        let Some(index) = self.consumable_index(id, Consumable::AhaRemovalWrench) else {
            return false;
        };
        if slots.iter().all(Option::is_none) {
            return false;
        }
        self.aha_bag
            .extend(slots.iter_mut().filter_map(Option::take));
        self.consumables.remove(index);
        true
    }
}

impl RunState {
    /// 独乐乐不如众乐乐。角色沿用普通穿戴限制和合装顺序，卸下未加工的原件时退回阿哈栏。
    pub fn equip_aha_on_character(&mut self, id: AhaEquipmentId, unit: crate::UnitId) -> bool {
        if self.effects.shop().shared_aha.is_none()
            || !self.has_unit(unit)
            || self.is_summoned(unit)
        {
            return false;
        }
        let Some(index) = self.items.aha_bag.iter().position(|x| x.instance_id == id) else {
            return false;
        };
        let piece = self.items.aha_bag[index];
        // 两个栏共用装备实例编号。穿戴失败时仅清除本次临时放入的原件。
        let definition_id = self.convert_equipment(piece.definition_id);
        self.items.equipment.push(Equipment {
            instance_id: id.0,
            definition_id,
            location: EquipmentLocation::Bag,
        });
        if !self.equip_from_bag(id.0, unit) {
            self.items.equipment.pop();
            return false;
        }
        self.items.aha_bag.remove(index);
        self.items.aha_reforges.retain(|r| r.target != id);
        if self.equipment().last().is_some_and(|item| {
            item.instance_id == id.0 && item.definition_id == piece.definition_id
        }) {
            self.items.shared_aha.push(piece);
        }
        true
    }

    pub fn aha_bag(&self) -> &[AhaEquipment] {
        &self.items.aha_bag
    }

    /// 以对应简易或进阶定义创建阿哈版装备，放入专属部品栏。
    pub fn add_aha_equipment(&mut self, definition_id: u32) -> Option<AhaEquipmentId> {
        if super::implant::is_implant(definition_id) {
            return None;
        }
        if !matches!(
            self.items.catalog.kind(definition_id),
            Some(EquipmentKind::Basic | EquipmentKind::Advanced)
        ) {
            return None;
        }
        let piece = self.items.new_aha_piece(definition_id);
        self.items.aha_bag.push(piece);
        Some(piece.instance_id)
    }
}
