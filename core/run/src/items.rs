mod aha;
pub(crate) use aha::AhaWear;
pub use aha::{AhaEquipment, AhaEquipmentId};
pub(crate) use crystal::Crystals;
pub(crate) mod crystal;
pub use crystal::{
    CrystalDrop, CrystalId, CrystalQuality, CrystalReward, GrantedCrystalReward, InvestmentCrystal,
};
mod equipment_box;
pub use equipment_box::{EquipmentBox, EquipmentBoxKind};
mod catalog;
mod craft;
pub use catalog::EquipmentCatalog;
mod implant;
mod pam;
pub(crate) use pam::PAM;
mod privilege;
mod projector;
mod wear;
pub use projector::ProjectorKind;
mod diamond;
mod dice;
mod investment;
mod spotlight;
mod templates;
mod temporary;
pub(crate) use diamond::WEALTH_DIAMOND;
pub use templates::TraitEquipment;
mod reforge;
pub(crate) use crate::generated_run_catalog::DICE;
pub use reforge::{EquipmentKind, ReforgePool, ReforgeTarget};

use crate::{
    RunState, UnitId,
    event::RunEvent,
    generated_run_catalog::{occupies_all_slots, star_emblem},
};

const EQUIPMENT_SLOTS: usize = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum Consumable {
    RemovalWrench,
    AhaRemovalWrench,
    AhaFurnace,
    AhaPrivilegeCard,
    PrecisionWrench,
    LuckyToken,
    EmployeeProjector,
    InternProjector,
    PerfectProjector,
    TrailblazeProjector,
    /// 350112，仅限一费开拓银轨成员。
    InternTrailblazeProjector,
    PerfectTrailblazeProjector,
    Furnace,
    PrivilegeCard,
    /// 350110，千星商会的可充能特权卡。
    ChamberCard,
    ChimeraProjector,
    ChimeraSnack,
    Other(u32),
}

/// 由当前对局在领取道具时签发。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableId(u32);

