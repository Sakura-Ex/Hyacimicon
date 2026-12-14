//! 角色本体在普通回合开始时推进自己的护盾时钟。
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub source: Option<usize>,
    pub key: Option<u32>,
    pub amount: f64,
    pub turns: u16,
}

#[derive(Default)]
pub(super) struct ShieldBook {
    pub opening: f64,
    layers: Vec<Layer>,
}

impl ShieldBook {
    pub fn total(&self) -> f64 {
        self.layers.iter().fold(self.opening, |n, s| n + s.amount)
    }

    fn grant(&mut self, mut layer: Layer, cap: f64, mode: ShieldMode) -> Result<f64, String> {
        let total = self.total();
        let old = self
            .layers
            .iter()
            .position(|s| s.source == layer.source && s.key == layer.key);
        let before = old.map_or(0.0, |i| self.layers[i].amount);
        let maximum = if layer.key.is_none() {
            (cap - total).max(0.0) + before
        } else {
            cap
        };
        layer.amount = match mode {
            ShieldMode::Stack => before + layer.amount.min((maximum - before).max(0.0)),
            ShieldMode::Replace => layer.amount.min(maximum),
            ShieldMode::KeepStronger => layer.amount.min(maximum).max(before),
        };
        finite(total - before + layer.amount, "total shield")?;
        if let Some(i) = old {
            if mode != ShieldMode::Replace {
                let previous = self.layers[i].turns;
                layer.turns = if previous == 0 || layer.turns == 0 {
                    0
                } else {
                    previous.max(layer.turns)
                };
            }
            self.layers[i] = layer;
        } else if layer.amount > 0.0 {
            self.layers.push(layer);
        }
        Ok((layer.amount - before).max(0.0))
    }

    /// 有时限的盾优先，同期限按首次施加顺序，最后扣开场盾。
    pub fn absorb(&mut self, amount: f64) -> (f64, Vec<Layer>) {
        let mut broken = Vec::new();
        let mut remaining = amount;
        while remaining > 0.0 {
            let Some((i, layer)) = self.layers.iter_mut().enumerate().min_by_key(|(_, s)| {
                if s.turns == 0 {
                    u32::MAX
                } else {
                    u32::from(s.turns)
                }
            }) else {
                break;
            };
            if layer.amount > remaining {
                layer.amount -= remaining;
                remaining = 0.0;
            } else {
                remaining -= layer.amount;
                broken.push(self.layers.remove(i));
            }
        }
        let opening = remaining.min(self.opening);
        self.opening -= opening;
        if opening > 0.0 && self.opening == 0.0 {
            broken.push(Layer {
                source: None,
                key: None,
                amount: opening,
                turns: 0,
            });
        }
        ((amount - remaining + opening).min(amount), broken)
    }

    fn tick(&mut self) -> Vec<Layer> {
        let mut expired = vec![];
        self.layers.retain_mut(|s| {
            if s.turns == 0 {
                return true;
            }
            s.turns -= 1;
            if s.turns == 0 {
                expired.push(*s);
            }
            s.turns > 0
        });
        expired
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn shield_event(
        &mut self,
        event: BattleEvent,
        target: usize,
        layer: Layer,
        action: Option<&str>,
    ) -> Result<(), String> {
        let context = EventContext {
            source: layer.source.map(Source::Unit),
            target: Some(target),
            change: EventResult::Shield {
                amount: layer.amount,
                key: layer.key,
            },
        };
        self.dispatch_event(event, Some(target.into()), action, None, context)
    }

    pub(super) fn grant_shield(
        &mut self,
        action: &str,
        target: Target,
        mut layer: Layer,
        cap: f64,
        mode: ShieldMode,
    ) -> Result<(), String> {
        let actor = layer.source.ok_or("shield grant requires source")?;
        layer.amount = math::shield(layer.amount, self.total(actor, Attribute::ShieldBonus)?)?;
        if layer.amount < 0.0 || finite(cap, "shield cap")? < 0.0 {
            return Err("negative shield or cap".into());
        }
        if layer.amount == 0.0 || cap == 0.0 {
            return Ok(());
        }
        for recipient in self.targets(actor, action, target)? {
            if !self.units[recipient].alive() {
                continue;
            }
            if self.convert_support(recipient, action, layer.amount)? {
                continue;
            }
            let actual = self.units[recipient].shields.grant(layer, cap, mode)?;
            trace!(
                self,
                "shield",
                actor,
                Some(recipient),
                Some(action),
                Some(actual),
                None
            );
            if actual > 0.0 {
                self.shield_event(
                    BattleEvent::ShieldGained,
                    recipient,
                    Layer {
                        amount: actual,
                        ..layer
                    },
                    Some(action),
                )?;
            }
        }
        Ok(())
    }

    pub(super) fn tick_shields(&mut self, actor: usize) -> Result<(), String> {
        for expired in self.units[actor].shields.tick() {
            trace!(
                self,
                "shield_expired",
                actor,
                Some(actor),
                None,
                Some(expired.amount),
                None
            );
            self.shield_event(BattleEvent::ShieldExpired, actor, expired, None)?;
        }
        Ok(())
    }
}
