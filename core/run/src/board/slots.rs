//! 棋盘只管理占位与行容量。角色、羁绊和奖励规则由运营层处理。
use super::{
    BenchOccupant, EquipmentBox, FRONT_SLOTS, MAX_FIELD_UNITS, Position, PositionError, UnitId,
};

#[derive(Clone, Debug)]
pub(crate) struct Board {
    field: Vec<Option<UnitId>>,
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
            initial_slots,
            bench: vec![None; bench].into(),
            overflow: Vec::new(),
        }
    }

    pub(super) fn field(&self) -> &[Option<UnitId>] {
        &self.field
    }
    pub(super) fn front(&self) -> &[Option<UnitId>] {
        &self.field[..self.field.len().min(FRONT_SLOTS)]
    }
    pub(super) fn back(&self) -> &[Option<UnitId>] {
        &self.field[self.front().len()..]
    }
    pub(super) fn bench(&self) -> &[Option<BenchOccupant>] {
        &self.bench
    }
    pub(super) fn overflow(&self) -> &[Option<BenchOccupant>] {
        &self.overflow
    }
    pub(super) fn capacity(&self, bonus: usize) -> usize {
        if self.initial_slots < FRONT_SLOTS {
            self.initial_slots
        } else {
            (self.initial_slots + bonus).min(MAX_FIELD_UNITS)
        }
    }

    pub(super) fn open_back_slot(&mut self, bonus: usize) -> Option<Position> {
        let limit = self.capacity(bonus).saturating_sub(FRONT_SLOTS);
        if self.back().iter().flatten().count() >= limit || !self.resize(bonus) {
            return None;
        }
        self.back()
            .iter()
            .position(Option::is_none)
            .map(|i| Position::Field(FRONT_SLOTS + i))
    }
    /// 收回末格前先确认后台容得下原有成员。只移动被收回格上的角色。
    pub(super) fn resize(&mut self, bonus: usize) -> bool {
        let slots = self.capacity(bonus);
        if slots < self.field.len() {
            if self.back().iter().flatten().count() > slots.saturating_sub(FRONT_SLOTS) {
                return false;
            }
            for i in slots..self.field.len() {
                if let Some(unit) = self.field[i].take() {
                    let free = self.field[FRONT_SLOTS..slots]
                        .iter_mut()
                        .find(|slot| slot.is_none())
                        .expect("checked back capacity");
                    *free = Some(unit);
                }
            }
        }
        self.field.resize(slots, None);
        true
    }

    pub(crate) fn fielded_units(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.field.iter().flatten().copied()
    }

    pub(crate) fn position_of(&self, id: UnitId) -> Option<Position> {
        let occupied = |slot: &Option<UnitId>| *slot == Some(id);
        self.field
            .iter()
            .position(occupied)
            .map(Position::Field)
            .or_else(|| {
                self.bench
                    .iter()
                    .position(|s| *s == Some(BenchOccupant::Unit(id)))
                    .map(Position::Bench)
            })
            .or_else(|| {
                self.overflow
                    .iter()
                    .position(|s| *s == Some(BenchOccupant::Unit(id)))
                    .map(Position::Overflow)
            })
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
