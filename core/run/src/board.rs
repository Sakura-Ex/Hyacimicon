use crate::{EquipmentBox, RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Field(usize),
    Bench(usize),
    Overflow(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionError {
    CharacterAlreadyFielded,
    BoxOnField,
    BoxIntoOverflow,
    BoxOccupied,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchOccupant {
    Unit(UnitId),
    Box(EquipmentBox),
}

impl BenchOccupant {
    pub fn unit(self) -> Option<UnitId> {
        match self {
            Self::Unit(id) => Some(id),
            Self::Box(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) struct Board {
    field: Box<[Option<UnitId>]>,
    bench: Box<[Option<BenchOccupant>]>,
    overflow: Vec<Option<BenchOccupant>>,
}

impl Board {
    pub(crate) fn empty(field: usize, bench: usize) -> Self {
        Self {
            overflow: Vec::new(),
            field: vec![None; field].into(),
            bench: vec![None; bench].into(),
        }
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

    pub(crate) fn occupant(&self, pos: Position) -> Option<BenchOccupant> {
        match pos {
            Position::Field(i) => self.field[i].map(BenchOccupant::Unit),
            Position::Bench(i) => self.bench[i],
            Position::Overflow(i) => self.overflow[i],
        }
    }

    pub(crate) fn put(&mut self, pos: Position, occupant: Option<BenchOccupant>) {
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
}

impl RunState {
    pub fn field(&self) -> &[Option<UnitId>] {
        &self.board.field
    }
    pub fn bench(&self) -> &[Option<BenchOccupant>] {
        &self.board.bench
    }

    pub fn overflow(&self) -> &[Option<BenchOccupant>] {
        &self.board.overflow
    }

    pub fn has_overflow_occupants(&self) -> bool {
        self.overflow().iter().any(Option::is_some)
    }

    /// 传入本局尚未放置的实例，目标为空格。传入 None 可清空该格。
    pub fn set_position(
        &mut self,
        position: Position,
        unit: Option<UnitId>,
    ) -> Result<(), PositionError> {
        if matches!(self.board.occupant(position), Some(BenchOccupant::Box(_))) {
            return Err(PositionError::BoxOccupied);
        }
        if let (Position::Field(slot), Some(id)) = (position, unit) {
            self.check_field_entry(slot, id)?;
        }
        self.write_position(position, unit);
        Ok(())
    }

    fn check_field_entry(&self, field_slot: usize, incoming: UnitId) -> Result<(), PositionError> {
        let character = self.unit(incoming).character;
        for (slot, occupant) in self.field().iter().enumerate() {
            if slot != field_slot && occupant.is_some_and(|id| self.unit(id).character == character)
            {
                return Err(PositionError::CharacterAlreadyFielded);
            }
        }
        Ok(())
    }

    /// 内部放置已知合法的实例，或清空一个格子。
    pub(crate) fn write_position(&mut self, position: Position, unit: Option<UnitId>) {
        debug_assert!(
            !matches!((position, unit), (Position::Field(i), Some(id)) if self.check_field_entry(i, id).is_err())
        );
        debug_assert!(unit.is_none_or(|id| {
            self.has_unit(id)
                && !self.field().contains(&Some(id))
                && !self.bench().contains(&Some(crate::BenchOccupant::Unit(id)))
                && !self
                    .overflow()
                    .contains(&Some(crate::BenchOccupant::Unit(id)))
        }));
        let old = self.board.occupant(position);
        debug_assert!(unit.is_none() || old.is_none());
        self.board.put(position, unit.map(BenchOccupant::Unit));
        if matches!(position, Position::Field(_)) {
            self.field_traits_changed(old.and_then(BenchOccupant::unit), unit);
        }
    }

    pub fn swap_positions(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        let first = self.board.occupant(a);
        let second = self.board.occupant(b);
        if a != b
            && (matches!(
                (first, b),
                (Some(BenchOccupant::Box(_)), Position::Overflow(_))
            ) || matches!(
                (second, a),
                (Some(BenchOccupant::Box(_)), Position::Overflow(_))
            ))
        {
            return Err(PositionError::BoxIntoOverflow);
        }
        let field_change = match (a, b) {
            (Position::Field(_), Position::Field(_)) => None,
            (Position::Field(i), _) => Some((i, first, second)),
            (_, Position::Field(i)) => Some((i, second, first)),
            _ => None,
        };
        if let Some((slot, _, Some(incoming))) = field_change {
            let id = incoming.unit().ok_or(PositionError::BoxOnField)?;
            self.check_field_entry(slot, id)?;
        }
        self.board.put(a, second);
        self.board.put(b, first);
        if let Some((_, outgoing, incoming)) = field_change {
            self.field_traits_changed(
                outgoing.and_then(BenchOccupant::unit),
                incoming.and_then(BenchOccupant::unit),
            );
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Layout, Unit};

    #[test]
    fn duplicates_are_rejected_before_writing_but_can_replace_each_other() {
        let mut run = RunState::empty(
            Layout {
                offers: 0,
                field: 3,
                bench: 1,
            },
            crate::tests::fixtures(),
        );
        let character = crate::tests::character(0);
        let one = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        let two = run.insert_unit(Unit {
            character,
            stars: 2,
        });
        let three = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        let other = run.insert_unit(Unit {
            character: crate::tests::character(1),
            stars: 1,
        });
        let field = Position::Field;
        let bench = Position::Bench(0);
        run.set_position(field(0), Some(one)).unwrap();
        assert_eq!(
            run.set_position(field(2), Some(two)),
            Err(PositionError::CharacterAlreadyFielded)
        );
        run.set_position(field(1), Some(other)).unwrap();
        run.set_position(bench, Some(two)).unwrap();
        let overflow = run.board.reward_position();
        run.set_position(overflow, Some(three)).unwrap();

        for pos in [bench, overflow] {
            for target in [field(1), field(2)] {
                assert_eq!(
                    run.swap_positions(pos, target),
                    Err(PositionError::CharacterAlreadyFielded)
                );
                assert_eq!(
                    run.swap_positions(target, pos),
                    Err(PositionError::CharacterAlreadyFielded)
                );
            }
        }
        assert_eq!(run.field(), &[Some(one), Some(other), None]);
        assert_eq!(run.bench(), &[Some(crate::BenchOccupant::Unit(two))]);
        assert_eq!(run.overflow(), &[Some(crate::BenchOccupant::Unit(three))]);

        run.swap_positions(field(0), bench).unwrap();
        assert_eq!(run.bench(), &[Some(crate::BenchOccupant::Unit(one))]);
        assert_eq!(run.field()[0], Some(two));
        run.swap_positions(field(0), field(1)).unwrap();
        run.swap_positions(overflow, field(1)).unwrap();
        assert_eq!(run.field(), &[Some(other), Some(three), None]);
        assert_eq!(run.overflow(), &[Some(crate::BenchOccupant::Unit(two))]);
        run.sell_unit(three);
        run.swap_positions(bench, field(2)).unwrap();
        assert_eq!(run.field(), &[Some(other), None, Some(one)]);
    }
}
