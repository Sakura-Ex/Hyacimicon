//! 独立行动实体由本场战斗登记。轴位负责排期，实体持有机制状态。
use super::*;
use starskiff::StarskiffState;

#[derive(Clone, Copy)]
#[repr(transparent)]
pub(super) struct IndependentId(usize);

pub(super) enum IndependentAction {
    Starskiff(StarskiffState),
}

#[derive(Default)]
pub(super) struct Independents {
    entries: Vec<IndependentAction>,
}

impl Independents {
    pub(super) fn capacity_for(input: &Scenario) -> usize {
        usize::from(input.mechanics.starskiff.is_some())
    }

    pub(super) fn get_mut(&mut self, id: IndependentId) -> &mut IndependentAction {
        &mut self.entries[id.0]
    }
}

impl<'a, F: DamageFormula> State<'a, F> {
    pub(super) fn spawn_independents(&mut self) -> Result<(), String> {
        self.spawn_starskiff()
    }

    pub(super) fn register_independent(
        &mut self,
        name: &'a str,
        speed: f64,
        action: IndependentAction,
    ) -> usize {
        let id = IndependentId(self.independents.entries.len());
        self.independents.entries.push(action);
        let axis = self.axes.len();
        self.axes
            .push(Axis::independent(name, speed, AxisKind::Independent(id)));
        axis
    }

    pub(super) fn act_independent(&mut self, id: IndependentId, axis: usize) -> Result<(), String> {
        match &self.independents.entries[id.0] {
            IndependentAction::Starskiff(_) => self.act_starskiff(id, axis),
        }
    }

    pub(super) fn record_independent_damage(
        &mut self,
        actor: usize,
        action: &str,
        amount: f64,
    ) -> Result<(), String> {
        for i in 0..self.independents.entries.len() {
            let id = IndependentId(i);
            match &self.independents.entries[i] {
                IndependentAction::Starskiff(_) => {
                    self.record_starskiff_damage(id, actor, action, amount)?
                }
            }
        }
        Ok(())
    }
}
