//! 战斗集成测试共用一组构造方法，按机制组织用例。
mod boundaries;
mod combat;
mod common;
#[cfg(feature = "diagnostics")]
mod diagnostics;
mod effects;
mod event_rules;
mod interactions;
mod recipient;
mod session;
mod timeline;
mod variables;
