//! 战斗集成测试共用一组构造方法，按机制组织用例。
mod boundaries;
#[cfg(feature = "roster")]
mod characters;
mod combat;
mod common;
#[cfg(feature = "roster")]
mod currency_wars;
#[cfg(feature = "diagnostics")]
mod diagnostics;
mod effects;
mod fields;
mod hit_groups;
mod interactions;
mod profiles;
mod session;
#[cfg(feature = "roster")]
mod support;
mod timeline;
#[cfg(feature = "roster")]
mod units;
mod variables;
