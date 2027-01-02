//! 同一模板的具名轴各自持有一份排期。所有写入都经由时间线维护距离和就绪顺序。
use super::super::operations::TargetValidity;
use super::*;
use crate::model::{EventActors, EventInstance, EventRetiming, EventSelector};

#[derive(Clone, Copy)]
pub(in crate::engine) struct EventSlot {
    template: usize,
    instance: Option<usize>,
    pub(super) enemy: bool,
    pub(in crate::engine) actors: Option<EventActors>,
}

impl EventSlot {
    fn config(self, m: &Mechanics) -> Option<&EventInstance> {
        self.instance.map(|i| &m.event_instances[i])
    }

    fn name(self, m: &Mechanics) -> &str {
        self.config(m)
            .map_or(&m.scheduled_events[self.template].id, |e| &e.id)
    }
}

/// 开场排期发生在正式轴表组装前，两个阶段共用同一套定位和写入。
#[derive(Clone, Copy)]
struct Position {
    index: usize,
    id: IndependentId,
    slot: EventSlot,
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(in crate::engine) fn prepare_scheduled_events(&mut self) -> Result<(), String> {
        let m = self.rules();
        let mut templates = HashMap::new();
        for (i, e) in m.scheduled_events.iter().enumerate() {
            if templates.insert(e.id.as_str(), i).is_some()
                || e.id.trim().is_empty()
                || !state::has_finite_wait(DISTANCE, e.speed)
            {
                return Err(format!("invalid independent event {}", e.id));
            }
            self.register_event(i, None);
        }
        let mut names = std::collections::HashSet::new();
        for (i, e) in m.event_instances.iter().enumerate() {
            let Some(&template) = templates.get(e.template.as_str()) else {
                return Err(format!("unknown event template {}", e.template));
            };
            if e.id.trim().is_empty()
                || templates.contains_key(e.id.as_str())
                || !names.insert(&e.id)
            {
                return Err(format!("invalid independent event {}", e.id));
            }
            self.register_event(template, Some(i));
        }
        Ok(())
    }

    fn register_event(&mut self, template: usize, instance: Option<usize>) {
        let m = self.rules();
        let e = &m.scheduled_events[template];
        let slot = EventSlot {
            template,
            instance,
            enemy: e.enemy,
            actors: None,
        };
        let id = self
            .independents
            .register(IndependentAction::Scheduled(slot));
        let axis = id
            .axis(slot.name(m), &self.axis_definitions, e.speed)
            .initially_dormant(true);
        self.independents.opening_axes.push(axis);
    }

    fn event_position(&self, index: usize) -> Option<Position> {
        let axis = self
            .axes
            .get(index)
            .or_else(|| self.independents.opening_axes.get(index - self.axes.len()))?;
        let AxisKind::Independent(id) = axis.kind() else {
            return None;
        };
        let IndependentAction::Scheduled(slot) = *self.independents.get(id) else {
            return None;
        };
        Some(Position { index, id, slot })
    }

    fn event_axis_mut(&mut self, index: usize) -> &mut Axis {
        let n = self.axes.len();
        if index < n {
            &mut self.axes[index]
        } else {
            &mut self.independents.opening_axes[index - n]
        }
    }

    fn named_event(&self, name: &str) -> Result<Position, String> {
        let missing = || format!("unknown event {name}");
        let key = self.listeners.names.lookup(name).ok_or_else(missing)?;
        let index = self
            .axes
            .iter()
            .chain(&self.independents.opening_axes)
            .position(|a| a.name() == Some(key))
            .ok_or_else(missing)?;
        self.event_position(index)
            .ok_or_else(|| "expected scheduled event".into())
    }

