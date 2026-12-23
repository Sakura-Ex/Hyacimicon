//! 财富宝钻按实际持有增加人口。佩戴收入单独试算，不计入战斗投影的装备副本。
use super::{Equipment, EquipmentLocation, RunState, UnitId};

pub(crate) const WEALTH_CROWN: u32 = 350701;

#[derive(Clone, Copy, Debug)]
pub(super) struct WornCrown {
    item: u32,
    holder: UnitId,
    phase: u8,
}

impl RunState {
    fn wealth_crowns(&self) -> impl Iterator<Item = &Equipment> {
        self.equipment()
            .iter()
            .filter(|item| item.definition_id == WEALTH_CROWN)
    }

    pub(crate) fn equipment_population(&self) -> usize {
        // 持有即生效，多件暂按一份。
        usize::from(self.wealth_crowns().next().is_some())
    }

    pub(crate) fn enable_crown_income(&mut self) {
        self.items.crown_phases = Some(Vec::new());
    }

    // 只比较相邻两次有效结算。按装备顺序保存，局面克隆后各自继续。
    fn next_crown_phases(&self, previous: &[WornCrown]) -> impl Iterator<Item = WornCrown> {
        self.wealth_crowns().filter_map(move |item| {
            let EquipmentLocation::Equipped { unit, .. } = item.location else {
                return None;
            };
            if !self.field().contains(&Some(unit)) {
                return None;
            }
            let phase = previous
                .iter()
                .find(|crown| crown.item == item.instance_id && crown.holder == unit)
                .map_or(1, |crown| (crown.phase + 1) % 3);
            Some(WornCrown {
                item: item.instance_id,
                holder: unit,
                phase,
            })
        })
    }

    pub(crate) fn preview_crown_gold(&self) -> u32 {
        let Some(previous) = &self.items.crown_phases else {
            return 0;
        };
        self.next_crown_phases(previous)
            .map(|crown| u32::from(crown.phase == 0))
            .sum()
    }

    pub(crate) fn settle_crown_income(&mut self) {
        if let Some(previous) = &self.items.crown_phases {
            self.items.crown_phases = Some(self.next_crown_phases(previous).collect());
        }
    }
}
