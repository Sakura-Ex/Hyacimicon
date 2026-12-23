//! 角色注册、阵容校验与战斗场景组装。公开类型仍由 model 导出。
use crate::model::*;

mod aglaea;
mod aha;
mod aha_debt;
mod ashveil;
mod blade;
mod companions;
pub(crate) use companions::Companion;
mod elation;
mod elation_support;
mod jade;
mod kafka;
#[cfg(feature = "diagnostics")]
mod legacy;
#[cfg(feature = "diagnostics")]
pub(crate) use legacy::{migrate_legacy_characters, migrate_legacy_effects};
mod lineup;
mod registry;
mod rules;
pub use rules::CharacterRules;
mod setup;

pub use crate::characters::elation::aha::*;
pub use crate::characters::elation::aventurine_sp::AventurineSp;
pub use crate::characters::elation::{silver_wolf_999::SilverWolf999, yao_guang::YaoGuang};
pub use crate::currency_wars::twin_dragons::TwinDragonsBuild;
pub use aglaea::*;
pub use ashveil::*;
pub use jade::*;
pub use kafka::*;
pub use lineup::*;
pub use registry::*;
pub(crate) use setup::{CharacterSetup, TeamLinkSetup};
