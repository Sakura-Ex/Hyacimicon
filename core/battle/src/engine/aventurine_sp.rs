//! Bridge between action boundaries and the character rules.
use super::*;
use crate::characters::elation::aventurine_sp::*;

impl<F: DamageFormula> State<'_, F> {
    fn wave(&self) -> Option<(usize, AventurineSp)> {
        let (owner, kit) = self.input.mechanics.aventurine_sp.as_ref()?;
        self.input
            .participants()
            .find_map(|(i, u)| (u.id == *owner && self.units[i].alive()).then_some((i, *kit)))
    }
    fn wave_promotion(&self, i: usize) -> Promotion {
        Promotion {
            active: self.elation_promoted(i),
            enhanced: self
                .input
                .mechanics
                .aha
                .as_ref()
                .is_some_and(|a| a.extended_manifold),
        }
    }
    pub(super) fn wave_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        if !self.units[actor].ally
            || !matches!(
                stat,
                Attribute::Speed
                    | Attribute::Elation
                    | Attribute::CritDamage
                    | Attribute::ResistancePenetration
            )
        {
            return 0.;
        }
        let Some((i, kit)) = self.wave() else {
            return 0.;
        };
        let u = &self.units[actor];
        kit.bonus(
            stat,
            Panel {
                own: actor == i,
                front: u.on_row(BattleRow::Front),
                speed: u.axis.map_or(u.unmodified_speed, |a| self.axes[a].speed),
                base_speed: self
                    .input
                    .mechanics
                    .base_speed
                    .get(u.spec.id)
                    .copied()
                    .unwrap_or(u.spec.stats.speed),
                promotion: self.wave_promotion(i),
            },
        )
    }
    fn wave_reward(&mut self, i: usize, action: &str, r: Reward) -> Result<(), String> {
        if r.banger > 0. {
            self.gain_banger(i, r.banger)?;
        }
        if r.speed > 0. {
            self.boost_moment_speed(r.speed)?;
        }
        if r.points > 0. {
            self.gain_punchlines(action, r.points)?;
        }
        if r.crit {
            self.apply_effects(i, action, &[dream_buff()])?;
        }
        Ok(())
    }
    pub(super) fn wave_attack_end(
        &mut self,
        actor: usize,
        action: &str,
        insert_hit: bool,
    ) -> Result<(), String> {
        if !self.units[actor].ally || self.current_summon.is_some() || self.is_opening_event(actor)
        {
            return Ok(());
        }
        let Some((i, kit)) = self.wave() else {
            return Ok(());
        };
        let peer = actor != i && self.units[actor].on_row(BattleRow::Front);
        let promoted = self.wave_promotion(i);
        let r = kit.attack(
            Counters(&mut self.units[i].dynamic_values),
            peer,
            promoted,
            insert_hit,
        );
        self.wave_reward(i, action, r)
    }
    pub(super) fn wave_cast(&mut self, actor: usize, action: &Action) {
        if let Some((i, kit)) = self.wave().filter(|(i, _)| *i == actor) {
            kit.cast(
                Counters(&mut self.units[i].dynamic_values),
                action,
                self.independents.moment_damage.is_some(),
            );
        }
    }
    pub(super) fn wave_action_end(&mut self, actor: usize, action: &Action) -> Result<(), String> {
        if !self.units[actor].ally || self.is_opening_event(actor) {
            return Ok(());
        }
        let Some((i, kit)) = self.wave() else {
            return Ok(());
        };
        let front = self.units[actor].on_row(BattleRow::Front);
        let r = kit.finish(
            Counters(&mut self.units[i].dynamic_values),
            action,
            i == actor,
            front,
            self.independents.moment_damage.is_some(),
        );
        self.wave_reward(i, &action.id, r)
    }
    pub(super) fn performance_index(
        &self,
        actor: usize,
        index: usize,
        mode: CastMode,
    ) -> Result<usize, String> {
        if mode != CastMode::Moment {
            return Ok(index);
        }
        let Some((i, kit)) = self.wave() else {
            return Ok(index);
        };
        let actions = &self.units[actor].spec.actions;
        if i == actor
            && actions[index].id == ELATION
            && kit.enhanced(
                &self.units[i].dynamic_values,
                self.independents.moment_damage.is_some(),
            )
        {
            return actions
                .iter()
                .position(|a| a.id == ALL_IN)
                .ok_or_else(|| "missing enhanced performance".into());
        }
        Ok(index)
    }
    pub(super) fn pending_performance(&self) -> Result<Option<(usize, usize)>, String> {
        let Some((i, _)) = self.wave() else {
            return Ok(None);
        };
        if self.units[i]
            .dynamic_values
            .get(PENDING)
            .is_some_and(|n| *n > 0.)
            && self.can_act(i)
        {
            let index = self.units[i]
                .spec
                .actions
                .iter()
                .position(|a| a.id == ELATION)
                .ok_or("missing threshold performance")?;
            return Ok(Some((i, index)));
        }
        Ok(None)
    }
}
