use super::{EquipmentLocation, Items};
use crate::{NpcId, RunState};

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
}

impl RunState {
    pub(crate) fn diamond_population(&self) -> usize {
        self.items.diamonds.len()
    }

    pub(super) fn sync_diamonds(&mut self) {
        use DiamondSource::*;
        let items = &mut self.items;
        let previous = items.diamonds.len();
        items.diamonds.retain(|&(source, _)| match source {
            Equipment(id) => items
                .equipment
                .iter()
                .any(|e| e.instance_id == id && e.definition_id == WEALTH_DIAMOND),
            Npc(_) => true,
        });
        for e in &items.equipment {
            if e.definition_id == WEALTH_DIAMOND
                && !items
                    .diamonds
                    .iter()
                    .any(|&(source, _)| source == Equipment(e.instance_id))
            {
                items.diamonds.push((Equipment(e.instance_id), 0));
            }
        }
        if previous != items.diamonds.len() {
            self.sync_field_slots();
        }
    }

    fn diamond_worn(&self, source: DiamondSource) -> bool {
        match source {
            DiamondSource::Npc(_) => true,
            DiamondSource::Equipment(id) => self.items.equipment.iter().any(|e| {
                e.instance_id == id && matches!(e.location, EquipmentLocation::Equipped { .. })
            }),
        }
    }

    pub(crate) fn advance_diamonds(&mut self) {
        for i in 0..self.items.diamonds.len() {
            let (source, steps) = self.items.diamonds[i];
            if self.diamond_worn(source) {
                self.items.diamonds[i].1 = (steps + 1) % 3;
                self.credit(u32::from(steps == 2));
            }
        }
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
    let unit = run.field()[0].unwrap();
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
    assert_eq!(run.field().len(), 13);
    assert_eq!(run.equipment().len(), 3);
    assert!(
        run.equipment()
            .iter()
            .all(|e| e.definition_id == WEALTH_DIAMOND)
    );
}