#[cfg(feature = "diagnostics")]
impl ConsumableId {
    pub(crate) fn number(self) -> u32 {
        self.0
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableInstance {
    pub id: ConsumableId,
    pub kind: Consumable,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentLocation {
    Bag,
    /// 场上角色独立的普通改件位。
    Implant {
        unit: UnitId,
    },
    Equipped {
        unit: UnitId,
        slot: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    pub instance_id: u32,
    pub definition_id: u32,
    pub location: EquipmentLocation,
}

impl Equipment {
    // 复制装备保留原持有者，改件使用独立位置。
    pub(crate) fn worn_by(&self, owner: UnitId) -> bool {
        matches!(self.location,EquipmentLocation::Equipped{unit,..} if unit==owner)
    }
}

#[derive(Clone, Debug, Default)]
pub(crate) struct Items {
    catalog: std::sync::Arc<EquipmentCatalog>,
    furnace_uses: u32,
    lucky_tokens: u32,
    projector_uses: [u32; ProjectorKind::ALL.len()],
    last_instance_id: u32,
    gold_trash_count: u8,
    first_advanced: Option<craft::FirstAdvanced>,
    templates: Option<Box<templates::Templates>>,
    equipment: Vec<Equipment>,
    dice: Vec<dice::DiceRoll>,
    diamonds: Vec<(diamond::DiamondSource, u8)>,
    aha_bag: Vec<AhaEquipment>,
    // 角色穿戴中的阿哈原件，以实例和定义同时匹配。合成、分解后的成品走普通装备规则。
    shared_aha: Vec<AhaEquipment>,
    aha_reforges: Vec<aha::Reforge>,
    removal_wrench_uses: u32,
    last_consumable_id: u32,
    consumables: Vec<ConsumableInstance>,
}

pub(crate) struct ReturnedEquipment {
    ordinary: std::ops::Range<usize>,
    aha: std::ops::Range<usize>,
}
impl ReturnedEquipment {
    pub(crate) fn is_empty(&self) -> bool {
        self.ordinary.is_empty() && self.aha.is_empty()
    }
}

impl Items {
    pub(crate) fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.catalog.kind(definition)
    }

    pub(crate) fn knows_equipment(&self, definition: u32) -> bool {
        self.kind(definition).is_some()
    }

    fn consumable_index(&self, id: ConsumableId, kind: Consumable) -> Option<usize> {
        self.consumables
            .iter()
            .position(|item| item.id == id && item.kind == kind)
    }

    fn next_equipment_id(&mut self) -> u32 {
        self.last_instance_id = self
            .last_instance_id
            .checked_add(1)
            .expect("equipment instance IDs exhausted");
        self.last_instance_id
    }

    fn bag_index(&self, instance_id: u32) -> Option<usize> {
        self.equipment.iter().position(|item| {
            item.instance_id == instance_id && item.location == EquipmentLocation::Bag
        })
    }

    // 升星合装会批量移除材料，先写入成品并记录是否需要重算人口。
    fn apply_recipe(&mut self, keep: usize, consume: usize, product: u32) -> bool {
        let first = std::mem::replace(&mut self.equipment[keep].definition_id, product);
        [first, self.equipment[consume].definition_id, product].contains(&WEALTH_DIAMOND)
    }

    pub(crate) fn return_to_bag(&mut self, owner: UnitId) -> ReturnedEquipment {
        self.return_slots_to_bag(owner, 0)
    }

    pub(crate) fn return_slots_to_bag(&mut self, owner: UnitId, first: usize) -> ReturnedEquipment {
        let mut slots = [None; EQUIPMENT_SLOTS];
        self.equipment.retain(|item| {
            if let EquipmentLocation::Equipped { unit, slot } = item.location
                && unit == owner
                && slot >= first
            {
                slots[slot] = Some(Equipment {
                    location: EquipmentLocation::Bag,
                    ..*item
                });
                return false;
            }
            true
        });
        let start = self.equipment.len();
        let aha = self.aha_bag.len();
        for piece in slots.into_iter().flatten() {
            if !self.return_shared_aha(piece) {
                self.equipment.push(piece);
            }
        }
        ReturnedEquipment {
            ordinary: start..self.equipment.len(),
            aha: aha..self.aha_bag.len(),
        }
    }
}

impl RunState {
    /// 初始化时传入共享定义表。后续动作直接查询该表。
    pub fn with_equipment_catalog(mut self, catalog: std::sync::Arc<EquipmentCatalog>) -> Self {
        self.items.catalog = catalog;
        self
    }

    /// 普通拆装扳手的剩余次数。道具栏在次数大于零时展示一叠。
    pub fn removal_wrench_uses(&self) -> u32 {
        self.items.removal_wrench_uses
    }

    /// 按领取顺序读取独立道具实例。普通扳手的叠数由 removal_wrench_uses 提供。
    pub fn consumables(&self) -> &[ConsumableInstance] {
        &self.items.consumables
    }

    /// 在花园中选中指定种类和星级的奇美拉，成功后消耗这件道具。
    pub fn use_garden_item(&mut self, item: ConsumableId, target: crate::Chimera) -> bool {
        let Some(index) = self
            .items
            .consumables
            .iter()
            .position(|entry| entry.id == item)
        else {
            return false;
        };
        if !self.apply_garden_item(self.items.consumables[index].kind, target) {
            return false;
        }
        self.items.consumables.remove(index);
        true
    }

    fn has_precision_wrench(&self) -> bool {
        self.consumables()
            .iter()
            .any(|c| c.kind == Consumable::PrecisionWrench)
    }

    pub(crate) fn grant_consumable(&mut self, item: Consumable) {
        self.grant_resolved(crate::ResolvedReward::Item(item));
    }

    pub(crate) fn receive_consumable(&mut self, item: Consumable) -> GrantedCrystalReward {
        if item == Consumable::RemovalWrench && self.has_precision_wrench() {
            self.credit(1);
            return GrantedCrystalReward::Coins(1);
        }
        self.store_consumable(item);
        GrantedCrystalReward::Item(item)
    }

    fn store_consumable(&mut self, item: Consumable) {
        let stack = match item {
            Consumable::RemovalWrench => Some(&mut self.items.removal_wrench_uses),
            Consumable::Furnace => Some(&mut self.items.furnace_uses),
            Consumable::LuckyToken => Some(&mut self.items.lucky_tokens),
            Consumable::EmployeeProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::Employee as usize])
            }
            Consumable::InternProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::Intern as usize])
            }
            Consumable::InternTrailblazeProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::InternTrailblaze as usize])
            }
            Consumable::TrailblazeProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::Trailblaze as usize])
            }
            Consumable::PerfectTrailblazeProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::PerfectTrailblaze as usize])
            }
            Consumable::PerfectProjector => {
                Some(&mut self.items.projector_uses[ProjectorKind::Perfect as usize])
            }
            _ => None,
        };
        if let Some(count) = stack {
            *count = count.saturating_add(1);
            return;
        }
        let next = self
            .items
            .last_consumable_id
            .checked_add(1)
            .expect("consumable IDs exhausted");
        self.items.last_consumable_id = next;
        self.items.consumables.push(ConsumableInstance {
            id: ConsumableId(next),
            kind: item,
        });
    }

    /// 备战卸装时优先使用可重复使用的精密扳手。
    pub fn use_wrench(&mut self, unit: UnitId) -> bool {
        if !self.has_unit(unit) {
            return false;
        }
        if self.has_precision_wrench() {
            self.remove_worn_equipment(unit)
        } else {
            self.use_removal_wrench(unit)
        }
    }

    fn remove_worn_equipment(&mut self, unit: UnitId) -> bool {
        if self.items.return_to_bag(unit).is_empty() {
            return false;
        }
        self.dispatch(RunEvent::EquipmentChanged(unit));
        true
    }

    /// 从道具栏消耗一把拆装扳手，将目标角色的装备按槽位顺序追加到部品栏。
    pub fn use_removal_wrench(&mut self, unit: UnitId) -> bool {
        if self.items.removal_wrench_uses == 0 || !self.remove_worn_equipment(unit) {
            return false;
        }
        self.items.removal_wrench_uses = self.items.removal_wrench_uses.saturating_sub(1);
        true
    }

    /// 使用指定的精密扳手卸下全部装备，该实例立即可再次使用。
    pub fn use_precision_wrench(&mut self, wrench: ConsumableId, unit: UnitId) -> bool {
        self.items
            .consumable_index(wrench, Consumable::PrecisionWrench)
            .is_some()
            && self.remove_worn_equipment(unit)
    }

    /// 当前可用的好运令牌数量，确认推荐装备后扣除。
    pub fn lucky_tokens(&self) -> u32 {
        self.items.lucky_tokens
    }

    pub(crate) fn lucky_token_options(
        &self,
        unit: UnitId,
        below: crate::effect::Draw<'_>,
    ) -> Option<[u32; 4]> {
        if self.lucky_tokens() == 0 || !self.has_unit(unit) || self.is_summoned(unit) {
            return None;
        }
        let role = crate::catalog::S2RoleId(self.catalog.s2_role(self.unit(unit).character)?);
        let back = self.back().contains(&Some(unit))
            || (!self.front().contains(&Some(unit))
                && crate::generated_run_catalog::bench_prefers_back(role));
        let list = crate::generated_run_catalog::recommended_equipment(role, back)?;
        Some(crate::sampling::distinct_indices(list.len(), below).map(|i| list[i]))
    }

    pub(crate) fn claim_lucky_token(&mut self, definition: u32) {
        self.items.lucky_tokens = self.items.lucky_tokens.saturating_sub(1);
        self.grant_equipment(definition);
    }

    pub(crate) fn rust_stacks(&self) -> u8 {
        if !self.has_affix(crate::affix::RUST) {
            return 0;
        }
        self.ordinary_bag_count(10) as u8
    }

    fn ordinary_bag_count(&self, limit: usize) -> usize {
        self.equipment()
            .iter()
            .filter(|e| {
                e.location == EquipmentLocation::Bag && !implant::is_implant(e.definition_id)
            })
            .take(limit)
            .count()
    }

    pub fn equipment(&self) -> &[Equipment] {
        &self.items.equipment
    }

    pub(crate) fn grant_equipment(&mut self, definition: u32) {
        self.grant_resolved(crate::ResolvedReward::Equipment(definition));
    }

    pub(crate) fn receive_equipment(&mut self, definition: u32) -> crate::GrantedCrystalReward {
        let definition = self.effects.received_item(definition);
        if let Some(kind) = self.effects.basic_box().or_else(|| {
            (self.companion.effect() == 110002).then_some(crate::EquipmentBoxKind::Basic)
        }) && self.items.catalog.kind(definition) == Some(EquipmentKind::Basic)
        {
            self.grant_reward_box(kind);
            return crate::GrantedCrystalReward::Box(kind);
        }
        let definition = self.companion.turbulent_item(definition);
        let definition = self.convert_equipment(definition);
        self.store_equipment(definition);
        crate::GrantedCrystalReward::Equipment(definition)
    }

    /// 在部品栏创建装备，返回本局签发的稳定实例 ID。
    pub fn add_equipment(&mut self, definition_id: u32) -> u32 {
        self.store_equipment(self.convert_equipment(definition_id))
    }

    fn store_equipment(&mut self, definition_id: u32) -> u32 {
        let id = self.items.add_equipment(definition_id);
        self.on_new_equipment(definition_id);
        if definition_id == WEALTH_DIAMOND {
            self.sync_diamonds();
        }
        id
    }
}
impl Items {
    pub(crate) fn add_equipment(&mut self, definition_id: u32) -> u32 {
        let instance_id = self.next_equipment_id();
        self.equipment.push(Equipment {
            instance_id,
            definition_id,
            location: EquipmentLocation::Bag,
        });
        instance_id
    }
}
impl RunState {
    /// 用两件部品栏装备的实例 ID 合成。成品装备沿用第一件的 ID，转为好运令牌时消耗两件材料。
    pub fn combine_in_bag(&mut self, first_id: u32, second_id: u32) -> bool {
        if first_id == second_id {
            return false;
        }
        let (Some(first), Some(second)) = (
            self.items.bag_index(first_id),
            self.items.bag_index(second_id),
        ) else {
            return false;
        };
        let Some(product) = self.items.catalog.product(
            self.equipment()[first].definition_id,
            self.equipment()[second].definition_id,
        ) else {
            return false;
        };
        self.combine_pair(first, second, product);
        true
    }

