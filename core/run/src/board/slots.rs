//! 棋盘只管理占位与行容量。角色、羁绊和奖励规则由运营层处理。
use super::{
    BenchOccupant, EquipmentBox, FRONT_SLOTS, MAX_FIELD_UNITS, Position, PositionError, UnitId,
};

/// 场上、备战席和溢出区的当前占位。读取完整场上名单用 [`Self::field_slots`]，调整阵容用 [`crate::RunState::swap_positions`]。
#[derive(Clone, Debug)]
pub struct Board {
    pub(super) field: Vec<Option<UnitId>>,
    pub(super) npcs: Vec<super::Npc>,
    pub(super) next_npc: usize,
    initial_slots: usize,
    bench: Box<[Option<BenchOccupant>]>,
    overflow: Vec<Option<BenchOccupant>>,
}

impl Board {
    pub(crate) fn empty(field: usize, bench: usize) -> Self {
        let initial_slots = field.min(10);
        let mut slots = Vec::with_capacity(field.min(MAX_FIELD_UNITS));
        slots.resize(initial_slots, None);
        Self {
            field: slots,
            npcs: Vec::new(),
            next_npc: 0,
            initial_slots,
            bench: vec![None; bench].into(),
            overflow: Vec::new(),
        }
    }

    /// 场上角色投影。读取含特殊单位的实际占位请用 [Self::field_slots]。
    pub fn field(&self) -> &[Option<UnitId>] {
        &self.field
    }
    /// 读取前台角色格，最多四格。特殊单位另见 [`Self::field_slots`]。
    pub fn front(&self) -> &[Option<UnitId>] {
        &self.field[..self.initial_slots.min(FRONT_SLOTS)]
    }
    /// 后台的普通角色与召唤角色。检查空位时用 [Self::field_occupant]。
    pub fn back(&self) -> &[Option<UnitId>] {
        &self.field[self.front().len()..]
    }
    /// 按格位读取常规备战席，保留空格与箱典。
    pub fn bench(&self) -> &[Option<BenchOccupant>] {
        &self.bench
    }
    /// 按原格位读取溢出区。即使切片非空，也要检查是否仍有占用物。
    pub fn overflow(&self) -> &[Option<BenchOccupant>] {
        &self.overflow
    }
    pub(super) fn capacity(&self, bonus: usize) -> usize {
        let ordinary = if self.initial_slots < FRONT_SLOTS {
            self.initial_slots
        } else {
            (self.initial_slots + bonus).min(MAX_FIELD_UNITS)
        };
        ordinary + self.npcs.len()
    }

    pub(super) fn free_back_slot(&self, end: usize) -> Option<usize> {
        (self.front().len()..end).find(|&i| self.field[i].is_none() && self.npc_at(i).is_none())
    }

    pub(super) fn open_back_slot(&mut self, bonus: usize) -> Option<Position> {
        let end = self.capacity(bonus);
        if self.back().iter().flatten().count() + self.npcs.len() >= end - self.front().len() {
            return None;
        }
        self.resize(bonus);
        self.free_back_slot(end).map(Position::Field)
    }

    /// 缩容只回收后台空格。从末尾开始移除，保留角色和特殊单位的相对顺序。
    /// 空格不够时，多出的单位留在场上，下一次腾出空格再收回。
    pub(super) fn resize(&mut self, bonus: usize) {
        let limit = self.capacity(bonus);
        if self.field.len() <= limit {
            self.field.resize(limit, None);
            return;
        }
        for i in (self.front().len()..self.field.len()).rev() {
            if self.field[i].is_some() || self.npc_at(i).is_some() {
                continue;
            }
            self.field.remove(i);
            for npc in &mut self.npcs {
                if npc.field > i {
                    npc.field -= 1;
                }
            }
            if self.field.len() == limit {
                break;
            }
        }
    }

