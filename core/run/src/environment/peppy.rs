use super::{Effect, EnvironmentError, EnvironmentInputs};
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
    npc_id: u32,
    unit: Option<crate::NpcId>,
    emblems: [u32; 3],
    transferred: [Option<PeppyEmblem>; 3],
    random: bool,
    transfer_on_entry: [Option<usize>; 3],
}

impl fmt::Debug for Companion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Companion")
            .field("npc_id", &self.npc_id)
            .field("unit", &self.unit)
            .finish_non_exhaustive()
    }
}

impl Companion {
    pub(super) fn resolve(
        npc_id: u32,
        inputs: &EnvironmentInputs,
        random: bool,
    ) -> Result<Box<Self>, EnvironmentError> {
        use EnvironmentError::*;
        let replay = inputs.peppy.ok_or(MissingPeppyReplay)?;
        let entries = ROUTE
            .iter()
            .filter(|node| node.kind != NodeKind::Supply)
            .count();
        for (slot, definition) in replay.emblems.into_iter().enumerate() {
            if crate::generated_run_catalog::star_emblem(definition).is_none() {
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
            npc_id,
            unit: None,
            emblems: replay.emblems,
            transferred: [None; 3],
            random,
            transfer_on_entry: replay.transfer_on_entry,
        }))
    }

    pub(super) fn place(&mut self, run: &mut RunState) {
        self.unit = Some(run.add_npc(self.npc_id, self.emblems.map(Some)));
    }

    pub(super) fn enter(
        &mut self,
        entry: usize,
        below: &mut impl FnMut(usize) -> usize,
        board: &mut crate::board::Board,
        items: &mut Items,
    ) -> Option<crate::NpcId> {
        let id = self.unit?;
        if self.random {
            let mut remaining = self
                .transferred
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.is_none().then_some(i));
            let n = remaining.clone().count();
            // 4.8 试算，每次正式入场有 20% 概率掉一枚。
            if n > 0 && below(5) == 0 {
                self.transfer_on_entry[remaining.nth(below(n)).unwrap()] = Some(entry);
            }
        }
        let mut changed = false;
        for (slot, due) in self.transfer_on_entry.into_iter().enumerate() {
            if due == Some(entry)
                && let Some(definition) = board.transfer_npc_equipment(id, slot)
            {
                changed = true;
                self.transferred[slot] = Some(PeppyEmblem::Transferred {
                    definition,
                    instance_id: items.add_equipment(definition),
                    entry,
                });
            }
        }
        changed.then_some(id)
    }
}

impl RunState {
    pub(crate) fn stop_peppy_transfers(&mut self) {
        if let Some(environment) = &mut self.environment
            && let Effect::Peppy(companion) = &mut environment.effect
        {
            companion.unit = None;
        }
    }

    /// 开局环境 115、116 的佩佩和已经发生的星徽转移。所有特殊单位的站位见 [Self::npcs]。
    pub fn peppy(&self) -> Option<Peppy> {
        let Effect::Peppy(companion) = &self.environment.as_ref()?.effect else {
            return None;
        };
        let npc = self
            .npcs()
            .iter()
            .find(|npc| Some(npc.id) == companion.unit)?;
        Some(Peppy {
            npc_id: npc.npc_id,
            slots: std::array::from_fn(|i| {
                companion.transferred[i].unwrap_or(PeppyEmblem::Worn(companion.emblems[i]))
            }),
        })
    }
}
