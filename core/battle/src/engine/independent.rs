//! 独立行动实体由本场战斗登记。轴位负责排期，实体持有机制状态。
use super::*;
mod phase;
use starskiff::StarskiffState;

#[derive(Clone, Copy)]
pub(super) struct IndependentId(usize, bool);
impl IndependentId {
    pub(super) fn is_enemy(self) -> bool {
        self.1
    }
}

/// 独立实体拥有自己的机制状态，由轴位或战斗事件驱动。
///
/// 星槎和阿哈时刻到点执行自身行为。复活倒计时响应死亡，使用现有轮次轴。
/// 独立实体的事件入口由此模块分派，普通单位与传统召唤物的配置监听使用 [Trigger]。
#[derive(Clone)]
pub(super) enum IndependentAction {
    Starskiff(StarskiffState),
    Moment,
    Scheduled(usize, bool, Option<UnitId>),
    SharedPhase(usize, bool),
    RevivalCountdown(currency_wars::revival::RevivalCountdown),
}

#[derive(Clone, Default)]
pub(super) struct Independents {
    entries: Vec<IndependentAction>,
    phases: Vec<phase::Phase>,
    pub(super) punchlines: f64,
    pub(super) moment_speed: f64,
    pub(super) performers: Vec<UnitId>,
    pub(super) bangers: Vec<(UnitId, f64, u8)>,
    pub(super) requested_elation: std::collections::VecDeque<elation::RequestedElation>,
    pub(super) active_elation: Option<elation::RequestedElation>,
    pub(super) moment_damage: Option<f64>,
    pub(super) paused_moment: Option<elation::PausedMoment>,
    pub(super) extra_moments: std::collections::VecDeque<f64>,
    pub(super) extra_points: Option<f64>,
}

impl Independents {
    pub(super) fn capacity_for(input: &Scenario) -> usize {
        input.mechanics.scheduled_events.len()
            + input.mechanics.shared_phases.len()
            + usize::from(input.mechanics.starskiff.is_some())
            + usize::from(input.mechanics.aha_moment.is_some())
    }

    pub(super) fn register(&mut self, action: IndependentAction) -> IndependentId {
        let id = IndependentId(
            self.entries.len(),
            matches!(
                action,
                IndependentAction::SharedPhase(_, true) | IndependentAction::Scheduled(_, true, _)
            ),
        );
        self.entries.push(action);
        id
    }

    pub(super) fn get(&self, id: IndependentId) -> &IndependentAction {
        &self.entries[id.0]
    }

    pub(super) fn get_mut(&mut self, id: IndependentId) -> &mut IndependentAction {
        &mut self.entries[id.0]
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn spawn_independents(&mut self) -> Result<(), String> {
        self.spawn_starskiff()?;
        self.spawn_moment()?;
        self.spawn_phases()?;
        for (i, e) in self.input.mechanics.scheduled_events.iter().enumerate() {
            if e.id.is_empty()
                || self
                    .axes
                    .iter()
                    .any(|a| matches!(&a.id,EventId::Axis(n) if n==&e.id))
                || e.speed <= 0.
                || !e.speed.is_finite()
                || !(DISTANCE / e.speed).is_finite()
            {
                return Err(format!("invalid independent event {}", e.id));
            }
            let (_, axis) = self.register_independent(
                &e.id,
                e.speed,
                IndependentAction::Scheduled(i, e.enemy, None),
            );
            self.axes[axis].dormant = true;
        }
        Ok(())
    }

    pub(super) fn register_independent(
        &mut self,
        name: &'a str,
        speed: f64,
        action: IndependentAction,
    ) -> (IndependentId, usize) {
        let id = self.independents.register(action);
        (
            id,
            self.append_axis(Axis::new(
                EventId::Axis(name.to_owned()),
                speed,
                AxisKind::Independent(id),
            )),
        )
    }

    pub(super) fn schedule_event(
        &mut self,
        actor: UnitId,
        name: &str,
        delay: Option<f64>,
    ) -> Result<(), String> {
        let axis = self
            .axes
            .iter_mut()
            .find(|a| matches!(&a.id,EventId::Axis(n) if n==name))
            .ok_or_else(|| format!("unknown event {name}"))?;
        let AxisKind::Independent(id) = axis.kind else {
            return Err("expected independent axis".into());
        };
        let IndependentAction::Scheduled(_, _, source) = self.independents.get_mut(id) else {
            return Err("expected scheduled event".into());
        };
        let distance = delay.unwrap_or(0.) * DISTANCE;
        if distance < 0. || !distance.is_finite() || !(distance / axis.speed).is_finite() {
            return Err("invalid event delay".into());
        }
        *source = delay.map(|_| actor);
        axis.remaining = distance;
        axis.dormant = delay.is_none();
        Ok(())
    }
    pub(super) fn act_independent(&mut self, id: IndependentId, axis: usize) -> Result<(), String> {
        match &self.independents.entries[id.0] {
            IndependentAction::Starskiff(_) => self.act_starskiff(id, axis),
            IndependentAction::SharedPhase(i, _) => self.expire_phase(*i, axis),
            IndependentAction::Scheduled(i, _, actor) => {
                self.axes[axis].dormant = true;
                let Some(actor) = *actor else {
                    return Err("event has no source".into());
                };
                if !self.units[actor.index()].alive() {
                    return Ok(());
                }
                let event = &self.input.mechanics.scheduled_events[*i];
                let source = Source::Axis(axis);
                let name = event.id.as_str();
                self.record_resolution(None, name)?;
                self.actions += 1;
                self.dispatch_source(BattleEvent::ActionStart, source, name.into())?;
                self.dispatch_source(BattleEvent::BeforeSkillUse, source, name.into())?;
                self.apply_effects(actor, name.into(), &event.effects)?;
                self.dispatch_source(BattleEvent::ActionEnd, source, name.into())
            }
            IndependentAction::Moment => self.act_moment(axis),
            IndependentAction::RevivalCountdown(_) => unreachable!("cycle boundary"),
        }
    }
}
