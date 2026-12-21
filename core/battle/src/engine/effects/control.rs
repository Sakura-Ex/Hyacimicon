//! 状态判定、免疫与可驱散状态选择。
use super::*;

#[derive(Clone, Copy)]
pub(super) enum DispelOrder {
    Oldest(Option<u16>),
    Latest,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn check_chance(
        &mut self,
        actor: usize,
        action: &str,
        recipient: usize,
        chance: Chance,
        control: bool,
    ) -> Result<bool, String> {
        let rate = match chance {
            Chance::Fixed(rate) => rate,
            Chance::Base(base) => {
                let hit = self.total(actor, Attribute::EffectHit)?;
                let resistance = self.total(recipient, Attribute::EffectRes)?;
                let special = if control {
                    self.total(recipient, Attribute::ControlRes)?
                } else {
                    0.0
                };
                finite(
                    base * (1.0 + hit).max(0.0)
                        * (1.0 - resistance).max(0.0)
                        * (1.0 - special).max(0.0),
                    "effect chance",
                )?
                .clamp(0.0, 1.0)
            }
        };
        let success = self.roll_effect(actor, action, recipient, rate)?;
        trace!(
            self,
            if success {
                "effect_success"
            } else {
                "effect_failed"
            },
            actor,
            Some(recipient),
            Some(action),
            Some(rate),
            None
        );
        Ok(success)
    }

    pub(super) fn dispel(
        &mut self,
        actor: usize,
        action: &str,
        recipient: usize,
        target: Target,
        kind: StatusKind,
        order: DispelOrder,
    ) -> Result<(), String> {
        let rules = &self.input.mechanics.status_rules;
        let mut ids = Vec::new();
        let summon = self.modifier_summon(target);
        let mut instances = self.effect_modifiers(recipient, summon).instances.iter();
        let count = match order {
            DispelOrder::Oldest(count) => count,
            DispelOrder::Latest => Some(1),
        };
        while let Some(m) = match order {
            DispelOrder::Oldest(_) => instances.next(),
            DispelOrder::Latest => instances.next_back(),
        } {
            if m.shared() {
                continue;
            }
            let id = &m.state.id;
            let removable = match &m.break_tick {
                Some(tick) => kind.includes(super::breaks::status_kind(tick.element)),
                None => rules
                    .get(id)
                    .is_some_and(|r| r.dispellable && kind.includes(r.kind)),
            };
            if removable && !ids.contains(id) {
                if matches!(order, DispelOrder::Latest) {
                    let source = m.source_index;
                    let id = id.clone();
                    self.remove_modifier_from_targets(
                        actor,
                        &id,
                        Some(source),
                        summon,
                        Targets::One(Some(recipient)),
                    )?;
                    return self.sync_speeds();
                }
                ids.push(id.clone());
                if count.is_some_and(|n| ids.len() == usize::from(n)) {
                    break;
                }
            }
        }
        for id in ids {
            let effect = Effect::RemoveModifier {
                id,
                from_any_source: true,
                target: if target == Target::SelfUnit {
                    target
                } else {
                    Target::ContextTarget
                },
            };
            self.apply_to_context_target(actor, action, recipient, 1, &[effect])?;
        }
        Ok(())
    }
}
