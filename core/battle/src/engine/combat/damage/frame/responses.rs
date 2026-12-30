//! 首次响应、攻击组收尾和独立轴的命中入口。派发事件时只借用预留，允许结算重入。
use super::*;

impl Attacks {
    /// 组内首次响应前冻结盾层。重入同一条生命时保留原来的快照。
    pub(in crate::engine) fn begin_group_response(
        &mut self,
        life: UnitLife,
        shields: impl Iterator<Item = (UnitId, u32)>,
    ) -> bool {
        let target = self.active_mut().group.target(life);
        if target.responded {
            return false;
        }
        target.responded = true;
        target.shields.extend(shields);
        true
    }
}

/// 只有受击入口会创建预留。首次响应在派发之前登记，重入时可区分尚未派发的响应。
impl<F: DamageFormula> State<'_, F> {
    pub(in crate::engine) fn reserve_attack_hit(
        &mut self,
        roles: DamageSource,
        victim: UnitId,
        action: EffectOrigin<'_>,
        guard: Option<UnitId>,
        batch: &mut DamageBatch,
    ) -> Result<Option<PendingHit>, String> {
        if !self.attack_source_current()
            || !roles.available(self)
            || !self.can_resume_effects(roles.actor())
        {
            return Ok(None);
        }
        let actor = roles.actor();
        let unit = self
            .attack
            .unit
            .ok_or("direct hit requires an active attack")?;
        self.reserve_direct(
            AttackKey::Unit(actor, unit.snapshot.id),
            HitSource::effect(roles),
            victim,
            action,
            guard,
            batch,
        )
    }

    fn reserve_direct(
        &mut self,
        attack: AttackKey,
        binding: HitSource,
        victim: UnitId,
        action: EffectOrigin<'_>,
        guard: Option<UnitId>,
        batch: &mut DamageBatch,
    ) -> Result<Option<PendingHit>, String> {
        let source = binding.event();
        let mut pending = PendingHit {
            attack,
            group: self.attack.group.number,
            source: binding,
            life: self.unit_life(victim),
        };
        if !pending.belongs_to(&self.attack) {
            return Err("direct hit does not belong to the current attack".into());
        }
        if pending.actor() != Some(victim) {
            if !self.enter_hit_group(&mut pending, action, batch)? {
                return Ok(None);
            }
            for event in [
                BattleEvent::BeforeFirstHit,
                BattleEvent::BeforeBeingAttacked,
            ] {
                let personal = event == BattleEvent::BeforeBeingAttacked;
                if !self.listeners.observes(event)
                    || !personal
                        && pending
                            .actor()
                            .is_some_and(|i| self.units[i].ally == self.units[victim].ally)
                    || !self.attack.active_mut().claim_response(&pending, event)
                {
                    continue;
                }
                let subject = if personal {
                    trace!(
                        self,
                        "before_being_attacked",
                        source,
                        victim,
                        action.label()
                    );
                    victim.into()
                } else {
                    source
                };
                if !self.dispatch_before_hit(&pending, event, subject, action, batch)? {
                    return Ok(None);
                }
            }
        }
        if guard == Some(victim) && !self.attack.guard_offered() {
            self.attack.active_mut().guard = FrontGuard::Offered(victim);
            if !self.dispatch_before_hit(
                &pending,
                BattleEvent::BeforeFrontCharacterDamage,
                victim.into(),
                action,
                batch,
            )? {
                return Ok(None);
            }
        }
        Ok(Some(pending))
    }

    /// 显式收尾可能发生在分摊或付款内。未扣血的原命中进入当前组，整次首次响应继续沿用。
    fn enter_hit_group(
        &mut self,
        pending: &mut PendingHit,
        action: EffectOrigin<'_>,
        batch: &mut DamageBatch,
    ) -> Result<bool, String> {
        pending.group = self.attack.group.number;
        let victim = pending.life.id();
        if !self.attack.track_groups || pending.actor() == Some(victim) {
            return Ok(true);
        }
        if !self.begin_group_response(pending.life) {
            return Ok(true);
        }
        let unit = &self.units[victim];
        if self.listeners.observes(BattleEvent::BeforeGroupHit)
            && pending
                .actor()
                .is_some_and(|i| self.units[i].ally != unit.ally)
        {
            return self.dispatch_before_hit(
                pending,
                BattleEvent::BeforeGroupHit,
                pending.source(),
                action,
                batch,
            );
        }
        Ok(true)
    }

    fn dispatch_before_hit(
        &mut self,
        pending: &PendingHit,
        event: BattleEvent,
        subject: Source,
        action: EffectOrigin<'_>,
        batch: &mut DamageBatch,
    ) -> Result<bool, String> {
        let guard = event == BattleEvent::BeforeFrontCharacterDamage;
        let source = if guard {
            pending.actor().map_or(pending.source(), Source::Unit)
        } else {
            pending.source()
        };
        let change = self
            .attack
            .preview(batch, None)
            .map_or(EventResult::None, |(snapshot, _)| {
                EventResult::Attack(snapshot)
            });
        let context = EventContext::for_unit(source, pending.life.id(), change)
            .for_hit(pending.binding(), pending.life);
        self.dispatch_event(
            event,
            Some(subject),
            Some(action),
            guard.then_some(Reaction::Guard),
            context,
        )?;
        self.recheck_damage_batch(batch);
        Ok(self.attack_source_current()
            && pending.life.can_receive_hit(self)
            && pending.belongs_to(&self.attack)
            && pending.binding().retains_roles(self)
            && pending
                .actor()
                .is_none_or(|actor| self.can_resume_effects(actor)))
    }

    /// 预留跨过显式收尾时，复查原生命并续接当前组。已结算的份额留在各自结算时的组内。
    pub(in crate::engine::combat::damage) fn resume_hit_group(
        &mut self,
        pending: &mut PendingHit,
        action: EffectOrigin<'_>,
    ) -> Result<bool, String> {
        if !pending.belongs_to(&self.attack) || !pending.life.in_segment(self) {
            return Ok(false);
        }
        while pending.group != self.attack.group.number {
            if !self.enter_hit_group(pending, action, &mut DamageBatch::default())? {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// 关闭原组前先冻结正式受击名单。所有受击响应共用原命中顺序，依次复查存活。
    pub(super) fn finish_received_attacks(
        &mut self,
        action: EffectOrigin<'_>,
    ) -> Result<(), String> {
        let source = match self.attack.axis {
            Some(axis) => Source::Axis(axis),
            None => self
                .attack
                .identity()
                .ok_or("missing attack for group finish")?
                .source(),
        };
        self.attack.active_mut().group.primary = None;
        let receipts = self.attack.receipts();
        if self.observes_received_attack() {
            for receipt in &receipts {
                if self.units[receipt.victim].alive() {
                    self.dispatch_received_attack(source, action, receipt)?;
                }
            }
        }
        if let Some(actor) = self.attack.owner {
            self.dispatch_front_attacks(actor, action, &receipts)?;
        }
        self.attack.active_mut().next_group();
        Ok(())
    }

    /// 独立轴使用相同的组内受击边界。保留原有无单位攻击编号的结束标记。
    pub(in crate::engine) fn with_axis_attack(
        &mut self,
        axis: usize,
        action: EffectOrigin<'_>,
        run: impl FnOnce(&mut Self, Source) -> Result<(), String>,
    ) -> Result<(), String> {
        let frame = AttackFrame {
            axis: Some(axis),
            depth: self.event_depth,
            ..AttackFrame::new(self.attack.track_groups)
        };
        self.with_attack_frame(frame, |state| {
            let source = Source::Axis(axis);
            run(state, source)?;
            state.dispatch_attack_marker(source, action)?;
            state.finish_received_attacks(action)
        })
    }

    /// 独立轴的直接命中在响应后取值。派生真伤仍用独立扣血入口。
    pub(in crate::engine) fn axis_direct_hit(
        &mut self,
        victim: UnitId,
        action: EffectOrigin<'_>,
        damage: impl FnOnce(&mut Self) -> Result<f64, String>,
    ) -> Result<(), String> {
        let axis = self.attack.axis.ok_or("missing independent attack axis")?;
        if let Some(pending) = self.reserve_direct(
            AttackKey::Axis(axis),
            HitSource::axis(axis),
            victim,
            action,
            None,
            &mut DamageBatch::default(),
        )? {
            let amount = damage(self)?;
            self.resolve_direct_hit(pending, Target::AllEnemies, action, amount)?;
        }
        Ok(())
    }
}
