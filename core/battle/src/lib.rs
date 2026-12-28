//! 接收局面运营层组装的配置，以显式随机源执行战斗。
//!
//! 账号静态配置先经过局面运营与战斗组装，再进入本库；货币战争专属乘区由 Mechanics::currency_wars 提供。
mod empty;
pub use empty::InstalledRules;
pub mod batch;
pub mod decision;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
pub mod engine;
mod entries;
#[path = "content/light_cones/mod.rs"]
pub mod light_cones;
pub mod mechanics;
pub mod model;
pub mod variables;

pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
