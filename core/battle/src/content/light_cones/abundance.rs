//! 丰饶光锥。
use crate::light_cones::support::*;

pub mod echoes_of_the_coffin;
pub mod night_of_fright;
pub mod scent_alone_stays_true;
pub mod time_waits_for_no_one;

/// 梦的蒙太奇。
/// @cone 21048
pub(in crate::light_cones) fn restore_energy_on_break(
    [_, restored_energy, turn_limit]: [f64; 3],
) -> Option<Vec<ConeEffect>> {
    Some(vec![listen(
        E::AttackCompleted,
        Some(Condition::AttackHitBrokenEnemy),
        limited_energy(
            LightConeId::DREAMS_MONTAGE,
            LimitScope::OwnerTurn,
            ticks(turn_limit)?,
            restored_energy,
        ),
    )])
}
