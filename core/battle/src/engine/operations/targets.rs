//! 按声明的选择器查找当前存活目标。
use crate::engine::*;

/// 选人结束后再执行效果。零个和单个目标直接保存在迭代器中。
pub(in crate::engine) enum Targets {
    One(Option<usize>),
    Many(std::vec::IntoIter<usize>),
}

impl Iterator for Targets {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        match self {
            Self::One(index) => index.take(),
            Self::Many(indices) => indices.next(),
        }
    }
}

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
            .candidates(actor, !self.units[actor].ally)
            .map(|index| (index, self.units[index].spec.id)))
    }

    fn candidates(&self, actor: usize, ally: bool) -> impl Iterator<Item = usize> + '_ {
        self.field_side(ally)
            .iter()
            .copied()
            .filter(move |&i| self.selectable(actor, i))
    }

    pub(super) fn lowest_hp_target(&self, actor: usize, ally: bool) -> Option<usize> {
        self.candidates(actor, ally)
            .map(|i| (self.units[i].hp / self.units[i].health.max_hp, i))
            .min_by(|(left, a), (right, b)| left.total_cmp(right).then(a.cmp(b)))
            .map(|(_, index)| index)
    }

    /// 按 target 取得当前存活目标，随机选择消耗目标随机流。
    pub(in crate::engine) fn targets(
        &mut self,
        actor: usize,
        action: &str,
        target: Target,
    ) -> Result<Targets, String> {
        let side = self.units[actor].ally;
        let selected = match target {
            Target::EventSource => self
                .event
                .source
                .and_then(Source::unit)
                .filter(|&i| self.units[i].alive()),
            Target::EventTarget => self.event.target.filter(|&i| self.units[i].alive()),
            Target::ContextTarget => {
                let index = self
                    .context_target
                    .ok_or("context target used outside a retarget scope")?;
                self.units[index].alive().then_some(index)
            }
            Target::AbilityTarget => self.bound_target.filter(|&i| self.selectable(actor, i)),
            Target::SelfUnit => self.units[actor].alive().then_some(actor),
            Target::AllyLowestHp => self.lowest_hp_target(actor, side),
            Target::EnemyLowestHp => self.lowest_hp_target(actor, !side),
            Target::AllAllies | Target::AllEnemies => {
                let side = if target == Target::AllAllies {
                    side
                } else {
                    !side
                };
                let indices: Vec<_> = self.candidates(actor, side).collect();
                return Ok(Targets::Many(indices.into_iter()));
            }
            Target::EnemyRandomUniform | Target::EnemyRandomTaunt => {
                let candidates: Vec<_> = self.candidates(actor, !side).collect();
                if candidates.is_empty() {
                    return Ok(Targets::One(None));
                }
                let draw = if target == Target::EnemyRandomUniform {
                    rng::TargetDraw::UniformEnemy
                } else {
                    rng::TargetDraw::TauntEnemy
                };
                Some(self.draw_target(actor, action, &candidates, draw)?)
            }
        };
        Ok(Targets::One(selected))
    }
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
