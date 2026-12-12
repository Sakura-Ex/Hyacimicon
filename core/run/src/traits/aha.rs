use crate::{AhaEquipment, AhaEquipmentId, ConsumableId, RunState, TraitId};

const TIERS: [usize; 4] = [3, 5, 6, 8];

#[derive(Clone, Debug)]
pub(super) struct Aha {
    trait_id: TraitId,
    slots: [Option<AhaEquipment>; 4],
    stars: usize,
    unlocked: usize,
}

impl RunState {
    /// 绑定欢愉并预抽前三格的初始简易装备。重复绑定不会重抽。
    pub fn enable_aha(&mut self, trait_id: TraitId, below: impl FnMut(usize) -> usize) -> bool {
        if self.traits.aha.is_some()
            || trait_id.index() >= self.catalog.trait_count()
            || self.catalog.trait_definition(trait_id).thresholds.as_ref() != TIERS
        {
            return false;
        }
        let Some([a, b, c]) = self.items.initial_aha_gear(below) else {
            return false;
        };
        self.traits.aha = Some(Box::new(Aha {
            trait_id,
            slots: [Some(a), Some(b), Some(c), None],
            stars: 0,
            unlocked: 0,
        }));
        self.sync_aha();
        true
    }

    pub(super) fn sync_aha(&mut self) {
        let Some(aha) = &mut self.traits.aha else {
            return;
        };
        let tier = self.traits.counts[aha.trait_id.index()].active_threshold;
        aha.stars = TIERS.partition_point(|&min| min <= tier);
        aha.unlocked = aha.unlocked.max(aha.stars);
    }

    /// 0 表示尚未激活。当前星级也是生效的装备栏数量。
    pub fn aha_stars(&self) -> usize {
        self.traits.aha.as_ref().map_or(0, |aha| aha.stars)
    }

    pub fn aha_slots(&self) -> &[Option<AhaEquipment>] {
        let Some(aha) = &self.traits.aha else {
            return &[];
        };
        &aha.slots[..aha.stars]
    }

    pub fn equip_aha(&mut self, id: AhaEquipmentId) -> bool {
        let Some(aha) = &mut self.traits.aha else {
            return false;
        };
        aha.stars > 0 && self.items.wear_aha(id, &mut aha.slots[..aha.stars])
    }

    /// 选取当前生效栏位中的一件装备。关闭后再次查看沿用原候选。
    pub fn view_aha_furnace(
        &mut self,
        furnace: ConsumableId,
        target: AhaEquipmentId,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; 4]> {
        let piece = self
            .aha_slots()
            .iter()
            .flatten()
            .find(|p| p.instance_id == target)
            .copied()?;
        self.items.view_aha_reforge(furnace, piece, below)
    }

    /// 在原槽位重铸选中装备，成功后消耗所选的阿哈冶金炉。
    pub fn use_aha_furnace(
        &mut self,
        furnace: ConsumableId,
        target: AhaEquipmentId,
        choice: usize,
    ) -> bool {
        let Some(aha) = &mut self.traits.aha else {
            return false;
        };
        let Some(piece) = aha.slots[..aha.stars]
            .iter_mut()
            .flatten()
            .find(|p| p.instance_id == target)
        else {
            return false;
        };
        self.items.reforge_aha(furnace, piece, choice)
    }

    /// 选中生效栏位的一件阿哈进阶装备，升级后退回阿哈专属部品栏。
    pub fn use_aha_privilege_card(&mut self, card: ConsumableId, target: AhaEquipmentId) -> bool {
        let Some(aha) = &mut self.traits.aha else {
            return false;
        };
        self.items
            .upgrade_aha(card, target, &mut aha.slots[..aha.stars])
    }

    /// 专属扳手卸下所有曾开放栏位中的装备，包括降档后暂时锁定的装备。
    pub fn use_aha_removal_wrench(&mut self, id: ConsumableId) -> bool {
        let Some(aha) = &mut self.traits.aha else {
            return false;
        };
        aha.stars > 0 && self.items.strip_aha(id, &mut aha.slots[..aha.unlocked])
    }
}

#[cfg(test)]
mod tests;
