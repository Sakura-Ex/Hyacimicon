//! 入场、轮次和独立事件的排期。开场事件尚未加入登记表时也使用相同的校验。
use super::axis::DueAxis;
use crate::engine::independent::EventSlot;
use crate::engine::*;
use crate::model::EventActors;

/// 同一事件的连续排期可以共用轴位和事件名。暂停、恢复和收尾持有原排期。
#[derive(Clone, Copy)]
pub(in crate::engine) struct IndependentTurn {
    due: DueAxis,
    id: IndependentId,
}

impl IndependentTurn {
    pub(super) fn new(due: DueAxis, id: IndependentId) -> Self {
        Self { due, id }
    }

    pub(in crate::engine) fn axis(self) -> usize {
        self.due.0.slot()
    }

    pub(in crate::engine) fn current<F>(self, state: &State<'_, F>) -> bool {
        self.due.resolve(state).is_some()
    }

    /// 施放前登记和消费排期共用来源检查。阶段到期只触发切换，没有独立施放。
    pub(in crate::engine) fn has_cast<F>(self, state: &State<'_, F>) -> bool {
        self.current(state)
            && match state.independents.get(self.id) {
                IndependentAction::Scheduled(slot) => slot
                    .actors
                    .is_some_and(|a| state.units[a.owner].alive() && state.units[a.panel].alive()),
                IndependentAction::Starskiff(_) | IndependentAction::Moment => true,
                IndependentAction::SharedPhase(..) | IndependentAction::RevivalCountdown(_) => {
                    false
                }
            }
    }
}

/// 一次性排期在返回动作前消费。循环排期保留到最后一段动作结束。
pub(in crate::engine) enum IndependentStep {
    Scheduled(EventSlot, EventActors),
    PhaseExpired(usize),
    Starskiff(IndependentId),
    Moment,
}

impl Axis {
    pub(in crate::engine) fn advance_event_distance(&mut self, fraction: f64) {
        self.remaining = (self.remaining - DISTANCE * fraction).max(0.);
    }

    /// 保留等待时只换算一次距离。就绪轴保持零距离和原同刻顺序。
    pub(in crate::engine) fn retime_event(
        &mut self,
        speed: f64,
        keep_deadline: bool,
    ) -> Result<(), String> {
        if self.speed == speed {
            return Ok(());
        }
        let distance = if keep_deadline {
            self.remaining / self.speed * speed
        } else {
            self.remaining
        };
        if !state::has_finite_wait(DISTANCE, speed)
            || !state::has_finite_wait(distance, speed)
            || (self.remaining > 0. && distance == 0.)
        {
            return Err("invalid scheduled event speed".into());
        }
        self.remaining = distance;
        self.speed = speed;
        Ok(())
    }

    pub(in crate::engine) fn schedule_event(&mut self, delay: Option<f64>) -> Result<(), String> {
        if !matches!(self.kind, AxisKind::Independent(_)) {
            return Err("expected independent axis".into());
        }
        let distance = delay.unwrap_or(0.) * DISTANCE;
        if distance < 0. || !distance.is_finite() || !(distance / self.speed).is_finite() {
            return Err("invalid event delay".into());
        }
        self.invalidate_ready_position()?;
        self.remaining = distance;
        self.dormant = delay.is_none();
        Ok(())
    }
}

