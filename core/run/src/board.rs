pub(crate) use unit::Units;
pub const FRONT_SLOTS: usize = 4;
const MAX_FIELD_UNITS: usize = 13;
mod character;
pub use character::{
    CharacterCatalog, CharacterCost, CharacterDefinition, CharacterForm, CharacterId,
    CharacterSpec, PoolEntryId, S2RoleError, ShopTier,
};
mod npc;
pub use npc::{FieldOccupant, Npc, NpcId};
mod slots;
pub(crate) use slots::Board;
mod twin_dragons;
mod unit;
use crate::event::RunEvent;
use crate::{EquipmentBox, RunState};
pub use unit::{Unit, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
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

impl RunState {
    /// 场上角色投影。读取含特殊单位的实际占位请用 [Self::field_slots]。
    pub fn field(&self) -> &[Option<UnitId>] {
        self.board.field()
    }
    pub fn front(&self) -> &[Option<UnitId>] {
        self.board.front()
    }
    /// 后台的普通角色与召唤角色。检查空位时用 [Self::field_occupant]。
    pub fn back(&self) -> &[Option<UnitId>] {
        self.board.back()
    }
    pub fn bench(&self) -> &[Option<BenchOccupant>] {
        self.board.bench()
    }
    pub fn overflow(&self) -> &[Option<BenchOccupant>] {
        self.board.overflow()
    }

    // 商店 11 级的人口已经计入等级，额外开放一个后台格。
    fn slot_bonus(&self, level: u8, extra: u8, paired: bool) -> usize {
        usize::from(level == 11)
            + usize::from(extra)
            + self.effects.population_bonus()
            + usize::from(paired)
            + self.diamond_population()
    }

    fn current_slot_bonus(&self) -> usize {
        self.slot_bonus(
            self.shop_level(),
            self.extra_population,
            self.twin_dragons.is_some(),
        )
    }

    /// 当前允许的场格数，包含特殊单位提供的格子。收不回的已占用格仍可通过 [Self::field_slots] 读取。
    pub fn field_slot_limit(&self) -> usize {
        self.board.capacity(self.current_slot_bonus())
    }

    /// 当前允许的总上阵人数，包含特殊单位和腾荒本人。
    pub fn population_limit(&self) -> usize {
        self.population_at(self.field_slot_limit(), self.twin_dragons.is_some())
    }

    fn population_at(&self, slots: usize, paired: bool) -> usize {
        slots.min(
            usize::from(self.shop_level())
                + usize::from(self.extra_population)
                + self.effects.population_bonus()
                + usize::from(paired)
                + self.diamond_population()
                + self.npcs().len(),
        )
    }

    // 原位升费先撤下旧角色。饮月离场时同步撤下分身并回收后台格。
    pub(crate) fn field_upgrade_room(
        &self,
        id: UnitId,
        slot: usize,
        retiring: Option<crate::EffectHandle>,
    ) -> usize {
        // 饮月在满员时可能还没有召出腾荒。撤下其他后台成员后，分身会立即占用
        // 第一个可用后台格。若正是目标格，本次就无法原位升费。
        if slot >= FRONT_SLOTS
            && self.twin_dragons().is_none()
            && self.fielded_imbibitor().is_some_and(|source| source != id)
            && self.board.free_back_slot(slot).is_none()
        {
            return 0;
        }
        let back = self
            .twin_dragons()
            .filter(|&(source, _)| source == id)
            .map(|(_, back)| back);
        let paired = self.twin_dragons().is_some() && back.is_none();
        let limit =
            self.board
                .capacity(self.slot_bonus(self.shop_level(), self.extra_population, paired));
        let shrink = self.field().len().saturating_sub(limit);
        if shrink > 0 && slot >= FRONT_SLOTS {
            // resize 从最右侧回收空格。右边空位不足时，目标原格会消失或被后面的成员占据。
            let spare = (slot + 1..self.field().len())
                .filter(|&i| {
                    self.board.npc_at(i).is_none()
                        && (self.field()[i].is_none() || self.field()[i] == back)
                })
                .count();
            if spare < shrink {
                return 0;
            }
        }
        let others = self
            .board
            .fielded_units()
            .filter(|&other| other != id && Some(other) != back)
            .map(|other| self.population_after_reselection(other, retiring))
            .sum::<usize>();
        self.population_at(limit, paired)
            .saturating_sub(others + self.npcs().len())
    }

    /// 容量改变时保留场上单位，只收回空格。移走成员或恢复容量后重新检查。
    pub(crate) fn sync_field_slots(&mut self) {
        self.board.resize(self.current_slot_bonus());
    }

    /// 设置额外人口，每点同时增加一个后台格。新值立即生效，返回当前阵容是否已能容纳。
    pub fn set_extra_population(&mut self, extra: u8) -> bool {
        self.extra_population = extra;
        self.sync_field_slots();
        self.field_overflow() == 0
    }

    /// 超出总人口或后台格数的数量，取两者中较大的一项。同一单位只需处理一次。
    pub fn field_overflow(&self) -> usize {
        let fielded = self
            .board
            .fielded_units()
            .map(|id| self.spotlight_population(id))
            .sum::<usize>()
            + self.npcs().len();
        let excess = fielded.saturating_sub(self.population_limit());
        excess.max(self.field().len().saturating_sub(self.field_slot_limit()))
    }

    /// 场上超员或备战溢出区仍有角色、箱典时，开战等待玩家处理。
    pub fn has_overflow_occupants(&self) -> bool {
        self.overflow().iter().any(Option::is_some) || self.field_overflow() != 0
    }

    /// 传入本局尚未放置的实例，目标为空格。传入 None 可清空该格。
    pub fn set_position(
        &mut self,
        position: Position,
        unit: Option<UnitId>,
    ) -> Result<(), PositionError> {
        self.board.check_slot(position)?;
        if self.board.has_npc(position) {
            return Err(PositionError::MovementLocked);
        }
        if unit.is_some_and(|id| !self.has_unit(id) || self.is_summoned(id))
            || self
                .board
                .unit_at(position)
                .is_some_and(|id| self.is_summoned(id) || self.is_retained(id))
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
        if self.retreat_blocks(self.unit(incoming).character)
            || self
                .hero_wait()
                .is_some_and(|(id, remaining)| id == incoming && remaining > 0)
        {
            return Err(PositionError::WaitingForDebut);
        }
        let character = self.unit(incoming).character;
        self.check_twin_entry(field_slot, incoming)?;
        let mut others = self.npcs().len();
        for (slot, occupant) in self.field().iter().enumerate() {
            if slot != field_slot
                && let Some(id) = occupant
            {
                if self.unit(*id).character == character {
                    return Err(PositionError::CharacterAlreadyFielded);
                }
                others += self.spotlight_population(*id);
            }
        }
        if others + self.spotlight_population(incoming) > self.population_limit() {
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
            self.dispatch(RunEvent::FormationChanged {
                outgoing: old,
                incoming: unit,
            });
        }
    }

    pub(crate) fn check_swap_positions(
        &self,
        a: Position,
        b: Position,
    ) -> Result<(), PositionError> {
        if let (Position::Field(i), Position::Field(j)) = (a, b) {
            for (from, to) in [(i, j), (j, i)] {
                if let Some(id) = *self
                    .field()
                    .get(from)
                    .ok_or(PositionError::LockedFieldSlot)?
                {
                    self.check_row(to, id)?;
                }
            }
            return self.board.check_swap(a, b);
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
        if let Some((_, Some(BenchOccupant::Unit(outgoing)), _)) = field_change
            && self.is_retained(outgoing)
        {
            return Err(PositionError::MovementLocked);
        }
        if let Some((slot, _, Some(incoming))) = field_change {
            let id = incoming.unit().ok_or(PositionError::BoxOnField)?;
            self.check_field_entry(slot, id)?;
        }
        self.board.check_swap(a, b)
    }

    pub(crate) fn swap_checked(&mut self, a: Position, b: Position, paused: bool) {
        self.board.swap_checked(a, b);
        match (a, b) {
            (Position::Field(_), Position::Field(_)) => {
                if self.field().len() > self.field_slot_limit() {
                    self.sync_field_slots();
                }
                if !paused {
                    self.refresh_companion();
                }
            }
            (field @ Position::Field(_), other) | (other, field @ Position::Field(_)) => {
                self.dispatch(RunEvent::FormationChanged {
                    outgoing: self.board.unit_at(other),
                    incoming: self.board.unit_at(field),
                });
            }
            _ => {}
        }
    }

    pub fn swap_positions(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        self.check_swap_positions(a, b)?;
        self.swap_checked(a, b, false);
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
        assert!(run.set_shop_progress(1, 0));
        assert_eq!((run.shop_level(), run.shop_experience()), (1, 0));
        assert!(run.has_overflow_occupants());
        assert!(run.set_extra_population(1));
        assert!(run.set_shop_progress(1, 0));

        // 删去唯一一颗普通宝钻后，两个后台成员都留在原位。玩家手动撤下一人后回收空格。
        run.add_equipment(crate::items::WEALTH_DIAMOND);
        assert!(run.set_extra_population(0));
        let unit = run.field()[1].unwrap();
        run.swap_positions(Position::Field(1), Position::Field(4))
            .unwrap();
        let peppy = run.add_npc(1, [None; 3]);
        assert_eq!(run.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
        run.remove_equipment(0);
        assert_eq!((run.population_limit(), run.field().len()), (2, 6));
        assert_eq!((run.field_slot_limit(), run.field_overflow()), (5, 1));
        let mut expanded = run.clone();
        let twin = expanded.add_npc(1, [None; 3]);
        assert_eq!(expanded.field_occupant(6), Some(FieldOccupant::Npc(twin)));
        assert_eq!(expanded.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
        assert_eq!(expanded.field_overflow(), 1);
        assert!(expanded.set_extra_population(1));
        assert_eq!(expanded.field_overflow(), 0);
        assert!(run.has_overflow_occupants());
        assert_eq!(run.field()[4], Some(unit));
        assert_eq!(run.field_occupant(5), Some(FieldOccupant::Npc(peppy)));
        assert_eq!(run.bench(), &[None]);
        assert!(run.overflow().is_empty());
        run.swap_positions(Position::Field(4), Position::Bench(0))
            .unwrap();
        assert!(!run.has_overflow_occupants());
        assert_eq!(run.field().len(), 5);
        assert_eq!(run.field_occupant(4), Some(FieldOccupant::Npc(peppy)));
        assert_eq!(run.bench()[0], Some(BenchOccupant::Unit(unit)));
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
