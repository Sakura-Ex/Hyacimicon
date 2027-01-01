//! 装备与道具库存。上阵、出售或合成时由运营状态同步羁绊和人口。
//!
//! 通过 [`crate::RunState::items`] 查看已签发的装备和消耗品，按实例提交穿戴或使用操作。
//! [`crate::RunState::crystals`] 保留待开晶矿的品质与编号，开启后才能取得实际奖励。
//! [`AhaEquipmentId`] 对应专属装备，使用 [`crate::route::session::AhaAction`] 提交。
//!
//! # 穿戴后按实例查找位置
//!
//! ```
//! use run_core::{Layout, Position, RunState, Unit, items::EquipmentLocation};
//! # use run_core::board::{CharacterCatalog, CharacterSpec};
//!
//! # let card = CharacterSpec { max_stars: 3 };
//! # let catalog = CharacterCatalog::new([vec![card], vec![], vec![], vec![], vec![]]);
//! # let character = catalog.character_id(1, 0);
//! # let mut run = RunState::empty(Layout { offers: 0, field: 1, bench: 1 }, catalog.into());
//! let owner = run.insert_unit(Unit { character, stars: 1 });
//! run.set_position(Position::Field(0), Some(owner))?;
//! let id = run.add_equipment(350201);
//! assert!(run.equip_from_bag(id, owner));
//! let piece = run.items().equipment().iter().find(|e| e.instance_id == id).unwrap();
//! assert_eq!(piece.location, EquipmentLocation::Equipped { unit: owner, slot: 0 });
//! assert!(!run.equip_from_bag(id, owner));
//! # Ok::<(), run_core::board::PositionError>(())
//! ```
mod aha;
mod catalog;
mod consumable;
mod craft;
pub(crate) mod crystal;
mod diamond;
mod dice;
mod equipment_box;
mod implant;
mod projector;
mod reforge;
mod templates;
mod temporary;
mod wear;

pub use aha::{AhaEquipment, AhaEquipmentId};
pub use catalog::EquipmentCatalog;
pub use consumable::{Consumable, ConsumableId, ConsumableInstance};
pub use crystal::Crystals;
pub use crystal::{
    CrystalDrop, CrystalId, CrystalQuality, CrystalReward, GrantedCrystalReward, InvestmentCrystal,
};
pub use equipment_box::{EquipmentBox, EquipmentBoxKind};
pub use projector::ProjectorKind;
pub use reforge::{EquipmentKind, ReforgePool, ReforgeTarget};
pub use templates::TraitEquipment;

pub(crate) use crate::generated_run_catalog::DICE;
pub(crate) use aha::AhaWear;
pub(crate) use diamond::WEALTH_DIAMOND;
pub(crate) use implant::PAM;

use crate::{RunState, UnitId, event::RunEvent, generated_run_catalog::star_emblem};

const EQUIPMENT_SLOTS: usize = 3;

/// 普通装备实例在当前局面中的唯一位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentLocation {
    /// 部品栏，可按实例编号选择。
    Bag,
    /// 场上角色独立的普通改件位。
    Implant {
        /// 占用独立改件位的角色实例。
        unit: UnitId,
    },
    /// 角色的常规装备槽，槽位按角色分别编号。
    Equipped {
        /// 当前穿戴者的局内实例。
        unit: UnitId,
        /// 从零起算的装备槽下标，受 [`crate::RunState::equipment_slot_count`] 限制。
        slot: usize,
    },
}

/// 一件普通装备的实例快照。移动后可用实例编号重新查询位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Equipment {
    /// 本局内区分同类装备的编号。消耗或移除后失效。
    pub instance_id: u32,
    /// 当前装备在定义表中的编号。重铸后可能改变。
    pub definition_id: u32,
    /// 读取快照时的部品栏或穿戴位置。
    pub location: EquipmentLocation,
}

