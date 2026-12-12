//! Source and fallback target selection for the 4.7 reporter photo.
use super::*;
use rng::TargetDraw;

impl State<'_> {
    pub(super) fn validate_reporter_photos(input: &Scenario) -> Result<(), String> {
        for (id, photo) in &input.mechanics.reporter_photos {
            let mut reporters = input.waves.iter().flatten().filter(|unit| unit.id == *id);
            let first = reporters
                .next()
                .ok_or_else(|| format!("unknown enemy reporter {id:?}"))?;
            for unit in std::iter::once(first).chain(reporters) {
                Self::death_rattle_action_index(unit, photo)
                    .map_err(|error| format!("reporter_photos[{id:?}]: {error}"))?;
            }
        }
        Ok(())
    }

    /// A qualifying hit replaces this reporter's own mark, even on lethal damage.
    pub(super) fn mark_reporter_hit(
        &mut self,
        actor: usize,
        reporter: usize,
        action: &str,
    ) -> Result<(), String> {
        let unit = &self.units[reporter];
        if unit.ally
            || !self
                .input
                .mechanics
                .reporter_photos
                .contains_key(&unit.spec.id)
            || matches!(
                self.hit_attack_type(actor),
                AttackType::Pursued | AttackType::TrueDamage
            )
        {
            return Ok(());
        }
        let source = self.units[actor]
            .summon
            .as_ref()
            .map_or(actor, |summon| summon.owner);
        let mark = if self.is_primary_enemy(reporter, source) {
            Some(source)
        } else {
            self.draw_reporter_target(reporter, action, TargetDraw::ReporterMark)?
        };
        self.units[reporter].reporter_killer = mark;
        trace!(
            self,
            "reporter_killer_mark",
            reporter,
            mark,
            Some(action),
            None,
            None
        );
        Ok(())
    }

    /// Retain the reporter's living mark or select a new one at permanent death.
    pub(super) fn queue_reporter_photo(&mut self, reporter: usize) -> Result<(), String> {
        let unit = &self.units[reporter];
        if unit.ally {
            return Ok(());
        }
        let Some(action) = self.input.mechanics.reporter_photos.get(&unit.spec.id) else {
            return Ok(());
        };
        let action = action.clone();
        let mark = unit
            .reporter_killer
            .filter(|&target| self.is_primary_enemy(reporter, target));
        let target = if self.opening_turn == Some(reporter) || mark.is_none() {
            let target =
                self.draw_reporter_target(reporter, &action, TargetDraw::ReporterDeathTarget)?;
            trace!(
                self,
                "reporter_death_target_fallback",
                reporter,
                target,
                Some(&action),
                None,
                None
            );
            target
        } else {
            mark
        };
        // Marks belong to this reporter instance and do not survive its permanent death.
        self.units[reporter].reporter_killer = None;
        if let Some(target) = target {
            self.enqueue_death_rattle(reporter, target, &action)?;
        }
        Ok(())
    }

    fn draw_reporter_target(
        &mut self,
        reporter: usize,
        action: &str,
        draw: TargetDraw,
    ) -> Result<Option<usize>, String> {
        let candidates: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .filter_map(|(index, _)| self.is_primary_enemy(reporter, index).then_some(index))
            .collect();
        if candidates.is_empty() {
            return Ok(None);
        }
        self.draw_target(reporter, action, &candidates, draw)
            .map(Some)
    }
}