    pub(crate) fn fielded_units(&self) -> impl Iterator<Item = UnitId> + Clone + '_ {
        self.field.iter().flatten().copied()
    }

    pub(crate) fn position_of(&self, id: UnitId) -> Option<Position> {
        self.field
            .iter()
            .position(|&slot| slot == Some(id))
            .map(Position::Field)
            .or_else(|| {
                self.reserve_slots().find_map(|(position, occupant)| {
                    (occupant == Some(BenchOccupant::Unit(id))).then_some(position)
                })
            })
    }

    /// 收起的格位按原顺序优先补空位，多出的角色和箱子进入溢出区。
    pub(crate) fn resize_bench(&mut self, len: usize) {
        let mut slots = std::mem::take(&mut self.bench).into_vec();
        if len >= slots.len() {
            slots.resize(len, None);
            self.bench = slots.into();
            return;
        }
        let displaced = slots.split_off(len);
        self.bench = slots.into();
        for item in displaced.into_iter().flatten() {
            let pos = self.reward_position();
            self.put(pos, Some(item));
        }
    }

    pub(crate) fn reward_position(&mut self) -> Position {
        if let Some(i) = self.bench.iter().position(Option::is_none) {
            return Position::Bench(i);
        }
        if let Some(i) = self.overflow.iter().position(Option::is_none) {
            return Position::Overflow(i);
        }
        self.overflow.push(None);
        Position::Overflow(self.overflow.len() - 1)
    }

    pub(crate) fn reserve_positions(&self) -> impl Iterator<Item = Position> + Clone + use<> {
        (0..self.bench.len())
            .map(Position::Bench)
            .chain((0..self.overflow.len()).map(Position::Overflow))
    }

    /// 先备战席，再溢出区。保留原格位和空格，供换位、箱典和诊断共用。
    pub(crate) fn reserve_slots(
        &self,
    ) -> impl Iterator<Item = (Position, Option<BenchOccupant>)> + '_ {
        self.reserve_positions()
            .map(|pos| (pos, self.occupant(pos)))
    }

    pub(crate) fn unit_at(&self, pos: Position) -> Option<UnitId> {
        self.occupant(pos)?.unit()
    }

    pub(crate) fn occupant(&self, pos: Position) -> Option<BenchOccupant> {
        match pos {
            Position::Field(i) => self.field[i].map(BenchOccupant::Unit),
            Position::Bench(i) => self.bench[i],
            Position::Overflow(i) => self.overflow[i],
        }
    }

    fn put(&mut self, pos: Position, occupant: Option<BenchOccupant>) {
        match pos {
            Position::Field(i) => {
                self.field[i] = occupant.map(|entry| match entry {
                    BenchOccupant::Unit(id) => id,
                    BenchOccupant::Box(_) => unreachable!("box on field"),
                })
            }
            Position::Bench(i) => self.bench[i] = occupant,
            Position::Overflow(i) => self.overflow[i] = occupant,
        }
    }

    pub(super) fn check_slot(&self, pos: Position) -> Result<(), PositionError> {
        match pos {
            Position::Field(i) if i >= self.field.len() => Err(PositionError::LockedFieldSlot),
            Position::Bench(i) if i >= self.bench().len() => Err(PositionError::InvalidSlot),
            Position::Overflow(i) if i >= self.overflow().len() => Err(PositionError::InvalidSlot),
            _ => Ok(()),
        }
    }

    pub(super) fn place(
        &mut self,
        pos: Position,
        unit: Option<UnitId>,
    ) -> Result<Option<UnitId>, PositionError> {
        self.check_slot(pos)?;
        if self.has_npc(pos) {
            return Err(PositionError::MovementLocked);
        }
        let old = self.occupant(pos);
        if matches!(old, Some(BenchOccupant::Box(_))) {
            return Err(PositionError::BoxOccupied);
        }
        if let Some(id) = unit
            && (old.is_some() || self.position_of(id).is_some())
        {
            return Err(PositionError::MovementLocked);
        }
        self.put(pos, unit.map(BenchOccupant::Unit));
        Ok(old.and_then(BenchOccupant::unit))
    }

    pub(super) fn swap(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        self.check_slot(a)?;
        self.check_slot(b)?;
        if a == b {
            return Ok(());
        }
        if let (Position::Field(i), Position::Field(j)) = (a, b) {
            if (i < self.front().len() && self.npc_at(j).is_some())
                || (j < self.front().len() && self.npc_at(i).is_some())
            {
                return Err(PositionError::MovementLocked);
            }
            self.swap_fields(i, j);
            return Ok(());
        }
        if self.has_npc(a) || self.has_npc(b) {
            return Err(PositionError::MovementLocked);
        }
        let first = self.occupant(a);
        let second = self.occupant(b);
        for (item, dest) in [(first, b), (second, a)] {
            if matches!(item, Some(BenchOccupant::Box(_))) {
                match dest {
                    Position::Field(_) => return Err(PositionError::BoxOnField),
                    Position::Overflow(_) => return Err(PositionError::BoxIntoOverflow),
                    Position::Bench(_) => {}
                }
            }
        }
        self.put(a, second);
        self.put(b, first);
        Ok(())
    }

    pub(crate) fn set_box(&mut self, pos: Position, item: Option<EquipmentBox>) {
        let slot = match pos {
            Position::Bench(i) => &mut self.bench[i],
            Position::Overflow(i) => &mut self.overflow[i],
            Position::Field(_) => unreachable!("boxes require a reserve slot"),
        };
        assert!(!matches!(slot, Some(BenchOccupant::Unit(_))));
        *slot = item.map(BenchOccupant::Box);
    }
}
