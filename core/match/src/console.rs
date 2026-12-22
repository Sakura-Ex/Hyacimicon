use crate::{BattleStart, MatchSession};
use battle_core::model::{Scenario, Unit, UnitResult};
use run_core::{CrystalDrop, session::AttemptId};

/// 替换发生在安装阵容前。保留实例编号以沿用该敌人的节点进度权重。
#[derive(Debug)]
pub struct ConsoleTrotters {
    attempt: AttemptId,
    ids: Vec<String>,
}

impl ConsoleTrotters {
    pub fn prepare(
        game: &MatchSession,
        start: &BattleStart,
        scene: &mut Scenario,
        mut below: impl FnMut(usize) -> usize,
        mut template: impl FnMut(&Unit) -> Unit,
    ) -> Result<Self, String> {
        game.require_attempt(start.id)
            .map_err(|_| "stale battle attempt")?;
        let chance = game
            .run()
            .silver_wolf_trotter_percent(game.route().current().kind);
        let mut ids = Vec::new();
        if chance != 0 {
            for enemy in scene.waves.iter_mut().flatten() {
                if below(100) < usize::from(chance) {
                    let mut trotter = template(enemy);
                    trotter.id.clone_from(&enemy.id);
                    ids.push(enemy.id.clone());
                    scene.mechanics.enemy_phases.remove(&enemy.id);
                    scene.mechanics.base_speed.remove(&enemy.id);
                    *enemy = trotter;
                }
            }
        }
        Ok(Self {
            attempt: start.id,
            ids,
        })
    }

    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// 与其余掉落一起交给 finish_battle。未出场、逃走或仍存活的扑满无掉落。
    pub fn drops(
        self,
        game: &MatchSession,
        results: &[UnitResult],
        mut reward: impl FnMut(&str) -> CrystalDrop,
    ) -> Result<Vec<CrystalDrop>, String> {
        game.require_attempt(self.attempt)
            .map_err(|_| "stale battle attempt")?;
        Ok(self
            .ids
            .iter()
            .filter(|id| {
                results.iter().any(|unit| {
                    unit.id == **id && !unit.ally && !unit.absent && !unit.alive && unit.hp <= 0.0
                })
            })
            .map(|id| reward(id))
            .collect())
    }
}
