//! 逐层结算授盾和吸收，按实增量通知获盾，破盾保留耗尽前的盾量和来源。
//! 角色本体在普通回合开始时推进自己的护盾时钟。
use super::resources::{ChangeReason, ValueChange};
use super::*;
use crate::engine::outcome::OutcomeAmounts;
use crate::entries::Entries;
use crate::model::{EffectStatus, OutcomeKind};

#[derive(Clone, Copy)]
pub(super) struct Layer {
    pub source: Option<UnitId>,
    pub key: Option<u32>,
    pub amount: f64,
    pub turns: u16,
}

impl Layer {
    // 零回合表示永久盾。刷新取较长的期限，吸收从最短的期限开始。
    fn duration(&self) -> (bool, u16) {
        (self.turns == 0, self.turns)
    }
}

#[derive(Clone, Default)]
pub(super) struct ShieldBook {
    pub opening: f64,
    layers: Vec<Layer>,
    // 冷却独立于盾层存续，破盾后重新授盾不重置。
    control_cooldowns: Vec<(UnitId, u32, u16)>,
}

/// 同一击依次经过队伍盾、个人盾和开场盾。每层实扣和剩余伤害分别记账。
pub(super) struct Absorption {
    pub(super) absorbed: f64,
    pub(super) remaining: f64,
    pub(super) broken: Vec<Layer>,
}

impl Absorption {
    pub(super) fn resolve<'a>(
        amount: f64,
        books: impl IntoIterator<Item = &'a mut ShieldBook>,
    ) -> Self {
        let mut hit = Self {
            absorbed: 0.,
            remaining: amount,
            broken: Vec::new(),
        };
        for book in books {
            if hit.remaining == 0. {
                break;
            }
            book.absorb_into(&mut hit);
        }
        // 全吸收时直接报告原伤害。大额伤害扣去小盾时，余量可能舍入回原值。
        hit.absorbed = if hit.remaining == 0. {
            amount
        } else {
            hit.absorbed.min(amount)
        };
        hit
    }

    fn debit(&mut self, balance: f64) -> ValueChange {
        let change = ValueChange::debit(balance, self.remaining, ChangeReason::Absorb);
        self.absorbed -= change.actual;
        self.remaining = change.underflow;
        change
    }
}

/// 同一次写入产生的获盾事件参数与结算回执。替换较弱的盾时净增加量为零。
pub(in crate::engine) struct Grant {
    gained: Layer,
    amounts: OutcomeAmounts,
}

impl ShieldBook {
    pub(super) fn start_cooldown(&mut self, entry: (UnitId, u32, u16)) {
        self.control_cooldowns.push(entry);
    }

    pub(super) fn remove_layers(&mut self, source: impl Fn(UnitId) -> bool, key: Option<u32>) {
        self.layers.retain(|layer| {
            !(layer.source.is_some_and(&source) && key.is_none_or(|k| layer.key == Some(k)))
        });
    }

    pub fn total(&self) -> f64 {
        self.layers.iter().fold(self.opening, |n, s| n + s.amount)
    }

    pub(super) fn keyed_layers(&self) -> impl Iterator<Item = (UnitId, u32)> + '_ {
        self.layers.iter().filter_map(|s| s.source.zip(s.key))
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

    /// 写入完整盾层，分别保留净增加量和受上下限约束的数值。
    pub(super) fn grant(
        &mut self,
        mut layer: Layer,
        mut cap: f64,
        mode: ShieldMode,
    ) -> Result<Grant, String> {
        let total = self.total();
        let old = self
            .layers
            .iter_mut()
            .find(|s| s.source == layer.source && s.key == layer.key);
        let before = old.as_ref().map_or(0., |s| s.amount);
        if layer.key.is_none() {
            // 普通盾共享总上限。扣掉其他层，避免从缺口反算本层上限。
            cap = if cap > total {
                cap - (total - before)
            } else {
                before
            };
        }
        let reason = ChangeReason::Shield(mode);
        let change = match mode {
            ShieldMode::Stack => ValueChange::replenish(before, layer.amount, cap, reason),
            ShieldMode::Replace | ShieldMode::KeepStronger => {
                ValueChange::assign(before, layer.amount, Some(cap), reason)
            }
        };
        layer.amount = change.after;
        finite(total - before + layer.amount, "total shield")?;
        if let Some(previous) = old {
            if mode != ShieldMode::Replace && previous.duration() > layer.duration() {
                layer.turns = previous.turns;
            }
            *previous = layer;
        } else if layer.amount > 0.0 {
            self.layers.push(layer);
        }
        layer.amount = change.actual.max(0.);
        Ok(Grant {
            gained: layer,
            amounts: OutcomeAmounts {
                requested: change.requested,
                actual: layer.amount,
                overflow: change.overflow,
                underflow: change.underflow,
                ..Default::default()
            },
        })
    }

