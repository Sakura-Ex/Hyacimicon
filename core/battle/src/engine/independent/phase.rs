//! 独立阶段持有唯一进度。单位状态用来展示进度和提供阶段属性。
use super::*;
use crate::expression::Expression;
use crate::model::SharedPhase;

#[derive(Clone, Default)]
pub(super) struct Phase {
    name: String,
    axis: Option<usize>,
    count: u32,
    active: bool,
}

impl<F: DamageFormula> State<'_, F> {
    pub(super) fn spawn_phases(&mut self) -> Result<(), String> {
        let m = &self.input.mechanics;
        for name in m.phase_members.values().flatten() {
            if !m.shared_phases.contains_key(name) {
                return Err(format!("unknown shared phase {name}"));
            }
        }
        for (i, (name, r)) in m.shared_phases.iter().enumerate() {
            if name.is_empty()
                || r.threshold == 0
                || r.gain.is_global()
                || r.exit.is_some_and(BattleEvent::is_global)
                || r.progress == r.active
                || r.speed.is_some_and(|s| !s.is_finite() || s <= 0.)
                || self
                    .axes
                    .iter()
                    .any(|a| a.id == EventId::Axis(name.clone()))
            {
                return Err(format!("invalid shared phase {name}"));
            }
            self.modifier_index.required(&r.progress)?;
            self.modifier_index.required(&r.active)?;
            let axis = r.speed.map(|s| {
                let (_, a) =
                    self.register_independent(name, s, IndependentAction::SharedPhase(i, r.enemy));
                self.axes[a].dormant = true;
                a
            });
            self.independents.phases.push(Phase {
                name: name.clone(),
                axis,
                ..Default::default()
            });
        }
        Ok(())
    }

    fn members(&self, i: usize, r: &SharedPhase) -> Vec<UnitId> {
        let name = &self.independents.phases[i].name;
        self.field
            .side(!r.enemy)
            .iter()
            .copied()
            .filter(|u| {
                let unit = &self.units[u.index()];
                unit.alive()
                    && self
                        .input
                        .mechanics
                        .phase_members
                        .get(&unit.spec.rule_id)
                        .is_some_and(|v| v.contains(name))
            })
            .collect()
    }

    fn phase_mark(&mut self, u: UnitId, id: &str, n: u32) -> Result<(), String> {
        let target = Target::SelfUnit;
        let effect = if n == 0 {
            Effect::RemoveModifier {
                id: id.into(),
                from_any_source: false,
                target,
            }
        } else {
            Effect::AddModifier {
                id: id.into(),
                stacks: Expression::Constant {
                    value: f64::from(n),
                },
                target,
            }
        };
        let summon = self.current_summon.take();
        let result = self.apply_effect(u, id.into(), &effect);
        self.current_summon = summon;
        result
    }

    pub(in crate::engine) fn phase_event(
        &mut self,
        event: BattleEvent,
        subject: Option<UnitId>,
    ) -> Result<(), String> {
        let Some(u) = subject else { return Ok(()) };
        for i in 0..self.independents.phases.len() {
            let phase = &self.independents.phases[i];
            let rule = &self.input.mechanics.shared_phases[&phase.name];
            if self.units[u.index()].ally == rule.enemy {
                continue;
            }
            let members = self.members(i, rule);
            if members.is_empty() {
                self.pending.cancel_phase(i);
                self.set_phase(i, false);
                continue;
            }
            if matches!(event, BattleEvent::EnemyEntered | BattleEvent::Revive)
                && members.contains(&u)
            {
                if phase.active {
                    self.phase_mark(u, &rule.active, 1)?
                } else if phase.count > 0 {
                    self.phase_mark(u, &rule.progress, phase.count)?
                }
                continue;
            }
            if phase.active {
                if Some(event) == rule.exit && members.contains(&u) {
                    self.phase_mark(u, &rule.active, 0)?
                }
                let mark = self.modifier_index.required(&rule.active)?;
                if !members
                    .iter()
                    .any(|m| self.units[m.index()].modifiers.contains(mark))
                {
                    self.pending.queue_phase(i, rule.priority)?;
                }
            } else if event == rule.gain && phase.count < rule.threshold {
                let count = phase.count + 1;
                self.independents.phases[i].count = count;
                for m in members {
                    self.phase_mark(m, &rule.progress, count)?
                }
                if count == rule.threshold {
                    self.pending.queue_phase(i, rule.priority)?
                }
            }
        }
        Ok(())
    }

    fn set_phase(&mut self, i: usize, active: bool) {
        let phase = &mut self.independents.phases[i];
        phase.count = 0;
        phase.active = active;
        if let Some(a) = phase.axis {
            self.axes[a].dormant = !active;
            self.axes[a].remaining = DISTANCE;
        }
    }
    pub(in crate::engine) fn switch_phase(&mut self, i: usize) -> Result<(), String> {
        let phase = &self.independents.phases[i];
        let r = &self.input.mechanics.shared_phases[&phase.name];
        let members = self.members(i, r);
        let entering = !phase.active && !members.is_empty();
        self.set_phase(i, entering);
        for u in members {
            if entering {
                self.phase_mark(u, &r.progress, 0)?
            }
            self.phase_mark(u, &r.active, u32::from(entering))?;
        }
        Ok(())
    }
    pub(super) fn expire_phase(&mut self, i: usize, axis: usize) -> Result<(), String> {
        self.axes[axis].dormant = true;
        let r = &self.input.mechanics.shared_phases[&self.independents.phases[i].name];
        self.pending.queue_phase(i, r.priority)
    }
}
