//! 事件只携带本次结算的数据，嵌套派发结束后恢复外层。
use crate::engine::*;

/// 结算后的监听读取命中时的类别，此时外层攻击或提供别名的状态可能已结束。
#[derive(Clone, Copy)]
pub(in crate::engine) struct HitType {
    pub(in crate::engine) original: AttackType,
    pub(super) regarded_as: Option<AttackType>,
    implicit_follow_up: bool,
}

impl HitType {
    pub(in crate::engine) fn matches(self, kind: AttackType) -> bool {
        self.original.matches_attack_type(self.regarded_as, kind)
    }

    pub(in crate::engine) fn is_follow_up(self) -> bool {
        self.implicit_follow_up || self.matches(AttackType::Insert)
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 查询属性和命中别名时，传统召唤轴使用当前主人。事件来源仍保留轴身份。
    pub(super) fn source_actor(&self, source: Source) -> Option<UnitId> {
        match source {
            Source::Unit(i) => Some(i),
            Source::Axis(i) => match self.axes[i].kind {
                AxisKind::Normal(unit) | AxisKind::Summon { owner: unit, .. } => Some(unit),
                _ => None,
            },
        }
    }

    pub(in crate::engine) fn classify_hit(&self, source: Source, original: AttackType) -> HitType {
        let actor = self.source_actor(source);
        HitType {
            original,
            regarded_as: actor.and_then(|i| self.regarded_hit_attack_type(i, original)),
            // 持续伤害在命中前仍可能处在追击动作中，只有默认直接命中继承动作类别。
            implicit_follow_up: original == AttackType::Direct
                && actor.is_some_and(|i| self.implicit_follow_up(i)),
        }
    }
}

#[derive(Clone, Copy)]
pub(in crate::engine) struct DamageReport {
    pub tag: Option<u32>,
    pub attack: Option<state::AttackSnapshot>,
    pub amount: f64,
    pub target_total: f64,
    pub joint: bool,
    pub absorbed: f64,
    pub hp_loss: f64,
    pub critical: bool,
    pub lucky: bool,
    pub lethal: bool,
    pub additional: bool,
    pub shared: bool,
    /// 供伤后监听者识别灼烧，包括多种状态共用的持续伤害。
    pub burn: bool,
    pub break_damage: bool,
    pub counts_as_hit: bool,
    pub dot_element: Option<Element>,
    pub attack_type: Option<HitType>,
}

/// 同一事件只携带本次结算对应的结果。
#[derive(Clone, Copy, Default)]
pub(in crate::engine) enum EventResult {
    #[default]
    None,
    Effect(EffectKind),
    /// 召唤物技能以主人派发单位通知，另保留这次施放的具名轴供身份查询。
    SummonSkill {
        axis: usize,
    },
    Attack(state::AttackSnapshot),
    Received(Option<state::AttackSnapshot>, f64),
    PendingDamage {
        tag: Option<u32>,
        snapshot: Option<state::AttackSnapshot>,
        kind: Option<HitType>,
        additional: bool,
    },
    Damage(DamageReport),
    AppliedModifier {
        key: ModifierId,
        defense_down: bool,
    },
    ModifierWrite {
        key: ModifierId,
        before: Option<u32>,
        after: u32,
    },
    RejectedModifier(ModifierId),
    RemovedModifier(ModifierId),
    Resource {
        amount: f64,
        side: usize,
        energy: Option<resources::EnergyChange>,
    },
    Punchlines {
        amount: f64,
        total: f64,
    },
    DynamicValue {
        before: f64,
        after: f64,
    },
    Elapsed(f64),
    Shield {
        amount: f64,
        key: Option<u32>,
    },
    DirectLoss(f64),
    /// 本次生命变化从零恢复到正值。具体治疗量由治疗事件携带。
    RecoveredFromZero,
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
    pub target: Option<UnitId>,
    pub change: EventResult,
}

impl EventContext {
    /// 仅当前召唤技能通知附带施放轴。嵌套的资源、伤害通知沿用自己的来源。
    pub(super) fn summon_skill_axis(&self) -> Option<usize> {
        match self.change {
            EventResult::SummonSkill { axis } => Some(axis),
            _ => None,
        }
    }

