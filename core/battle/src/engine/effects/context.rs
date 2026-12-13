//! 事件只携带本次结算的数据，嵌套派发结束后恢复外层。
use crate::engine::*;

#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageReport {
    pub amount: f64,
    pub absorbed: f64,
    pub hp_loss: f64,
    pub critical: bool,
    pub lucky: bool,
    pub lethal: bool,
    pub attack_type: Option<(AttackType, Option<AttackType>)>,
}

/// 单次事件只有一种生命结算来源，防止把耗血当作伤害。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) enum HpChange {
    #[default]
    None,
    Damage(DamageReport),
    DirectLoss(f64),
    Consumption {
        requested: f64,
        actual: f64,
    },
    Healing {
        raw: f64,
        actual: f64,
    },
}

#[derive(Clone, Copy, Default)]
pub(in crate::engine) struct EventContext {
    pub source: Option<Source>,
    pub target: Option<usize>,
    pub change: HpChange,
}

impl EventContext {
    pub(in crate::engine) fn damage(&self) -> Option<DamageReport> {
        match self.change {
            HpChange::Damage(d) => Some(d),
            _ => None,
        }
    }

    pub(in crate::engine) fn value(&self, field: EventValue) -> Result<f64, String> {
        use EventValue::*;
        match (field, self.change) {
            (HpLoss, HpChange::DirectLoss(loss)) => Ok(loss),
            (HpLoss | HpConsumed, HpChange::Consumption { actual, .. }) => Ok(actual),
            (RequestedHpCost, HpChange::Consumption { requested, .. }) => Ok(requested),
            (Healing, HpChange::Healing { raw, .. }) => Ok(raw),
            (EffectiveHealing, HpChange::Healing { actual, .. }) => Ok(actual),
            (Overhealing, HpChange::Healing { raw, actual }) => Ok(raw - actual),
            (Damage, HpChange::Damage(d)) => Ok(d.amount),
            (ShieldAbsorbed, HpChange::Damage(d)) => Ok(d.absorbed),
            (HpLoss, HpChange::Damage(d)) => Ok(d.hp_loss),
            (EffectiveDamage, HpChange::Damage(d)) => Ok(d.absorbed + d.hp_loss),
            (Damage | ShieldAbsorbed | EffectiveDamage, _) => {
                Err("event value requires damage context".into())
            }
            (HpLoss, _) => Err("event HP loss requires damage context or direct HP loss".into()),
            (RequestedHpCost | HpConsumed, _) => Err("event value requires HP consumption".into()),
            (Healing | EffectiveHealing | Overhealing, _) => {
                Err("event value requires healing".into())
            }
        }
    }

    pub(in crate::engine) fn matches(&self, actor: usize, flag: EventFlag) -> bool {
        match flag {
            EventFlag::SourceIsSelf => self.source.and_then(Source::unit) == Some(actor),
            EventFlag::TargetIsSelf => self.target == Some(actor),
            EventFlag::HpConsumption => matches!(self.change, HpChange::Consumption { .. }),
            EventFlag::Critical => self.damage().is_some_and(|d| d.critical),
            EventFlag::LuckyHit => self.damage().is_some_and(|d| d.lucky),
            EventFlag::Lethal => self.damage().is_some_and(|d| d.lethal),
        }
    }
}

#[derive(Default)]
pub(in crate::engine) struct EventLimits {
    action: Vec<(Source, u32, u32)>,
    turn: Vec<(Source, u32, u32)>,
    in_action: bool,
    in_turn: bool,
}

impl EventLimits {
    pub(super) fn boundary(&mut self, event: BattleEvent) {
        match event {
            BattleEvent::ActionStart => {
                self.action.clear();
                self.in_action = true;
            }
            BattleEvent::ActionEnd => self.in_action = false,
            BattleEvent::TurnStart => {
                self.turn.clear();
                self.in_turn = true;
            }
            BattleEvent::TurnEnd => self.in_turn = false,
            _ => {}
        }
    }

    pub(super) fn consume(
        &mut self,
        scope: LimitScope,
        owner: Source,
        key: u32,
        max: u32,
    ) -> Result<bool, String> {
        if max == 0 {
            return Err("limited effect requires positive max_uses".into());
        }
        let counts = match scope {
            LimitScope::Action if self.in_action => &mut self.action,
            LimitScope::NaturalTurn if self.in_turn => &mut self.turn,
            _ => return Ok(false),
        };
        if let Some((_, _, used)) = counts
            .iter_mut()
            .find(|(unit, id, _)| *unit == owner && *id == key)
        {
            if *used >= max {
                return Ok(false);
            }
            *used += 1;
        } else {
            counts.push((owner, key, 1));
        }
        Ok(true)
    }
}
