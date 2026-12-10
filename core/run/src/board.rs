use crate::{RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Field(usize),
    Bench(usize),
    Overflow(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharacterAlreadyFielded;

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
    pub(crate) fn position_of(&self, id: UnitId) -> Option<Position> {
        let occupied = |slot: &Option<UnitId>| *slot == Some(id);
        self.field
            .iter()
            .position(occupied)
            .map(Position::Field)
            .or_else(|| self.bench.iter().position(occupied).map(Position::Bench))
            .or_else(|| {
                self.overflow
                    .iter()
                    .position(occupied)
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
    pub fn set_position(
        &mut self,
        position: Position,
        unit: Option<UnitId>,
    ) -> Result<(), CharacterAlreadyFielded> {
        if let (Position::Field(slot), Some(id)) = (position, unit) {
            self.check_field_entry(slot, id)?;
        }
        self.write_position(position, unit);
        Ok(())
    }

    fn check_field_entry(
        &self,
        field_slot: usize,
        incoming: UnitId,
    ) -> Result<(), CharacterAlreadyFielded> {
        let character = self.unit(incoming).character;
        for (slot, occupant) in self.field().iter().enumerate() {
            if slot != field_slot && occupant.is_some_and(|id| self.unit(id).character == character)
            {
                return Err(CharacterAlreadyFielded);
            }
        }
        Ok(())
    }

    /// 内部放置已知合法的实例，或清空一个格子。
    pub(crate) fn write_position(&mut self, position: Position, unit: Option<UnitId>) {
        debug_assert!(
            !matches!((position, unit), (Position::Field(i), Some(id)) if self.check_field_entry(i, id).is_err())
        );
        debug_assert!(unit.is_none_or(|id| self.has_unit(id)
            && !self.field().contains(&Some(id))
            && !self.bench().contains(&Some(id))
            && !self.overflow().contains(&Some(id))));
        let slot = self.board.slot(position);
        debug_assert!(unit.is_none() || slot.is_none());
        let old = std::mem::replace(slot, unit);
        if matches!(position, Position::Field(_)) {
            self.field_traits_changed(old, unit);
        }
    }

    pub fn swap_positions(
        &mut self,
        a: Position,
        b: Position,
    ) -> Result<(), CharacterAlreadyFielded> {
        let entry = match (a, b) {
            (Position::Field(_), Position::Field(_)) => None,
            (Position::Field(i), other) | (other, Position::Field(i)) => {
                self.board.slot(other).map(|id| (i, id))
            }
            _ => None,
        };
        if let Some((slot, id)) = entry {
            self.check_field_entry(slot, id)?;
        }
        let first = *self.board.slot(a);
        let second = std::mem::replace(self.board.slot(b), first);
        *self.board.slot(a) = second;
        match (a, b) {
            (Position::Field(_), Position::Field(_)) => {}
            (Position::Field(_), _) => self.field_traits_changed(first, second),
            (_, Position::Field(_)) => self.field_traits_changed(second, first),
            _ => {}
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
                crystal_kinds: 0,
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
            Err(CharacterAlreadyFielded)
        );
        run.set_position(field(1), Some(other)).unwrap();
        run.set_position(bench, Some(two)).unwrap();
        let overflow = run.board.reward_position();
        run.set_position(overflow, Some(three)).unwrap();

        for pos in [bench, overflow] {
            for target in [field(1), field(2)] {
                assert_eq!(
                    run.swap_positions(pos, target),
                    Err(CharacterAlreadyFielded)
                );
                assert_eq!(
                    run.swap_positions(target, pos),
                    Err(CharacterAlreadyFielded)
                );
            }
        }
        assert_eq!(run.field(), &[Some(one), Some(other), None]);
        assert_eq!(run.bench(), &[Some(two)]);
        assert_eq!(run.overflow(), &[Some(three)]);

        run.swap_positions(field(0), bench).unwrap();
        assert_eq!(run.bench(), &[Some(one)]);
        assert_eq!(run.field()[0], Some(two));
        run.swap_positions(field(0), field(1)).unwrap();
        run.swap_positions(overflow, field(1)).unwrap();
        assert_eq!(run.field(), &[Some(other), Some(three), None]);
        assert_eq!(run.overflow(), &[Some(two)]);
        run.sell_unit(three);
        run.swap_positions(bench, field(2)).unwrap();
        assert_eq!(run.field(), &[Some(other), None, Some(one)]);
    }
}