    pub(super) fn modifier_write(
        target: UnitId,
        mark: crate::modifiers::ActiveModifier,
        before: Option<u32>,
    ) -> Self {
        Self::for_unit(
            mark.source,
            target,
            EventResult::ModifierWrite {
                key: mark.id,
                before,
                after: mark.stacks,
            },
        )
    }

    pub(in crate::engine) fn for_unit(
        source: impl Into<Source>,
        target: UnitId,
        change: EventResult,
    ) -> Self {
        Self {
            source: Some(source.into()),
            target: Some(target),
            change,
        }
    }

    pub(in crate::engine) fn damage(&self) -> Option<DamageReport> {
        match self.change {
            EventResult::Damage(d) => Some(d),
            _ => None,
        }
    }

    pub(in crate::engine) fn attack_snapshot(&self) -> Option<state::AttackSnapshot> {
        match self.change {
            EventResult::Attack(snapshot) => Some(snapshot),
            EventResult::Received(snapshot, _) => snapshot,
            EventResult::PendingDamage { snapshot, .. } => snapshot,
            EventResult::Damage(report) => report.attack,
            _ => None,
        }
    }

    fn attack(&self) -> Result<state::AttackSnapshot, String> {
        self.attack_snapshot()
            .ok_or_else(|| "event value requires attack context".into())
    }