    /// 有时限的盾优先，同期限按首次施加顺序，最后扣开场盾。
    fn absorb_into(&mut self, hit: &mut Absorption) {
        while hit.remaining > 0. {
            let layers = self.layers.iter_mut().enumerate();
            let Some((i, layer)) = layers.min_by_key(|(_, s)| s.duration()) else {
                break;
            };
            let change = hit.debit(layer.amount);
            if change.after > 0. {
                layer.amount = change.after;
            } else {
                hit.broken.push(self.layers.remove(i));
            }
        }
        if self.opening > 0. && hit.remaining > 0. {
            let change = hit.debit(self.opening);
            self.opening = change.after;
            if self.opening == 0. {
                hit.broken.push(Layer {
                    source: None,
                    key: None,
                    amount: -change.actual,
                    turns: 0,
                });
            }
        }
    }

    pub(super) fn tick(&mut self) -> Entries<Layer> {
        let tick = |turns: &mut u16| {
            *turns -= 1;
            *turns != 0
        };
        self.control_cooldowns
            .retain_mut(|(_, _, turns)| tick(turns));
        let mut expired = Entries::Empty;
        self.layers.retain_mut(|layer| {
            let keep = layer.turns == 0 || tick(&mut layer.turns);
            if !keep {
                expired.push(*layer);
            }
            keep
        });
        expired
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 每侧共用一个盾层表，场上队员共同消耗。角色自己的起始盾和定时盾保留在原表。
    pub(super) fn shield_total(&self, unit: &state::CombatUnit<'_>) -> f64 {
        let mut total = unit.shields.total();
        if unit.alive() {
            total += self.team_shields(unit.ally).total();
        }
        total
    }

    pub(super) fn grant_team_shield(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        key: u32,
        base: f64,
    ) -> Result<(), String> {
        let amount = math::shield(base, self.total(actor, Attribute::ShieldBonus)?)?;
        if amount < 0. {
            return Err("negative team shield".into());
        }
        let unit = &self.units[actor];
        if amount == 0. || !unit.alive() {
            return Ok(());
        }
        let layer = Layer {
            source: Some(actor),
            key: Some(key),
            amount,
            turns: 0,
        };
        let life = self.unit_life(actor);
        let mut frame = self.target_scope(self.bound_target(), 1);
        frame.selection_count = Some(std::num::NonZeroUsize::MIN);
        let grant = self.write_values(|write| write.grant_team_shield(actor, layer))?;
        self.record_outcome(
            OutcomeKind::Shield,
            Some((life, frame)),
            EffectStatus::Applied,
            grant.amounts,
        );
        self.notify_shield_grant(action, actor, actor, grant.gained)
    }

    fn notify_shield_grant(
        &mut self,
        action: EffectOrigin<'_>,
        _actor: UnitId,
        recipient: UnitId,
        gained: Layer,
    ) -> Result<(), String> {
        let amount = gained.amount;
        trace!(self, "shield", _actor, recipient, action.label(), amount);
        if amount > 0.0 {
            self.shield_event(BattleEvent::ShieldGained, recipient, gained, Some(action))?;
        }
        Ok(())
    }

    fn shield_bonuses(
        &self,
        recipient: UnitId,
    ) -> impl Iterator<Item = (UnitId, u32, ShieldBonuses)> + '_ {
        let rules = &self.rules().shield_bonuses;
        let unit = &self.units[recipient];
        let shared = self
            .team_shields(unit.ally)
            .keyed_layers()
            .filter(move |&(source, key)| unit.alive() && !unit.shields.has(source, key));
        unit.shields
            .keyed_layers()
            .chain(shared)
            .filter_map(move |(source, key)| {
                let id = self.rule_id(source);
                Some((source, key, *rules.get(&id)?.get(&key)?))
            })
    }

