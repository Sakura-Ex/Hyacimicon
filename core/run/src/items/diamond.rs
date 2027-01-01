use super::{EquipmentLocation, Items};
#[cfg(test)]
use crate::RunState;
use crate::board::NpcId;

pub(crate) const WEALTH_DIAMOND: u32 = 350701;

/// 普通装备按物品实例跟踪。特殊单位的固定装备各有独立的备战计数。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DiamondSource {
    Equipment(u32),
    Npc(NpcId),
}

impl Items {
    pub(crate) fn return_npc_gear(&mut self, npc: NpcId, definition: u32) {
        let instance = self.add_equipment(definition);
        if definition == WEALTH_DIAMOND
            && let Some((source, _)) = self
                .diamonds
                .iter_mut()
                .find(|(source, _)| *source == DiamondSource::Npc(npc))
        {
            *source = DiamondSource::Equipment(instance);
        }
    }

    pub(crate) fn add_worn_diamond(&mut self, npc: NpcId) {
        self.diamonds.push((DiamondSource::Npc(npc), 0));
    }

    pub(crate) fn diamond_population(&self) -> usize {
        self.diamonds.len()
    }

    fn diamond_worn(&self, source: DiamondSource) -> bool {
        match source {
            DiamondSource::Npc(_) => true,
            DiamondSource::Equipment(id) => self.equipment.iter().any(|e| {
                e.instance_id == id && matches!(e.location, EquipmentLocation::Equipped { .. })
            }),
        }
    }

    pub(super) fn sync_diamonds(&mut self) -> bool {
        use DiamondSource::*;

        let previous = self.diamonds.len();
        self.diamonds.retain(|&(source, _)| match source {
            Equipment(id) => self
                .equipment
                .iter()
                .any(|e| e.instance_id == id && e.definition_id == WEALTH_DIAMOND),
            Npc(_) => true,
        });
        for e in &self.equipment {
            if e.definition_id == WEALTH_DIAMOND
                && !self
                    .diamonds
                    .iter()
                    .any(|&(source, _)| source == Equipment(e.instance_id))
            {
                self.diamonds.push((Equipment(e.instance_id), 0));
            }
        }
        previous != self.diamonds.len()
    }
    pub(crate) fn advance_diamonds(&mut self) -> u32 {
        let mut coins: u32 = 0;
        for i in 0..self.diamonds.len() {
            let (source, steps) = self.diamonds[i];
            if self.diamond_worn(source) {
                self.diamonds[i].1 = (steps + 1) % 3;
                coins = coins.saturating_add(u32::from(steps == 2));
            }
        }
        coins
    }
}

#[test]
fn crafting_wealth_diamonds_updates_population_and_back_slots() {
    let mut run = RunState::empty(
        crate::Layout {
            field: 10,
            bench: 2,
            offers: 1,
        },
        crate::tests::fixtures(),
    );
    crate::tests::place_front(&mut run);
    let unit = run.board.field()[0].unwrap();
    let initial = run.population_limit();
    let [blue, red] = [350602, 350601].map(|id| run.add_equipment(id));
    assert!(run.combine_in_bag(blue, red));
    assert_eq!(run.population_limit(), initial + 1);

    for _ in 0..2 {
        let red = run.add_equipment(350601);
        assert!(run.equip_from_bag(red, unit));
    }
    assert_eq!(run.population_limit(), initial + 2);

    let copy = run.grant_reward_unit(*run.unit(unit));
    for owner in [unit, copy] {
        let blue = run.add_equipment(350602);
        assert!(run.equip_from_bag(blue, owner));
    }
    run.grant_reward_unit(*run.unit(unit));
    assert_eq!(run.unit(unit).stars, 2);
    assert_eq!(run.population_limit(), initial + 3);
    assert_eq!(run.board.field().len(), 13);
    assert_eq!(run.items.equipment().len(), 3);
    assert!(
        run.items
            .equipment()
            .iter()
            .all(|e| e.definition_id == WEALTH_DIAMOND)
    );
}
