//! 战斗组装输入和执行结果的公开入口。
mod action;
mod control;
pub use control::*;
mod currency_wars;
pub use currency_wars::*;
mod events;
mod formation;
pub use formation::*;
mod result;
mod scenario;
mod talent;
mod unit;
pub use talent::TalentTemplate;

pub use action::*;
pub use events::*;
pub use result::*;
pub use scenario::*;
pub use unit::*;
