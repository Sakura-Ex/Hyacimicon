use super::*;

// 0 表示新施放，1 和 2 分别记录自然回合和额外回合开始的续打。
// 3 和 4 表示尚在等待下一批敌人。弹数为零时仍可能留有最后一击。
const RESUME: &str = "silver_wolf_999/resume";

impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn resume_wolf_barrage(&mut self) -> Result<(), String> {
        let Some((i, _)) = self.input.mechanics.silver_wolf_999 else {
            return Ok(());
        };
        let pending = self.wolf_var(i, RESUME);
        if pending < 3. || !self.can_act(i) {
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
            self.write_dynamic_value(i, i, RESUME, pending - 2.)?;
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

    fn wolf_toughness(
        &mut self,
        i: usize,
        action: &str,
        amount: f64,
        target: Target,
        kit: SilverWolf999,
    ) -> Result<(), String> {
        if let Some(break_damage) = kit.break_damage {
            self.apply_effect(
                i,
                action,
                &Effect::ElementalToughness {
                    amount,
                    element: Element::Imaginary,
                    ignore_weakness: 0.,
                    efficiency: 0.,
                    super_break: None,
                    break_damage,
                    target,
                },
            )?;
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
        let mut ratio = kit.box_ratio / count as f64;
        if technique {
            ratio *= self.elation_multiplier(i, 99.)
                / self.elation_multiplier(i, self.elation_points(i));
        } else if action == wolf::ENHANCED_BASIC {
            ratio *= 1. + kit.enhancement(self.wolf_score(i));
        }
        self.elation_hit(
            i,
            action,
            Element::Imaginary,
            ratio,
            DamageSequence::Attack(1),
            Target::AllEnemies,
        )?;
        let total = self.attack.snapshot.map_or(0., |s| s.damage_total) - before;
        self.wolf_toughness(i, action, 10., Target::AllEnemies, kit)?;
        let roll = if technique {
            0.
        } else {
            f64::from(self.draw_effect_integer(i, action, 0, 999_999)?) / 1_000_000.
        };
        let kind = kit.box_kind(roll, technique, f64::from(self.sp[0]), self.wolf_score(i));
        if kind == 1 && total > 0. {
            let victim = self
                .targets(i, action, Target::AllEnemies)?
                .max_by(|&a, &b| {
                    self.units[a]
                        .hp
                        .total_cmp(&self.units[b].hp)
                        .then(b.cmp(&a))
                });
            if let Some(victim) = victim {
                let previous = self.damage_attack_type.replace(AttackType::TrueDamage);
                let result =
                    self.resolve_hit(i.into(), victim, action, DamageResult::plain(total * 0.2));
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
        let (target, ratio, stance) = if count == 0 {
            (Target::ContextTarget, kit.hit_ratio, 0.1)
        } else {
            (Target::AllEnemies, kit.final_ratio / count as f64, 10.)
        };
        let ratio = ratio * (1. + kit.enhancement(self.wolf_score(i)));
        if self.banger(i) > 0. {
            self.elation_hit(
                i,
                action,
                Element::Imaginary,
                ratio,
                DamageSequence::Attack(1),
                target,
            )?;
        } else {
            let base = self.total(i, Attribute::Attack)? * ratio;
            self.with_damage_element(
                i,
                action,
                DamageElement::Fixed {
                    element: Element::Imaginary,
                },
                AttackType::Direct,
                |s| s.damage_hits(i, action, base, DamageSequence::Attack(1), true, target),
            )?;
        }
        self.wolf_toughness(i, action, stance, target, kit)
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
        let resume = self.wolf_var(i, RESUME);
        let extra = if resume > 0. {
            resume == 2. || resume == 4.
        } else {
            self.in_extra_turn(i)
        };
        let (mut hits, mut boxes) = if resume > 0. {
            (
                self.wolf_var(i, wolf::HITS) as u32,
                self.wolf_var(i, wolf::BOXES) as u32,
            )
        } else {
            (100, 3)
        };
        if hits > 100 || boxes > 3 || boxes * 25 > hits {
            return Err("invalid remaining Silver Wolf barrage".into());
        }
        while self.units[i].alive() {
            let count = self.targets(i, action, Target::AllEnemies)?.count();
            if count == 0 {
                if resume == 0. {
                    self.wolf_extend(i);
                }
                self.write_dynamic_value(i, i, wolf::HITS, f64::from(hits))?;
                self.write_dynamic_value(i, i, wolf::BOXES, f64::from(boxes))?;
                return self.write_dynamic_value(i, i, RESUME, if extra { 4. } else { 3. });
            }
            if boxes > 0 && hits == boxes * 25 {
                self.wolf_box(i, action, false)?;
                boxes -= 1;
            } else if hits > 0 {
                let target = self
                    .targets(i, action, Target::EnemyRandomUniform)?
                    .next()
                    .ok_or("missing Silver Wolf bounce target")?;
                let segment = self.begin_segment();
                self.with_target_scope(target, self.target_scope(Some(target), 0), |s| {
                    s.wolf_bullet(i, action, kit, 0)
                })?;
                self.end_segment_at(i, action, segment, Some(target))?;
                hits -= 1;
            } else {
                self.wolf_bullet(i, action, kit, count)?;
                if resume > 0. {
                    for key in [wolf::HITS, wolf::BOXES, RESUME] {
                        self.write_dynamic_value(i, i, key, 0.)?;
                    }
                }
                return self.apply_effects(i, action, &kit.finish_basic(extra));
            }
        }
        Ok(())
    }
}