    pub(super) fn shield_attribute(&self, recipient: UnitId, stat: Attribute) -> f64 {
        let bonuses = || self.shield_bonuses(recipient);
        match stat {
            Attribute::EffectRes => bonuses().map(|(_, _, b)| b.effect_res).sum(),
            Attribute::CritDamage => bonuses().map(|(_, _, b)| b.crit_damage).sum(),
            _ => 0.,
        }
    }

    /// 仅在实际施加控制时消耗一次免疫，普通资格查询不消耗。
    pub(super) fn block_status(&mut self, recipient: UnitId, kind: StatusKind) -> bool {
        let immune = self.status_immune(recipient, kind);
        if immune || kind != StatusKind::Control {
            return immune;
        }
        let cooldowns = &self.units[recipient].shields.control_cooldowns;
        let ready = self
            .shield_bonuses(recipient)
            .find_map(|(source, key, bonus)| {
                (bonus.control_cooldown > 0
                    && (!bonus.self_only_control || source == recipient)
                    && !cooldowns.iter().any(|&(s, k, _)| (s, k) == (source, key)))
                .then_some((source, key, bonus.control_cooldown))
            });
        let Some(cooldown) = ready else { return false };
        self.consume_immunity(recipient, cooldown);
        true
    }

    pub(super) fn shield_event(
        &mut self,
        event: BattleEvent,
        target: UnitId,
        layer: Layer,
        action: Option<EffectOrigin<'_>>,
    ) -> Result<(), String> {
        let context = EventContext {
            source: layer.source.map(Source::Unit),
            target: Some(target),
            change: EventResult::Shield {
                amount: layer.amount,
                key: layer.key,
            },
        };
        self.dispatch_event(
            event,
            Some(target.into()),
            action,
            None,
            context.for_life(self.unit_life(target)),
        )
    }

    pub(super) fn grant_shield(
        &mut self,
        action: EffectOrigin<'_>,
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
        self.for_each_effect_occurrence(actor, action, target, |state, recipient, frame| {
            let life = state.unit_life(recipient);
            if state.convert_support(recipient, action, layer.amount)? {
                state.record_outcome(
                    OutcomeKind::Shield,
                    Some((life, frame)),
                    EffectStatus::Blocked,
                    OutcomeAmounts {
                        requested: layer.amount,
                        ..Default::default()
                    },
                );
                return Ok(());
            }
            let grant =
                state.write_values(|write| write.grant_shield(recipient, layer, cap, mode))?;
            state.record_outcome(
                OutcomeKind::Shield,
                Some((life, frame)),
                EffectStatus::Applied,
                grant.amounts,
            );
            state.notify_shield_grant(action, actor, recipient, grant.gained)
        })
    }

