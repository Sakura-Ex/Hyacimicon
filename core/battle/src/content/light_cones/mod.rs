//! 前台光锥。按命途组织公式与战斗规则，装配时绑定装备者的状态和监听。
//! 在 [ids] 中按英文名选择光锥，通过 [crate::model::Scenario::install_light_cone] 安装到场景。
//! [LIGHT_CONES] 列出全部编号、显示名和命途。
mod abundance;
mod destruction;
mod elation;
mod erudition;
/// 按命途和光锥短名查询的数值公式。
#[path = "generated_registry.rs"]
pub mod formulas;
mod harmony;
mod hunt;
/// 按英文名查找光锥编号。例如「论剑」对应 [ids::SWORDPLAY]。
#[path = "generated_ids.rs"]
pub mod ids;
mod install;
mod nihility;
mod preservation;
mod registry;
mod remembrance;
#[path = "support.rs"]
mod support;
pub use registry::*;
pub use support::{bind_effects, bind_with_status, ConeEffect, ConeTask, Sequence};
