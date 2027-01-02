//! 角色目录、实例与站位。先从 [`CharacterCatalog`] 取得 [`CharacterId`]，
//! 再用 [`crate::RunState::insert_unit`] 为每张牌取得独立的 [`UnitId`]。
//!
//! 通过 [`crate::RunState::board`] 读取占位。[`Board::field_slots`] 同时列出角色和特殊单位。
//! 要把场格关联到战斗成员，按 [`crate::route::session::BattleUnitInput::field`] 匹配。

pub use crate::catalog::{EnhancementId, S2RoleId};
pub(crate) use unit::Units;
/// 标准前台占用的格数。更小的场地取实际格数。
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
pub use slots::Board;
mod twin_dragons;
mod unit;
use crate::{RunState, event::RunEvent, items::EquipmentBox};
pub use unit::{Unit, UnitId};

/// 当前局面的格位。三个区域分别从零编号，扩容或收起后请重新读取格位。
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum Position {
    /// 场上原始格位，前台在前，后台索引接续前台。
    Field(usize),
    /// 常规备战席格位，可存放角色或箱典。
    Bench(usize),
    /// 奖励溢出区格位，开战前需清理。
    Overflow(usize),
}

/// 放置或交换被拒绝的原因。失败后保持原站位，可调整目标再试。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PositionError {
    /// 角色受留场、闭关、召唤或行列等限制，或直接放置时实例已有位置。
    MovementLocked,
    /// 位置下标超出当前区域的格数。
    InvalidSlot,
    /// 上阵后会有同名角色或与双龙召唤物重复。
    CharacterAlreadyFielded,
    /// 新阵容超过当前可用人口。
    PopulationFull,
    /// 饮月登场时，角色目录缺少配对的后台角色。
    MissingTwinDragon,
    /// 该角色仍需满足首次登场条件。
    WaitingForDebut,
    /// 目标场格已由特殊单位占用或受站位规则锁定。
    LockedFieldSlot,
    /// 操作会把箱典移上场。
    BoxOnField,
    /// 操作会把普通备战席中的箱典送入溢出区。
    BoxIntoOverflow,
    /// 目标格有箱典，需要先处理箱典或用允许的换位操作。
    BoxOccupied,
}

/// 备战席或溢出区中实际占用一格的对象。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BenchOccupant {
    /// 指向本局存活角色实例。
    Unit(UnitId),
    /// 待选择的装备箱典或聘用书。
    Box(EquipmentBox),
}

impl BenchOccupant {
    /// 取出角色实例编号。箱典返回 `None`。
    pub fn unit(self) -> Option<UnitId> {
        match self {
            Self::Unit(id) => Some(id),
            Self::Box(_) => None,
        }
    }
}

impl RunState {
    // 商店 11 级的人口已经计入等级，额外开放一个后台格。
    fn slot_bonus(&self, level: u8, extra: u8, paired: bool) -> usize {
        usize::from(level == 11)
            + usize::from(extra)
            + self.effects.population_bonus()
            + usize::from(paired)
            + self.items.diamond_population()
    }

    fn current_slot_bonus(&self) -> usize {
        self.slot_bonus(
            self.economy.level(),
            self.extra_population,
            self.twin_dragons.is_some(),
        )
    }

    /// 当前允许的场格数，包含特殊单位提供的格子。收不回的已占用格仍可通过 [Board::field_slots] 读取。
    pub fn field_slot_limit(&self) -> usize {
        self.board.capacity(self.current_slot_bonus())
    }

    /// 当前允许的总上阵人数，包含特殊单位和腾荒本人。
    pub fn population_limit(&self) -> usize {
        self.field_slot_limit().min(
            usize::from(self.economy.level())
                + usize::from(self.extra_population)
                + self.effects.population_bonus()
                + usize::from(self.twin_dragons.is_some())
                + self.items.diamond_population()
                + self.board.npcs().len(),
        )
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
            + self.board.npcs().len();
        let excess = fielded.saturating_sub(self.population_limit());
        excess.max(
            self.board
                .field()
                .len()
                .saturating_sub(self.field_slot_limit()),
        )
    }

    /// 场上超员或备战溢出区仍有角色、箱典时，开战等待玩家处理。
    pub fn has_overflow_occupants(&self) -> bool {
        self.board.overflow().iter().any(Option::is_some) || self.field_overflow() != 0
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
        if unit.is_some_and(|id| !self.units.contains(id) || self.is_summoned(id))
            || self
                .board
                .unit_at(position)
                .is_some_and(|id| self.is_summoned(id) || self.effects.is_retained(id))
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
        debug_assert!(field_slot < self.board.field().len());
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
        let mut others = self.board.npcs().len();
        for (slot, occupant) in self.board.field().iter().enumerate() {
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

    pub(crate) fn reposition_field(&mut self, i: usize, j: usize) -> Result<(), PositionError> {
        for (from, to) in [(i, j), (j, i)] {
            if let Some(id) = *self
                .board
                .field()
                .get(from)
                .ok_or(PositionError::LockedFieldSlot)?
            {
                self.check_row(to, id)?;
            }
        }
        self.board.swap(Position::Field(i), Position::Field(j))?;
        if self.board.field().len() > self.field_slot_limit() {
            self.sync_field_slots();
        }
        Ok(())
    }
    /// 交换本局两个格位的占用物，空格也可作为目标。校验通过后同步上下场、羁绊和特殊单位。
    ///
    /// 格位无效或违反移动限制时返回 [`PositionError`]，原阵容保持不变。
    pub fn swap_positions(&mut self, a: Position, b: Position) -> Result<(), PositionError> {
        if let (Position::Field(i), Position::Field(j)) = (a, b) {
            self.reposition_field(i, j)?;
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
        if let Some((_, Some(BenchOccupant::Unit(outgoing)), _)) = field_change
            && self.effects.is_retained(outgoing)
        {
            return Err(PositionError::MovementLocked);
        }
        if let Some((slot, _, Some(incoming))) = field_change {
            let id = incoming.unit().ok_or(PositionError::BoxOnField)?;
            self.check_field_entry(slot, id)?;
        }
        self.board.swap(a, b)?;
        if let Some((_, outgoing, incoming)) = field_change {
            self.dispatch(RunEvent::FormationChanged {
                outgoing: outgoing.and_then(BenchOccupant::unit),
                incoming: incoming.and_then(BenchOccupant::unit),
            });
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests;
