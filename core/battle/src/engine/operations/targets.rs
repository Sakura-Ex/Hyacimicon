//! 按声明的选择器查找当前存活目标。
use crate::engine::*;

impl<F: DamageFormula> State<'_, F> {
    /// Only living regular opponents may be selected as primary enemies.
    pub(in crate::engine) fn is_primary_enemy(&self, actor: usize, index: usize) -> bool {
        let unit = &self.units[index];
        self.selectable(actor, index) && unit.ally != self.units[actor].ally
    }

    /// Return selectable runtime instances for an already validated operation.
    pub(in crate::engine) fn primary_enemy_candidates(
        &self,
        actor: usize,
        action: usize,
    ) -> Result<impl Iterator<Item = (usize, &str)> + '_, String> {
        let action = &self.units[actor].spec.actions[action];
        if !has_bound_enemy_hit(&action.effects, 0) {
            return Err("action does not accept a primary enemy target".into());
        }
        Ok(self
            .units
            .iter()
            .enumerate()
            .filter_map(move |(index, unit)| {
                self.is_primary_enemy(actor, index)
                    .then_some((index, unit.spec.id))
            }))
    }

    /// 按 target 取得当前存活目标，随机选择消耗目标随机流。
    pub(in crate::engine) fn targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
    ) -> Result<Vec<usize>, String> {
        if matches!(target, Target::EventSource | Target::EventTarget) {
            let index = if target == Target::EventSource {
                self.event.source.and_then(Source::unit)
            } else {
                self.event.target
            };
            return Ok(index
                .into_iter()
                .filter(|&i| self.units[i].alive())
                .collect());
        }
        if target == Target::ContextTarget {
            let index = self
                .context_target
                .ok_or("context target used outside a retarget scope")?;
            return Ok(if self.units[index].alive() {
                vec![index]
            } else {
                vec![]
            });
        }
        if target == Target::AbilityTarget {
            return Ok(self
                .bound_target
                .into_iter()
                .filter(|&i| self.selectable(actor, i))
                .collect());
        }
        if target == Target::SelfUnit {
            return Ok(if self.units[actor].alive() {
                vec![actor]
            } else {
                Vec::new()
            });
        }
        let allies = matches!(target, Target::AllyLowestHp | Target::AllAllies);
        let side = self.units[actor].ally;
        let candidates: Vec<_> = self
            .units
            .iter()
            .enumerate()
            .filter(|(i, u)| self.selectable(actor, *i) && (u.ally == side) == allies)
            .map(|(i, _)| i)
            .collect();
        if candidates.is_empty() {
            return Ok(Vec::new());
        }
        match target {
            Target::AllAllies | Target::AllEnemies => Ok(candidates),
            Target::AllyLowestHp | Target::EnemyLowestHp => {
                let selected = candidates
                    .into_iter()
                    .min_by(|&a, &b| {
                        let left = self.units[a].hp / self.units[a].health.max_hp;
                        let right = self.units[b].hp / self.units[b].health.max_hp;
                        left.total_cmp(&right).then(a.cmp(&b))
                    })
                    .ok_or("target selection unexpectedly empty")?;
                Ok(vec![selected])
            }
            Target::EnemyRandomUniform => Ok(vec![self.draw_target(
                actor,
                action,
                &candidates,
                rng::TargetDraw::UniformEnemy,
            )?]),
            Target::EnemyRandomTaunt => Ok(vec![self.draw_target(
                actor,
                action,
                &candidates,
                rng::TargetDraw::TauntEnemy,
            )?]),
            Target::AbilityTarget => unreachable!("bound target handled above"),
            Target::EventSource | Target::EventTarget => {
                unreachable!("event participants handled above")
            }
            Target::ContextTarget => unreachable!("context target handled above"),
            Target::SelfUnit => unreachable!("self target handled before candidate selection"),
        }
    }
    // Called only by the hit that changed this unit's HP from positive to zero.
    // Do not infer a new death from HP observed after a nested listener returns.
}

/// A direct hit, status or chance gate with a bound target opts in. Effects exclusively behind a
/// condition or retarget scope do not advertise a selectable primary enemy.
fn has_bound_enemy_hit(effects: &[Effect], depth: usize) -> bool {
    depth < 64
        && effects.iter().any(|effect| match effect {
            Effect::WithTargets {
                selection:
                    TargetSelection {
                        area: TargetArea::Blast | TargetArea::Splash,
                        ..
                    },
                ..
            }
            | Effect::AddModifier {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::Chance {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::Damage {
                hits: 1..,
                target: Target::AbilityTarget,
                ..
            }
            | Effect::ElementalToughness {
                target: Target::AbilityTarget,
                ..
            }
            | Effect::ElementalDamage {
                target: Target::AbilityTarget,
                ..
            } => true,
            Effect::Limited { effects, .. }
            | Effect::WithDynamicScope { effects, .. }
            | Effect::WithAttackScope { effects }
            | Effect::WithAttackTypeAlias { effects, .. } => {
                has_bound_enemy_hit(effects, depth + 1)
            }
            _ => false,
        })
}
