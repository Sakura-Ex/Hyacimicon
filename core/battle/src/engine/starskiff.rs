//! The S2 fleet assist and its independently scheduled action.
use super::*;
use crate::expression::Expression;

pub(super) struct StarskiffState {
    actor: usize,
    members: Vec<usize>,
    damage_total: f64,
}

impl State<'_> {
    /// Place the event on the axis before any battle-start damage can accrue.
    pub(super) fn spawn_starskiff(&mut self) -> Result<(), String> {
        let Some(config) = &self.input.mechanics.starskiff else {
            return Ok(());
        };
        let mechanics = &self.input.mechanics;
        let id = &config.id;
        if id.is_empty()
            || self
                .input
                .allies
                .iter()
                .chain(self.input.waves.iter().flatten())
                .any(|unit| unit.id == *id)
            || mechanics.traditional_summons.iter().any(|s| s.id == *id)
            || mechanics
                .opening_battle_event
                .as_ref()
                .is_some_and(|event| event.id == *id)
        {
            return Err(format!("invalid or duplicate starskiff ID: {id:?}"));
        }
        let speed = config.stats.speed;
        if !speed.is_finite() || speed <= 0.0 || !(DISTANCE / speed).is_finite() {
            return Err("starskiff needs positive speed and finite waiting AV".into());
        }
        for (name, value) in [
            ("fire_base_damage", config.fire_base_damage),
            ("true_damage_ratio", config.true_damage_ratio),
        ] {
            if !value.is_finite() || value < 0.0 {
                return Err(format!("starskiff {name} must be finite and non-negative"));
            }
        }
        if config.trait_level == 0 || config.members.is_empty() {
            return Err(
                "starskiff needs a positive trait level and at least one fleet member".into(),
            );
        }
        let mut members = Vec::with_capacity(config.members.len());
        for member in &config.members {
            let mut matches = self
                .input
                .allies
                .iter()
                .enumerate()
                .filter(|(_, ally)| ally.id == *member);
            let (index, _) = matches
                .next()
                .ok_or_else(|| format!("unknown starskiff fleet ally {member:?}"))?;
            if matches.next().is_some() || members.contains(&index) {
                return Err(format!(
                    "ambiguous or repeated starskiff fleet ally {member:?}"
                ));
            }
            members.push(index);
        }

        let fire = Effect::ElementalDamage {
            scale: Scale::Attack,
            flat: Expression::Constant {
                value: config.fire_base_damage,
            },
            ratio: Expression::Constant { value: 0.0 },
            element: DamageElement::Fixed {
                element: Element::Fire,
            },
            attack_type: AttackType::Insert,
            can_crit: false,
            target: Target::AllEnemies,
        };
        let spec = Unit {
            id: id.clone(),
            stats: config.stats.clone(),
            initial_hp: 0.0,
            initial_energy: 0.0,
            max_energy: 0.0,
            revival: None,
            actions: vec![Action {
                id: "starskiff_attack".into(),
                kind: ActionKind::FollowUp,
                sp_cost: 0,
                sp_gain: 0,
                energy_cost: 0.0,
                energy_gain: 0.0,
                effects: vec![fire],
            }],
        };
        let actor = self.units.len();
        // The event attacks the enemy team but has no targetable life pool.
        self.units
            .push(state::CombatUnit::new(&spec, true, mechanics));
        self.starskiff = Some(StarskiffState {
            actor,
            members,
            damage_total: 0.0,
        });
        trace!(
            self,
            "starskiff_spawn",
            actor,
            None,
            None,
            Some(speed),
            None
        );
        Ok(())
    }

    pub(super) fn starskiff_actor(&self) -> Option<usize> {
        self.starskiff.as_ref().map(|event| event.actor)
    }

    /// Battle events may take an axis slot without being a combat target.
    pub(super) fn on_axis(&self, actor: usize) -> bool {
        self.units[actor].alive() || self.starskiff_actor() == Some(actor)
    }

    /// Credit the current resolved amount to a member or its traditional summon.
    pub(super) fn record_starskiff_damage(
        &mut self,
        actor: usize,
        _action: &str,
        amount: f64,
    ) -> Result<(), String> {
        let Some(event) = self.starskiff.as_mut() else {
            return Ok(());
        };
        if amount <= 0.0 {
            return Ok(());
        }
        let member = self.units[actor]
            .summon
            .as_ref()
            .map_or(actor, |summon| summon.owner);
        if !event.members.contains(&member) {
            return Ok(());
        }
        let total = finite(event.damage_total + amount, "starskiff accumulated damage")?;
        event.damage_total = total;
        #[cfg(feature = "diagnostics")]
        let target = event.actor;
        trace!(
            self,
            "starskiff_damage_accumulated",
            actor,
            Some(target),
            Some(_action),
            Some(total),
            None
        );
        Ok(())
    }

    /// Resolve the two damage portions as one action and clear the damage ledger.
    pub(super) fn starskiff_effects(
        &mut self,
        actor: usize,
        action: &Action,
    ) -> Result<(), String> {
        let event = self.starskiff.as_ref().ok_or("missing starskiff runtime")?;
        let total = event.damage_total;
        let config = self
            .input
            .mechanics
            .starskiff
            .as_ref()
            .ok_or("missing starskiff config")?;
        let split = if config.trait_level >= 2 {
            finite(total * config.true_damage_ratio, "starskiff extra damage")?
        } else {
            0.0
        };
        trace!(
            self,
            "starskiff_damage_snapshot",
            actor,
            None,
            Some(&action.id),
            Some(total),
            None
        );
        self.apply_effects(actor, &action.id, &action.effects)?;
        if split > 0.0 {
            self.split_true_damage(actor, &action.id, split)?;
        }
        self.apply_effects(actor, &action.id, &[Effect::AttackFinish])?;
        self.starskiff
            .as_mut()
            .ok_or("missing starskiff runtime")?
            .damage_total = 0.0;
        trace!(
            self,
            "starskiff_damage_reset",
            actor,
            None,
            Some(&action.id),
            Some(0.0),
            None
        );
        Ok(())
    }
}