    fn select_event(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        event: &EventSelector,
    ) -> Result<Option<Position>, String> {
        let (template, owner) = match event {
            EventSelector::Instance(name) => {
                let pos = self.named_event(name)?;
                return Ok(pos.slot.actors.map(|_| pos));
            }
            EventSelector::Earliest { template, owner } => (template, owner),
        };
        let rule = self.named_event(template)?.slot;
        if rule.instance.is_some() {
            return Err("expected an event template".into());
        }
        let owner = if let Some(target) = owner {
            let Some(id) = self.effect_binding(actor, action, *target, TargetValidity::Living)?
            else {
                return Ok(None);
            };
            Some(id)
        } else {
            None
        };
        Ok(self
            .axes
            .iter()
            .chain(&self.independents.opening_axes)
            .enumerate()
            .filter_map(|(i, axis)| {
                let pos = self.event_position(i)?;
                let actors = pos.slot.actors?;
                (pos.slot.template == rule.template && owner.is_none_or(|id| actors.owner == id))
                    .then_some((pos, axis.travel_av()?))
            })
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(pos, _)| pos))
    }

    fn bind_event(&mut self, mut pos: Position, actors: Option<EventActors>) {
        pos.slot.actors = actors;
        *self.independents.get_mut(pos.id) = IndependentAction::Scheduled(pos.slot);
    }

    pub(in crate::engine) fn schedule_event(
        &mut self,
        actor: UnitId,
        name: &str,
        delay: Option<f64>,
    ) -> Result<(), String> {
        let pos = self.named_event(name)?;
        let actors = delay.map(|_| EventActors {
            owner: actor,
            panel: actor,
        });
        if actors.is_some() {
            self.update_event_speed(pos, actor, true)?;
        }
        self.event_axis_mut(pos.index).schedule_event(delay)?;
        self.bind_event(pos, actors);
        Ok(())
    }

    pub(in crate::engine) fn advance_event(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        event: &EventSelector,
        fraction: f64,
    ) -> Result<(), String> {
        check_nonnegative(fraction, "invalid independent advance")?;
        if let Some(pos) = self.select_event(actor, action, event)? {
            if pos.index < self.axes.len() {
                self.advance_event_axis(pos.index, fraction);
            } else {
                self.event_axis_mut(pos.index)
                    .advance_event_distance(fraction);
            }
        }
        Ok(())
    }

    pub(in crate::engine) fn transfer_event(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        event: &EventSelector,
        owner: Target,
        panel: Option<Target>,
    ) -> Result<(), String> {
        let Some(pos) = self.select_event(actor, action, event)? else {
            return Ok(());
        };
        let Some(owner) = self.effect_binding(actor, action, owner, TargetValidity::Living)? else {
            return Ok(());
        };
        let panel = match panel {
            Some(target) => {
                let Some(id) =
                    self.effect_binding(actor, action, target, TargetValidity::Living)?
                else {
                    return Ok(());
                };
                id
            }
            None => owner,
        };
        self.update_event_speed(pos, owner, false)?;
        self.bind_event(pos, Some(EventActors { owner, panel }));
        Ok(())
    }

    pub(in crate::engine) fn refresh_event_speeds(&mut self) -> Result<(), String> {
        if self.rules().event_instances.is_empty() {
            return Ok(());
        }
        for index in 0..self.axes.len() + self.independents.opening_axes.len() {
            let Some(pos) = self.event_position(index) else {
                continue;
            };
            if let Some(actors) = pos.slot.actors.filter(|a| self.units[a.owner].alive()) {
                self.update_event_speed(pos, actors.owner, false)?;
            }
        }
        Ok(())
    }

    fn update_event_speed(
        &mut self,
        pos: Position,
        owner: UnitId,
        reset: bool,
    ) -> Result<(), String> {
        let Some(e) = pos.slot.config(self.rules()) else {
            return Ok(());
        };
        let Some(value) = &e.speed else { return Ok(()) };
        let speed = self.evaluate(owner, value)?;
        let keep = !reset && e.retiming == EventRetiming::KeepDeadline;
        self.event_axis_mut(pos.index).retime_event(speed, keep)
    }

    pub(in crate::engine) fn retire_event(
        &mut self,
        actor: UnitId,
        action: EffectOrigin<'_>,
        event: &EventSelector,
        silent: bool,
    ) -> Result<(), String> {
        let Some(pos) = self.select_event(actor, action, event)? else {
            return Ok(());
        };
        let Some(actors) = pos.slot.actors else {
            return Ok(());
        };
        self.event_axis_mut(pos.index).schedule_event(None)?;
        self.bind_event(pos, None);
        if !silent {
            self.notify_retired(pos.slot, actors.owner)?;
        }
        Ok(())
    }

    fn notify_retired(&mut self, slot: EventSlot, owner: UnitId) -> Result<(), String> {
        let m = self.rules();
        if slot.config(m).is_some_and(|e| e.notify_removal) {
            self.dispatch(
                BattleEvent::EventRetired,
                Some(owner),
                Some(slot.name(m).into()),
            )?;
        }
        Ok(())
    }

    pub(in crate::engine) fn visible_event(&self, index: usize) -> Option<EventActors> {
        let actors = self.event_position(index)?.slot.actors?;
        Some(EventActors {
            owner: self.public_ids.unit(actors.owner),
            panel: self.public_ids.unit(actors.panel),
        })
    }

    pub(in crate::engine) fn scheduled_panel(&self, actor: UnitId) -> Option<state::UnitLife> {
        let (owner, life) = self.independents.event_panel?;
        (actor == owner && self.event_depth == 0).then_some(life)
    }

    pub(super) fn run_scheduled(
        &mut self,
        axis: usize,
        slot: EventSlot,
        actors: EventActors,
    ) -> Result<(), String> {
        let m = self.rules();
        let event = &m.scheduled_events[slot.template];
        let EventActors { owner, panel } = actors;
        let executor = self.unit_life(owner);
        let life = self.unit_life(panel);
        self.run_axis_action(axis, slot.name(m), |state, _, action| {
            if !executor.living(state) || !life.living(state) {
                return Ok(());
            }
            let previous = state.independents.event_panel.replace((owner, life));
            let result = state.with_instance_attack(owner, action, false, |state| {
                state.apply_effects(owner, action, &event.effects)
            });
            state.independents.event_panel = previous;
            result
        })?;
        self.notify_retired(slot, owner)
    }
}