    fn refund_material(&mut self, first: usize, second: usize) {
        if self.companion.effect() != 110001 || self.companion.refunded {
            return;
        }
        if let Some(id) = [first, second]
            .map(|i| self.items.equipment[i].definition_id)
            .into_iter()
            .find(|&id| self.items.catalog.kind(id) == Some(EquipmentKind::Basic))
        {
            self.companion.refunded = true;
            self.grant_equipment(id);
        }
    }
    fn combine_pair(&mut self, keep: usize, consume: usize, product: u32) {
        if let Some(product) = self.craft_product(keep, consume, product) {
            let diamonds_changed = self.items.apply_recipe(keep, consume, product);
            self.items.equipment.remove(consume);
            let kept = keep - usize::from(consume < keep);
            let result = self.items.equipment[kept];
            if let EquipmentLocation::Equipped { unit, .. } = result.location {
                if !self.can_wear(unit, result) {
                    self.items.equipment[kept].location = EquipmentLocation::Bag;
                } else if occupies_all_slots(product) {
                    self.items.equipment[kept].location =
                        EquipmentLocation::Equipped { unit, slot: 0 };
                }
            }
            if diamonds_changed {
                self.sync_diamonds();
            }
        } else {
            self.items.equipment.remove(keep.max(consume));
            self.items.equipment.remove(keep.min(consume));
        }
        self.dispatch(RunEvent::EquipmentCrafted(1));
    }

