//! 独立行动轴连续施放已登记的欢愉技。按一次轴行动计入场景预算，
//! 每名施放者有独立动作。战场切换后从下一人续放，普通插队等整次时刻收尾。
use crate::engine::*;
use crate::model::moment;

mod guard;
mod turn;
pub(super) use turn::TurnCredit;

/// 单独欢愉技在动作边界执行。联动压轴携带前一动作的伤害快照，可跨波延续。
#[derive(Clone, Copy)]
pub(super) struct RequestedElation {
    actor: UnitId,
    points: f64,
    multiplier: f64,
    damage: f64,
    finale: Option<(UnitId, f64)>,
    pub(super) split: Option<(f64, f64)>,
}

/// 已施放者保留在独立轴的 performers。暂停期间战场事件不计入压轴伤害。
#[derive(Clone)]
pub(super) struct PausedMoment {
    axis: usize,
    next: usize,
    damage: f64,
    extra: Option<f64>,
    /// 转阶段或清场后先更新战场，纯登记沿用当前在场单位。
    pub(super) field_update: bool,
    pub(super) registration_pending: bool,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn spawn_moment(&mut self) -> Result<(), String> {
        if let Some(config) = &self.input.mechanics.aha_moment {
            config.validate(self.input, true)?;
            let mut speed = config.speed;
            let star = self.input.mechanics.finale.as_ref().map(|s| s.owner);
            for owner in config.performers.iter().map(|p| p.owner).chain(star) {
                speed = finite(
                    speed + self.elation_rules(owner).aha_speed_bonus,
                    "moment speed",
                )?;
                self.gain_banger(owner, moment::OPENING_BANGER)?;
            }
            self.independents.moment_speed = speed;
            let (id, _) = self.register_independent(MOMENT_AXIS, speed, IndependentAction::Moment);
            self.listeners
                .register(listeners::Subscription::Damage(id, |state, id, hit| {
                    state.record_moment_damage(id, hit)
                }));
            self.listeners.register(listeners::Subscription::TurnClock(
                id,
                |state, id, actor| state.tick_bangers(id, actor),
            ));
            self.seed_punchlines(config)?;
            // 万相和结界挂在来源身上，队友也要跟随来源状态刷新速度。
            for (_, unit) in self.input.participants() {
                if self.tracks_elation_speed(unit.id) {
                    self.prepare_speed(unit.id, false)?;
                }
            }
        } else if self.input.mechanics.finale.is_some()
            || !self.input.mechanics.elation_skills.is_empty()
            || !self.input.mechanics.banger_guards.is_empty()
        {
            return Err("missing moment for elation skills".into());
        }
        Ok(())
    }

    // 4.7 StageAbility_Elation 的 OnEnterBattle 和 OnListenElationTimeEnd。
    fn seed_punchlines(&mut self, config: &AhaMoment) -> Result<(), String> {
        let star = self.input.mechanics.finale.as_ref().map(|s| s.owner);
        let mut count = 0;
        for owner in config.performers.iter().map(|p| p.owner).chain(star) {
            if self.units[owner.index()].alive() {
                count += 1;
            }
        }
        if count != 0 {
            self.gain_punchlines(None, MOMENT_AXIS.into(), f64::from(count))?;
        }
        Ok(())
    }

    pub(in crate::engine) fn act_moment(&mut self, axis: usize) -> Result<(), String> {
        self.perform_moment(axis, None)
    }

    pub(super) fn act_extra_moment(&mut self) -> Result<(), String> {
        let axis = self
            .axes
            .iter()
            .position(|a| matches!(&a.id, EventId::Axis(name) if name == MOMENT_AXIS))
            .ok_or("missing moment axis")?;
        let points = self
            .independents
            .extra_moments
            .pop_front()
            .ok_or("missing extra moment")?;
        self.perform_moment(axis, Some(points))
    }

    fn perform_moment(&mut self, axis: usize, extra: Option<f64>) -> Result<(), String> {
        self.record_resolution(None, "aha_moment")?;
        self.actions += 1;
        trace!(
            self,
            "aha_moment_start",
            Source::Axis(axis),
            None,
            None,
            Some(extra.unwrap_or_else(|| self.punchlines())),
            None
        );
        self.play_moment(axis, extra, 0, 0.)
    }

