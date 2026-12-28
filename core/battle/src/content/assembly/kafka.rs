//! 卡芙卡本体与货币战争前台的场景和回放名称。
use crate::{
    content::characters::nihility::kafka,
    content::currency_wars::characters::nihility::kafka_control,
};

/// 卡芙卡普攻的观测名称。
pub const KAFKA_BASIC: &str = kafka::BASIC.name();
/// 卡芙卡战技的观测名称。
pub const KAFKA_SKILL: &str = kafka::SKILL.name();
/// 卡芙卡终结技的观测名称。
pub const KAFKA_ULTIMATE: &str = kafka::ULTIMATE.name();
/// 卡芙卡天赋追击的观测名称。
pub const KAFKA_FOLLOW_UP: &str = kafka::FOLLOW_UP.name();
/// 卡芙卡触电的观测名称。
pub const KAFKA_SHOCK: &str = kafka::SHOCK.name();
/// 卡芙卡追击充能的观测名称。
pub const KAFKA_CHARGE: &str = kafka::CHARGE.name();
/// 卡芙卡一魂持续伤害易伤的观测名称。
pub const KAFKA_DOT_VULNERABILITY: &str = kafka::DOT_VULNERABILITY.name();
/// 卡芙卡行迹与二魂队伍增益的观测名称。
pub const KAFKA_TEAM: &str = kafka::TEAM.name();
/// 卡芙卡互妨的观测名称。
pub const KAFKA_MIND_CONTROL: &str = kafka_control::MIND_CONTROL.name();
/// 卡芙卡自妨的观测名称。
pub const KAFKA_MIND_BOMB: &str = kafka_control::MIND_BOMB.name();
