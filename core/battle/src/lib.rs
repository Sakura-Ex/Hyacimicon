//! 接收局面运营层组装的配置，以显式随机源执行战斗。
//!
//! 默认启用 `roster`，调用方可通过角色注册表组装阵容。
//! 使用 `--no-default-features` 时，直接在 [model::Scenario] 中提供动作、效果和面板。
//! 两种构建都支持 `diagnostics`，可读取场景并回放操作。关闭 `roster` 后，
//! 反序列化会拒绝角色配置，执行未绑定的联动信号会返回错误。
#[cfg(feature = "roster")]
pub use content::CharacterRules as InstalledRules;
#[cfg(not(feature = "roster"))]
mod empty;
#[cfg(not(feature = "roster"))]
pub use empty::InstalledRules;
pub mod batch;
#[cfg(feature = "roster")]
pub mod content;
pub mod decision;
#[cfg(feature = "diagnostics")]
pub mod diagnostics;
pub mod engine;
mod entries;
pub mod mechanics;
pub mod model;
pub mod variables;

pub use mechanics::{dynamic_scope, elements, expression, math, modifiers, weakness};
