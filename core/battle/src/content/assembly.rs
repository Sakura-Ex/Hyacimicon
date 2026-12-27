//! 角色注册、阵容校验与战斗场景组装。
use crate::model::*;

mod aha;
mod aha_debt;
mod ashveil;
mod automatic;
mod blade;
mod elation;
mod elation_support;
mod identity;
mod kafka;
mod light_cone;
mod lineup;
mod registry;
mod rules;
pub use rules::CharacterRules;
mod setup;

pub use crate::content::characters::elation::aha::*;
pub use crate::content::characters::elation::aventurine_sp::AventurineSp;
pub use crate::content::characters::elation::{
    silver_wolf_999::SilverWolf999, yao_guang::YaoGuang,
};
pub use crate::content::characters::erudition::jade::{JADE_BASIC, JADE_FOLLOW_UP, JADE_ULTIMATE};
pub use crate::content::characters::remembrance::{aglaea::*, registry::LinkBuild};
pub use crate::content::currency_wars::characters::hunt::march_7th_hunt::march_7th_hunt_growth;
pub use crate::content::currency_wars::twin_dragons::TwinDragonsBuild;

pub use ashveil::*;
pub use kafka::*;
pub use light_cone::{LightConeBuild, LightConeId};
pub use lineup::*;
pub use registry::*;
pub(crate) use setup::{CharacterSetup, TeamLinkSetup};

mod unit_setup;
mod units;
pub use unit_setup::{UnitSetup, UnitSource};
pub use units::*;
