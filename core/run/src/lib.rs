//! 货币战争单局的基础状态。
//!
//! ```
//! use run_core::{CharacterId, Layout, Position, RunState, Unit};
//!
//! let mut run = RunState::empty(Layout { offers: 3, field: 1, bench: 2, crystal_kinds: 2 });
//! let id = run.insert_unit(Unit { character: CharacterId(42), stars: 1 });
//! run.set_position(Position::Bench(0), Some(id));
//! run.swap_positions(Position::Bench(0), Position::Field(0));
//! assert_eq!(run.field(), &[Some(id)]);
//! ```

mod board;
mod items;
mod shop;
mod unit;

pub use board::Position;
pub use items::{Equipment, EquipmentLocation};
pub use unit::{CharacterId, Unit, UnitId};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    pub current: u32,
    pub maximum: u32,
}

#[derive(Clone, Copy, Debug)]
pub struct Layout {
    pub offers: usize,
    pub field: usize,
    pub bench: usize,
    pub crystal_kinds: usize,
}

#[derive(Clone, Debug)]
pub struct RunState {
    coins: u32,
    health: Health,
    units: unit::Units,
    shop: shop::Shop,
    board: board::Board,
    items: items::Items,
}

impl RunState {
    pub fn empty(layout: Layout) -> Self {
        Self {
            coins: 0,
            health: Health::default(),
            units: unit::Units::default(),
            shop: shop::Shop::empty(layout.offers),
            board: board::Board::empty(layout.field, layout.bench),
            items: items::Items::empty(layout.crystal_kinds),
        }
    }

    pub fn coins(&self) -> u32 {
        self.coins
    }
    pub fn set_coins(&mut self, coins: u32) {
        self.coins = coins;
    }
    pub fn health(&self) -> Health {
        self.health
    }
    pub fn set_health(&mut self, health: Health) {
        self.health = health;
    }
}

#[cfg(test)]
mod tests;
