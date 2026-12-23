//! 独立行动实体由本场战斗登记。轴位负责排期，实体持有机制状态。
use super::*;
use starskiff::StarskiffState;

#[derive(Clone, Copy)]
#[repr(transparent)]
pub(super) struct IndependentId(usize);

/// 独立实体拥有自己的机制状态，由轴位或战斗事件驱动。
///
/// 星槎和阿哈时刻到点执行自身行为。复活倒计时响应死亡，使用现有轮次轴。
/// 独立实体的事件入口由此模块分派，普通单位与传统召唤物的配置监听使用 [Trigger]。
#[derive(Clone)]
pub(super) enum IndependentAction {
    Starskiff(StarskiffState),
    Moment,
    RevivalCountdown(currency_wars::revival::RevivalCountdown),
}

#[derive(Clone, Default)]
pub(super) struct Independents {
    entries: Vec<IndependentAction>,
    pub(super) punchlines: f64,
    pub(super) moment_speed: f64,
    pub(super) performers: Vec<usize>,
    pub(super) bangers: Vec<(usize, f64, u8)>,
    pub(super) moment_damage: Option<f64>,
    pub(super) extra_moments: std::collections::VecDeque<f64>,
    pub(super) extra_points: Option<f64>,
}

impl Independents {
    pub(super) fn capacity_for(input: &Scenario) -> usize {
        usize::from(input.mechanics.starskiff.is_some())
            + usize::from(input.mechanics.aha_moment.is_some())
    }

    pub(super) fn register(&mut self, action: IndependentAction) -> IndependentId {
        let id = IndependentId(self.entries.len());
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
        self.spawn_moment()
    }

    pub(super) fn register_independent(
        &mut self,
        name: &'a str,
        speed: f64,
        action: IndependentAction,
    ) -> usize {
        let id = self.independents.register(action);
        self.append_axis(Axis::new(name, speed, AxisKind::Independent(id)))
    }

    pub(super) fn act_independent(&mut self, id: IndependentId, axis: usize) -> Result<(), String> {
        match &self.independents.entries[id.0] {
            IndependentAction::Starskiff(_) => self.act_starskiff(id, axis),
            IndependentAction::Moment => self.act_moment(axis),
            IndependentAction::RevivalCountdown(_) => unreachable!("cycle boundary"),
        }
    }

    /// 死亡监听全部结束后，独立单位可以响应仍处于无法战斗状态的目标。
    pub(super) fn notify_independent_death(
        &mut self,
        target: usize,
        action: &str,
    ) -> Result<bool, String> {
        for i in 0..self.independents.entries.len() {
            let id = IndependentId(i);
            match self.independents.get(id) {
                IndependentAction::RevivalCountdown(_) => {
                    if self.revive_from_countdown(id, target, action)? {
                        return Ok(true);
                    }
                }
                IndependentAction::Starskiff(_) | IndependentAction::Moment => {}
            }
        }
        Ok(false)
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
                IndependentAction::Moment | IndependentAction::RevivalCountdown(_) => {}
                IndependentAction::Starskiff(_) => {
                    self.record_starskiff_damage(id, actor, action, amount)?
                }
            }
        }
        Ok(())
    }
}
