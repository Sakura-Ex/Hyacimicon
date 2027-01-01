//! 特殊单位共用后台场格。位置、已穿戴的固定装备与玩家可操作的角色实例分别记录。
use super::{Board, Position, RunState, UnitId};

/// 本局特殊单位的稳定编号，换位后仍指向同一实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct NpcId(usize);

/// 同一场格中的角色或特殊单位。只给普通角色分配可出售的 [UnitId]。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldOccupant {
    /// 玩家持有或角色效果召唤的局内实例。
    Unit(UnitId),
    /// 独立于角色牌库的场上特殊单位。
    Npc(NpcId),
}

/// 当前位置和穿戴情况。装备栏按游戏中的顺序保存物品编号，空栏为 None。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Npc {
    /// 本局签发的特殊单位实例编号，可区分同种单位。
    pub id: NpcId,
    /// GridFightNpcConfig.ID。
    pub npc_id: u32,
    /// 与 [Position::Field] 相同的全场下标。
    pub field: usize,
    /// 三个固定装备槽。空槽为 `None`，其余值为装备定义编号。
    pub equipment: [Option<u32>; 3],
}

impl Npc {
    /// 佩佩及其孪生副本。4.8 的 NpcType 1 对应 1 到 8。
    pub fn is_peppy(&self) -> bool {
        matches!(self.npc_id, 1..=8)
    }
}

impl Board {
    pub(super) fn npc_at(&self, field: usize) -> Option<NpcId> {
        self.npcs
            .iter()
            .find(|npc| npc.field == field)
            .map(|npc| npc.id)
    }

    pub(super) fn has_npc(&self, position: Position) -> bool {
        matches!(position, Position::Field(field) if self.npc_at(field).is_some())
    }

    pub(super) fn swap_fields(&mut self, first: usize, second: usize) {
        self.field.swap(first, second);
        for npc in &mut self.npcs {
            if npc.field == first {
                npc.field = second;
            } else if npc.field == second {
                npc.field = first;
            }
        }
    }

    pub(crate) fn npc_equipment(&self, id: NpcId) -> [Option<u32>; 3] {
        self.npcs
            .iter()
            .find(|npc| npc.id == id)
            .map_or([None; 3], |npc| npc.equipment)
    }

    pub(crate) fn set_apprentice_emblem(&mut self, id: NpcId, emblem: Option<u32>) {
        let npc = self
            .npcs
            .iter_mut()
            .find(|npc| npc.id == id)
            .expect("fielded apprentice");
        debug_assert_eq!(npc.npc_id, 201);
        npc.equipment[0] = emblem;
    }

    pub(crate) fn transfer_npc_equipment(&mut self, id: NpcId, slot: usize) -> Option<u32> {
        self.npcs.iter_mut().find(|npc| npc.id == id)?.equipment[slot].take()
    }

    /// 按获得顺序列出特殊单位。换位只更新 [Npc::field]，每个实例持有自己的固定装备。
    pub fn npcs(&self) -> &[Npc] {
        &self.npcs
    }

    /// 按实际站位读取角色和特殊单位，空格或越界返回 None。
    pub fn field_occupant(&self, field: usize) -> Option<FieldOccupant> {
        match self.field().get(field)? {
            Some(id) => Some(FieldOccupant::Unit(*id)),
            None => self.npc_at(field).map(FieldOccupant::Npc),
        }
    }

    /// 从前台第一格到后台末格依次读取占用情况，包含空格。
    pub fn field_slots(&self) -> impl ExactSizeIterator<Item = Option<FieldOccupant>> + '_ {
        (0..self.field().len()).map(|i| self.field_occupant(i))
    }

    /// 所有来源的佩佩数量，包括仍在场的孪生副本。
    pub fn peppy_count(&self) -> u32 {
        self.npcs().iter().filter(|npc| npc.is_peppy()).count() as u32
    }
}

impl RunState {
    /// 先登记固定装备，再按当前等级、额外人口和所有在场单位统一扩容。
    pub(crate) fn add_npc(&mut self, npc_id: u32, equipment: [Option<u32>; 3]) -> NpcId {
        let equipment = equipment.map(|item| item.map(|id| self.convert_equipment(id)));
        let id = NpcId(self.board.next_npc);
        self.board.next_npc += 1;
        let index = self.board.npcs.len();
        let field = self.board().field().len();
        // 已有溢出占位时，也给新来的单位追加一格，保留现有成员的站位。
        self.board.field.push(None);
        self.board.npcs.push(Npc {
            id,
            npc_id,
            field,
            equipment,
        });
        for item in equipment.into_iter().flatten() {
            self.on_new_equipment(item);
            if item == crate::items::WEALTH_DIAMOND {
                self.items.add_worn_diamond(id);
            }
        }
        self.sync_field_slots();
        self.board.npcs[index].field = self.board.field().len() - 1;
        self.sync_emblems(FieldOccupant::Npc(id));
        id
    }

    pub(crate) fn convert_npc_gear(&mut self) {
        for index in 0..self.board.npcs.len() {
            let equipment = self.board.npcs[index].equipment;
            self.board.npcs[index].equipment =
                equipment.map(|item| item.map(|id| self.convert_equipment(id)));
        }
    }

    pub(crate) fn equip_random_peppy(&mut self, draw: crate::effect::Draw<'_>) {
        let eligible = self
            .board
            .npcs()
            .iter()
            .enumerate()
            .filter_map(|(index, npc)| {
                if !npc.is_peppy() {
                    return None;
                }
                npc.equipment
                    .iter()
                    .position(Option::is_none)
                    .map(|slot| (index, slot))
            });
        if let Some((index, slot)) = crate::sampling::pick(eligible, draw) {
            let pool = self
                .items
                .aha_definitions(crate::items::EquipmentKind::Advanced);
            self.board.npcs[index].equipment[slot] =
                Some(self.convert_equipment(pool[draw(pool.len())]));
        }
    }

    /// 阿兰带走全部佩佩。保留其他特殊单位的编号，归还物品沿用穿戴前的定义。
    pub(crate) fn dismiss_peppies(&mut self) {
        if let Some(env) = &mut self.environment {
            env.stop_peppy_transfers();
        }
        for i in 0..self.board.npcs.len() {
            let npc = &mut self.board.npcs[i];
            if !npc.is_peppy() {
                continue;
            }
            let id = npc.id;
            let gear = std::mem::take(&mut npc.equipment);
            self.sync_emblems(FieldOccupant::Npc(id));
            for definition in gear.into_iter().flatten() {
                self.items.return_npc_gear(id, definition);
            }
        }
        self.board.npcs.retain(|npc| !npc.is_peppy());
        self.sync_field_slots();
    }
}