    /// 续放沿用原来的轴行动。已消耗的动作预算、开场通知和笑点覆盖值均不重置。
    pub(super) fn resume_moment(&mut self, paused: PausedMoment) -> Result<(), String> {
        if paused.field_update {
            trace!(
                self,
                "aha_moment_resume",
                Source::Axis(paused.axis),
                None,
                None,
                Some(paused.next as f64),
                None
            );
        }
        self.play_moment(paused.axis, paused.extra, paused.next, paused.damage)
    }

    fn play_moment(
        &mut self,
        axis: usize,
        extra: Option<f64>,
        next: usize,
        damage: f64,
    ) -> Result<(), String> {
        let config = self
            .input
            .mechanics
            .aha_moment
            .as_ref()
            .ok_or("missing moment configuration")?;
        self.independents.moment_damage = Some(damage);
        self.independents.extra_points = extra;
        let star = self.input.mechanics.finale.as_ref();
        let mut step = MomentStep {
            state: self,
            cast: false,
        };
        let result = moment::perform(&mut step, config, star, next);
        let cast = step.cast;
        let total = self
            .independents
            .moment_damage
            .take()
            .ok_or("missing moment damage")?;
        self.independents.extra_points = None;
        if let Some(next) = result? {
            let field_update = self.moment_needs_field_update();
            self.independents.paused_moment = Some(PausedMoment {
                axis,
                next,
                damage: total,
                extra,
                field_update,
                registration_pending: cast,
            });
            if field_update {
                trace!(
                    self,
                    "aha_moment_pause",
                    Source::Axis(axis),
                    None,
                    None,
                    Some(next as f64),
                    None
                );
            }
            return Ok(());
        }
        self.settle_enemy_phases()?;
        if extra.is_none() {
            self.axes[axis].speed = self.independents.moment_speed;
        }
        // 额外时刻按指定点数发好活，保留原余额和期间获得的笑点。
        let consumed = extra.unwrap_or_else(|| self.take_punchlines());
        // 只给实际施放者发放。最后一人结束前，前面参演者仍持有原来的点数。
        for i in 0..self.independents.performers.len() {
            self.gain_banger(self.independents.performers[i], consumed)?;
        }
        self.independents.performers.clear();
        for index in 0..self.listeners.performers.after.len() {
            let (owner, energy) = self.listeners.performers.after[index];
            if self.units[owner.index()].alive() {
                self.change_energy(
                    owner,
                    owner,
                    MOMENT_AXIS.into(),
                    energy,
                    resources::ResourceOrigin::RegularEffect,
                )?;
            }
        }
        // 额外时刻保留奖励标记和原有余额。常规时刻先重置标记，再按本次消耗返还。
        if let Some(star) = self
            .input
            .mechanics
            .finale
            .as_ref()
            .filter(|_| extra.is_none())
        {
            let owner = star.owner;
            if let Some(reward) = &star.reward {
                if self.units[owner.index()]
                    .dynamic_values
                    .get(&reward.used_key)
                    .is_some()
                {
                    self.write_dynamic_value(owner, owner, &reward.used_key, 0.)?;
                }
            }
            if let Some(refund) = star
                .promotion
                .as_ref()
                .and_then(|p| p.refund_step)
                .filter(|_| self.elation_promoted(owner))
                .map(|step| (consumed / step).floor())
                .filter(|&n| n > 0.)
            {
                trace!(
                    self,
                    "punchline_refund",
                    owner,
                    None,
                    Some(MOMENT_AXIS),
                    Some(refund),
                    None
                );
                self.gain_punchlines(None, MOMENT_AXIS.into(), refund)?;
            }
        }
        self.seed_punchlines(config)?;
        if self.listeners.observes(BattleEvent::AhaMomentEnd) {
            self.dispatch(BattleEvent::AhaMomentEnd, None, Some(MOMENT_AXIS.into()))?;
        }
        trace!(
            self,
            "aha_moment_end",
            Source::Axis(axis),
            None,
            None,
            Some(total),
            None
        );
        if extra.is_none() {
            self.reset_independent_axis(axis);
        }
        Ok(())
    }

    pub(in crate::engine) fn gain_punchlines(
        &mut self,
        provider: Option<UnitId>,
        action: crate::engine::EffectOrigin<'_>,
        amount: f64,
    ) -> Result<(), String> {
        self.credit_punchlines(provider, action, amount, None)
    }

