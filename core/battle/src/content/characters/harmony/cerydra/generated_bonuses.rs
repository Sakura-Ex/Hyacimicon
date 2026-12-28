//! 本体行迹和星魂的固定参数。角色按养成条件读取。
pub(super) const ATTACK_STEP: f64 = 100.0;
pub(super) const ATTACK_THRESHOLD: f64 = 2000.0;
pub(super) const CRIT_DAMAGE_CAP: f64 = 3.6;
pub(super) const CRIT_DAMAGE_PER_STEP: f64 = 0.18;
pub(super) const TRACE_CRIT_RATE: f64 = 1.0;
pub(super) const ULTIMATE_CHARGE: f64 = 1.0;
pub(super) const SPEED_BONUS: f64 = 20.0;
pub(super) const SPEED_TURNS: f64 = 3.0;
pub(super) const E1_ENERGY: f64 = 2.0;
pub(super) const E1_MERIT: f64 = 0.16;
pub(super) const E1_PEERAGE: f64 = 0.2;
pub(super) const E2_MERIT: f64 = 0.4;
pub(super) const E2_SUPPORT: f64 = 1.6;
pub(super) const E4_ULTIMATE: f64 = 2.4;
pub(super) const E6_ADDITIONAL: f64 = 3.0;
pub(super) const E6_PEN: f64 = 0.2;
