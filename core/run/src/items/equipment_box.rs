use crate::{Position, RunState, board::BenchOccupant, items::EquipmentKind};

/// 箱子对应的候选池。按种类选择装备、阿哈装备或聘用书的查看入口。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum EquipmentBoxKind {
    /// 简易装备四选一。
    Basic,
    /// 进阶装备四选一。
    Advanced,
    /// 特权装备四选一。
    Privilege,
    /// 星徽四选一。
    StarEmblem,
    /// 阿哈简易装备四选一。
    AhaBasic,
    /// 从四名同费用角色中选择一名。
    Hiring(u8),
}

impl EquipmentBoxKind {
    fn equipment_kind(self) -> Option<EquipmentKind> {
        Some(match self {
            Self::Hiring(_) => return None,
            Self::Basic | Self::AhaBasic => EquipmentKind::Basic,
            Self::Advanced => EquipmentKind::Advanced,
            Self::Privilege => EquipmentKind::Privilege,
            Self::StarEmblem => EquipmentKind::StarEmblem,
        })
    }
}

/// 占用一个位置的箱子，首次查看后保存候选，确认领取时腾出位置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EquipmentBox {
    /// 首次查看时使用的候选类别。
    pub kind: EquipmentBoxKind,
    offers: Option<[u32; 4]>,
}

impl EquipmentBox {
    /// 读取已经展示的候选。聘用书中保存角色定义表下标。
    pub(crate) fn revealed(self) -> Option<[u32; 4]> {
        self.offers
    }

    pub(crate) fn new(kind: EquipmentBoxKind) -> Self {
        Self { kind, offers: None }
    }
}

fn draw_offers(pool: &[u32], below: impl FnMut(usize) -> usize) -> Option<[u32; 4]> {
    if pool.len() < 4 {
        return None;
    }
    Some(crate::sampling::distinct_indices(pool.len(), below).map(|i| pool[i]))
}

impl super::EquipmentCatalog {
    pub(crate) fn can_offer_box(&self, kind: EquipmentBoxKind) -> bool {
        kind.equipment_kind()
            .is_some_and(|k| self.reforge_pool.definitions(k).len() >= 4)
    }
}

impl RunState {
    pub(crate) fn grant_reward_box(&mut self, kind: EquipmentBoxKind) {
        let pos = self.board.reward_position();
        self.board.set_box(pos, Some(EquipmentBox::new(kind)));
    }

    fn equipment_box_at(&self, pos: Position) -> Option<EquipmentBox> {
        let slot = match pos {
            Position::Bench(i) => self.board.bench().get(i),
            Position::Overflow(i) => self.board.overflow().get(i),
            Position::Field(_) => None,
        };
        match slot {
            Some(Some(BenchOccupant::Box(b))) => Some(*b),
            _ => None,
        }
    }

    /// 首次查看时从该种类等概率抽取四件。再次查看返回同一组，关闭无需修改对局。
    pub fn view_equipment_box(
        &mut self,
        pos: Position,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[u32; 4]> {
        let mut equipment_box = self.equipment_box_at(pos)?;
        let kind = equipment_box.kind.equipment_kind()?;
        if let Some(offers) = equipment_box.offers {
            return Some(offers);
        }
        let pool = self.items.catalog.reforge_pool.definitions(kind);
        let offers = draw_offers(pool, below)?;
        equipment_box.offers = Some(offers);
        self.board.set_box(pos, Some(equipment_box));
        Some(offers)
    }

    /// 首次查看聘用书时抽取四名不同角色。重复查看和挪动保留候选。
    pub fn view_hiring(
        &mut self,
        pos: Position,
        below: impl FnMut(usize) -> usize,
    ) -> Option<[crate::CharacterId; 4]> {
        let mut book = self.equipment_box_at(pos)?;
        let EquipmentBoxKind::Hiring(cost) = book.kind else {
            return None;
        };
        if let Some(ids) = book.offers {
            return Some(ids.map(|i| self.catalog.id_at(i as usize)));
        }
        let candidates: Vec<_> = (0..self.catalog.tier_range(4).end)
            .map(|i| self.catalog.id_at(i))
            .filter(|&id| self.character_cost(id) == cost)
            .collect();
        if candidates.len() < 4 {
            return None;
        }
        let ids = crate::sampling::distinct_indices(candidates.len(), below).map(|i| candidates[i]);
        book.offers = Some(ids.map(|id| id.index() as u32));
        self.board.set_box(pos, Some(book));
        Some(ids)
    }
    /// 消耗已查看的聘用书，发放所选的一星角色。无效选择保留原件。
    pub fn hire_character(&mut self, pos: Position, choice: usize) -> Option<crate::CharacterId> {
        let book = self.equipment_box_at(pos)?;
        let EquipmentBoxKind::Hiring(_) = book.kind else {
            return None;
        };
        let character = self.catalog.id_at(*book.offers?.get(choice)? as usize);
        self.board.set_box(pos, None);
        self.grant_reward_character(character);
        Some(character)
    }

    fn box_choice(&self, pos: Position, choice: usize, aha: bool) -> Option<u32> {
        let selected = self.equipment_box_at(pos)?;
        selected.kind.equipment_kind()?;
        if (selected.kind == EquipmentBoxKind::AhaBasic) != aha {
            return None;
        }
        selected.offers?.get(choice).copied()
    }

    /// 从已查看的普通箱典中确认一项，创建装备并腾出格位。
    pub fn open_equipment_box(&mut self, pos: Position, choice: usize) -> Option<u32> {
        let definition = self.box_choice(pos, choice, false)?;
        let definition = self
            .companion
            .turbulent_item(self.effects.received_item(definition));
        let id = self.add_equipment(definition);
        self.board.set_box(pos, None);
        Some(id)
    }

    /// 阿哈简易武装箱与普通箱典共用查看流程，领取时签发专属实例。
    pub fn open_aha_equipment_box(
        &mut self,
        pos: Position,
        choice: usize,
    ) -> Option<crate::items::AhaEquipmentId> {
        let definition = self.box_choice(pos, choice, true)?;
        let id = self.add_aha_equipment(definition)?;
        self.board.set_box(pos, None);
        Some(id)
    }
}

#[cfg(test)]
mod tests;
