pub(crate) use unit::Units;
pub const FRONT_SLOTS: usize = 4;
const MAX_FIELD_UNITS: usize = 13;
mod character;
pub use character::{
    CharacterCatalog, CharacterDefinition, CharacterId, CharacterSpec, S2RoleError,
};
mod twin_dragons;
mod unit;
use crate::{EquipmentBox, RunState};
pub use unit::{Unit, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Position {
    Field(usize),
    Bench(usize),
    Overflow(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionError {
    MovementLocked,
    InvalidSlot,
    CharacterAlreadyFielded,
    PopulationFull,
    MissingTwinDragon,
    WaitingForDebut,
    LockedFieldSlot,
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
    twin_dragons: Option<(UnitId, UnitId)>,
    field: Box<[Option<UnitId>]>,
    /// 常驻开放格数，不含腾荒借用的末格。
    available_slots: usize,
    /// 自动扩格前的棋盘分配长度，原本预留的锁定格要保留。
    before_twin_extension: Option<usize>,
    initial_back: u8,
    extra_population: u8,
    bench: Box<[Option<BenchOccupant>]>,
    overflow: Vec<Option<BenchOccupant>>,
}

impl Board {
    fn open_slots(&self) -> usize {
        if self.before_twin_extension.is_some() {
            self.available_slots.max(FRONT_SLOTS) + 1
        } else {
            self.available_slots
        }
    }

    pub(crate) fn fielded_units(&self) -> impl Iterator<Item = UnitId> + '_ {
        self.field.iter().flatten().copied()
    }

    pub(crate) fn empty(field: usize, bench: usize) -> Self {
        Self {
            twin_dragons: None,
            overflow: Vec::new(),
            available_slots: field.min(10),
            before_twin_extension: None,
            initial_back: field.saturating_sub(FRONT_SLOTS).min(6) as u8,
            extra_population: 0,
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
    pub fn front(&self) -> &[Option<UnitId>] {
        &self.field()[..self.field().len().min(FRONT_SLOTS)]
    }

    pub fn back(&self) -> &[Option<UnitId>] {
        &self.field()[self.front().len()..self.board.open_slots()]
    }

    pub(crate) fn fits_shop_level(&self, level: u8) -> bool {
        self.population() <= usize::from(level) + usize::from(self.board.extra_population)
    }

    pub fn population_limit(&self) -> usize {
        self.board
            .available_slots
            .min(MAX_FIELD_UNITS)
            .min(usize::from(self.shop_level()) + usize::from(self.board.extra_population))
    }

    /// 设置额外人口和已开放的后台格数。缩容时先移走超额角色。
    pub fn set_team_capacity(&mut self, extra_population: u8, back_slots: usize) -> bool {
        if (self.field().len() < 4 && back_slots != 0)
            || back_slots > 9
            || back_slots < usize::from(self.board.initial_back)
        {
            return false;
        }
        let slots = self.front().len() + back_slots;
        if self.population() > usize::from(self.shop_level()) + usize::from(extra_population) {
            return false;
        }
        if slots != self.board.available_slots {
            if self.field().iter().skip(slots).any(Option::is_some) {
                return false;
            }
            // 常驻扩容覆盖了临时格，之后腾荒离场不再回收该格。
            self.ensure_field_storage(slots);
            self.board.available_slots = slots;
            self.board.before_twin_extension = None;
        }
        self.board.extra_population = extra_population;
        true
    }

    fn ensure_field_storage(&mut self, slots: usize) {
        if slots > self.field().len() {
            let mut field = std::mem::take(&mut self.board.field).into_vec();
            field.resize(slots, None);
            self.board.field = field.into_boxed_slice();
        }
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
        self.check_slot(position)?;
        if unit.is_some_and(|id| !self.has_unit(id) || self.is_summoned(id))
            || self
                .board
                .unit_at(position)
                .is_some_and(|id| self.is_summoned(id))
        {
            return Err(PositionError::MovementLocked);
        }
        if matches!(self.board.occupant(position), Some(BenchOccupant::Box(_))) {
            return Err(PositionError::BoxOccupied);
        }
        if let Some(id) = unit
            && (self.board.unit_at(position).is_some() || self.board.position_of(id).is_some())
        {
            return Err(PositionError::MovementLocked);
        }
        if let (Position::Field(slot), Some(id)) = (position, unit) {
            self.check_field_entry(slot, id)?;
        }
        self.write_position(position, unit);
        Ok(())
    }

    fn check_slot(&self, pos: Position) -> Result<(), PositionError> {
        match pos {
            Position::Field(i) if i >= self.board.open_slots() => {
                Err(PositionError::LockedFieldSlot)
            }
            Position::Bench(i) if i >= self.bench().len() => Err(PositionError::InvalidSlot),
            Position::Overflow(i) if i >= self.overflow().len() => Err(PositionError::InvalidSlot),
            _ => Ok(()),
        }
    }

    fn check_row(&self, slot: usize, id: UnitId) -> Result<(), PositionError> {
        if slot < FRONT_SLOTS
            && self
                .catalog
                .s2_role(self.unit(id).character)
                .is_some_and(currency_wars_rules::requires_back_row)
        {
            return Err(PositionError::MovementLocked);
        }
        Ok(())
    }

    fn check_field_entry(&self, field_slot: usize, incoming: UnitId) -> Result<(), PositionError> {
        debug_assert!(field_slot < self.board.open_slots());
        self.check_row(field_slot, incoming)?;
        if self
            .hero_wait()
            .is_some_and(|(id, remaining)| id == incoming && remaining > 0)
        {
            return Err(PositionError::WaitingForDebut);
        }
        let character = self.unit(incoming).character;
        self.check_twin_entry(field_slot, incoming)?;
        let mut others = 0;
        for (slot, occupant) in self.field().iter().enumerate() {
            if slot != field_slot
                && let Some(id) = occupant
            {
                if self.unit(*id).character == character {
                    return Err(PositionError::CharacterAlreadyFielded);
                }
                if !self.is_summoned(*id) {
                    others += 1;
                }
            }
        }
        if others >= self.population_limit()
            || (self.field()[field_slot].is_none()
                && self.board.fielded_units().count() >= MAX_FIELD_UNITS)
        {
            return Err(PositionError::PopulationFull);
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
        self.check_slot(a)?;
        self.check_slot(b)?;
        let first = self.board.occupant(a);
        let second = self.board.occupant(b);
        for (occupant, destination) in [(first, b), (second, a)] {
            if occupant
                .and_then(BenchOccupant::unit)
                .is_some_and(|id| self.is_summoned(id))
                && !matches!(destination, Position::Field(i) if i >= FRONT_SLOTS)
            {
                return Err(PositionError::MovementLocked);
            }
        }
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
            (Position::Field(i), Position::Field(j)) => {
                if let Some(id) = first.and_then(BenchOccupant::unit) {
                    self.check_row(j, id)?;
                }
                if let Some(id) = second.and_then(BenchOccupant::unit) {
                    self.check_row(i, id)?;
                }
                None
            }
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
    fn capacity_and_shop_changes_preserve_the_layout_and_roster() {
        let mut run = RunState::empty(
            Layout {
                field: 4,
                bench: 1,
                offers: 0,
            },
            crate::tests::fixtures(),
        );
        assert!(run.set_team_capacity(0, 9));
        assert!(run.set_team_capacity(0, 0));
        assert!(run.back().is_empty());
        assert!(run.set_shop_progress(3, 2));
        for i in 0..2 {
            let id = run.insert_unit(Unit {
                character: crate::tests::character(i),
                stars: 1,
            });
            run.set_position(Position::Field(i), Some(id)).unwrap();
        }
        assert!(!run.set_shop_progress(1, 0));
        assert_eq!((run.shop_level(), run.shop_experience()), (3, 2));
        assert!(run.set_team_capacity(1, 0));
        assert!(run.set_shop_progress(1, 0));
    }

    #[test]
    fn short_front_row_cannot_grow_by_requesting_back_slots() {
        let mut run = crate::tests::state();
        assert!(!run.set_team_capacity(0, 1));
        assert_eq!(run.front().len(), 1);
        assert!(run.back().is_empty());
        assert!(run.set_team_capacity(0, 0));
    }

    #[test]
    fn standard_back_row_can_expand_without_preallocating_extra_slots() {
        let mut run = RunState::empty(
            Layout {
                offers: 5,
                field: 10,
                bench: 9,
            },
            crate::tests::fixtures(),
        );
        crate::tests::place_front(&mut run);
        let front = run.front()[0];
        assert!(run.set_team_capacity(0, 9));
        assert_eq!(run.back().len(), 9);
        assert_eq!(run.front()[0], front);
        assert!(!run.set_team_capacity(0, 10));
        assert!(!run.set_team_capacity(0, 5));
        assert!(run.set_team_capacity(0, 6));
        assert_eq!(
            run.swap_positions(Position::Field(0), Position::Overflow(0)),
            Err(PositionError::InvalidSlot)
        );
        assert_eq!(run.front()[0], front);
    }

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
        run.set_shop_progress(3, 0);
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
        run.swap_positions(bench, field(0)).unwrap();
        assert_eq!(run.field()[0], Some(one));
        run.swap_positions(field(0), bench).unwrap();
        run.swap_positions(field(0), field(1)).unwrap();
        run.swap_positions(overflow, field(1)).unwrap();
        assert_eq!(run.field(), &[Some(other), Some(three), None]);
        assert_eq!(run.overflow(), &[Some(crate::BenchOccupant::Unit(two))]);
        run.sell_unit(three);
        run.swap_positions(bench, field(2)).unwrap();
        assert_eq!(run.field(), &[Some(other), None, Some(one)]);
    }
}
