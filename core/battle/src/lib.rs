//! 接收局面运营层组装的配置，以显式随机源执行战斗。
//!
//! 默认启用 `roster`，调用方可通过角色注册表组装阵容。
//! 使用 `--no-default-features` 时，直接在 [model::Scenario] 中提供动作、效果和面板。
//! 两种构建都支持 `diagnostics`，可读取场景并回放操作。关闭 `roster` 后，
//! 含角色专属配置或联动事件的场景会在反序列化时被拒绝。
#[cfg(feature = "roster")]
mod assembly;
pub mod batch;
#[cfg(feature = "roster")]
mod characters;
#[cfg(feature = "roster")]
mod currency_wars;
pub mod decision;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
pub mod engine;
pub mod mechanics;
pub mod model;
pub use model::ImbibitorLunaePath;
#[cfg(feature = "roster")]
pub use model::{LightConeBuild, LightConeId, TwinDragonsBuild};

// 保留现有调用方使用的公开路径；实现统一放在 mechanics。
pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
