//! 独立行动轴连续施放已登记的欢愉技。按一次轴行动计入场景预算，
//! 每名施放者有独立动作。战场切换后从下一人续放，普通插队等整次时刻收尾。
use super::performers::{Banger, BangerExpired, Punchlines};
use crate::engine::*;
use crate::model::moment;
use resources::{ChangeReason, Range, Request, ResourceOrigin::RegularEffect, ValueChange};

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

#[derive(Clone, Copy)]
enum MomentSource {
    Regular(timeline::IndependentTurn),
    // 额外时刻借用轴名派发事件，保留自然时刻的排期。
    Extra { axis: usize, points: f64 },
}

impl MomentSource {
    fn axis(self) -> usize {
        match self {
            Self::Regular(turn) => turn.axis(),
            Self::Extra { axis, .. } => axis,
        }
    }

    fn points(self) -> Option<f64> {
        match self {
            Self::Regular(_) => None,
            Self::Extra { points, .. } => Some(points),
        }
    }
}

/// 已施放者保留在独立轴的 performers。暂停期间战场事件不计入压轴伤害。
#[derive(Clone)]
pub(super) struct PausedMoment {
    source: MomentSource,
    next: usize,
    damage: f64,
    /// 转阶段或清场后先更新战场，纯登记沿用当前在场单位。
    pub(super) field_update: bool,
    pub(super) registration_pending: bool,
}

