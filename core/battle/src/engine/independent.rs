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

    fn axis(self, name: &str, speed: f64) -> Axis {
        Axis::new(
            EventId::Axis(name.to_owned()),
            speed,
            AxisKind::Independent(self),
        )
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
    /// 开场监听可以改写排期。轴位在召唤物和其他独立实体之后加入时间线，保留同刻顺序。
    opening_axes: Vec<Axis>,
    phases: Vec<phase::Phase>,
    pub(super) punchlines: f64,
    pub(super) moment_speed: f64,
    pub(super) performers: Vec<UnitId>,
    pub(super) bangers: Vec<(UnitId, f64, Option<u8>)>,
    pub(super) requested_elation: std::collections::VecDeque<elation::RequestedElation>,
    /// 前置欢愉技已经施放，结清场上变化后继续本次联动的压轴。
    pub(super) paused_finale: Option<elation::RequestedElation>,
    pub(super) active_elation: Option<elation::RequestedElation>,
    pub(super) moment_damage: Option<f64>,
    pub(super) paused_moment: Option<elation::PausedMoment>,
    pub(super) extra_moments: std::collections::VecDeque<f64>,
    pub(super) extra_points: Option<f64>,
}

impl Axis {
    pub(super) fn named(&self, name: &str) -> bool {
        matches!(&self.id, EventId::Axis(id) if id == name)
    }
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
    /// 在开场扣血等效果派发事件前，登记可排期的独立事件。
    pub(super) fn prepare_scheduled_events(&mut self) -> Result<(), String> {
        for (i, e) in self.rules().scheduled_events.iter().enumerate() {
            if e.id.is_empty()
                || e.speed <= 0.
                || !e.speed.is_finite()
                || !(DISTANCE / e.speed).is_finite()
            {
                return Err(format!("invalid independent event {}", e.id));
            }
            let action = IndependentAction::Scheduled(i, e.enemy, None);
            let id = self.independents.register(action);
            let mut axis = id.axis(&e.id, e.speed);
            axis.dormant = true;
            self.independents.opening_axes.push(axis);
        }
        Ok(())
    }

    pub(super) fn spawn_independents(&mut self) -> Result<(), String> {
        self.spawn_starskiff()?;
        self.spawn_moment()?;
        self.spawn_phases()?;
        for axis in std::mem::take(&mut self.independents.opening_axes) {
            if self.axes.iter().any(|a| a.id == axis.id) {
                let EventId::Axis(name) = axis.id else {
                    unreachable!("scheduled events have named axes")
                };
                return Err(format!("invalid independent event {name}"));
            }
            self.append_axis(axis);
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
        (id, self.append_axis(id.axis(name, speed)))
    }

    pub(super) fn begin_independent_action(&mut self, name: &'a str) -> Result<(), String> {
        self.record_resolution(None, name)?;
        self.actions += 1;
        Ok(())
    }

    /// 自带动作名的独立轴没有角色付款和选招，执行成功后才发布结束。
    /// 阿哈时刻仅共用排期计数，各参演者用自己的角色施放边界。
    pub(super) fn run_axis_action(
        &mut self,
        axis: usize,
        name: &'a str,
        apply: impl FnOnce(&mut Self, Source, EffectOrigin<'a>) -> Result<(), String>,
    ) -> Result<(), String> {
        self.begin_independent_action(name)?;
        let source = Source::Axis(axis);
        let action = name.into();
        self.open_action_events(source, action, |_, _| Ok(()))?;
        apply(self, source, action)?;
        self.close_action_events(source, action)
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
            .chain(&mut self.independents.opening_axes)
            .find(|a| a.named(name))
            .ok_or_else(|| format!("unknown event {name}"))?;
        let AxisKind::Independent(id) = axis.kind else {
            return Err("expected independent axis".into());
        };
        let IndependentAction::Scheduled(_, _, source) = &mut self.independents.entries[id.0]
        else {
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
        match self.independents.get_mut(id) {
            IndependentAction::Starskiff(_) => self.act_starskiff(id, axis),
            IndependentAction::SharedPhase(i, _) => {
                let phase = *i;
                self.expire_phase(phase, axis)
            }
            IndependentAction::Scheduled(i, _, actor) => {
                // 先消费本次排期。开始、效果和结束回调写入的都是下一次排期。
                self.axes[axis].dormant = true;
                let actor = actor.take().ok_or("event has no source")?;
                if !self.units[actor].alive() {
                    return Ok(());
                }
                let index = *i;
                let event = &self.rules().scheduled_events[index];
                return self.run_axis_action(axis, &event.id, |state, _, action| {
                    state.apply_effects(actor, action, &event.effects)
                });
            }
            IndependentAction::Moment => return self.act_moment(axis),
            IndependentAction::RevivalCountdown(_) => unreachable!("cycle boundary"),
        }?;
        self.reset_independent_axis(axis);
        Ok(())
    }

    /// 全部施放及结束通知结清后才重排行动轴，下次自然同刻按登记顺序行动。
    pub(super) fn reset_independent_axis(&mut self, axis: usize) {
        self.ready_group.retain(|&i| i != axis);
        self.axes[axis].remaining = DISTANCE;
    }
}
