pub(crate) use unit::Units;
pub const FRONT_SLOTS: usize = 4;
const MAX_FIELD_UNITS: usize = 13;
mod character;
pub use character::{
    CharacterCatalog, CharacterDefinition, CharacterId, CharacterSpec, S2RoleError,
};
mod slots;
pub(crate) use slots::Board;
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

struct TeamCapacity {
    slots: usize,
    population: usize,
}

impl RunState {
    pub fn field(&self) -> &[Option<UnitId>] {
        self.board.field()
    }
    pub fn front(&self) -> &[Option<UnitId>] {
        self.board.front()
    }
    pub fn back(&self) -> &[Option<UnitId>] {
        self.board.back()
    }
    pub fn bench(&self) -> &[Option<BenchOccupant>] {
        self.board.bench()
    }
    pub fn overflow(&self) -> &[Option<BenchOccupant>] {
        self.board.overflow()
    }

    fn team_capacity(&self, level: u8, extra: u8, paired: bool) -> TeamCapacity {
        let bonus = usize::from(extra) + usize::from(paired) + self.equipment_population();
        // 商店 11 级的人口已经计入等级，额外开放一个后台格。
        let slots = self.board.capacity(bonus + usize::from(level == 11));
        TeamCapacity {
            slots,
            population: slots.min(usize::from(level) + bonus),
        }
    }

    fn current_capacity(&self) -> TeamCapacity {
        self.team_capacity(
            self.shop_level(),
            self.extra_population,
            self.twin_dragons.is_some(),
        )
    }

    pub fn population_limit(&self) -> usize {
        self.current_capacity().population
    }

    pub(crate) fn over_population_limit(&self) -> bool {
        let limit = self.current_capacity();
        self.field().len() > limit.slots || self.board.fielded_units().count() > limit.population
    }

    /// 失去装备加成时保留放不下的后台成员，撤人或换到前台后再收回末格。
    pub(crate) fn sync_team_slots(&mut self) {
        let slots = self.current_capacity().slots;
        if slots != self.field().len() {
            self.board.resize(slots.max(self.board.minimum_slots()));
        }
    }

    pub(crate) fn resize_team(&mut self, level: u8, extra: u8) -> bool {
        let limit = self.team_capacity(level, extra, self.twin_dragons.is_some());
        if self.board.fielded_units().count() > limit.population
            || self.board.minimum_slots() > limit.slots
        {
            return false;
        }
        self.board.resize(limit.slots);
        true
    }

    /// 设置除商店等级、随队角色和装备之外的额外人口。每点同时增加一个后台格。
    pub fn set_extra_population(&mut self, extra: u8) -> bool {
        if !self.resize_team(self.shop_level(), extra) {
            return false;
        }
        self.extra_population = extra;
        true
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
        self.board.check_slot(position)?;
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
        debug_assert!(field_slot < self.field().len());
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
                others += 1;
            }
        }
        if others >= self.population_limit() {
            return Err(PositionError::PopulationFull);
        }
        Ok(())
    }

    /// 内部放置已知合法的实例，或清空一个格子。
    pub(crate) fn write_position(&mut self, position: Position, unit: Option<UnitId>) {
        debug_assert!(
            !matches!((position, unit), (Position::Field(i), Some(id)) if self.check_field_entry(i, id).is_err())
        );
        let old = self
            .board
            .place(position, unit)
            .expect("validated unit placement");
        if matches!(position, Position::Field(_)) {
            self.field_traits_changed(old, unit);
            self.sync_team_slots();
        }
    }

    pub(crate) fn reposition_field(&mut self, i: usize, j: usize) -> Result<(), PositionError> {
        for (from, to) in [(i, j), (j, i)] {
            if let Some(id) = *self
                .field()
                .get(from)
                .ok_or(PositionError::LockedFieldSlot)?
            {
                self.check_row(to, id)?;
            }
        }
        self.board.swap(Position::Field(i), Position::Field(j))
    }
    pub fn swap_positions(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        if let (Position::Field(i), Position::Field(j)) = (a, b) {
            self.reposition_field(i, j)?;
            self.sync_team_slots();
            self.refresh_companion();
            return Ok(());
        }
        self.board.check_slot(a)?;
        self.board.check_slot(b)?;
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
        let field_change = match (a, b) {
            (Position::Field(i), _) => Some((i, first, second)),
            (_, Position::Field(i)) => Some((i, second, first)),
            _ => None,
        };
        if let Some((slot, _, Some(incoming))) = field_change {
            let id = incoming.unit().ok_or(PositionError::BoxOnField)?;
            self.check_field_entry(slot, id)?;
        }
        self.board.swap(a, b)?;
        if let Some((_, outgoing, incoming)) = field_change {
            self.field_traits_changed(
                outgoing.and_then(BenchOccupant::unit),
                incoming.and_then(BenchOccupant::unit),
            );
            self.sync_team_slots();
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
        assert!(run.set_extra_population(3));
        assert!(run.set_extra_population(0));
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
        assert!(run.set_extra_population(1));
        assert!(run.set_shop_progress(1, 0));
    }

    #[test]
    fn short_front_row_cannot_grow_by_requesting_back_slots() {
        let mut run = crate::tests::state();
        assert!(run.set_extra_population(1));
        assert_eq!(run.front().len(), 1);
        assert!(run.back().is_empty());
        assert!(run.set_extra_population(0));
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
        assert!(run.set_extra_population(3));
        assert_eq!(run.back().len(), 9);
        assert_eq!(run.front()[0], front);
        assert!(run.set_extra_population(4));
        assert_eq!(run.back().len(), 9);

        assert!(run.set_extra_population(0));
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
