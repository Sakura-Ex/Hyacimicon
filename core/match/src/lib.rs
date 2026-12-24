//! 整局会话的运营与战斗衔接。
mod assembly;
mod console;
pub mod progress;
pub use assembly::BattleStartExt;
use battle_core::model::{BattleResult, Outcome};
pub use console::ConsoleTrotters;
pub use run_core::session::{BattleStart, MatchSession};
use run_core::{TimedNodeHpInput, TimedNodeHpSettlement};

pub fn settle_ordinary_timed_node_hp(
    battle: &BattleResult,
    input: TimedNodeHpInput,
) -> Result<TimedNodeHpSettlement, &'static str> {
    if battle.outcome == Outcome::Incomplete {
        return Ok(TimedNodeHpSettlement::Incomplete);
    }
    run_core::preview_ordinary_timed_node_hp(input)
}
