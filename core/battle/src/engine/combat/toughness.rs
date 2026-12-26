//! Natural-turn recovery of an assembled enemy's main toughness gauge.
use crate::engine::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn validate_toughness_recovery(input: &Scenario) -> Result<(), String> {
        let mechanics = &input.mechanics;
        for id in &mechanics.toughness_recovery {
            let maximum =
                mechanics.max_toughness.get(id).copied().ok_or_else(|| {
                    format!("toughness recovery target {id:?} needs max_toughness")
                })?;
            if !maximum.is_finite() || maximum <= 0.0 {
                return Err(format!(
                    "toughness recovery target {id:?} max_toughness must be finite and positive"
                ));
            }
            let current = mechanics.toughness.get(id).copied().ok_or_else(|| {
                format!("toughness recovery target {id:?} needs initial toughness")
            })?;
            if !(0.0..=maximum).contains(&current) {
                return Err(format!(
                    "toughness recovery target {id:?} initial toughness must be between zero and its maximum"
                ));
            }
            let enemy = input
                .enemy(*id)
                .ok_or_else(|| format!("unknown enemy toughness recovery target {id:?}"))?;
            if enemy.stats.toughness_broken != (current == 0.) {
                return Err(format!(
                    "toughness recovery target {id:?} broken state conflicts with its initial gauge"
                ));
            }
        }
        Ok(())
    }

    /// Restore the gauge after a living enemy's opening damage and callbacks.
    pub(in crate::engine) fn recover_toughness(&mut self, actor: UnitId) -> Result<(), String> {
        let unit = &mut self.units[actor.index()];
        let mechanics = &self.input.mechanics;
        if unit.ally
            || !unit.toughness_broken
            || !mechanics.toughness_recovery.contains(&unit.spec.rule_id)
        {
            return Ok(());
        }
        let maximum = unit.max_toughness.ok_or_else(|| {
            format!(
                "toughness recovery target {:?} needs max_toughness",
                unit.spec.rule_id
            )
        })?;
        unit.toughness = maximum;
        unit.toughness_broken = false;
        unit.exo = Default::default();
        trace!(
            self,
            "toughness_recovered",
            actor,
            Some(actor),
            None,
            Some(maximum),
            None
        );
        self.dispatch(BattleEvent::ToughnessRecovered, Some(actor), None)
    }
}