    pub(in crate::engine) fn value(
        &self,
        field: EventValue,
        live: Option<&state::AttackSnapshot>,
    ) -> Result<f64, String> {
        use EventValue::*;
        let energy = || match self.change {
            EventResult::Resource {
                energy: Some(change),
                ..
            } => Ok(change),
            _ => Err("requested energy requires an energy event"),
        };
        match (field, self.change) {
            (AttackId, _) => Ok(self.attack()?.id as f64),
            (SegmentIndex, _) => Ok(f64::from(self.attack()?.segment_index)),
            (HitIndex, _) => Ok(f64::from(self.attack()?.hit_index)),
            (TargetAttackDamage, EventResult::Received(_, amount)) => Ok(amount),
            (TargetAttackDamage, EventResult::Damage(report)) => Ok(report.target_total),
            (TargetAttackDamage, _) => {
                Err("target attack damage requires damage or unit_attacked".into())
            }
            (AttackDamage, _) => {
                let snapshot = self.attack()?;
                Ok(live
                    .filter(|a| a.id == snapshot.id)
                    .unwrap_or(&snapshot)
                    .damage_total)
            }
            (TargetCount, _) => Ok(self.attack()?.target_count as f64),
            (ToughnessLoss, _) => Ok(self.attack()?.toughness_loss),
            (
                ResourceAmount,
                EventResult::Resource { amount, .. } | EventResult::Punchlines { amount, .. },
            ) => Ok(amount),
            (PunchlineTotal, EventResult::Punchlines { total, .. }) => Ok(total),
            (PunchlineTotal, _) => Err("event value requires punchline gain".into()),
            (ResourceAmount, _) => Err("event value requires resource change".into()),
            (ModifierStacksBefore, EventResult::ModifierWrite { before, .. }) => {
                Ok(f64::from(before.unwrap_or(0)))
            }
            (ModifierStacksAfter, EventResult::ModifierWrite { after, .. }) => Ok(f64::from(after)),
            (ModifierStacksBefore | ModifierStacksAfter, _) => {
                Err("event value requires modifier write".into())
            }
            (DynamicValueBefore, EventResult::DynamicValue { before, .. }) => Ok(before),
            (DynamicValueAfter, EventResult::DynamicValue { after, .. }) => Ok(after),
            (DynamicValueDelta, EventResult::DynamicValue { before, after }) => Ok(after - before),
            (DynamicValueBefore | DynamicValueAfter | DynamicValueDelta, _) => {
                Err("event value requires dynamic value change".into())
            }
            (RequestedEnergy, _) => Ok(energy()?.requested),
            (EnergyDelta, _) => Ok(energy()?.actual),
            (EnergyOverflowAmount, _) => Ok(energy()?.overflow),
            (ElapsedAv, EventResult::Elapsed(delta)) => Ok(delta),
            (ElapsedAv, _) => Err("event value requires time advance".into()),
            (ShieldAmount, EventResult::Shield { amount, .. }) => Ok(amount),
            (ShieldAmount, _) => Err("event value requires shield".into()),
            (HpLoss, EventResult::DirectLoss(loss)) => Ok(loss),
            (HpLoss | HpConsumed, EventResult::Consumption { actual, .. }) => Ok(actual),
            (RequestedHpCost, EventResult::Consumption { requested, .. }) => Ok(requested),
            (Healing, EventResult::Healing { raw, .. }) => Ok(raw),
            (EffectiveHealing, EventResult::Healing { actual, .. }) => Ok(actual),
            (Overhealing, EventResult::Healing { raw, actual }) => Ok(raw - actual),
            (Damage, EventResult::Damage(d)) => Ok(d.amount),
            (ShieldAbsorbed, EventResult::Damage(d)) => Ok(d.absorbed),
            (HpLoss, EventResult::Damage(d)) => Ok(d.hp_loss),
            (EffectiveDamage, EventResult::Damage(d)) => Ok(d.absorbed + d.hp_loss),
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

    pub(in crate::engine) fn damage_tag(&self) -> Option<u32> {
        match self.change {
            EventResult::PendingDamage { tag, .. } => tag,
            _ => self.damage().and_then(|d| d.tag),
        }
    }

    pub(in crate::engine) fn hit_type(&self) -> Option<HitType> {
        match self.change {
            EventResult::PendingDamage { kind, .. } => kind,
            _ => self.damage().and_then(|d| d.attack_type),
        }
    }

    pub(in crate::engine) fn matches(&self, actor: UnitId, flag: EventFlag) -> bool {
        if let EventResult::PendingDamage {
            kind, additional, ..
        } = self.change
        {
            match flag {
                EventFlag::BreakDamage => return kind.is_none(),
                EventFlag::AdditionalDamage => return additional,
                _ => {}
            }
        }
        match flag {
            EventFlag::SourceIsSelf => self.source.and_then(Source::unit) == Some(actor),
            EventFlag::TargetIsSelf => self.target == Some(actor),
            EventFlag::EnergyTag(tag) => matches!(self.change,
                EventResult::Resource { energy: Some(change), .. } if change.tag == Some(tag)
            ),
            EventFlag::RecoveredFromZero => matches!(self.change, EventResult::RecoveredFromZero),
            EventFlag::DefenseDownApplied => {
                matches!(
                    self.change,
                    EventResult::AppliedModifier {
                        defense_down: true,
                        ..
                    }
                )
            }
            EventFlag::HpConsumption => matches!(self.change, EventResult::Consumption { .. }),
            EventFlag::Critical => self.damage().is_some_and(|d| d.critical),
            EventFlag::LuckyHit => self.damage().is_some_and(|d| d.lucky),
            EventFlag::AdditionalDamage => self.damage().is_some_and(|d| d.additional),
            EventFlag::JointAttack => self.damage().is_some_and(|d| d.joint),
            EventFlag::BreakDamage => self.damage().is_some_and(|d| d.break_damage),
            EventFlag::BurnDamage => self
                .damage()
                .is_some_and(|d| d.burn || d.dot_element == Some(Element::Fire)),
            EventFlag::SharedDamage => self.damage().is_some_and(|d| d.shared),
            EventFlag::Lethal => self.damage().is_some_and(|d| d.lethal),
        }
    }
}

#[derive(Clone, Default)]
pub(in crate::engine) struct EventLimits {
    action: Vec<(Source, u32, u32)>,
    turn: Vec<(Source, u32, u32)>,
    until_end: Vec<(Source, u32, u32)>,
    owner_turn: Vec<(Source, u32, u32)>,
    in_action: bool,
    in_turn: bool,
}

impl EventLimits {
    pub(super) fn boundary(&mut self, event: BattleEvent, subject: Option<Source>) {
        match event {
            BattleEvent::ActionStart => {
                self.action.clear();
                self.in_action = true;
            }
            BattleEvent::ActionEnd => self.in_action = false,
            BattleEvent::TurnStart => {
                self.owner_turn
                    .retain(|(owner, _, _)| Some(*owner) != subject);
                self.turn.clear();
                self.in_turn = true;
            }
            BattleEvent::TurnEnd => {
                self.in_turn = false;
                self.until_end.clear();
            }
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
            LimitScope::UntilTurnEnd => &mut self.until_end,
            LimitScope::OwnerTurn => &mut self.owner_turn,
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