impl Equipment {
    // 复制装备保留原持有者，改件使用独立位置。
    pub(crate) fn worn_by(&self, owner: UnitId) -> bool {
        matches!(self.location,EquipmentLocation::Equipped{unit,..} if unit==owner)
    }
}

/// 本局的装备与道具库存。通过 [`crate::RunState::items`] 区分独立实例和按次数叠放的道具。
#[derive(Clone, Debug, Default)]
pub struct Items {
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

    fn ordinary_bag_count(&self, limit: usize) -> usize {
        self.equipment()
            .iter()
            .filter(|e| {
                e.location == EquipmentLocation::Bag && !implant::is_implant(e.definition_id)
            })
            .take(limit)
            .count()
    }

    /// 返回全部普通装备，包括部品栏、已穿戴装备与独立改件。移除后，后方元素的下标随之前移。
    pub fn equipment(&self) -> &[Equipment] {
        &self.equipment
    }

    pub(super) fn worn_slots(&self, unit: UnitId) -> [Option<usize>; EQUIPMENT_SLOTS] {
        let mut slots = [None; EQUIPMENT_SLOTS];
        for (index, piece) in self.equipment.iter().enumerate() {
            if let EquipmentLocation::Equipped { unit: owner, slot } = piece.location
                && owner == unit
            {
                slots[slot] = Some(index);
            }
        }
        slots
    }

    pub(crate) fn allocate_suit(&mut self) -> [u32; 3] {
        std::array::from_fn(|_| self.next_equipment_id())
    }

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
    /// 初始化时传入共享定义表。后续动作直接查询该表。
    pub fn with_equipment_catalog(mut self, catalog: std::sync::Arc<EquipmentCatalog>) -> Self {
        self.items.catalog = catalog;
        self
    }

    pub(crate) fn rust_stacks(&self) -> u8 {
        if !self.has_affix(crate::affix::RUST) {
            return 0;
        }
        self.items.ordinary_bag_count(10) as u8
    }

    pub(crate) fn grant_equipment(&mut self, definition: u32) {
        self.grant_resolved(crate::reward::ResolvedReward::Equipment(definition));
    }

    pub(crate) fn receive_equipment(
        &mut self,
        definition: u32,
    ) -> crate::items::GrantedCrystalReward {
        let definition = self.effects.received_item(definition);
        if let Some(kind) = self.effects.modifiers().basic_box.or_else(|| {
            (self.companion.effect() == 110002).then_some(crate::items::EquipmentBoxKind::Basic)
        }) && self.items.catalog.kind(definition) == Some(EquipmentKind::Basic)
        {
            self.grant_reward_box(kind);
            return crate::items::GrantedCrystalReward::Box(kind);
        }
        let definition = self.companion.turbulent_item(definition);
        let definition = self.convert_equipment(definition);
        self.store_equipment(definition);
        crate::items::GrantedCrystalReward::Equipment(definition)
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

    fn sync_diamonds(&mut self) {
        if self.items.sync_diamonds() {
            self.sync_field_slots();
        }
    }

    fn equipment_sale(&self, instance: u32) -> Option<(usize, u32)> {
        if !self.effects.shop().equipment_sales || self.items.is_borrowed(instance) {
            return None;
        }
        let index = self.items.bag_index(instance)?;
        let price = crate::generated_run_catalog::equipment_sale_price(
            self.items.equipment()[index].definition_id,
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
        self.economy.credit(price);
        Some(price)
    }

    /// 从 [`Items::equipment`] 当前切片中按下标取走一件装备，按需同步钻石和星徽效果。出售时应使用 [`Self::sell_equipment`] 结算金币。
    ///
    /// # 可能的 panic
    ///
    /// 下标越界时触发 panic。传入切片下标，装备实例编号用于查找该下标。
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

    /// 以对应简易或进阶定义创建阿哈版装备，放入专属部品栏。
    pub fn add_aha_equipment(&mut self, definition_id: u32) -> Option<AhaEquipmentId> {
        if implant::is_implant(definition_id) {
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

#[cfg(test)]
mod tests;