impl AhaMoment {
    /// 参演者按登记顺序结算，压轴持有者排在末尾。
    fn owners(&self, star: Option<&FinaleRules>) -> impl Iterator<Item = UnitId> + '_ {
        self.performers
            .iter()
            .map(|p| p.owner)
            .chain(star.map(|s| s.owner))
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn spawn_moment(&mut self) -> Result<(), String> {
        let rules = self.rules();
        if let Some(config) = &rules.aha_moment {
            config.validate(self.input, true)?;
            let mut speed = config.speed;
            for owner in config.owners(rules.finale.as_ref()) {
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
        } else if rules.finale.is_some()
            || !rules.elation_skills.is_empty()
            || !rules.banger_guards.is_empty()
        {
            return Err("missing moment for elation skills".into());
        }
        Ok(())
    }

    // 4.7 StageAbility_Elation 的 OnEnterBattle 和 OnListenElationTimeEnd。
    fn seed_punchlines(&mut self, config: &AhaMoment) -> Result<(), String> {
        let count = config
            .owners(self.rules().finale.as_ref())
            .filter(|owner| self.units[*owner].alive())
            .count();
        self.gain_punchlines(None, MOMENT_AXIS.into(), count as f64)
    }

    fn moment_axis(&self) -> Option<usize> {
        self.axes.iter().position(|axis| axis.named(MOMENT_AXIS))
    }

    #[cfg(feature = "diagnostics")]
    fn trace_moment(&mut self, kind: &str, axis: usize, amount: f64) {
        trace!(self, kind, Source::Axis(axis), None, None, amount);
    }

    pub(in crate::engine) fn act_moment(
        &mut self,
        turn: timeline::IndependentTurn,
    ) -> Result<(), String> {
        self.perform_moment(MomentSource::Regular(turn))
    }

    pub(super) fn act_extra_moment(&mut self) -> Result<(), String> {
        let axis = self.moment_axis().ok_or("missing moment axis")?;
        let points = self
            .independents
            .extra_moments
            .pop_front()
            .ok_or("missing extra moment")?;
        self.perform_moment(MomentSource::Extra { axis, points })
    }

    fn perform_moment(&mut self, source: MomentSource) -> Result<(), String> {
        self.begin_independent_action("aha_moment")?;
        #[cfg(feature = "diagnostics")]
        if self.trace {
            self.trace_moment(
                "aha_moment_start",
                source.axis(),
                source.points().unwrap_or_else(|| self.punchlines()),
            );
        }
        self.resume_moment(PausedMoment {
            source,
            next: 0,
            damage: 0.,
            field_update: false,
            registration_pending: false,
        })
    }

    /// 续放沿用原来的轴行动。已消耗的动作预算、开场通知和笑点覆盖值均不重置。
    pub(super) fn resume_moment(&mut self, paused: PausedMoment) -> Result<(), String> {
        if let MomentSource::Regular(turn) = paused.source {
            if !turn.current(self) {
                return Ok(());
            }
        }
        let axis = paused.source.axis();
        let next = paused.next;
        #[cfg(feature = "diagnostics")]
        if paused.field_update {
            self.trace_moment("aha_moment_resume", axis, next as f64);
        }
        let rules = self.rules();
        let config = rules
            .aha_moment
            .as_ref()
            .ok_or("missing moment configuration")?;
        self.independents.moment_damage = Some(paused.damage);
        self.independents.extra_points = paused.source.points();
        let mut step = MomentStep {
            state: self,
            progress: paused,
        };
        let result = moment::perform(&mut step, config, rules.finale.as_ref(), next);
        let mut progress = step.progress;
        progress.damage = self
            .independents
            .moment_damage
            .take()
            .ok_or("missing moment damage")?;
        self.independents.extra_points = None;
        if let Some(next) = result? {
            progress.next = next;
            #[cfg(feature = "diagnostics")]
            let field_update = progress.field_update;
            self.independents.paused_moment = Some(progress);
            #[cfg(feature = "diagnostics")]
            if field_update {
                self.trace_moment("aha_moment_pause", axis, next as f64);
            }
            return Ok(());
        }
        self.settle_enemy_phases()?;
        // 额外时刻按指定点数发好活，保留原余额和期间获得的笑点。
        let regular = matches!(progress.source, MomentSource::Regular(_));
        let consumed = progress.source.points().unwrap_or_else(|| {
            self.axes[axis].speed = self.independents.moment_speed;
            self.take_punchlines()
        });
        // 只给实际施放者发放。最后一人结束前，前面参演者仍持有原来的点数。
        for i in 0..self.independents.performers.len() {
            self.gain_banger(self.independents.performers[i], consumed)?;
        }
        self.independents.performers.clear();
        for index in 0..self.listeners.performers.after.len() {
            let (owner, energy) = self.listeners.performers.after[index];
            if self.units[owner].alive() {
                self.change_energy(owner, owner, MOMENT_AXIS.into(), energy, RegularEffect)?;
            }
        }
        // 额外时刻保留奖励标记和原有余额。常规时刻先重置标记，再按本次消耗返还。
        if let Some(star) = rules.finale.as_ref().filter(|_| regular) {
            let owner = star.owner;
            let values = &self.units[owner].dynamic_values;
            if let Some(reward) = star
                .reward
                .as_ref()
                .filter(|r| values.get(&r.used_key).is_some())
            {
                self.write_dynamic_value(owner, owner, &reward.used_key, 0.)?;
            }
            if let Some(refund) = star
                .promotion
                .as_ref()
                .and_then(|p| p.refund_step)
                .filter(|_| self.elation_promoted(owner))
                .map(|step| (consumed / step).floor())
                .filter(|&n| n > 0.)
            {
                trace!(self, "punchline_refund", owner, None, MOMENT_AXIS, refund);
                self.gain_punchlines(None, MOMENT_AXIS.into(), refund)?;
            }
        }
        self.seed_punchlines(config)?;
        if self.listeners.observes(BattleEvent::AhaMomentEnd) {
            self.dispatch(BattleEvent::AhaMomentEnd, None, Some(MOMENT_AXIS.into()))?;
        }
        #[cfg(feature = "diagnostics")]
        self.trace_moment("aha_moment_end", axis, progress.damage);
        if let MomentSource::Regular(turn) = progress.source {
            self.finish_independent_turn(turn)?;
        }
        Ok(())
    }

    pub(in crate::engine) fn gain_punchlines(
        &mut self,
        provider: Option<UnitId>,
        action: EffectOrigin<'_>,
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
        check_nonnegative(amount, "invalid punchline gain")?;
        self.change_punchlines(provider, action, Request::Delta(amount), retention)?;
        Ok(())
    }

    pub(super) fn change_punchlines(
        &mut self,
        provider: Option<UnitId>,
        action: EffectOrigin<'_>,
        request: Request,
        retention: Option<f64>,
    ) -> Result<ValueChange, String> {
        let before = self.punchlines();
        let mut change =
            Range::capped(f64::INFINITY).settle(before, request, ChangeReason::Assign)?;
        let amount = request.signed(before);
        if amount <= 0. {
            if matches!(request, Request::Set(_)) && before == self.independents.punchlines {
                self.independents.punchlines = change.after;
            } else {
                self.spend_punchlines(-change.actual);
            }
            return change.capture(self.punchlines());
        }
        if let Some(ratio) = retention {
            let Some(credit) = self.current_credit() else {
                return change.capture(before);
            };
            credit.punchlines.grant(amount, ratio);
        } else {
            self.independents.punchlines += amount;
        }
        change = change.capture(self.punchlines())?;
        let total = change.after;
        self.unit_event(Some(action), Punchlines(amount), None)?;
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
        let star = self.rules().finale.as_ref();
        #[cfg(feature = "diagnostics")]
        if self.trace {
            let source = star
                .map(|s| Source::Unit(s.owner))
                .or_else(|| self.moment_axis().map(Source::Axis));
            if let Some(source) = source {
                trace!(self, "punchlines", source, None, action.label(), total);
            }
        }
        if let Some(config) = star {
            let owner = config.owner;
            let unit = &self.units[owner];
            if let Some(reward) = config.reward.as_ref().filter(|rule| {
                total >= rule.threshold
                    && unit.alive()
                    && unit
                        .dynamic_values
                        .get(&rule.used_key)
                        .is_none_or(|&v| v == 0.)
            }) {
                self.write_dynamic_value(owner, owner, &reward.used_key, 1.)?;
                self.apply_effects(owner, action, &reward.effects)?;
            }
        }
        Ok(change)
    }

    /// 每次选取欢愉技或返还笑点前检查压轴持有者的状态和参演名单。
    pub(in crate::engine) fn elation_promoted(&self, actor: UnitId) -> bool {
        let m = self.rules();
        let (Some(star), Some(_), Some(unit)) = (
            m.finale.as_ref(),
            &m.aha_moment,
            self.input.allies.get(actor.index()),
        ) else {
            return false;
        };
        star.promotion.as_ref().is_some_and(|rule| {
            (rule.include_back || m.ally_row(actor.index()) == BattleRow::Front)
                && (unit.id == star.owner
                    || self.listeners.performers.personal(unit.id).number.is_some())
                && self.modifier_index.promotion.is_some_and(|id| {
                    let owner = &self.units[star.owner];
                    owner.alive() && owner.modifiers.contains(id)
                })
        })
    }

    /// 指定动作的自动施放和代行伤害均以当前存活的标记持有者为准。
    pub(in crate::engine) fn designated_ally(&self) -> Option<UnitId> {
        let id = self.modifier_index.designation?;
        self.living_allies()
            .find(|&i| self.units[i].modifiers.contains(id))
    }

    /// 返回当前代行者、伤害属性和要额外计入的攻击类别。
    pub(in crate::engine) fn emanator_hit(
        &self,
    ) -> Result<Option<(UnitId, Element, AttackType)>, String> {
        let star = self.rules().finale.as_ref();
        let Some(rule) = star.and_then(|s| s.designation.as_ref()) else {
            return Ok(None);
        };
        let Some(source) = self.designated_ally() else {
            return Ok(None);
        };
        let element = rule
            .elements
            .get(&self.rule_id(source))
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
            .filter_map(|&(owner, value)| self.units[owner].alive().then_some(value))
    }
    /// 每次命中单独读取，保留视为追加攻击取得的暴伤。
    pub(super) fn elation_hit_stats(&self, attacker: &mut Stats) {
        attacker.damage_bonus = 0.;
        for value in self.living_support(&self.listeners.performers.defense) {
            attacker.defense_ignore += value;
        }
    }

    fn active_elation(&self, actor: UnitId) -> Option<&RequestedElation> {
        self.independents
            .active_elation
            .as_ref()
            .filter(|cast| cast.actor == actor)
    }

    /// 额外时刻中只修正施放者欢愉技的直接伤害。
    pub(super) fn extra_moment_multiplier(&self, actor: UnitId, direct: bool) -> f64 {
        if !direct {
            return 1.;
        }
        if let Some(cast) = self.active_elation(actor) {
            return cast.multiplier;
        }
        if self.independents.extra_points.is_none()
            || self
                .caster_action(actor)
                .is_none_or(|a| a.kind != ActionKind::Elation)
        {
            return 1.;
        }
        self.living_support(&self.listeners.performers.multiplier)
            .product()
    }

    pub(super) fn tracks_elation_speed(&self, actor: UnitId) -> bool {
        let mechanics = self.rules();
        let unit = &self.units[actor];
        // 按安装时的星魂登记，结界到期或来源退场时仍需撤销速度加成。
        let team_speed = self.listeners.performers.team_speed;
        unit.ally
            && ((team_speed && (unit.on_row(BattleRow::Front) || unit.on_row(BattleRow::Back)))
                || (mechanics.finale.is_some()
                    && !mechanics.elation_skills.is_empty()
                    && unit.on_row(BattleRow::Front)))
    }

    fn elation_rules(&self, actor: UnitId) -> ElationSkillRules {
        self.rules()
            .elation_skills
            .get(&self.rule_id(actor))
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
            .find(|a| a.named(MOMENT_AXIS) && matches!(a.kind(), AxisKind::Independent(_)))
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
            .turns
            .credits()
            .map(|(owner, credit)| (owner, credit.banger.remaining));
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
        if !amount.is_finite() || amount < 0. {
            return Err("invalid banger gain or missing moment".into());
        }
        self.change_banger(actor, Request::Delta(amount), retention)?;
        Ok(())
    }

    pub(super) fn banger_range(&self, actor: UnitId) -> Range {
        let maximum = self
            .rules()
            .banger_guards
            .get(&actor)
            .map_or(f64::INFINITY, |guard| self.banger_cap(actor, guard));
        Range::capped(maximum)
    }

    pub(super) fn change_banger(
        &mut self,
        actor: UnitId,
        request: Request,
        retention: Option<f64>,
    ) -> Result<ValueChange, String> {
        if self.rules().aha_moment.is_none() {
            return Err("invalid banger gain or missing moment".into());
        }
        let initial = self.banger(actor);
        let mut amount = request.signed(initial);
        if amount <= 0. {
            let change = self
                .banger_range(actor)
                .settle(initial, request, ChangeReason::Assign)?;
            self.spend_banger(actor, -change.actual);
            return change.capture(self.banger(actor));
        }
        let original = amount;
        // 转入方向严格按参演编号递增。同一批好活仅对留在持有者身上的份额触发获得事件。
        let performers = &self.listeners.performers;
        if let Some(from) = performers.personal(actor).number {
            for i in 0..performers.transfers.len() {
                let (owner, fraction, bonus) = self.listeners.performers.transfers[i];
                let to = self.listeners.performers.personal(owner).number;
                if to.is_none_or(|n| n <= from) || !self.units[owner].alive() {
                    continue;
                }
                let moved = amount * fraction;
                amount -= moved;
                self.gain_banger(owner, moved)?;
                if bonus > 0. {
                    self.gain_banger(owner, moved * bonus)?;
                }
            }
        }
        // 分流回调可能再次修改接收者。本笔按轮到本人时的余额和上限入账。
        let before = self.banger(actor);
        let retained = if amount == original && initial == before {
            request
        } else {
            Request::Delta(amount)
        };
        let mut change = self
            .banger_range(actor)
            .settle(before, retained, ChangeReason::Assign)?;
        change.requested = request.value();
        if change.overflow > 0. {
            amount = change.actual.max(0.);
        }
        if amount == 0. {
            return change.capture(before);
        }
        if let Some(ratio) = retention {
            let Some(credit) = self.current_credit() else {
                return change.capture(before);
            };
            credit.banger.grant(amount, ratio);
        } else {
            self.store_banger(actor, amount);
        }
        let change = change.capture(self.banger(actor))?;
        trace!(self, "banger", actor, None, None, change.after);
        self.unit_event(None, Banger(amount), Some(actor))?;
        Ok(change)
    }

    fn store_banger(&mut self, actor: UnitId, amount: f64) {
        let turns = (!self.rules().banger_guards.contains_key(&actor))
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
        if !hit.real && self.units[hit.actor].ally && !self.units[hit.victim].ally {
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

    fn tick_bangers(&mut self, _: IndependentId, actor: UnitId) -> Option<listeners::TurnExpiry> {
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
        (expired > 0.).then_some(listeners::TurnExpiry::Banger(actor, BangerExpired(expired)))
    }

    /// 取仍在场的参战角色持有的最高好活当赏。多份状态先逐人合并，再取最高值。
    pub(super) fn highest_banger(&self) -> f64 {
        self.living_participants()
            .map(|i| self.banger(i))
            .fold(0., f64::max)
    }

    pub(super) fn elation_points(&self, actor: UnitId) -> f64 {
        let own_moment = self
            .caster_action(actor)
            .is_some_and(|a| a.mode == CastMode::Moment);
        let points = if self.independents.moment_damage.is_some() {
            self.independents
                .extra_points
                .unwrap_or_else(|| self.punchlines())
        } else if own_moment {
            self.active_elation(actor)
                .map_or_else(|| self.elation_rules(actor).fixed_punchlines, |c| c.points)
        } else {
            self.banger(actor)
        };
        let personal = self.listeners.performers.personal(actor);
        personal.points.map_or(points, |rule| {
            rule.points(points, own_moment, &self.units[actor])
        })
    }

    pub(super) fn elation_multiplier(&self, actor: UnitId, points: f64) -> f64 {
        let unit = &self.units[actor];
        let star = self
            .rules()
            .finale
            .as_ref()
            .filter(|s| unit.ally && self.units[s.owner].alive());
        let merry = star.map_or(0., |s| s.team_merrymaking);
        let echo = match star {
            Some(s) if s.ally_banger_ratio > 0. && s.owner == unit.spec.rule_id => {
                self.banger_balances()
                    .filter_map(|(i, amount)| {
                        (i != actor && self.units[i].alive()).then_some(amount)
                    })
                    .sum::<f64>()
                    * s.ally_banger_ratio
            }
            _ => 0.,
        };
        let performers = &self.listeners.performers;
        let extra = performers
            .extra
            .iter()
            .filter(|&&(owner, scope, _)| match scope {
                Some(scope) => self.performer_applies(actor, owner, scope),
                None => self.units[owner].alive(),
            })
            .fold(0., |sum, &(_, _, value)| sum + value);
        let personal = performers.personal(actor).merry.map_or(0., |rule| {
            let kind = self.caster_action(actor).map(|a| a.kind);
            rule.merrymaking(kind, &self.units[actor])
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
        let m = self.rules();
        let ratio = if kind == ActionKind::Basic {
            self.listeners.performers.personal(actor).borrow
        } else if mode != CastMode::Moment {
            return Ok(());
        } else {
            m.finale
                .as_ref()
                .filter(|s| s.owner == self.rule_id(actor))
                .and_then(|s| s.borrow)
                .unwrap_or_else(|| self.elation_rules(actor).borrow)
        };
        if ratio == 0. {
            return Ok(());
        }
        let moment = m.aha_moment.as_ref().ok_or("missing moment")?;
        let b = if let Some(source) = moment.bonus_source {
            let panel = CurrencyWarsDamage::effective_panel(
                &m.currency_wars[source.index()],
                &self.units[source].modifiers,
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
        let unit = &mut self.units[actor];
        unit.borrowed = Some(Box::new(b.scaled(ratio)));
        unit.modifiers.currency_wars_revision += 1;
        Ok(())
    }

    pub(super) fn end_elation_borrow(&mut self, actor: UnitId) {
        let unit = &mut self.units[actor];
        if unit.borrowed.take().is_some() {
            unit.modifiers.currency_wars_revision += 1;
        }
    }

    /// 按实际施放时的升格状态选择欢愉技，星神使用压轴动作。
    pub(super) fn elation_skill(&self, owner: UnitId) -> Option<ActionId> {
        let choices = &self.units[owner].spec.actions.choices;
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
        let owner = self.rule_id(target);
        if self.elation_skill(owner).is_none() {
            return Err("missing requested elation skill".into());
        }
        let star = self.rules().finale.as_ref();
        let pair = actor != target
            && self.elation_promoted(actor)
            && star.is_some_and(|s| s.owner == owner);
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
        let mut request = self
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
        if request.finale.is_some() {
            request.points = self.highest_banger();
        }
        self.independents.active_elation = Some(request);
        let result = self.cast_moment(actor, index);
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

    pub(in crate::engine) fn emanator_bonus(&self, actor: UnitId, stat: Attribute) -> f64 {
        let rules = self.rules();
        let Some(moment) = &rules.aha_moment else {
            return 0.;
        };
        let unit = &self.units[actor];
        if !unit.ally {
            return 0.;
        }
        let id = unit.spec.rule_id;
        let base = if stat == Attribute::Elation {
            moment.elation.get(&id).copied().unwrap_or_default()
        } else {
            0.
        };
        let Some(star) = rules.finale.as_ref() else {
            return base;
        };
        let speed_bonus = if stat == Attribute::Elation && id == star.owner {
            let speed = self.panel_speed(actor);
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
                    && self.units[star.owner].alive()
            })
            .map_or(0., |d| match stat {
                Attribute::Elation => d.elation,
                Attribute::CritDamage => d.crit_damage,
                _ => 0.,
            });
        base + speed_bonus + shared
    }
}

struct MomentStep<'s, 'a, F: DamageFormula> {
    state: &'s mut State<'a, F>,
    progress: PausedMoment,
}

impl<F: DamageFormula> moment::MomentTurn for MomentStep<'_, '_, F> {
    fn cast(&mut self, owner: UnitId) -> Result<(), String> {
        let state = &mut *self.state;
        self.progress.registration_pending = false;
        if state.can_act(owner) && state.has_living_enemy(owner) {
            let action = state.elation_skill(owner).ok_or("missing elation skill")?;
            if let Some(index) = state.moment_action(owner, action)? {
                state.cast_moment(owner, index)?;
                state.independents.performers.push(owner);
                self.progress.registration_pending = true;
            }
        }
        self.progress.field_update = !state.pending_phases.is_empty()
            || (!state.has_living_enemy(owner)
                && (state.wave + 1 < state.input.waves.len() || state.enemies_present()));
        Ok(())
    }

    fn needs_field_update(&self) -> bool {
        self.progress.field_update
            || (self.progress.registration_pending
                && self.state.player_control()
                && self.state.enemies_present())
    }
}
