//! Match route progression and squad-health settlement reference.

pub mod progress;
pub mod route;

use battle_core::model::{BattleResult, Outcome};

/// Effective rule parameters for an ordinary timed node with no threshold penalty.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OrdinaryTimedNodeHpRule {
    /// Squad HP requested as a base loss when effective progress is below 100%.
    pub base_loss: u32,
    /// Squad HP requested for the unfinished fraction, before rounding to the nearest integer.
    pub progress_loss_coefficient: u32,
}

impl OrdinaryTimedNodeHpRule {
    fn losses(self, progress: f64) -> (u32, u32) {
        if progress == 100.0 {
            return (0, 0);
        }
        let coefficient = f64::from(self.progress_loss_coefficient);
        if coefficient == 0.0 {
            return (self.base_loss, 0);
        }
        let whole = ((100.0 - progress) * coefficient / 100.0).floor();
        // 在输入进度上比较半点分界，避免 97.2% 对应的 3.5 被减法误差压低。
        let boundary = (coefficient - whole - 0.5) * 100.0 / coefficient;
        (
            self.base_loss,
            whole as u32 + u32::from(progress <= boundary),
        )
    }
}

/// Squad state and inputs resolved by the caller for the completed node.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimedNodeHpInput {
    /// Squad HP immediately before the node settles.
    pub hp_before: u32,
    /// Effective squad HP cap at settlement.
    pub hp_cap: u32,
    /// Effective rule for the selected ordinary timed node.
    pub rule: OrdinaryTimedNodeHpRule,
    /// Actual progress percent after node-specific adjustments, or unknown.
    pub progress_percent: Option<f64>,
    /// Resolved recovery amount. Use Some(0) for known inactive and None for unknown.
    pub post_battle_healing: Option<u32>,
}

/// A requested HP change and its magnitude after the applicable HP limit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HpChange {
    /// Magnitude before limiting it to the available HP or healing capacity.
    pub requested: u32,
    /// Magnitude actually applied.
    pub applied: u32,
}

/// Known losses applied in order, followed by the remaining squad HP.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SquadHpLosses {
    /// Base loss.
    pub base: HpChange,
    /// Progress loss, applied after the base loss.
    pub progress: HpChange,
    /// Squad HP after both loss components and before any recovery.
    pub hp_after_losses: u32,
}

/// Preview of the squad HP changes, with incomplete or unresolved inputs made explicit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimedNodeHpSettlement {
    /// The simulation stopped before a battle outcome was reached.
    Incomplete,
    /// The effective progress is unknown. No loss is calculated.
    ProgressUnknown,
    /// Losses can be calculated while the recovery amount is unknown.
    RecoveryUnknown {
        /// Known losses and the HP before recovery.
        losses: SquadHpLosses,
    },
    /// A complete squad HP preview.
    Settled {
        /// Losses and HP before recovery.
        losses: SquadHpLosses,
        /// Recovery after applying the HP cap. None means HP reached zero before this step.
        recovery: Option<HpChange>,
        /// Squad HP after settlement.
        hp_after: u32,
    },
}

/// Calculate a squad HP preview using the 4.7 ordinary timed-node reference rule.
///
/// The caller supplies the effective rule, progress and recovery. The battle
/// outcome only determines whether settlement has been reached. This function
/// performs no write to the run or to the battle result.
pub fn settle_ordinary_timed_node_hp(
    battle: &BattleResult,
    input: TimedNodeHpInput,
) -> Result<TimedNodeHpSettlement, &'static str> {
    if battle.outcome == Outcome::Incomplete {
        return Ok(TimedNodeHpSettlement::Incomplete);
    }
    if input.hp_cap == 0 || input.hp_before > input.hp_cap {
        return Err("squad HP must fit within a positive HP cap");
    }
    let Some(progress) = input.progress_percent else {
        return Ok(TimedNodeHpSettlement::ProgressUnknown);
    };
    if !(0.0..=100.0).contains(&progress) {
        return Err("effective progress must be between 0 and 100 percent");
    }
    let (base_requested, progress_requested) = input.rule.losses(progress);
    let base_applied = base_requested.min(input.hp_before);
    let hp_after_base = input.hp_before - base_applied;
    let progress_applied = progress_requested.min(hp_after_base);
    let hp_after_losses = hp_after_base - progress_applied;
    let losses = SquadHpLosses {
        base: HpChange {
            requested: base_requested,
            applied: base_applied,
        },
        progress: HpChange {
            requested: progress_requested,
            applied: progress_applied,
        },
        hp_after_losses,
    };

    if hp_after_losses == 0 {
        return Ok(TimedNodeHpSettlement::Settled {
            losses,
            recovery: None,
            hp_after: 0,
        });
    }
    let Some(recovery_requested) = input.post_battle_healing else {
        return Ok(TimedNodeHpSettlement::RecoveryUnknown { losses });
    };
    let recovery_applied = recovery_requested.min(input.hp_cap - hp_after_losses);
    Ok(TimedNodeHpSettlement::Settled {
        losses,
        recovery: Some(HpChange {
            requested: recovery_requested,
            applied: recovery_applied,
        }),
        hp_after: hp_after_losses + recovery_applied,
    })
}

#[test]
fn hp_rounds_at_decimal_boundaries_without_rounding_progress_first() {
    let rule = OrdinaryTimedNodeHpRule {
        base_loss: 5,
        progress_loss_coefficient: 125,
    };
    for (progress, expected) in [
        (97.19, 4),
        (97.2, 4),
        (f64::from_bits(97.2_f64.to_bits() + 1), 3),
        (97.21, 3),
    ] {
        assert_eq!(rule.losses(progress), (5, expected));
    }
    for coefficient in [0, 10, 15, 20, 125] {
        let rule = OrdinaryTimedNodeHpRule {
            progress_loss_coefficient: coefficient,
            ..rule
        };
        for basis_points in 0..=10000 {
            let expected = ((10000 - basis_points) * coefficient + 5000) / 10000;
            assert_eq!(rule.losses(f64::from(basis_points) / 100.0).1, expected);
        }
    }
}
