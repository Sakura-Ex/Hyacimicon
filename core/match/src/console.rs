use crate::{BattleStart, MatchSession};
use battle_core::model::{Mechanics, Scenario, Unit, UnitResult};
use run_core::{CrystalDrop, session::AttemptId};
use std::collections::{BTreeMap, BTreeSet};

/// 安装阵容前确定的扑满实例。唯一敌人沿用原编号，同名敌人按替换位置分配独立编号。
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
    mechanics.resources.remove(id);
    mechanics.mind_control_resistant.remove(id);
    mechanics.mind_control_hits.remove(id);
    mechanics.mind_control_fallback.remove(id);
    mechanics.mind_control_excluded.remove(id);
    mechanics.shield_bonuses.remove(id);
    mechanics.inactive_turns.remove(id);
    mechanics.trigger_only_ultimates.remove(id);
    mechanics.uninterruptible_extra_turns.remove(id);
    mechanics.turn_ticks_on_actor.remove(id);
    mechanics.auto_skip_with_modifier.remove(id);
    mechanics.action_modifier_requirements.remove(id);
    mechanics.request_only_actions.remove(id);
    mechanics.resource_forms.remove(id);
    mechanics.ultimate_priority.remove(id);
    for triggers in
        std::iter::once(&mut mechanics.triggers).chain(mechanics.priority_triggers.values_mut())
    {
        triggers.retain(|trigger| trigger.owner != id && trigger.subject.as_deref() != Some(id));
    }
    mechanics
        .persistent_listeners
        .retain(|rule| rule.owner != id);
    if let Some(rule) = &mut mechanics.hp_occupation {
        rule.excluded.remove(id);
    }
}

impl ConsoleTrotters {
    /// 按波次和波内顺序逐个判定。每只扑满继承所在位置的挑战权重。
    /// 同名组中仍有原敌人时保留共享规则，最后一只被替换后才清理该组。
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
            let mut remaining = BTreeMap::<String, usize>::new();
            for enemy in scene.waves.iter().flatten() {
                *remaining.entry(enemy.id.clone()).or_default() += 1;
            }
            let m = &mut scene.mechanics;
            let mut reserved: BTreeSet<_> = remaining.keys().cloned().collect();
            reserved.extend(scene.allies.iter().map(|u| u.id.clone()));
            reserved.extend(m.challenge_weights.keys().cloned());
            reserved.extend(m.memosprites.iter().map(|s| s.unit.id.clone()));
            reserved.extend(m.traditional_summons.iter().map(|s| s.id.clone()));
            reserved.extend(m.transformations.values().map(|t| t.entity_id.clone()));
            reserved.extend(m.opening_battle_event.iter().map(|e| e.id.clone()));
            reserved.extend(m.starskiff.iter().map(|s| s.id.clone()));
            for (index, enemy) in scene.waves.iter_mut().flatten().enumerate() {
                if below(100) < usize::from(chance) {
                    let mut trotter = template(enemy);
                    let id = &enemy.id;
                    let left = remaining.get_mut(id).expect("counted planned enemy");
                    *left -= 1;
                    if *left == 0 {
                        // 唯一实例或整组最后一次替换可直接沿用原编号和权重。
                        trotter.id.clone_from(id);
                        clear_enemy(m, id);
                    } else {
                        let mut fresh = format!("{id}/trotter/{index}");
                        while !reserved.insert(fresh.clone()) {
                            fresh.push('_');
                        }
                        if let Some(&weight) = m.challenge_weights.get(id) {
                            m.challenge_weights.insert(fresh.clone(), weight);
                        }
                        trotter.id = fresh;
                    }
                    ids.push(trotter.id.clone());
                    *enemy = trotter;
                }
            }
        }
        Ok(Self {
            attempt: start.id,
            ids,
        })
    }

    /// 按替换顺序返回战果中用于判定击杀的实例编号。
    pub fn ids(&self) -> &[String] {
        &self.ids
    }

    /// 逐只按替换后的实例编号核对击杀，掉落与其他奖励一起交给 `finish_battle`。
    /// 未出场、逃走或仍存活的扑满无掉落。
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
