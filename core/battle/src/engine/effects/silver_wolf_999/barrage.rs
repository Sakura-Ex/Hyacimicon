use super::*;
use wolf::{Barrage, RESUME};

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn resume_wolf_barrage(&mut self) -> Result<(), String> {
        let Some((i, _)) = self.input.mechanics.silver_wolf_999 else {
            return Ok(());
        };
        let Some(resume) = Barrage::queued(self.wolf_var(i, RESUME)) else {
            return Ok(());
        };
        if !self.can_act(i) {
            return Ok(());
        }
        if !self
            .field
            .side(false)
            .iter()
            .any(|&j| self.units[j].alive())
        {
            self.refill_queue()?;
        }
        if self
            .field
            .side(false)
            .iter()
            .any(|&j| self.is_primary_enemy(i, j))
        {
            self.write_dynamic_value(i, i, RESUME, resume)?;
            self.enqueue(Pending {
                actor: i,
                summon: None,
                kind: RequestKind::ExtraTurn,
                action: None,
                primary_target: None,
                target_policy: state::TargetPolicy::Normal,
            })?;
        }
        Ok(())
    }

    pub(in crate::engine::effects) fn wolf_box(
        &mut self,
        i: usize,
        action: &str,
        technique: bool,
    ) -> Result<(), String> {
        let kit = self.wolf_kit(i).ok_or("missing Silver Wolf box owner")?;
        if !self.ensure_attack(i, action)? {
            return Ok(());
        }
        let count = self.targets(i, action, Target::AllEnemies)?.count();
        if count == 0 {
            return Ok(());
        }
        let before = self.attack.snapshot.map_or(0., |s| s.damage_total);
        let hit = kit.box_hit(
            count,
            technique,
            action,
            |points| self.elation_multiplier(i, points),
            || self.elation_points(i),
            || self.wolf_score(i),
        );
        self.elation_hit(
            i,
            action,
            SilverWolf999::BARRAGE_ELEMENT,
            hit.ratio,
            DamageSequence::Attack(1),
            hit.target,
        )?;
        // 先取本次盲盒伤害的增量，再削韧。抽奖使用削韧后的战技点和隐藏分。
        let total = self.attack.snapshot.map_or(0., |s| s.damage_total) - before;
        if let Some(reduction) = hit.toughness(kit) {
            self.apply_effect(i, action, &reduction)?;
        }
        let roll = SilverWolf999::box_roll(technique, |min, max| {
            self.draw_effect_integer(i, action, min, max)
        })?;
        let kind = kit.box_kind(roll, technique, f64::from(self.sp[0]), self.wolf_score(i));
        if let Some(amount) = SilverWolf999::box_true_damage(kind, total) {
            let targets = self.targets(i, action, Target::AllEnemies)?;
            if let Some(victim) = SilverWolf999::box_target(targets, |j| self.units[j].hp) {
                let previous = self.damage_attack_type.replace(AttackType::TrueDamage);
                let result =
                    self.resolve_hit(i.into(), victim, action, DamageResult::plain(amount));
                self.damage_attack_type = previous;
                result?;
            }
        }
        self.apply_effects(i, action, &kit.box_effects(kind))
    }

    fn wolf_bullet(
        &mut self,
        i: usize,
        action: &str,
        kit: SilverWolf999,
        count: usize,
    ) -> Result<(), String> {
        let hit = kit.bullet(count, self.wolf_score(i));
        if let Some(base) = hit.direct_base(self.banger(i), || self.total(i, Attribute::Attack))? {
            self.with_damage_element(
                i,
                action,
                DamageElement::Fixed {
                    element: SilverWolf999::BARRAGE_ELEMENT,
                },
                AttackType::Direct,
                |s| s.damage_hits(i, action, base, DamageSequence::Attack(1), true, hit.target),
            )?;
        } else {
            self.elation_hit(
                i,
                action,
                SilverWolf999::BARRAGE_ELEMENT,
                hit.ratio,
                DamageSequence::Attack(1),
                hit.target,
            )?;
        }
        if let Some(reduction) = hit.toughness(kit) {
            self.apply_effect(i, action, &reduction)?;
        }
        Ok(())
    }

    pub(in crate::engine::effects) fn wolf_hits(
        &mut self,
        i: usize,
        action: &str,
    ) -> Result<(), String> {
        let kit = self
            .wolf_kit(i)
            .ok_or("missing Silver Wolf barrage owner")?;
        if !self.ensure_attack(i, action)? {
            return Ok(());
        }
        let mut barrage = Barrage::start(self.wolf_var(i, RESUME), self.in_extra_turn(i), || {
            (self.wolf_var(i, wolf::HITS), self.wolf_var(i, wolf::BOXES))
        })?;
        while self.units[i].alive() {
            let count = self.targets(i, action, Target::AllEnemies)?.count();
            if count == 0 {
                if barrage.extend_buffs() {
                    self.extend_buffs(i);
                }
                let (hits, boxes, pending) = barrage.pending();
                self.write_dynamic_value(i, i, wolf::HITS, hits)?;
                self.write_dynamic_value(i, i, wolf::BOXES, boxes)?;
                return self.write_dynamic_value(i, i, RESUME, pending);
            }
            if barrage.open_box() {
                self.wolf_box(i, action, false)?;
            } else if barrage.fire_bullet() {
                let target = self
                    .targets(i, action, Target::EnemyRandomUniform)?
                    .next()
                    .ok_or("missing Silver Wolf bounce target")?;
                let segment = self.begin_segment();
                self.with_target_scope(target, self.target_scope(Some(target), 0), |s| {
                    s.wolf_bullet(i, action, kit, 0)
                })?;
                self.end_segment_at(i, action, segment, Some(target))?;
            } else {
                self.wolf_bullet(i, action, kit, count)?;
                if barrage.resumed() {
                    for key in [wolf::HITS, wolf::BOXES, RESUME] {
                        self.write_dynamic_value(i, i, key, 0.)?;
                    }
                }
                return self.apply_effects(i, action, &barrage.finish(kit));
            }
        }
        Ok(())
    }
}