    pub fn equipment_slot_count(&self, unit: UnitId) -> usize {
        if self.is_summoned(unit) {
            usize::from(self.unit(unit).stars).min(EQUIPMENT_SLOTS)
        } else {
            EQUIPMENT_SLOTS
        }
    }

    /// 按实例 ID 将部品栏装备穿给本局有效角色。成功穿戴或合成返回 true。
    /// 直接穿戴冲突时返回 false。合成会消耗材料，无法穿戴的成品退回部品栏。
    pub fn equip_from_bag(&mut self, instance_id: u32, unit: UnitId) -> bool {
        if !self.has_unit(unit) {
            return false;
        }
        let Some(index) = self.items.bag_index(instance_id) else {
            return false;
        };
        let definition = self.items.equipment[index].definition_id;
        if implant::is_implant(definition) {
            if !self.can_install_implant(unit, definition) {
                return false;
            }
            self.return_implant(unit);
            self.items.equipment[index].location = EquipmentLocation::Implant { unit };
            return true;
        }
        if !self.can_wear(unit, self.items.equipment[index]) {
            return false;
        }

        let mut slots = [None; EQUIPMENT_SLOTS];
        for (held, item) in self.items.equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit: owner, slot } = item.location
                && owner == unit
            {
                slots[slot] = Some(held);
            }
        }
        for held in slots.iter().flatten().copied() {
            let piece = self.equipment()[held];
            let incoming = self.equipment()[index].definition_id;
            if let Some(product) = self
                .items
                .catalog
                .product(piece.definition_id, incoming)
                .or_else(|| self.fusion_product(held, index))
            {
                self.combine_pair(held, index, product);
                self.fuse_worn(unit);
                self.dispatch(RunEvent::EquipmentChanged(unit));
                return true;
            }
        }
        let Some(slot) = slots[..self.equipment_slot_count(unit)]
            .iter()
            .position(Option::is_none)
        else {
            return false;
        };
        self.items.equipment[index].location = EquipmentLocation::Equipped { unit, slot };
        if star_emblem(self.equipment()[index].definition_id).is_some() {
            self.dispatch(RunEvent::EquipmentChanged(unit));
        }
        true
    }

    /// index 是 equipment() 切片中的位置。
    pub fn set_equipment_location(&mut self, index: usize, location: EquipmentLocation) {
        if !self.location_available(location, self.equipment()[index]) {
            return;
        }
        let previous = self.items.equipment[index];
        if location == EquipmentLocation::Bag && self.items.return_shared_aha(previous) {
            self.items.equipment.remove(index);
            return;
        }
        self.items.equipment[index].location = location;
        if star_emblem(previous.definition_id).is_some() {
            self.dispatch(RunEvent::EmblemMoved {
                from: previous.location,
                to: location,
            });
        } else if let EquipmentLocation::Equipped { unit, .. } = location {
            self.fuse_worn(unit);
        }
    }

    fn equipment_sale(&self, instance: u32) -> Option<(usize, u32)> {
        if !self.effects.shop().equipment_sales || self.items.is_borrowed(instance) {
            return None;
        }
        let index = self.items.bag_index(instance)?;
        let price = crate::generated_run_catalog::equipment_sale_price(
            self.equipment()[index].definition_id,
        )?;
        Some((index, price))
    }

    /// 装备变现的部品栏报价。已穿戴、未开放出售或物品类型不符时返回 None。
    pub fn equipment_sale_price(&self, instance: u32) -> Option<u32> {
        self.equipment_sale(instance).map(|(_, price)| price)
    }

    /// 按实例编号出售一件部品栏装备，收回宝钻提供的人口并发放金币。返回本次报价。
    pub fn sell_equipment(&mut self, instance: u32) -> Option<u32> {
        let (index, price) = self.equipment_sale(instance)?;
        self.remove_equipment(index);
        self.credit(price);
        Some(price)
    }

    pub fn remove_equipment(&mut self, index: usize) -> Equipment {
        self.items.forget_shared_aha(index);
        let item = self.items.equipment.remove(index);
        if item.definition_id == WEALTH_DIAMOND {
            self.sync_diamonds();
        } else if star_emblem(item.definition_id).is_some() {
            self.dispatch(RunEvent::EmblemMoved {
                from: item.location,
                to: EquipmentLocation::Bag,
            });
        }
        item
    }

    /// 依角色与原装备槽排序，产物占用较早材料的位置。按顺序装回最多三件兼容的装备。
    pub(crate) fn merge_equipment(&mut self, keep: UnitId, consumed: &[UnitId]) {
        self.merge_equipment_as(keep, consumed, self.unit(keep).character);
    }

    pub(crate) fn merge_equipment_as(
        &mut self,
        keep: UnitId,
        consumed: &[UnitId],
        target: crate::CharacterId,
    ) {
        for &unit in consumed {
            self.return_implant(unit);
        }
        if self.suit_instances(keep).is_some() && self.unit(keep).character == target {
            for &unit in consumed {
                self.items.return_to_bag(unit);
            }
            self.sync_suit(keep);
            return;
        }
        let mut ordered = Vec::new();
        for (index, item) in self.equipment().iter().enumerate() {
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
        let mut crafts = 0;
        let mut diamonds_changed = false;
        for (_, _, index) in ordered {
            let definition = self.items.equipment[index].definition_id;
            if let Some((at, earlier, product)) =
                kept.iter().enumerate().find_map(|(at, &previous)| {
                    let held = self.items.equipment[previous].definition_id;
                    self.items
                        .catalog
                        .product(held, definition)
                        .or_else(|| self.fusion_product(previous, index))
                        .map(|product| (at, previous, product))
                })
            {
                crafts += 1;
                if let Some(product) = self.craft_product(earlier, index, product) {
                    diamonds_changed |= self.items.apply_recipe(earlier, index, product);
                } else {
                    used.push(kept.remove(at));
                }
                used.push(index);
            } else {
                kept.push(index);
            }
        }
        let mut slot = 0;
        let mut worn = [0; EQUIPMENT_SLOTS];
        for index in kept {
            let definition = self.items.equipment[index].definition_id;
            let location = if slot < EQUIPMENT_SLOTS
                && self.can_wear_as(target, definition)
                && !worn[..slot]
                    .iter()
                    .any(|&other| wear::conflict(other, definition))
            {
                worn[slot] = definition;
                slot += 1;
                EquipmentLocation::Equipped {
                    unit: keep,
                    slot: slot - 1,
                }
            } else {
                EquipmentLocation::Bag
            };
            if location == EquipmentLocation::Bag
                && self.items.return_shared_aha(self.items.equipment[index])
            {
                used.push(index);
            } else {
                self.items.equipment[index].location = location;
            }
        }
        used.sort_unstable();
        for index in used.into_iter().rev() {
            self.items.equipment.remove(index);
        }
        if diamonds_changed {
            self.sync_diamonds();
        }
        self.fuse_worn(keep);
        self.dispatch(RunEvent::EquipmentChanged(keep));
        self.dispatch(RunEvent::EquipmentCrafted(crafts));
    }

    fn location_available(&self, location: EquipmentLocation, item: Equipment) -> bool {
        match location {
            EquipmentLocation::Bag => true,
            EquipmentLocation::Implant { unit } => {
                self.can_install_implant(unit, item.definition_id)
                    && self.equipped_implant(unit).is_none()
            }
            EquipmentLocation::Equipped { unit, slot } => {
                self.has_unit(unit)
                    && self.can_wear(unit, item)
                    && (slot == 0 || !occupies_all_slots(item.definition_id))
                    && slot < self.equipment_slot_count(unit)
                    && self
                        .equipment()
                        .iter()
                        .all(|e| e.instance_id == item.instance_id || e.location != location)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::place_equipment;
    #[test]
    fn bag_combination_keeps_first_selection_and_moves_only_consumed_material() {
        for reverse in [false, true] {
            let mut run = crate::tests::state().with_equipment_catalog(
                EquipmentCatalog::new([(2, 3, 20)], Default::default(), Default::default()).into(),
            );
            let a = run.add_equipment(2);
            let middle = run.add_equipment(7);
            let b = run.add_equipment(3);
            let (first, second) = if reverse { (b, a) } else { (a, b) };
            assert!(run.combine_in_bag(first, second));
            let result: Vec<_> = run
                .equipment()
                .iter()
                .map(|item| (item.instance_id, item.definition_id))
                .collect();
            let expected = if reverse {
                [(middle, 7), (first, 20)]
            } else {
                [(first, 20), (middle, 7)]
            };
            assert_eq!(result, expected);
            assert!(
                run.equipment()
                    .iter()
                    .all(|item| item.location == EquipmentLocation::Bag)
            );
            assert!(!run.combine_in_bag(first, second));
        }
    }

    #[test]
    fn bag_combination_requires_two_distinct_bag_instances_and_a_recipe() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new([(2, 2, 20)], Default::default(), Default::default()).into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let worn = place_equipment(&mut run, 2, EquipmentLocation::Equipped { unit, slot: 0 });
        let a = run.add_equipment(2);
        let b = run.add_equipment(2);
        let other = run.add_equipment(3);
        let before = run.equipment().to_vec();
        for (first, second) in [(a, a), (a, other), (a, worn), (worn, a)] {
            assert!(!run.combine_in_bag(first, second));
            assert_eq!(run.equipment(), before);
        }
        assert!(run.combine_in_bag(a, b));
    }

    #[test]
    fn rust_skips_ordinary_mods_and_worn_equipment() {
        let mut run = crate::simulation::s2_fixture();
        let ch = run.catalog().character_id(1, 0);
        let unit = run.insert_unit(crate::Unit {
            character: ch,
            stars: 1,
        });
        run.set_position(crate::Position::Field(0), Some(unit))
            .unwrap();
        let item = run.add_equipment(350201);
        run.add_equipment(353201);
        run.add_equipment(353103);
        assert_eq!(run.ordinary_bag_count(10), 1);
        assert!(run.equip_from_bag(item, unit));
        assert_eq!(run.ordinary_bag_count(10), 0);
    }

    #[test]
    fn individual_precision_wrenches_can_be_reused_immediately() {
        use crate::{CrystalQuality, CrystalReward, Unit};
        let mut run = crate::tests::state();
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::RemovalWrench,
                Consumable::Other(5),
                Consumable::PrecisionWrench,
                Consumable::PrecisionWrench,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        let other = run.consumables()[0].id;
        let a = run.consumables()[1].id;
        let b = run.consumables()[2].id;
        assert_ne!(a, b);
        let unit = run.insert_unit(Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let gear = [2, 0, 1]
            .map(|slot| place_equipment(&mut run, 10, EquipmentLocation::Equipped { unit, slot }));
        assert!(!run.use_precision_wrench(other, unit));
        assert!(run.use_removal_wrench(unit));
        let wrenches = run.consumables().to_vec();
        for wrench in [a, a, b, b] {
            for id in gear {
                assert!(run.equip_from_bag(id, unit));
            }
            assert!(run.use_precision_wrench(wrench, unit));
            assert!(
                run.equipment()
                    .iter()
                    .all(|item| item.location == EquipmentLocation::Bag)
            );
            assert_eq!(run.consumables(), wrenches);
        }
    }

    #[test]
    fn crystal_wrench_returns_all_target_slots_in_order() {
        use crate::{CrystalQuality, CrystalReward, Position, Unit};
        let mut run = crate::tests::state();
        let [target, other] = [0, 1].map(|i| {
            run.insert_unit(Unit {
                character: crate::tests::character(i),
                stars: 1,
            })
        });
        run.set_position(Position::Field(0), Some(target)).unwrap();
        let worn = |unit, slot| EquipmentLocation::Equipped { unit, slot };
        let last = place_equipment(&mut run, 9, worn(target, 2));
        let untouched = place_equipment(&mut run, 9, worn(other, 0));
        let bag = run.add_equipment(10);
        let first = place_equipment(&mut run, 9, worn(target, 0));
        let middle = place_equipment(&mut run, 11, worn(target, 1));
        assert!(!run.use_removal_wrench(target));
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            [
                Consumable::Other(7),
                Consumable::RemovalWrench,
                Consumable::RemovalWrench,
            ]
            .map(CrystalReward::Item),
        );
        run.open_crystal(crystal).unwrap();
        assert_eq!(run.removal_wrench_uses(), 2);
        assert!(run.use_removal_wrench(target));
        assert!(!run.use_removal_wrench(target));
        assert_eq!(
            run.consumables()
                .iter()
                .map(|item| item.kind)
                .collect::<Vec<_>>(),
            [Consumable::Other(7)]
        );
        assert_eq!(run.field()[0], Some(target));
        assert_eq!(
            run.equipment()
                .iter()
                .map(|e| (e.instance_id, e.location))
                .collect::<Vec<_>>(),
            [
                (untouched, worn(other, 0)),
                (bag, EquipmentLocation::Bag),
                (first, EquipmentLocation::Bag),
                (middle, EquipmentLocation::Bag),
                (last, EquipmentLocation::Bag)
            ]
        );
        assert_eq!(run.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(other));
        assert_eq!(run.removal_wrench_uses(), 0);
        assert!(run.equip_from_bag(first, target));
        assert!(!run.use_removal_wrench(target));
        let refill = run.add_crystal(
            CrystalQuality::Blue,
            [CrystalReward::Item(Consumable::RemovalWrench)],
        );
        run.open_crystal(refill).unwrap();
        assert_eq!(run.removal_wrench_uses(), 1);
        assert!(run.use_removal_wrench(target));
        assert_eq!(run.removal_wrench_uses(), 0);
    }

    #[test]
    fn full_loadout_combines_with_first_matching_slot_in_slot_order() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [(9, 2, 20), (9, 3, 20)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let equipped = |slot| EquipmentLocation::Equipped { unit, slot };
        let matching = run.add_equipment(9);
        place_equipment(&mut run, 3, equipped(2));
        place_equipment(&mut run, 1, equipped(0));
        place_equipment(&mut run, 2, equipped(1));
        let unmatched = run.add_equipment(77);
        let before = run.equipment().to_vec();
        assert!(!run.equip_from_bag(unmatched, unit));
        assert_eq!(run.equipment(), before);
        assert!(run.equip_from_bag(matching, unit));
        assert_eq!(
            run.equipment(),
            &[
                before[1],
                before[2],
                Equipment {
                    definition_id: 20,
                    ..before[3]
                },
                before[4]
            ]
        );
    }

    #[test]
    fn first_empty_slot_is_used_only_after_checking_recipes() {
        let mut run = crate::tests::state().with_equipment_catalog(
            EquipmentCatalog::new(
                [(2, 1, 12), (8, 3, 99)],
                Default::default(),
                Default::default(),
            )
            .into(),
        );
        let unit = run.insert_unit(crate::Unit {
            character: crate::tests::character(0),
            stars: 1,
        });
        let other = run.insert_unit(crate::Unit {
            character: crate::tests::character(1),
            stars: 1,
        });
        place_equipment(
            &mut run,
            8,
            EquipmentLocation::Equipped {
                unit: other,
                slot: 0,
            },
        );
        place_equipment(&mut run, 1, EquipmentLocation::Equipped { unit, slot: 2 });
        let material = run.add_equipment(2);
        let third = run.add_equipment(3);
        assert!(run.equip_from_bag(material, unit));
        assert_eq!(run.equipment()[1].definition_id, 12);
        assert!(!run.equip_from_bag(material, unit));
        assert!(run.equip_from_bag(third, unit));
        assert_eq!(
            run.equipment()[2],
            Equipment {
                instance_id: third,
                definition_id: 3,
                location: EquipmentLocation::Equipped { unit, slot: 0 }
            }
        );
        assert!(!run.equip_from_bag(third, other));
    }

    #[test]
    fn removed_equipment_ids_are_not_reissued() {
        let mut run = crate::tests::state();
        let first = run.add_equipment(13);
        let second = run.add_equipment(13);
        assert_ne!(first, second);
        assert_eq!(run.remove_equipment(1).instance_id, second);
        let third = run.add_equipment(13);
        assert!(third > second);
        assert_eq!(run.equipment()[0].instance_id, first);
    }
}
