//! 角色本体在普通回合开始时推进自己的护盾时钟。
use super::*;

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub source: Option<UnitId>,
    pub key: Option<u32>,
    pub amount: f64,
    pub turns: u16,
}

#[derive(Clone, Default)]
pub(super) struct ShieldBook {
    pub opening: f64,
    layers: Vec<Layer>,
    // 冷却独立于盾层存续，破盾后重新授盾不重置。
    control_cooldowns: Vec<(UnitId, u32, u16)>,
}

impl ShieldBook {
    pub fn total(&self) -> f64 {
        self.layers.iter().fold(self.opening, |n, s| n + s.amount)
    }

    pub(super) fn keyed_layers(&self) -> impl Iterator<Item = (UnitId, u32)> + '_ {
        self.layers.iter().filter_map(|s| Some((s.source?, s.key?)))
    }

    /// 逐层检查施加者，包含无编号的普通盾，不含无来源的开场盾。
    pub(super) fn has_source(&self, source: UnitId) -> bool {
        self.layers
            .iter()
            .any(|layer| layer.source == Some(source) && layer.amount > 0.)
    }

    pub(super) fn has(&self, source: UnitId, key: u32) -> bool {
        self.keyed_layers().any(|pair| pair == (source, key))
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
        self.control_cooldowns.retain_mut(|(_, _, turns)| {
            *turns -= 1;
            *turns != 0
        });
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
    /// 每侧共用一个盾层表，场上队员共同消耗。角色自己的起始盾和定时盾保留在原表。
    pub(super) fn shield_total(&self, unit: &state::CombatUnit<'_>) -> f64 {
        let own = unit.shields.total();
        if unit.alive() {
            own + self.team_shields[usize::from(unit.ally)].total()
        } else {
            own
        }
    }

    pub(super) fn clear_team_shields(&mut self, source: UnitId) {
        let side = usize::from(self.units[source.index()].ally);
        self.team_shields[side].layers.retain(|s| {
            s.source
                .is_none_or(|id| id != source && self.units[id.index()].hp_owner != Some(source))
        });
    }

    pub(super) fn absorb_shields(&mut self, recipient: UnitId, amount: f64) -> (f64, Vec<Layer>) {
        let unit = &mut self.units[recipient.index()];
        let team = &mut self.team_shields[usize::from(unit.ally)];
        if team.layers.is_empty() {
            return unit.shields.absorb(amount);
        }
        let (shared, mut broken) = team.absorb(amount);
        if shared >= amount {
            return (amount, broken);
        }
        let (own, personal) = unit.shields.absorb(amount - shared);
        broken.extend(personal);
        ((own + shared).min(amount), broken)
    }

    pub(super) fn grant_team_shield(
        &mut self,
        actor: UnitId,
        action: crate::engine::EffectOrigin<'_>,
        key: u32,
        base: f64,
    ) -> Result<(), String> {
        let amount = math::shield(base, self.total(actor, Attribute::ShieldBonus)?)?;
        if finite(amount, "team shield")? < 0. {
            return Err("negative team shield".into());
        }
        let unit = &self.units[actor.index()];
        if amount == 0. || !unit.alive() {
            return Ok(());
        }
        let side = usize::from(unit.ally);
        let layer = Layer {
            source: Some(actor),
            key: Some(key),
            amount,
            turns: 0,
        };
        let actual = self.team_shields[side].grant(layer, f64::MAX, ShieldMode::Replace)?;
        for &id in self.field.side(unit.ally) {
            finite(self.shield_total(&self.units[id.index()]), "total shield")?;
        }
        self.notify_shield_grant(action, actor, actor, layer, actual)
    }

    fn notify_shield_grant(
        &mut self,
        action: crate::engine::EffectOrigin<'_>,
        _actor: UnitId,
        recipient: UnitId,
        layer: Layer,
        actual: f64,
    ) -> Result<(), String> {
        trace!(
            self,
            "shield",
            _actor,
            Some(recipient),
            Some(action.label()),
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
        Ok(())
    }

    fn shield_bonuses(
        &self,
        recipient: UnitId,
    ) -> impl Iterator<Item = (UnitId, u32, ShieldBonuses)> + '_ {
        let rules = &self.input.mechanics.shield_bonuses;
        let unit = &self.units[recipient.index()];
        unit.shields
            .keyed_layers()
            .chain(
                self.team_shields[usize::from(unit.ally)]
                    .keyed_layers()
                    .filter(move |&(source, key)| unit.alive() && !unit.shields.has(source, key)),
            )
            .filter_map(move |(source, key)| {
                let bonus = rules
                    .get(&self.units[source.index()].spec.rule_id)?
                    .get(&key)?;
                Some((source, key, *bonus))
            })
    }

    pub(super) fn shield_attribute(&self, recipient: UnitId, stat: Attribute) -> f64 {
        if !matches!(stat, Attribute::EffectRes | Attribute::CritDamage) {
            return 0.;
        }
        self.shield_bonuses(recipient)
            .map(|(_, _, bonus)| {
                if stat == Attribute::EffectRes {
                    bonus.effect_res
                } else {
                    bonus.crit_damage
                }
            })
            .sum()
    }

    /// 仅在实际施加控制时消耗一次免疫，普通资格查询不消耗。
    pub(super) fn block_status(&mut self, recipient: UnitId, kind: StatusKind) -> bool {
        if self.status_immune(recipient, kind) {
            return true;
        }
        if kind != StatusKind::Control {
            return false;
        }
        let cooldowns = &self.units[recipient.index()].shields.control_cooldowns;
        let ready = self
            .shield_bonuses(recipient)
            .find(|&(source, key, bonus)| {
                bonus.control_cooldown > 0
                    && (!bonus.self_only_control || source == recipient)
                    && !cooldowns.iter().any(|&(s, k, _)| (s, k) == (source, key))
            });
        let Some((source, key, bonus)) = ready else {
            return false;
        };
        self.units[recipient.index()]
            .shields
            .control_cooldowns
            .push((source, key, bonus.control_cooldown));
        true
    }

    pub(super) fn shield_event(
        &mut self,
        event: BattleEvent,
        target: UnitId,
        layer: Layer,
        action: Option<crate::engine::EffectOrigin<'_>>,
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
        action: crate::engine::EffectOrigin<'_>,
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
        self.for_each_effect_target(actor, action, target, |state, recipient| {
            if state.convert_support(recipient, action, layer.amount)? {
                return Ok(());
            }
            let actual = state.units[recipient.index()]
                .shields
                .grant(layer, cap, mode)?;
            finite(
                state.shield_total(&state.units[recipient.index()]),
                "total shield",
            )?;
            state.notify_shield_grant(action, actor, recipient, layer, actual)
        })
    }

    pub(super) fn tick_shields(&mut self, actor: UnitId) -> Result<(), String> {
        for expired in self.units[actor.index()].shields.tick() {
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