    fn credit_punchlines(
        &mut self,
        provider: Option<UnitId>,
        action: EffectOrigin<'_>,
        amount: f64,
        retention: Option<f64>,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. {
            return Err("invalid punchline gain".into());
        }
        if amount == 0. {
            return Ok(());
        }
        let total = finite(self.punchlines() + amount, "punchlines")?;
        if let Some(ratio) = retention {
            let Some(credit) = self.current_credit() else {
                return Ok(());
            };
            credit.punchlines.grant(amount, ratio);
        } else {
            self.independents.punchlines += amount;
        }
        self.unit_event(Some(action), super::performers::Punchlines(amount), None)?;
        if self.listeners.observes(BattleEvent::PunchlinesGained) {
            self.dispatch_event(
                BattleEvent::PunchlinesGained,
                None,
                Some(action),
                None,
                EventContext {
                    source: provider.map(Source::Unit),
                    target: None,
                    change: EventResult::Punchlines { amount, total },
                },
            )?;
        }
        if let Some(config) = self.input.mechanics.finale.as_ref() {
            let owner = config.owner;
            trace!(
                self,
                "punchlines",
                owner,
                None,
                Some(action.label()),
                Some(total),
                None
            );
            let unit = &mut self.units[owner.index()];
            if let Some(reward) = config.reward.as_ref().filter(|rule| {
                amount > 0.
                    && total >= rule.threshold
                    && unit.alive()
                    && !unit
                        .dynamic_values
                        .get(&rule.used_key)
                        .is_some_and(|&v| v != 0.)
            }) {
                self.write_dynamic_value(owner, owner, &reward.used_key, 1.)?;
                self.apply_effects(owner, action, &reward.effects)?;
            }
            return Ok(());
        }
        #[cfg(feature = "diagnostics")]
        if let Some(axis) = self
            .axes
            .iter()
            .position(|a| matches!(&a.id, EventId::Axis(name) if name == MOMENT_AXIS))
        {
            self.emit(
                "punchlines",
                Source::Axis(axis),
                None,
                Some(action.label()),
                Some(total),
                None,
            );
        }
        Ok(())
    }

    /// 每次选取欢愉技或返还笑点前检查压轴持有者的状态和参演名单。
    pub(in crate::engine) fn elation_promoted(&self, actor: UnitId) -> bool {
        let m = &self.input.mechanics;
        let (Some(star), Some(moment), Some(unit)) = (
            m.finale.as_ref(),
            &m.aha_moment,
            self.input.allies.get(actor.index()),
        ) else {
            return false;
        };
        star.promotion.as_ref().is_some_and(|rule| {
            (rule.include_back || m.ally_row(actor.index()) == BattleRow::Front)
                && (unit.id == star.owner || moment.performers.iter().any(|p| p.owner == unit.id))
                && self.modifier_index.promotion.is_some_and(|id| {
                    self.units[star.owner.index()].alive()
                        && self.units[star.owner.index()].modifiers.contains(id)
                })
        })
    }

    /// 指定动作的自动施放和代行伤害均以当前存活的标记持有者为准。
    pub(in crate::engine) fn designated_ally(&self) -> Option<UnitId> {
        let id = self.modifier_index.designation?;
        self.living_allies()
            .find(|&i| self.units[i.index()].modifiers.contains(id))
    }

    /// 返回当前代行者、伤害属性和要额外计入的攻击类别。
    pub(in crate::engine) fn emanator_hit(
        &self,
    ) -> Result<Option<(UnitId, Element, AttackType)>, String> {
        let Some(rule) = self
            .input
            .mechanics
            .finale
            .as_ref()
            .and_then(|s| s.designation.as_ref())
        else {
            return Ok(None);
        };
        let Some(source) = self.designated_ally() else {
            return Ok(None);
        };
        let element = rule
            .elements
            .get(&self.units[source.index()].spec.rule_id)
            .copied()
            .ok_or("missing emanator element")?;
        Ok(Some((source, element, rule.attack_alias)))
    }

