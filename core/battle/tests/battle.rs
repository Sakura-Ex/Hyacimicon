//! 战斗集成测试共用一组构造方法，按机制组织用例。
mod combat;
mod common;
mod currency_wars;
#[cfg(feature = "diagnostics")]
mod diagnostics;
mod effects;
mod interactions;
mod session;
mod timeline;
