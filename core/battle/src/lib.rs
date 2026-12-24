//! 接收局面运营层组装的配置，以显式随机源执行战斗。
//!
//! 账号静态配置先经过局面运营与战斗组装，再进入本库；货币战争专属乘区由 Mechanics::currency_wars 提供。
mod assembly;
pub mod batch;
mod characters;
mod currency_wars;
pub mod decision;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
pub mod engine;
pub mod mechanics;
pub mod model;
pub use model::{ImbibitorLunaePath, LightConeBuild, LightConeId, TwinDragonsBuild};

// 保留现有调用方使用的公开路径；实现统一放在 mechanics。
pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