    /// 逐次检查来源存活，结界消失或来源退场时立即反映到下一次命中。
    fn living_support<'s>(
        &'s self,
        entries: &'s [(UnitId, f64)],
    ) -> impl Iterator<Item = f64> + 's {
        entries
            .iter()
            .filter_map(|&(owner, value)| self.units[owner.index()].alive().then_some(value))
    }
    /// 每次命中单独读取，保留视为追加攻击取得的暴伤。
    pub(super) fn elation_hit_stats(&self, attacker: &mut Stats) {
        attacker.damage_bonus = 0.;
        for value in self.living_support(&self.listeners.performers.defense) {
            attacker.defense_ignore += value;
        }
    }

    /// 额外时刻中只修正施放者欢愉技的直接伤害。
    pub(super) fn extra_moment_multiplier(
        &self,
        actor: UnitId,
        sequence: combat::DamageSequence,
    ) -> f64 {
        if let Some(cast) = self
            .independents
            .active_elation
            .filter(|c| c.actor == actor && matches!(sequence, combat::DamageSequence::Attack(_)))
        {
            return cast.multiplier;
        }
        if self.independents.extra_points.is_none()
            || self.action_caster() != Some(actor)
            || !self
                .current_action
                .is_some_and(|a| a.kind == ActionKind::Elation)
            || !matches!(sequence, combat::DamageSequence::Attack(_))
        {
            return 1.;
        }
        self.living_support(&self.listeners.performers.multiplier)
            .product()
    }

    pub(super) fn tracks_elation_speed(&self, actor: UnitId) -> bool {
        let mechanics = &self.input.mechanics;
        let unit = &self.units[actor.index()];
        // 按安装时的星魂登记，结界到期或来源退场时仍需撤销速度加成。
        let team_speed = self.listeners.performers.team_speed;
        unit.ally
            && ((team_speed && (unit.on_row(BattleRow::Front) || unit.on_row(BattleRow::Back)))
                || (mechanics.finale.is_some()
                    && !mechanics.elation_skills.is_empty()
                    && unit.on_row(BattleRow::Front)))
    }

    fn elation_rules(&self, actor: UnitId) -> ElationSkillRules {
        self.input
            .mechanics
            .elation_skills
            .get(&self.units[actor.index()].spec.rule_id)
            .copied()
            .unwrap_or_default()
    }

    pub(super) fn boost_moment_speed(&mut self, amount: f64) -> Result<(), String> {
        if amount < 0. || !amount.is_finite() {
            return Err("invalid temporary moment speed".into());
        }
        let axis = self
            .axes
            .iter_mut()
            .find(|a| {
                matches!(&a.id, EventId::Axis(name) if name == MOMENT_AXIS)
                    && matches!(a.kind, AxisKind::Independent(_))
            })
            .ok_or("missing moment axis")?;
        axis.speed = finite(axis.speed + amount, "moment speed")?;
        Ok(())
    }

    fn banger_balances(&self) -> impl Iterator<Item = (UnitId, f64)> + '_ {
        let ordinary = self
            .independents
            .bangers
            .iter()
            .map(|&(id, points, _)| (id, points));
        let temporary = self
            .extra_turns
            .iter()
            .filter_map(|turn| Some((turn.owner, turn.elation.as_ref()?.banger.remaining)));
        ordinary.chain(temporary)
    }

    pub(super) fn banger(&self, actor: UnitId) -> f64 {
        self.banger_balances()
            .filter(|(id, _)| *id == actor)
            .map(|(_, points)| points)
            .sum()
    }

    pub(super) fn gain_banger(&mut self, actor: UnitId, amount: f64) -> Result<(), String> {
        self.credit_banger(actor, amount, None)
    }

    fn credit_banger(
        &mut self,
        actor: UnitId,
        amount: f64,
        retention: Option<f64>,
    ) -> Result<(), String> {
        if !amount.is_finite() || amount < 0. || self.input.mechanics.aha_moment.is_none() {
            return Err("invalid banger gain or missing moment".into());
        }
        if amount == 0. {
            return Ok(());
        }
        // 转入方向严格按参演编号递增。同一批好活仅对留在持有者身上的份额触发获得事件。
        let mut amount = amount;
        for i in 0..self.listeners.performers.transfers.len() {
            let (owner, fraction, bonus) = self.listeners.performers.transfers[i];
            if owner == actor || !self.units[owner.index()].alive() {
                continue;
            }
            let number = |id: UnitId| {
                self.input
                    .mechanics
                    .aha_moment
                    .as_ref()?
                    .performers
                    .iter()
                    .find(|p| p.owner == id)
                    .map(|p| p.number)
            };
            if let (Some(from), Some(to)) = (number(actor), number(owner)) {
                if from < to {
                    let moved = amount * fraction;
                    amount -= moved;
                    self.gain_banger(owner, moved)?;
                    if bonus > 0. {
                        self.gain_banger(owner, moved * bonus)?;
                    }
                }
            }
        }
        let before = self.banger(actor);
        let guard = self.input.mechanics.banger_guards.get(&actor);
        if let Some(guard) = guard {
            amount = amount.min((self.banger_cap(actor, guard) - before).max(0.));
        }
        if amount == 0. {
            return Ok(());
        }
        let _total = finite(before + amount, "banger")?;
        if let Some(ratio) = retention {
            let Some(credit) = self.current_credit() else {
                return Ok(());
            };
            credit.banger.grant(amount, ratio);
        } else {
            self.store_banger(actor, amount);
        }
        trace!(self, "banger", actor, None, None, Some(_total), None);
        self.unit_event(None, super::performers::Banger(amount), Some(actor))?;
        Ok(())
    }

    fn store_banger(&mut self, actor: UnitId, amount: f64) {
        let turns = (!self.input.mechanics.banger_guards.contains_key(&actor))
            .then(|| self.elation_rules(actor).banger_turns());
        // 同一角色、相同剩余寿命的点数可以合并。其他批次照常独立到期。
        if let Some((_, points, _)) = self
            .independents
            .bangers
            .iter_mut()
            .find(|(id, _, left)| *id == actor && *left == turns)
        {
            *points += amount;
        } else {
            self.independents.bangers.push((actor, amount, turns));
        }
    }

    fn record_moment_damage(
        &mut self,
        _: IndependentId,
        hit: listeners::CalculatedDamage<'_>,
    ) -> Result<(), String> {
        if !hit.real && self.units[hit.actor.index()].ally && !self.units[hit.victim.index()].ally {
            if let Some(cast) = self.independents.active_elation.as_mut().filter(|c| {
                c.finale.is_some()
                    && c.actor == hit.actor
                    && self
                        .current_action
                        .is_some_and(|a| Some(a.definition.id.as_str()) == hit.action.action())
            }) {
                cast.damage = finite(cast.damage + hit.amount, "requested elation damage")?;
            }
            if let Some(total) = &mut self.independents.moment_damage {
                *total = finite(*total + hit.amount, "moment damage")?;
            }
        }
        Ok(())
    }

    fn tick_bangers(&mut self, _: IndependentId, actor: UnitId) -> Result<(), String> {
        let mut expired = 0.;
        self.independents.bangers.retain_mut(|(id, amount, left)| {
            let Some(left) = left.as_mut().filter(|_| *id == actor) else {
                return true;
            };
            *left -= 1;
            if *left == 0 {
                expired += *amount;
            }
            *left > 0
        });
        if expired > 0. {
            self.unit_event(None, super::performers::BangerExpired(expired), Some(actor))?;
        }
        Ok(())
    }

    /// 取仍在场的参战角色持有的最高好活当赏。多份状态先逐人合并，再取最高值。
    pub(super) fn highest_banger(&self) -> f64 {
        self.living_participants()
            .map(|i| self.banger(i))
            .fold(0., f64::max)
    }

    pub(super) fn elation_points(&self, actor: UnitId) -> f64 {
        let own_moment = || {
            self.action_caster() == Some(actor)
                && self
                    .current_action
                    .is_some_and(|a| a.mode == CastMode::Moment)
        };
        let points = if self.independents.moment_damage.is_some() {
            self.independents
                .extra_points
                .unwrap_or_else(|| self.punchlines())
        } else if own_moment() {
            self.independents
                .active_elation
                .filter(|c| c.actor == actor)
                .map_or_else(|| self.elation_rules(actor).fixed_punchlines, |c| c.points)
        } else {
            self.banger(actor)
        };
        self.listeners
            .performers
            .points
            .get(&actor)
            .map_or(points, |rule| {
                rule.points(points, own_moment(), &self.performer_values(actor))
            })
    }

    pub(super) fn elation_multiplier(&self, actor: UnitId, points: f64) -> f64 {
        let (merry, echo) = self
            .input
            .mechanics
            .finale
            .as_ref()
            .filter(|s| self.units[actor.index()].ally && self.units[s.owner.index()].alive())
            .map_or((0., 0.), |s| {
                let echo = if s.ally_banger_ratio > 0.
                    && s.owner == self.units[actor.index()].spec.rule_id
                {
                    self.banger_balances()
                        .filter(|(i, _)| *i != actor && self.units[i.index()].alive())
                        .map(|(_, amount)| amount)
                        .sum::<f64>()
                        * s.ally_banger_ratio
                } else {
                    0.
                };
                (s.team_merrymaking, echo)
            });
        let extra = self
            .listeners
            .performers
            .extra
            .iter()
            .filter(|&&(owner, scope, _)| match scope {
                Some(scope) => self.performer_applies(actor, owner, scope),
                None => self.units[owner.index()].alive(),
            })
            .fold(0., |sum, &(_, _, value)| sum + value);
        let personal = self
            .listeners
            .performers
            .merry
            .get(&actor)
            .map_or(0., |rule| {
                let kind = self
                    .current_action
                    .filter(|_| self.action_caster() == Some(actor))
                    .map(|a| a.kind);
                rule.merrymaking(kind, &self.performer_values(actor))
            });
        self.elation_rules(actor)
            .damage_multiplier(points + echo, extra + merry, personal)
    }

    /// 以欢愉技为采样边界。同一技能的各段共用快照，下一位重新读取。
    pub(super) fn begin_elation_borrow(
        &mut self,
        actor: UnitId,
        mode: CastMode,
        kind: ActionKind,
    ) -> Result<(), String> {
        let m = &self.input.mechanics;
        let ratio = if kind == ActionKind::Basic {
            self.listeners
                .performers
                .borrow
                .get(&actor)
                .copied()
                .unwrap_or(0.)
        } else if mode != CastMode::Moment {
            return Ok(());
        } else {
            m.finale
                .as_ref()
                .filter(|s| s.owner == self.units[actor.index()].spec.rule_id)
                .and_then(|s| s.borrow)
                .unwrap_or_else(|| self.elation_rules(actor).borrow)
        };
        if ratio == 0. {
            return Ok(());
        }
        let moment = m.aha_moment.as_ref().ok_or("missing moment")?;
        let b = if let Some(id) = &moment.bonus_source {
            let source = *id;
            let panel = CurrencyWarsDamage::effective_panel(
                &m.currency_wars[source.index()],
                &self.units[source.index()].modifiers,
            )?;
            AhaBonuses {
                front_strength: panel.front.bonus,
                back_strength: panel.back.bonus,
                damage_bonus: panel.damage_bonus,
                lucky_hit_rate: panel.lucky_hit_rate,
                lucky_hit_damage: panel.lucky_hit_damage,
                break_efficiency: self.total(source, Attribute::BreakEfficiency)?,
                break_effect: self.total(source, Attribute::BreakEffect)?,
            }
        } else {
            moment.bonuses.clone()
        };
        self.units[actor.index()].borrowed = Some(Box::new(b.scaled(ratio)));
        self.units[actor.index()].modifiers.currency_wars_revision += 1;
        Ok(())
    }

    pub(super) fn end_elation_borrow(&mut self, actor: UnitId) {
        if self.units[actor.index()].borrowed.take().is_some() {
            self.units[actor.index()].modifiers.currency_wars_revision += 1;
        }
    }

    /// 按实际施放时的升格状态选择欢愉技，星神使用压轴动作。
    pub(super) fn elation_skill(&self, owner: UnitId) -> Option<ActionId> {
        let choices = &self.units[owner.index()].spec.actions.choices;
        choices
            .promoted
            .filter(|_| self.elation_promoted(owner))
            .or(choices.elation)
    }
    /// 登记一次定点施放。独立请求不消耗全队笑点，也不触发整次时刻的收尾。
    pub(super) fn request_elation(
        &mut self,
        actor: UnitId,
        target: UnitId,
        points: f64,
        multiplier: f64,
        share: f64,
    ) -> Result<(), String> {
        if [points, multiplier, share]
            .iter()
            .any(|v| !v.is_finite() || *v < 0.)
        {
            return Err("invalid requested elation parameters".into());
        }
        let owner = self.units[target.index()].spec.rule_id;
        if self.elation_skill(owner).is_none() {
            return Err("missing requested elation skill".into());
        }
        let pair = actor != target
            && self.elation_promoted(actor)
            && self
                .input
                .mechanics
                .finale
                .as_ref()
                .is_some_and(|s| s.owner == owner);
        self.independents
            .requested_elation
            .push_back(RequestedElation {
                actor: if pair { actor } else { target },
                points,
                multiplier: if pair { multiplier } else { 1. },
                damage: 0.,
                finale: pair.then_some((target, share)),
                split: None,
            });
        Ok(())
    }

    pub(super) fn act_requested_elation(&mut self) -> Result<(), String> {
        let request = self
            .independents
            .paused_finale
            .take()
            .or_else(|| self.independents.requested_elation.pop_front())
            .ok_or("missing requested elation")?;
        let actor = request.actor;
        if !self.can_act(actor) || !self.has_selectable_enemy(actor) {
            return Ok(());
        }
        let index = self.elation_skill(actor).ok_or("missing requested skill")?;
        let Some(index) = self.moment_action(actor, index)? else {
            return Ok(());
        };
        // 升格的前置欢愉技在出手时锁定全队最高值，后续压轴沿用原指定笑点。
        let fixed_points = request.points;
        let mut request = request;
        if request.finale.is_some() {
            request.points = self.highest_banger();
        }
        self.independents.active_elation = Some(request);
        let result = self.act(actor, index, CastMode::Moment, None);
        let done = self
            .independents
            .active_elation
            .take()
            .ok_or("missing elation context")?;
        result?;
        if let Some((star, share)) = done.finale {
            self.independents.paused_finale = Some(RequestedElation {
                actor: star,
                points: fixed_points,
                multiplier: 1.,
                damage: 0.,
                finale: None,
                split: Some((done.damage, share)),
            });
        }
        Ok(())
    }

    fn perform_skill(&mut self, actor: UnitId) -> Result<(), String> {
        if !self.can_act(actor)
            || !self
                .field
                .side(false)
                .iter()
                .any(|&i| self.units[i.index()].alive())
        {
            return Ok(());
        }
        let action = self.elation_skill(actor).ok_or("missing elation skill")?;
        if let Some(index) = self.moment_action(actor, action)? {
            self.act(actor, index, CastMode::Moment, None)?;
            self.independents.performers.push(actor);
        }
        Ok(())
    }

    pub(in crate::engine) fn emanator_bonus(&self, actor: UnitId, stat: Attribute) -> f64 {
        let Some(moment) = &self.input.mechanics.aha_moment else {
            return 0.;
        };
        let unit = &self.units[actor.index()];
        if !unit.ally {
            return 0.;
        }
        let base = if stat == Attribute::Elation {
            moment
                .elation
                .get(&unit.spec.rule_id)
                .copied()
                .unwrap_or_default()
        } else {
            0.
        };
        let Some(star) = self.input.mechanics.finale.as_ref() else {
            return base;
        };
        let speed_bonus = if stat == Attribute::Elation && unit.spec.rule_id == star.owner {
            let speed = unit
                .axis
                .map_or(unit.unmodified_speed, |i| self.axes[i].speed);
            star.speed_tiers
                .iter()
                .rev()
                .find(|tier| speed >= tier[0])
                .map_or(0., |tier| tier[1])
        } else {
            0.
        };
        let shared = star
            .designation
            .as_ref()
            .filter(|_| {
                self.modifier_index
                    .emanator
                    .is_some_and(|id| unit.modifiers.contains(id))
                    && self.units[star.owner.index()].alive()
            })
            .map_or(0., |d| match stat {
                Attribute::Elation => d.elation,
                Attribute::CritDamage => d.crit_damage,
                _ => 0.,
            });
        base + speed_bonus + shared
    }
}

impl<F: DamageFormula> State<'_, F> {
    fn moment_needs_field_update(&self) -> bool {
        !self.pending_phases.is_empty()
            || (!self
                .field
                .side(false)
                .iter()
                .any(|&i| self.units[i.index()].alive())
                && (self.wave + 1 < self.input.waves.len() || self.enemies_present()))
    }
}

struct MomentStep<'s, 'a, F: DamageFormula> {
    state: &'s mut State<'a, F>,
    cast: bool,
}

impl<F: DamageFormula> moment::MomentTurn for MomentStep<'_, '_, F> {
    fn cast(&mut self, owner: UnitId) -> Result<(), String> {
        let before = self.state.independents.performers.len();
        self.state.perform_skill(owner)?;
        self.cast = self.state.independents.performers.len() > before;
        Ok(())
    }

    fn needs_field_update(&self) -> bool {
        self.state.moment_needs_field_update()
            || (self.cast && self.state.player_control() && self.state.enemies_present())
    }
}