impl<F: DamageFormula> State<'_, F> {
    /// 仅供新登记的敌人使用。显式距离和入场延后都在入场通知之前生效。
    pub(in crate::engine) fn place_enemy_axis(&mut self, unit: UnitId, distance: f64) {
        let index = self.primary(unit);
        self.axes[index].remaining = distance;
    }

    pub(in crate::engine) fn bind_countdown(&mut self, id: IndependentId) {
        self.axes[COUNTDOWN].kind = AxisKind::Independent(id);
    }

    pub(in crate::engine) fn charge_cycle(&mut self, amount: f64) {
        self.axes[COUNTDOWN].remaining = (self.cycle_av() - amount).max(0.);
    }

    pub(in crate::engine) fn begin_next_cycle(&mut self) -> Result<bool, String> {
        if !self.timeline.next_cycle()? {
            return Ok(false);
        }
        self.axes[COUNTDOWN].remaining = self.timeline.budget();
        Ok(true)
    }

    /// 变身实体从专用变身时钟取行动权。
    pub(in crate::engine) fn use_form_clock(&mut self, entity: UnitId) {
        let axis = self.primary(entity);
        self.axes[axis].dormant = true;
    }

    pub(in crate::engine) fn start_phase_axis(
        &mut self,
        axis: usize,
        active: bool,
    ) -> Result<(), String> {
        self.reset_independent_axis(axis)?;
        self.axes[axis].dormant = !active;
        Ok(())
    }

    pub(in crate::engine) fn resume_independent(
        &mut self,
        turn: IndependentTurn,
    ) -> Result<Option<IndependentStep>, String> {
        let Some(axis) = turn.due.resolve(self) else {
            return Ok(None);
        };
        let has_cast = turn.has_cast(self);
        Ok(Some(match self.independents.get_mut(turn.id) {
            IndependentAction::Scheduled(slot) => {
                let actors = slot.actors.take().ok_or("event has no source")?;
                self.axes[axis].invalidate_ready_position()?;
                self.timeline.forget_ready(axis);
                self.axes[axis].dormant = true;
                if !has_cast {
                    return Ok(None);
                }
                IndependentStep::Scheduled(*slot, actors)
            }
            IndependentAction::SharedPhase(i, _) => {
                let phase = *i;
                self.start_phase_axis(axis, false)?;
                IndependentStep::PhaseExpired(phase)
            }
            IndependentAction::Starskiff(_) => IndependentStep::Starskiff(turn.id),
            IndependentAction::Moment => IndependentStep::Moment,
            IndependentAction::RevivalCountdown(_) => unreachable!("cycle boundary"),
        }))
    }

    /// 循环事件等全部施放和结束通知结清后重排。开始之后另行写入的排期优先。
    pub(in crate::engine) fn finish_independent_turn(
        &mut self,
        turn: IndependentTurn,
    ) -> Result<(), String> {
        if turn.due.0.is_current(self) {
            self.reset_independent_axis(turn.axis())?;
        }
        Ok(())
    }

    fn reset_independent_axis(&mut self, axis: usize) -> Result<(), String> {
        self.axes[axis].invalidate_ready_position()?;
        self.timeline.forget_ready(axis);
        self.axes[axis].remaining = DISTANCE;
        Ok(())
    }
}

/// 变身回合与普通轴独立计时。额度仍由变身规则扣除，选招和下一次排期一起切换。
#[derive(Clone, Default)]
pub(in crate::engine) struct FormSchedule {
    distance: f64,
    selecting: bool,
}

impl FormSchedule {
    pub(in crate::engine) fn distance(&self) -> f64 {
        self.distance
    }
    pub(in crate::engine) fn due(&self) -> bool {
        self.distance == 0.
    }
    pub(in crate::engine) fn selecting(&self) -> bool {
        self.selecting
    }
    pub(in crate::engine) fn begin_turn(&mut self) {
        self.distance = DISTANCE;
        self.selecting = true;
    }
    pub(in crate::engine) fn end_selection(&mut self) {
        self.selecting = false;
    }
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn form_wait(&self) -> Result<Option<f64>, String> {
        let Some(form) = &self.form else {
            return Ok(None);
        };
        let speed = self.form_speed(form);
        if speed <= 0. || !speed.is_finite() {
            return Err("invalid transformation speed".into());
        }
        Ok(Some(finite(
            form.schedule.distance / speed,
            "transformation wait",
        )?))
    }

