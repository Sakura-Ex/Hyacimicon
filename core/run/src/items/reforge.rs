use crate::{RunState, UnitId};
use std::collections::HashMap;

/// 一次普通冶金炉操作的目标。用装备实例选单件，或用角色实例指定整套。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ReforgeTarget<U = UnitId> {
    /// 部品栏中待重铸的装备实例编号。
    BagEquipment(u32),
    /// 按该角色的装备槽顺序处理已穿戴装备。
    Character(U),
}

/// 装备定义在重铸目录中的分组。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EquipmentKind {
    /// 可作为普通合成材料的简易装备。
    Basic,
    /// 合成后的进阶装备。
    Advanced,
    /// 对应特权版本的装备。
    Privilege,
    /// 提供羁绊的星徽。
    StarEmblem,
    /// 目录中成对登记的钻石。
    Diamond,
}

/// 同类装备的定义分组。材料和候选顺序由调用方提供。
#[derive(Clone, Debug, Default)]
pub struct ReforgePool {
    definitions: [Vec<u32>; 5],
    positions: HashMap<u32, (EquipmentKind, usize)>,
}

impl ReforgePool {
    /// 按传入顺序建立五组定义和反向索引。钻石组固定两件，同一随机序列依赖候选顺序。
    ///
    /// # 可能的 panic
    ///
    /// 任一定义编号在组内重复或跨组重复时触发 panic。
    pub fn new(
        basic: Vec<u32>,
        advanced: Vec<u32>,
        privilege: Vec<u32>,
        star_emblems: Vec<u32>,
        diamonds: [u32; 2],
    ) -> Self {
        let definitions = [basic, advanced, privilege, star_emblems, diamonds.into()];
        let mut positions = HashMap::new();
        let kinds = [
            EquipmentKind::Basic,
            EquipmentKind::Advanced,
            EquipmentKind::Privilege,
            EquipmentKind::StarEmblem,
            EquipmentKind::Diamond,
        ];
        for (group, ids) in kinds.into_iter().zip(&definitions) {
            for (index, &id) in ids.iter().enumerate() {
                assert!(
                    positions.insert(id, (group, index)).is_none(),
                    "duplicate reforge definition"
                );
            }
        }
        Self {
            definitions,
            positions,
        }
    }

    pub(super) fn definitions(&self, kind: EquipmentKind) -> &[u32] {
        &self.definitions[kind as usize]
    }

    pub(super) fn kind(&self, definition: u32) -> Option<EquipmentKind> {
        self.positions.get(&definition).map(|&(kind, _)| kind)
    }

    fn furnace_result(
        &self,
        id: u32,
        upgrade: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) -> Option<u32> {
        if upgrade && self.kind(id) == Some(EquipmentKind::Basic) {
            let pool = self.definitions(EquipmentKind::Advanced);
            return (!pool.is_empty()).then(|| pool[below(pool.len())]);
        }
        self.replacement(id, below)
    }
    fn replacement(&self, definition: u32, below: &mut impl FnMut(usize) -> usize) -> Option<u32> {
        self.replacements::<1>(definition, below).map(|[id]| id)
    }

    /// 在同类池中跳过原装备，普通炉抽一件，阿哈炉抽四件。
    pub(super) fn replacements<const N: usize>(
        &self,
        definition: u32,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; N]> {
        let &(group, current) = self.positions.get(&definition)?;
        let ids = &self.definitions[group as usize];
        if ids.len() <= N {
            return None;
        }
        let rolls = crate::sampling::distinct_indices(ids.len() - 1, below);
        Some(rolls.map(|i| ids[i + usize::from(i >= current)]))
    }
}

impl super::Items {
    /// 返回剩余普通冶金炉次数。阿哈冶金炉按独立道具查询。
    pub fn furnace_uses(&self) -> u32 {
        self.furnace_uses
    }
}

impl RunState {
    pub(crate) fn reroll_bag(&mut self, mut below: impl FnMut(usize) -> usize) {
        let items = &mut self.items;
        for item in &mut items.equipment {
            if item.location == super::EquipmentLocation::Bag
                && let Some(new) = items
                    .catalog
                    .reforge_pool
                    .replacement(item.definition_id, &mut below)
            {
                item.definition_id = items
                    .catalog
                    .converted(new, self.effects.modifiers().dissolution);
            }
        }
        self.sync_diamonds();
    }

    /// 随机源返回 0..n 中的整数。对角色使用时按装备槽位顺序处理。
    pub fn use_furnace(
        &mut self,
        target: ReforgeTarget,
        mut below: impl FnMut(usize) -> usize,
    ) -> bool {
        let upgrade = self.effects.modifiers().upgrade_basic;
        let items = &mut self.items;
        let borrowed = match target {
            ReforgeTarget::BagEquipment(id) => items.is_borrowed(id),
            ReforgeTarget::Character(unit) => items
                .equipment
                .iter()
                .any(|e| e.worn_by(unit) && items.is_borrowed(e.instance_id)),
        };
        if borrowed || items.furnace_uses == 0 {
            return false;
        }
        match target {
            ReforgeTarget::BagEquipment(id) => {
                let Some(index) = items.bag_index(id) else {
                    return false;
                };
                let item = &mut items.equipment[index];
                let Some(new) = items.catalog.reforge_pool.furnace_result(
                    item.definition_id,
                    upgrade,
                    &mut below,
                ) else {
                    return false;
                };
                item.definition_id = items
                    .catalog
                    .converted(new, self.effects.modifiers().dissolution);
            }
            ReforgeTarget::Character(unit) => {
                if upgrade && items.catalog.reforge_pool.definitions(EquipmentKind::Advanced).is_empty()
                    && items.equipment.iter().any(|piece| {
                        matches!(piece.location, super::EquipmentLocation::Equipped { unit: owner, .. } if owner == unit)
                            && items.catalog.kind(piece.definition_id) == Some(EquipmentKind::Basic)
                    }) {
                    return false;
                }
                let returned = items.return_to_bag(unit);
                if returned.is_empty() {
                    return false;
                }
                for item in &mut items.equipment[returned.ordinary] {
                    if let Some(new) = items.catalog.reforge_pool.furnace_result(
                        item.definition_id,
                        upgrade,
                        &mut below,
                    ) {
                        item.definition_id = items
                            .catalog
                            .converted(new, self.effects.modifiers().dissolution);
                    }
                }
                for item in &mut items.aha_bag[returned.aha] {
                    if let Some(new) = items.catalog.reforge_pool.furnace_result(
                        item.definition_id,
                        upgrade,
                        &mut below,
                    ) {
                        item.definition_id = new;
                    }
                }
            }
        }
        items.furnace_uses = items.furnace_uses.saturating_sub(1);
        if let ReforgeTarget::Character(unit) = target {
            self.sync_equipped_emblems(unit);
        }
        self.sync_diamonds();
        true
    }
}

#[cfg(test)]
mod tests;
