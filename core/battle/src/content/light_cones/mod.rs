//! 前台光锥。按命途组织公式与战斗规则，装配时绑定装备者的状态和监听。
//! 通过 [LightConeId](crate::model::LightConeId) 的英文常量选择光锥，通过 [crate::model::Scenario::install_light_cone] 安装到场景。
//! [LIGHT_CONES] 列出全部编号、显示名和命途。
mod abundance;
mod destruction;
mod elation;
mod erudition;
/// 按命途和光锥短名查询的数值公式。
#[path = "generated_registry.rs"]
pub mod formulas;
mod generated_ids;
mod harmony;
mod hunt;
mod install;
mod nihility;
mod preservation;
mod registry;
mod remembrance;
#[path = "support.rs"]
mod support;
pub use registry::*;
pub use support::{bind_effects, bind_with_status, ConeEffect, ConeTask, Sequence};