    pub(super) fn tick_shields(&mut self, actor: UnitId) -> Result<(), String> {
        let layers = self.write_values(|write| Ok(write.tick_shields(actor)))?;
        for &expired in &layers {
            trace!(self, "shield_expired", actor, actor, None, expired.amount);
            self.shield_event(BattleEvent::ShieldExpired, actor, expired, None)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(key: Option<u32>, amount: f64, turns: u16) -> Layer {
        Layer {
            source: Some(UnitId(0)),
            key,
            amount,
            turns,
        }
    }

    #[test]
    fn stacking_reaches_the_layer_cap_without_rebuilding_it_from_the_gap() {
        for key in [None, Some(1)] {
            for before in [16.1, 16.4] {
                let mut shields = ShieldBook::default();
                shields
                    .grant(layer(key, before, 1), 100.8, ShieldMode::Stack)
                    .unwrap();
                let gain = shields
                    .grant(layer(key, 100., 2), 100.8, ShieldMode::Stack)
                    .unwrap();
                assert_eq!(shields.total(), 100.8);
                assert_eq!(gain.gained.amount, 100.8 - before);
            }
        }
    }

    #[test]
    fn tiny_stack_refreshes_duration_without_reporting_a_rounded_gain() {
        let mut shields = ShieldBook::default();
        let large = 9_007_199_254_740_992.;
        let cap = large + 4.;
        shields
            .grant(layer(Some(1), large, 1), cap, ShieldMode::Stack)
            .unwrap();
        let gain = shields
            .grant(layer(Some(1), 1., 3), cap, ShieldMode::Stack)
            .unwrap();
        assert_eq!(
            (shields.total(), gain.gained.amount, shields.layers[0].turns),
            (large, 0., 3)
        );
        let gain = shields
            .grant(layer(Some(1), 3., 1), cap, ShieldMode::Stack)
            .unwrap();
        assert_eq!(
            (shields.total(), gain.gained.amount, shields.layers[0].turns),
            (cap, 4., 3)
        );
    }

    #[test]
    fn lowered_caps_distinguish_ordinary_keyed_and_stronger_layers() {
        let mut shields = ShieldBook {
            opening: 4.,
            ..ShieldBook::default()
        };
        shields
            .grant(layer(None, 8., 2), 10., ShieldMode::Stack)
            .unwrap();
        assert_eq!(shields.total(), 10.);
        let gain = shields
            .grant(layer(None, 9., 1), 5., ShieldMode::Replace)
            .unwrap();
        assert_eq!((shields.total(), gain.gained.amount), (10., 0.));
        shields
            .grant(layer(Some(1), 8., 2), 8., ShieldMode::Replace)
            .unwrap();
        for mode in [ShieldMode::KeepStronger, ShieldMode::Stack] {
            let gain = shields.grant(layer(Some(1), 6., 1), 3., mode).unwrap();
            assert_eq!((shields.total(), gain.gained.amount), (18., 0.));
        }
        let gain = shields
            .grant(layer(Some(1), 6., 2), 3., ShieldMode::Replace)
            .unwrap();
        assert_eq!((shields.total(), gain.gained.amount), (13., 0.));
        let hit = Absorption::resolve(15., [&mut shields]);
        assert_eq!(
            (hit.absorbed, hit.remaining, shields.total()),
            (13., 2., 0.)
        );
        let amounts: Vec<_> = hit
            .broken
            .iter()
            .map(|layer| (layer.key, layer.amount))
            .collect();
        assert_eq!(amounts, [(None, 6.), (Some(1), 3.), (None, 4.)]);
    }

    #[test]
    fn each_layer_receives_the_preceding_remainder_including_opening_shield() {
        let mut team = ShieldBook::default();
        let mut personal = ShieldBook {
            opening: 100.,
            ..Default::default()
        };
        team.grant(layer(Some(1), 16.1, 0), 100., ShieldMode::Stack)
            .unwrap();
        personal
            .grant(layer(Some(2), 10., 2), 100., ShieldMode::Stack)
            .unwrap();
        let hit = Absorption::resolve(100.8, [&mut team, &mut personal]);
        assert_eq!((hit.absorbed, hit.remaining), (100.8, 0.));
        assert_eq!(personal.opening, 100. - (100.8 - 16.1 - 10.));
        let broken: Vec<_> = hit.broken.iter().map(|s| (s.key, s.amount)).collect();
        assert_eq!(broken, [(Some(1), 16.1), (Some(2), 10.)]);
    }

    #[test]
    fn failed_total_check_preserves_the_existing_layers() {
        let mut shields = ShieldBook::default();
        shields
            .grant(layer(Some(1), f64::MAX, 1), f64::MAX, ShieldMode::Replace)
            .unwrap();
        let result = shields.grant(layer(Some(2), f64::MAX, 1), f64::MAX, ShieldMode::Replace);
        assert_eq!(result.err().as_deref(), Some("nonfinite total shield"));
        assert_eq!(shields.total(), f64::MAX);
        assert!(!shields.has(UnitId(0), 2));
    }
}
