use crate::event::RunEvent;
use crate::{AhaEquipment, AhaEquipmentId, ConsumableId, RunState, TraitId};

const TIERS: [usize; 4] = [3, 5, 6, 8];

#[derive(Clone, Debug)]
pub(super) struct Aha {
    trait_id: TraitId,
    slots: [Option<AhaEquipment>; 4],
    stars: usize,
    unlocked: usize,
    template_chosen: bool,
    templates: Option<[u32; 4]>,
    // 初始实例及后来合入该实例的材料。第四个奖励格独立。
    initial: [(AhaEquipmentId, Option<AhaEquipment>); 3],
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
            template_chosen: false,
            templates: None,
            initial: [a, b, c].map(|piece| (piece.instance_id, None)),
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

    /// 欢愉已激活且本局尚未选择模板时，返回可见候选的数量。
    pub fn aha_template_count(&self) -> usize {
        if self
            .traits
            .aha
            .as_ref()
            .is_some_and(|a| a.stars > 0 && !a.template_chosen)
        {
            usize::from(self.effects.aha_choices())
        } else {
            0
        }
    }
    pub(crate) fn open_aha_templates(&mut self, below: crate::effect::Draw<'_>) {
        if self.aha_template_count() != 4 || self.aha_templates().is_some() {
            return;
        }
        let basic = self.items.aha_definitions(crate::EquipmentKind::Basic);
        let indices = crate::sampling::distinct_indices::<4>(basic.len(), below);
        self.traits.aha.as_mut().expect("active Aha").templates = Some(indices.map(|i| basic[i]));
    }

    pub(crate) fn aha_templates(&self) -> Option<[u32; 4]> {
        if self.aha_template_count() == 0 {
            return None;
        }
        self.traits.aha.as_ref()?.templates
    }

    pub(crate) fn pick_aha_template(&mut self, index: usize) -> bool {
        let Some(choices) = self.aha_templates() else {
            return false;
        };
        self.choose_aha_template(&choices.map(|id| [id; 3]), index)
    }

    /// 提交本次显示的阿哈初始装备模板。按初始实例拆出合成材料，三件分别替换。
    pub fn choose_aha_template(&mut self, options: &[[u32; 3]], choice: usize) -> bool {
        if options.len() != self.aha_template_count() || choice >= options.len() {
            return false;
        }
        let basic = self.items.aha_definitions(crate::EquipmentKind::Basic);
        if !options.iter().flatten().all(|id| basic.contains(id)) {
            return false;
        }
        let Some(aha) = self.traits.aha.as_mut() else {
            return false;
        };
        if let Some(templates) = aha.templates
            && options != templates.map(|id| [id; 3])
        {
            return false;
        }
        self.items
            .replace_aha_starters(&mut aha.slots, aha.initial, options[choice]);
        aha.templates = None;
        aha.template_chosen = true;
        true
    }

    pub fn equip_aha(&mut self, id: AhaEquipmentId) -> bool {
        let Some(aha) = &mut self.traits.aha else {
            return false;
        };
        match self.items.wear_aha(id, &mut aha.slots[..aha.stars]) {
            None => return false,
            Some(crate::items::AhaWear::Equipped) => {}
            Some(crate::items::AhaWear::Combined { base, material }) => {
                if !aha.template_chosen {
                    // 两件都为初始件时，沿用成品保留的编号作为主件。
                    if let Some((_, extra)) = aha
                        .initial
                        .iter_mut()
                        .find(|(id, _)| *id == base.instance_id)
                    {
                        *extra = Some(material);
                    } else if let Some((_, extra)) = aha
                        .initial
                        .iter_mut()
                        .find(|(id, _)| *id == material.instance_id)
                    {
                        *extra = Some(base);
                    }
                }
                self.dispatch(RunEvent::EquipmentCrafted(1));
            }
        }
        true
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
