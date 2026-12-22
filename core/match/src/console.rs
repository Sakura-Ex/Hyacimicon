use crate::{BattleStart, MatchSession};
use battle_core::model::{Mechanics, Scenario, Unit, UnitResult};
use run_core::{CrystalDrop, session::AttemptId};

/// 替换发生在安装阵容前。保留实例编号以沿用该敌人的节点进度权重。
#[derive(Debug)]
pub struct ConsoleTrotters {
    attempt: AttemptId,
    ids: Vec<String>,
}

// 保留槽位的进度权重和波次配置，移除原敌人按实例登记的规则。
fn clear_enemy(mechanics: &mut Mechanics, id: &str) {
    mechanics.elite_enemies.remove(id);
    mechanics.boss_enemies.remove(id);
    mechanics.enemy_phases.remove(id);
    mechanics.toughness.remove(id);
    mechanics.max_toughness.remove(id);
    mechanics.toughness_recovery.remove(id);
    mechanics.natural_weaknesses.remove(id);
    mechanics.element_profiles.remove(id);
    mechanics.base_attack.remove(id);
    mechanics.base_speed.remove(id);
    mechanics.base_defense.remove(id);
    mechanics.dynamic_values.remove(id);
    mechanics.mind_control_resistant.remove(id);
    mechanics.mind_control_hits.remove(id);
    mechanics.mind_control_excluded.remove(id);
    mechanics.shield_bonuses.remove(id);
    mechanics.inactive_turns.remove(id);
    mechanics.trigger_only_ultimates.remove(id);
    mechanics.uninterruptible_extra_turns.remove(id);
    mechanics.turn_ticks_on_actor.remove(id);
    mechanics.auto_skip_with_modifier.remove(id);
    mechanics.action_modifier_requirements.remove(id);
    mechanics.request_only_actions.remove(id);
    #[expect(deprecated, reason = "替换敌人时清除原实例的旧终结技配置")]
    {
        mechanics.ultimate_resources.remove(id);
        mechanics.dynamic_ultimate_thresholds.remove(id);
        mechanics.ultimate_forms.remove(id);
    }
    mechanics.ultimate_priority.remove(id);
    mechanics.triggers.retain(|trigger| trigger.owner != id);
    if let Some(rule) = &mut mechanics.hp_occupation {
        rule.excluded.remove(id);
        rule.previous_phase
            .retain(|next, previous| next != id && previous.as_str() != id);
    }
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
                    clear_enemy(&mut scene.mechanics, &enemy.id);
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
        game: &mut MatchSession,
        results: &[UnitResult],
        mut reward: impl FnMut(&str) -> CrystalDrop,
    ) -> Result<Vec<CrystalDrop>, String> {
        game.require_attempt(self.attempt)
            .map_err(|_| "stale battle attempt")?;
        let mut killed = self
            .ids
            .iter()
            .filter(|id| {
                results.iter().any(|unit| {
                    unit.id == **id && !unit.ally && !unit.absent && !unit.alive && unit.hp <= 0.0
                })
            })
            .peekable();
        if killed.peek().is_none() {
            return Ok(Vec::new());
        }
        game.claim_trotter_drops(self.attempt)?;
        Ok(killed.map(|id| reward(id)).collect())
    }
}
