//! 角色注册、阵容校验与战斗场景组装。公开类型仍由 model 导出。
use crate::model::*;

mod aha;
mod aha_debt;
mod ashveil;
mod blade;
mod elation;
mod elation_support;
mod kafka;
mod light_cone;
mod lineup;
mod registry;
mod rules;
pub use rules::CharacterRules;
mod setup;

pub use crate::characters::elation::aha::*;
pub use crate::characters::elation::aventurine_sp::AventurineSp;
pub use crate::characters::elation::{silver_wolf_999::SilverWolf999, yao_guang::YaoGuang};
pub use crate::characters::erudition::jade::{JADE_BASIC, JADE_FOLLOW_UP, JADE_ULTIMATE};
pub use crate::characters::remembrance::{aglaea::*, links::LinkSignal, registry::LinkBuild};
pub use crate::currency_wars::twin_dragons::TwinDragonsBuild;

pub use ashveil::*;
pub use kafka::*;
pub use light_cone::{LightConeBuild, LightConeId};
pub use lineup::*;
pub use registry::*;
pub(crate) use setup::{CharacterSetup, TeamLinkSetup};
