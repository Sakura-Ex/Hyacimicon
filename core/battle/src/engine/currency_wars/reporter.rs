//! Source and fallback target selection for the 4.7 reporter photo.
use crate::engine::*;
use rng::TargetDraw;

impl<'a, F: DamageFormula> State<'a, F> {
    fn reporter_photo(&self, reporter: UnitId) -> Option<&'a str> {
        let unit = &self.units[reporter];
        if unit.ally {
            return None;
        }
        self.rules()
            .reporter_photos
            .get(&unit.spec.rule_id)
            .map(String::as_str)
    }

    pub(in crate::engine) fn validate_reporter_photos(input: &Scenario) -> Result<(), String> {
        for (id, photo) in &input.mechanics.reporter_photos {
            let unit = input
                .enemy(*id)
                .ok_or_else(|| format!("unknown enemy reporter {id:?}"))?;
            // 拍照仅在最终死亡时触发，使用最后一次替换后的动作表。
            let actions = input
                .mechanics
                .enemy_phases
                .get(id)
                .and_then(|phases| phases.iter().rev().find_map(|p| p.actions.as_deref()))
                .unwrap_or(&unit.actions);
            Self::death_rattle_action_index(&ActionTable::new(actions), photo)
                .map_err(|error| format!("reporter_photos[{id:?}]: {error}"))?;
        }
        Ok(())
    }

    /// A qualifying hit replaces this reporter's own mark, even on lethal damage.
    pub(in crate::engine) fn mark_reporter_hit(
        &mut self,
        actor: Source,
        reporter: UnitId,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        if self.reporter_photo(reporter).is_none()
            || matches!(
                self.source_attack_type(actor),
                AttackType::Pursued | AttackType::TrueDamage
            )
        {
            return Ok(());
        }

        let mark =
            self.reporter_target(reporter, action, actor.unit(), TargetDraw::ReporterMark)?;
        self.units[reporter].reporter_killer = mark;
        trace!(
            self,
            "reporter_killer_mark",
            reporter,
            mark,
            action.label(),
            None
        );
        Ok(())
    }

    /// Retain the reporter's living mark or select a new one at permanent death.
    pub(in crate::engine) fn queue_reporter_photo(
        &mut self,
        reporter: UnitId,
    ) -> Result<(), String> {
        let Some(action) = self.reporter_photo(reporter) else {
            return Ok(());
        };
        let mark = self.units[reporter]
            .reporter_killer
            .filter(|_| self.opening_turn != Some(reporter));
        let target = self.reporter_target(
            reporter,
            action.into(),
            mark,
            TargetDraw::ReporterDeathTarget,
        )?;
        // Marks belong to this reporter instance and do not survive its permanent death.
        self.units[reporter].reporter_killer = None;
        if let Some(target) = target {
            self.enqueue_death_rattle(reporter, Some(target), action)?;
        }
        Ok(())
    }

    fn reporter_target(
        &mut self,
        reporter: UnitId,
        action: EffectOrigin<'_>,
        preferred: Option<UnitId>,
        draw: TargetDraw,
    ) -> Result<Option<UnitId>, String> {
        if let Some(target) = preferred.filter(|&i| self.is_primary_enemy(reporter, i)) {
            return Ok(Some(target));
        }
        let candidates: Vec<_> = self
            .candidates(reporter, !self.units[reporter].ally)
            .collect();
        let target = if candidates.is_empty() {
            None
        } else {
            Some(self.draw_target(reporter, action, &candidates, draw)?)
        };
        #[cfg(feature = "diagnostics")]
        if draw == TargetDraw::ReporterDeathTarget {
            trace!(
                self,
                "reporter_death_target_fallback",
                reporter,
                target,
                action.label(),
                None
            );
        }
        Ok(target)
    }
}
