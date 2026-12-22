//! Bridge between action boundaries and the character rules.
use super::*;
use crate::characters::elation::aventurine_sp::*;

impl Counters for state::CombatUnit<'_> {
    fn get(&self, counter: Counter) -> f64 {
        self.dynamic_values
            .get(counter.key())
            .copied()
            .unwrap_or_default()
    }

    fn set(&mut self, counter: Counter, value: f64) {
        if let Some(slot) = self.dynamic_values.get_mut(counter.key()) {
            *slot = value;
        }
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn wave(&self) -> Option<(usize, AventurineSp)> {
        let (owner, kit) = self.input.mechanics.aventurine_sp.as_ref()?;
        self.input
            .participants()
            .find_map(|(i, u)| (u.id == *owner && self.units[i].alive()).then_some((i, *kit)))
    }
    fn wave_promotion(&self, i: usize) -> Promotion {
        let star = self.input.mechanics.aha.as_ref();
        Promotion::new(
            self.elation_promoted(i),
            star.is_some_and(|s| s.extended_manifold),
        )
    }
    pub(super) fn wave_attribute(&self, actor: usize, stat: Attribute) -> f64 {
        if !self.units[actor].ally || !AventurineSp::affects(stat) {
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
        if let Some(effect) = r.dream_effect() {
            self.apply_effects(i, action, &[effect])?;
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
        let front = self.units[actor].on_row(BattleRow::Front);
        let promoted = self.wave_promotion(i);
        let r = kit.attack(&mut self.units[i], actor == i, front, promoted, insert_hit);
        self.wave_reward(i, action, r)
    }
    pub(super) fn wave_cast(&mut self, actor: usize, action: &Action) {
        if let Some((i, kit)) = self.wave().filter(|(i, _)| *i == actor) {
            kit.cast(
                &mut self.units[i],
                &action.id,
                action.kind,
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
            &mut self.units[i],
            &action.id,
            action.kind,
            i == actor,
            front,
            self.independents.moment_damage.is_some(),
        );
        self.wave_reward(i, &action.id, r)
    }
    pub(super) fn performance_index(&self, actor: usize, index: usize) -> Result<usize, String> {
        let Some((i, kit)) = self.wave().filter(|(i, _)| *i == actor) else {
            return Ok(index);
        };
        let actions = &self.units[actor].spec.actions;
        if let Some(id) = kit.replacement(
            &actions[index].id,
            &self.units[i],
            self.independents.moment_damage.is_some(),
        ) {
            return actions
                .iter()
                .position(|a| a.id == id)
                .ok_or_else(|| "missing enhanced performance".into());
        }
        Ok(index)
    }
    pub(super) fn pending_performance(&self) -> Result<Option<(usize, usize)>, String> {
        let Some((i, _)) = self.wave() else {
            return Ok(None);
        };
        if let Some(id) = self.units[i]
            .pending_performance()
            .filter(|_| self.can_act(i))
        {
            let index = self.units[i]
                .spec
                .actions
                .iter()
                .position(|a| a.id == id)
                .ok_or("missing threshold performance")?;
            // 待施放次数由实际施放扣减。受限时让调度继续，状态变化后再查。
            return Ok(self.moment_action(i, index)?.map(|action| (i, action)));
        }
        Ok(None)
    }
}