    pub(super) fn advance_form(&mut self, delta: f64) {
        let Some(speed) = self.form.as_ref().map(|f| self.form_speed(f)) else {
            return;
        };
        if let Some(form) = &mut self.form {
            form.schedule.distance = if form.schedule.distance / speed <= delta {
                0.
            } else {
                (form.schedule.distance - speed * delta).max(0.)
            };
        }
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod tests {
    use super::*;

    /// 开场的排期与正式轴使用同一声明，分支改期只改变自己的时钟。
    #[test]
    fn opening_schedule_survives_registration_and_forks_independently() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        scene
            .mechanics
            .scheduled_events
            .push(crate::model::ScheduledEvent {
                id: "relay".into(),
                speed: 100.,
                enemy: false,
                effects: vec![],
            });
        scene.allies[0].actions[0]
            .effects
            .push(Effect::ScheduleEvent {
                id: "relay".into(),
                delay: Some(0.25),
            });
        let Effect::ScheduleEvent { id, delay } =
            scene.allies[0].actions[0].effects.last().unwrap()
        else {
            unreachable!()
        };
        let mut root = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        root.prepare_scheduled_events().unwrap();
        root.schedule_event(UnitId(0), id, *delay).unwrap();
        root.spawn_independents().unwrap();
        let mut branch = root.clone();
        branch.schedule_event(UnitId(0), id, Some(0.5)).unwrap();
        let first = root.axes.last().unwrap();
        let second = branch.axes.last().unwrap();
        assert_eq!(first.id(), &EventId::Axis("relay".into()));
        assert!(std::ptr::eq(first.id(), second.id()));
        assert_eq!(first.remaining(), 2500.);
        assert_eq!(second.remaining(), 5000.);
    }

    #[test]
    fn resumed_event_and_old_completion_cannot_consume_a_replacement_schedule() {
        let mut scene = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        scene
            .mechanics
            .scheduled_events
            .push(crate::model::ScheduledEvent {
                id: "clock".into(),
                speed: 100.,
                enemy: false,
                effects: vec![],
            });
        let mut state = State::new(State::prepare(&scene, StandardDamage).unwrap(), 1, false);
        state.prepare_scheduled_events().unwrap();
        state.spawn_independents().unwrap();
        let owner = UnitId(0);
        state
            .schedule_event(owner, &scene.mechanics.scheduled_events[0].id, Some(0.))
            .unwrap();
        let next = |state: &mut State<'_, StandardDamage>| {
            let axis::Next::Act(due) = state.advance_to_next_axis().unwrap() else {
                panic!("expected a scheduled event")
            };
            let Some(timeline::AxisStart::Independent(turn)) = state.begin_axis_turn(due).unwrap()
            else {
                panic!("expected an independent turn")
            };
            turn
        };
        let paused = next(&mut state);
        // 相同轴位、排期者和距离仍然是新排期。
        state
            .schedule_event(owner, &scene.mechanics.scheduled_events[0].id, Some(0.))
            .unwrap();
        state.act_independent(paused).unwrap();
        assert_eq!(state.actions, 0);
        let replacement = next(&mut state);
        assert_eq!(replacement.axis(), paused.axis());
        state.act_independent(replacement).unwrap();
        assert_eq!(state.actions, 1);
        assert!(state.axes[replacement.axis()].dormant());

        state
            .schedule_event(owner, &scene.mechanics.scheduled_events[0].id, Some(0.25))
            .unwrap();
        state.finish_independent_turn(paused).unwrap();
        state.act_independent(replacement).unwrap();
        assert_eq!(state.actions, 1);
        let axis = &state.axes[replacement.axis()];
        assert_eq!(axis.remaining(), 2500.);
        assert!(!axis.dormant());
    }
}

#[cfg(all(test, feature = "diagnostics"))]
mod dynamic_effects {
    use super::*;
    use crate::model::links::Battle;

    #[test]
    fn cloned_branch_accepts_fresh_names_and_rejects_unknown_axes() -> Result<(), String> {
        let mut s = crate::diagnostics::ScenarioFile::from_slice(include_bytes!(
            "../../../examples/duel.json"
        ))
        .unwrap()
        .battle;
        s.mechanics
            .scheduled_events
            .push(crate::model::ScheduledEvent {
                id: "relay".into(),
                speed: 100.,
                enemy: false,
                effects: vec![],
            });
        let mut state = State::new(State::prepare(&s, StandardDamage)?, 1, false);
        state.prepare_scheduled_events()?;
        state.spawn_independents()?;
        let mut branch = state.clone();
        let mut apply = |effect| Battle::apply(&mut branch, UnitId(0), "runtime", None, effect);
        apply(Effect::ScheduleEvent {
            id: String::from("relay"),
            delay: Some(0.25),
        })?;
        for effect in [
            Effect::ScheduleEvent {
                id: "absent".into(),
                delay: None,
            },
            Effect::SetSharedPhase {
                key: "absent".into(),
                active: true,
            },
            Effect::ControlSummon {
                id: "absent".into(),
                active: true,
                immediate: false,
            },
            Effect::DeploySingleUseSummon {
                action: "absent".into(),
                immediate: false,
            },
        ] {
            let error = apply(effect).expect_err("unknown name must be rejected");
            assert!(error.contains("absent"), "{error}");
        }
        Ok(())
    }
}
