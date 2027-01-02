//! 施加与撤回使用同一个来源身份。每次更改都通过数值写入同步持有者面板。
use super::*;

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn apply_shield_effect(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        effect: &Effect,
    ) -> Result<(), String> {
        use Effect::*;
        match *effect {
            Shield {
                scale,
                ratio,
                flat,
                max_total,
                duration_turns,
                target,
            } => {
                let base = finite(
                    self.scale(self.unit_participants(actor).panel(), scale)? * ratio + flat,
                    "base shield",
                )?;
                self.grant_shield(
                    action,
                    target,
                    shield::Layer {
                        source: Some(actor),
                        key: None,
                        amount: base,
                        turns: duration_turns,
                    },
                    max_total,
                    ShieldMode::Stack,
                )?;
            }
            TeamShield { key, ref amount } => {
                let base = self.effect_value(actor, action, amount)?;
                self.grant_team_shield(actor, action, key, base)?;
            }
            LayeredShield {
                key,
                mode,
                ref amount,
                ref max_total,
                duration_turns,
                target,
            } => {
                let amount = self.effect_value(actor, action, amount)?;
                let max_total = self.effect_value(actor, action, max_total)?;
                self.grant_shield(
                    action,
                    target,
                    shield::Layer {
                        source: Some(actor),
                        key: Some(key),
                        amount,
                        turns: duration_turns,
                    },
                    max_total,
                    mode,
                )?;
            }
            ClearShieldLayers {
                source,
                layer_key,
                target,
            } => {
                let Some(source) = self.effect_values(actor, action).condition_binding(
                    actor,
                    &source,
                    "shield source",
                )?
                else {
                    return Ok(());
                };
                self.for_each_effect_target(actor, action, target, |state, recipient| {
                    state.write_values(|write| {
                        write.clear_shield_layers(recipient, source, layer_key);
                        Ok(())
                    })
                })?;
            }
            _ => unreachable!("expected a shield effect"),
        }
        Ok(())
    }
}
