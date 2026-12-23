use super::{Effect, EnvironmentError, EnvironmentInputs};
use crate::traits::emblems::emblem_members;
use crate::{
    EquipmentKind, RunState,
    items::Items,
    route::{NodeKind, ROUTE},
};
use std::fmt;

/// 115、116 的实抽星徽。116 试算各槽在第几次正式入场时转移，None 表示全程保留。
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct PeppyReplay {
    pub emblems: [u32; 3],
    pub transfer_on_entry: [Option<usize>; 3],
}

impl fmt::Debug for PeppyReplay {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PeppyReplay")
            .field("emblems", &self.emblems)
            .finish_non_exhaustive()
    }
}

/// 按开局槽位保留已发生的转移。此后装备的位置和当前定义由 equipment() 提供。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PeppyEmblem {
    Worn(u32),
    Transferred {
        definition: u32,
        instance_id: u32,
        entry: usize,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Peppy {
    pub npc_id: u32,
    pub slots: [PeppyEmblem; 3],
}

#[derive(Clone)]
pub(super) struct Companion {
    visible: Peppy,
    count_emblems: bool,
    transfer_on_entry: [Option<usize>; 3],
}

impl fmt::Debug for Companion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.visible.fmt(f)
    }
}

impl Companion {
    pub(super) fn resolve(
        npc_id: u32,
        inputs: &EnvironmentInputs,
    ) -> Result<Box<Self>, EnvironmentError> {
        use EnvironmentError::*;
        let replay = inputs.peppy.ok_or(MissingPeppyReplay)?;
        let entries = ROUTE
            .iter()
            .filter(|node| node.kind != NodeKind::Supply)
            .count();
        for (slot, definition) in replay.emblems.into_iter().enumerate() {
            if emblem_members(definition).is_none() {
                return Err(InvalidPeppyEmblem(definition));
            }
            if inputs.equipment.kind(definition) != Some(EquipmentKind::StarEmblem) {
                return Err(MissingEquipment {
                    definition,
                    expected: EquipmentKind::StarEmblem,
                });
            }
            if let Some(entry) = replay.transfer_on_entry[slot]
                && (npc_id != 7 || !(1..=entries).contains(&entry))
            {
                return Err(InvalidPeppyTransfer(slot));
            }
        }
        Ok(Box::new(Self {
            visible: Peppy {
                npc_id,
                slots: replay.emblems.map(PeppyEmblem::Worn),
            },
            count_emblems: inputs.count_peppy_emblems,
            transfer_on_entry: replay.transfer_on_entry,
        }))
    }

    fn enter(&mut self, entry: usize, items: &mut Items) {
        for (slot, due) in self.visible.slots.iter_mut().zip(self.transfer_on_entry) {
            if due == Some(entry)
                && let PeppyEmblem::Worn(definition) = *slot
            {
                *slot = PeppyEmblem::Transferred {
                    definition,
                    instance_id: items.add_equipment(definition),
                    entry,
                };
            }
        }
    }
}

impl Effect {
    pub(super) fn counted_emblems(&self) -> impl Iterator<Item = u32> + '_ {
        let slots = match self {
            Self::Peppy(p) if p.count_emblems => &p.visible.slots[..],
            _ => &[],
        };
        slots.iter().filter_map(|slot| match slot {
            PeppyEmblem::Worn(definition) => Some(*definition),
            PeppyEmblem::Transferred { .. } => None,
        })
    }
}

impl RunState {
    pub(crate) fn enter_environment_emblems(&mut self, entry: usize) {
        if let Some(Effect::Peppy(companion)) =
            self.environment.as_mut().map(|active| &mut active.effect)
        {
            companion.enter(entry, &mut self.items);
            if companion.count_emblems {
                self.sync_trait_effects();
            }
        }
    }

    /// 只向羁绊模块传递当前生效的羁绊，不传未发生的掉落时间。
    pub(crate) fn environment_emblems(&self) -> impl Iterator<Item = crate::TraitId> + '_ {
        self.environment
            .iter()
            .flat_map(|active| active.effect.counted_emblems())
            .filter_map(|definition| self.emblem_trait(definition))
    }

    pub fn peppy(&self) -> Option<Peppy> {
        match &self.environment.as_ref()?.effect {
            Effect::Peppy(companion) => Some(companion.visible),
            _ => None,
        }
    }
}
