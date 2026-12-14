//! 读取动态表达式与运行时条件。
use crate::engine::*;

impl<F: DamageFormula> State<'_, F> {
    /// 读取当前动作和命中上下文，短路计算条件树。
    pub(in crate::engine) fn condition(
        &self,
        actor: usize,
        condition: &Condition,
    ) -> Result<bool, String> {
        Ok(match condition {
            Condition::AbilityTargetHasWeakness { element } => {
                self.target_has_weakness(self.bound_target, *element, "ability")?
            }
            Condition::ContextTargetHasWeakness { element } => {
                let target = self
                    .context_target
                    .ok_or("context target weakness used outside a target scope")?;
                self.target_has_weakness(Some(target), *element, "context")?
            }
            Condition::HasModifier { id, target } => {
                let context = if *target == Target::ContextTarget {
                    Some(
                        self.context_target
                            .ok_or("context target modifier check used outside a target scope")?,
                    )
                } else {
                    None
                };
                self.field.members().iter().any(|&i| {
                    let u = &self.units[i];
                    let selected = match target {
                        Target::SelfUnit => i == actor,
                        Target::EventSource => Some(i) == self.event.source.and_then(Source::unit),
                        Target::EventTarget => Some(i) == self.event.target,
                        Target::AbilityTarget => Some(i) == self.bound_target,
                        Target::ContextTarget => Some(i) == context,
                        Target::AllEnemies => self.is_primary_enemy(actor, i),
                        _ => false,
                    };
                    selected && u.alive() && u.modifiers.instances.iter().any(|m| m.state.id == *id)
                })
            }
            Condition::Compare {
                left,
                comparison,
                right,
            } => {
                let l = self.evaluate(actor, left)?;
                let r = self.evaluate(actor, right)?;
                match comparison {
                    Comparison::Equal => l == r,
                    Comparison::NotEqual => l != r,
                    Comparison::Greater => l > r,
                    Comparison::GreaterEqual => l >= r,
                    Comparison::Less => l < r,
                    Comparison::LessEqual => l <= r,
                }
            }
            Condition::ActionKind { kind } => self.current_action_kind == Some(*kind),
            Condition::ShieldKey { key } => {
                matches!(self.event.change, EventResult::Shield {key: Some(k),..} if k==*key)
            }
            Condition::EventHpBelow { fraction } => {
                if !(0.0..=1.0).contains(fraction) {
                    return Err("event HP threshold must be in [0, 1]".into());
                }
                let i = self
                    .event
                    .target
                    .ok_or("HP threshold requires event target")?;
                let unit = &self.units[i];
                unit.hp < unit.health.max_hp * fraction
            }
            Condition::EventFlag { flag } => self.event.matches(actor, *flag),
            Condition::HitAttackType { attack_type } => {
                self.event.damage().and_then(|d| d.attack_type).is_some_and(
                    |(original, regarded_as)| {
                        original == *attack_type || regarded_as == Some(*attack_type)
                    },
                )
            }
            Condition::Not { condition } => !self.condition(actor, condition)?,
            Condition::All { conditions } => {
                let mut yes = true;
                for c in conditions {
                    if !self.condition(actor, c)? {
                        yes = false;
                        break;
                    }
                }
                yes
            }
            Condition::Any { conditions } => {
                let mut yes = false;
                for c in conditions {
                    if self.condition(actor, c)? {
                        yes = true;
                        break;
                    }
                }
                yes
            }
        })
    }

    /// Read current weaknesses for a target that can still receive effects.
    pub(super) fn target_has_weakness(
        &self,
        target: Option<usize>,
        element: Element,
        scope: &str,
    ) -> Result<bool, String> {
        let Some(target) = target.filter(|&index| self.units[index].alive()) else {
            return Ok(false);
        };
        let natural = self
            .input
            .mechanics
            .natural_weaknesses
            .get(self.units[target].spec.id)
            .ok_or_else(|| {
                format!(
                    "missing natural weaknesses for {scope} target {:?}",
                    self.units[target].spec.id
                )
            })?;
        Ok(natural.contains(&element) || self.attached_weaknesses(target).any(|e| e == element))
    }
}
