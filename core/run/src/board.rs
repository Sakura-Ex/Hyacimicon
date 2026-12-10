use crate::{RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Field(usize),
    Bench(usize),
    Overflow(usize),
}

#[derive(Clone, Debug)]
pub(crate) struct Board {
    field: Box<[Option<UnitId>]>,
    bench: Box<[Option<UnitId>]>,
    overflow: Vec<Option<UnitId>>,
}

impl Board {
    pub(crate) fn empty(field: usize, bench: usize) -> Self {
        Self {
            overflow: Vec::new(),
            field: vec![None; field].into(),
            bench: vec![None; bench].into(),
        }
    }
    pub(crate) fn clear_unit(&mut self, id: UnitId) {
        if let Some(slot) = self
            .field
            .iter_mut()
            .chain(&mut self.bench)
            .chain(&mut self.overflow)
            .find(|slot| **slot == Some(id))
        {
            *slot = None;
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

    fn slot(&mut self, position: Position) -> &mut Option<UnitId> {
        match position {
            Position::Field(i) => &mut self.field[i],
            Position::Overflow(i) => &mut self.overflow[i],
            Position::Bench(i) => &mut self.bench[i],
        }
    }
}

impl RunState {
    pub fn field(&self) -> &[Option<UnitId>] {
        &self.board.field
    }
    pub fn bench(&self) -> &[Option<UnitId>] {
        &self.board.bench
    }

    pub fn overflow(&self) -> &[Option<UnitId>] {
        &self.board.overflow
    }

    pub fn has_overflow_units(&self) -> bool {
        self.overflow().iter().any(Option::is_some)
    }

    /// 传入本局尚未放置的实例，目标为空格。传入 None 可清空该格。
    pub fn set_position(&mut self, position: Position, unit: Option<UnitId>) {
        debug_assert!(unit.is_none_or(|id| self.has_unit(id)
            && !self.field().contains(&Some(id))
            && !self.bench().contains(&Some(id))
            && !self.overflow().contains(&Some(id))));
        let slot = self.board.slot(position);
        debug_assert!(unit.is_none() || slot.is_none());
        *slot = unit;
    }

    pub fn swap_positions(&mut self, a: Position, b: Position) {
        let first = *self.board.slot(a);
        let second = std::mem::replace(self.board.slot(b), first);
        *self.board.slot(a) = second;
    }
}
