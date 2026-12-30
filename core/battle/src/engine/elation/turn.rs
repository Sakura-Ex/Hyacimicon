//! 额外回合中的笑点和好活先消耗本轮借入量，退还时保留回合内另行获得的资源。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn start_elation_turn(
        &mut self,
        source: UnitId,
        actor: UnitId,
        bonus: ElationTurnBonus,
    ) -> Result<(), String> {
        let promoted = self.elation_promoted(source);
        let retention = |ratio| if promoted { ratio } else { 0. };
        let credit = self.turns.current_credit().ok_or("missing elation turn")?;
        *credit = Some(TurnCredit::new(source));
        self.credit_punchlines(
            Some(source),
            MOMENT_AXIS.into(),
            bonus.punchlines,
            Some(retention(bonus.promoted_punchline_retention)),
        )?;
        if self
            .turns
            .current_credit()
            .is_some_and(|credit| credit.is_some())
        {
            BangerBatch::default().grant(
                self,
                actor,
                bonus.banger,
                Some(retention(bonus.promoted_banger_retention)),
            )?;
        }
        Ok(())
    }
}
