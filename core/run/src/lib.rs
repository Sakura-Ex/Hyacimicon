//! 货币战争单局的基础状态。

use std::ops::{Index, IndexMut};

/// 调用方为角色定义分配的数值标识，同名实例共享此值。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterId(pub u32);

/// 实例在本局角色表中的稳定下标。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UnitId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Unit {
    pub character: CharacterId,
    pub stars: u8,
}

#[derive(Clone, Debug, Default)]
pub struct Units(Vec<Option<Unit>>);

impl Units {
    pub fn insert(&mut self, unit: Unit) -> UnitId {
        let id = UnitId(self.0.len());
        self.0.push(Some(unit));
        id
    }

    /// 连续槽位按实例 ID 排列，离场角色留下空槽。
    pub fn slots(&self) -> &[Option<Unit>] {
        &self.0
    }
}

impl Index<UnitId> for Units {
    type Output = Option<Unit>;

    fn index(&self, id: UnitId) -> &Self::Output {
        &self.0[id.0]
    }
}

impl IndexMut<UnitId> for Units {
    fn index_mut(&mut self, id: UnitId) -> &mut Self::Output {
        &mut self.0[id.0]
    }
}

#[derive(Clone, Debug)]
pub struct Shop {
    pub level: u8,
    pub experience: u32,
    pub offers: Box<[Option<CharacterId>]>,
}

#[derive(Clone, Debug)]
pub struct Board {
    pub field: Box<[Option<UnitId>]>,
    pub bench: Box<[Option<UnitId>]>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub current: u32,
    pub maximum: u32,
}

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
pub struct Items {
    pub equipment: Vec<Equipment>,
    /// 下标为调用方约定的晶矿种类。
    pub crystals: Box<[u32]>,
}

impl Items {
    pub fn add_equipment(&mut self, item: Equipment) {
        debug_assert!(
            self.equipment
                .iter()
                .all(|held| held.instance_id != item.instance_id),
            "duplicate equipment instance ID: {}",
            item.instance_id
        );
        self.equipment.push(item);
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub offers: usize,
    pub field: usize,
    pub bench: usize,
    pub crystal_kinds: usize,
}

#[derive(Clone, Debug)]
pub struct RunState {
    pub coins: u32,
    pub units: Units,
    pub shop: Shop,
    pub board: Board,
    pub health: Health,
    pub items: Items,
}

impl RunState {
    /// 按给定布局创建空局面，数值由调用方填写。
    pub fn empty(layout: Layout) -> Self {
        Self {
            coins: 0,
            units: Units::default(),
            shop: Shop {
                level: 0,
                experience: 0,
                offers: vec![None; layout.offers].into(),
            },
            board: Board {
                field: vec![None; layout.field].into(),
                bench: vec![None; layout.bench].into(),
            },
            health: Health::default(),
            items: Items {
                equipment: Vec::new(),
                crystals: vec![0; layout.crystal_kinds].into(),
            },
        }
    }
}

#[cfg(test)]
mod tests;
