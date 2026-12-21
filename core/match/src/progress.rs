//! Ordinary node progress from the defeat weights of a complete planned roster.

use std::collections::{BTreeMap, BTreeSet};

use battle_core::model::{Scenario, UnitResult};
use serde::{Deserialize, Serialize};

/// Caller-resolved defeat weight for one planned enemy instance.
#[derive(Debug, Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
pub struct EnemyDefeatWeight {
    /// Unique instance ID in the assembled scenario.
    pub enemy_id: String,
    /// Score for permanent defeat. Use zero for a known non-scoring enemy.
    pub weight: u32,
}

/// Integer progress supported by a settled battle observation.
#[derive(Debug, PartialEq, Eq, Serialize)]
pub struct DefeatProgress {
    /// IDs of the scoring enemies permanently defeated, sorted by instance ID.
    pub defeated_ids: Vec<String>,
    /// Score earned from these instances.
    pub defeated_weight: u64,
    /// Sum of the complete planned roster's weights, including queued enemies.
    pub total_weight: u64,
    /// Integer progress, rounded down.
    pub percent: u8,
}

impl DefeatProgress {
    /// 战斗结算按原始权重计算，整数 percent 仅供展示。
    pub fn exact_percent(&self) -> f64 {
        100.0 * self.defeated_weight as f64 / self.total_weight as f64
    }
}

/// Checked weights for a scene whose ordinary progress is based on enemy defeats.
#[derive(Debug)]
pub struct DefeatProgressPlan<'a> {
    weights: BTreeMap<&'a str, u32>,
    total_weight: u64,
}

impl<'a> DefeatProgressPlan<'a> {
    /// Validate the caller's full defeat-weight roster against the assembled waves.
    ///
    /// Every planned enemy needs an entry, including entries with zero weight.
    /// Use distinct IDs for repeated copies of a monster template. This plan is
    /// for a defeat-only rule with a positive total. The caller resolves which
    /// node rules apply and any additional progress contributions.
    pub fn new(
        scenario: &Scenario,
        weights: &'a [EnemyDefeatWeight],
    ) -> Result<Self, &'static str> {
        let mut planned = BTreeMap::new();
        for enemy in scenario.waves.iter().flatten() {
            if enemy.id.trim().is_empty()
                || planned
                    .insert(enemy.id.as_str(), enemy.initial_hp)
                    .is_some()
            {
                return Err("defeat progress requires unique nonempty planned enemy IDs");
            }
        }
        if scenario
            .allies
            .iter()
            .any(|ally| planned.contains_key(ally.id.as_str()))
        {
            return Err("planned enemy ID also belongs to an ally");
        }
        let mut total_weight = 0u64;
        let mut by_id = BTreeMap::new();
        for weight in weights {
            let id = weight.enemy_id.as_str();
            let Some(&initial_hp) = planned.get(id) else {
                return Err("defeat weight names an enemy outside the planned roster");
            };
            if weight.weight > 0 && (!initial_hp.is_finite() || initial_hp <= 0.0) {
                return Err("a scoring enemy must start with positive finite HP");
            }
            if by_id.insert(id, weight.weight).is_some() {
                return Err("duplicate enemy defeat weight");
            }
            total_weight = total_weight
                .checked_add(u64::from(weight.weight))
                .ok_or("total enemy defeat weight overflows")?;
        }
        if by_id.len() != planned.len() || total_weight == 0 {
            return Err("defeat progress requires all planned enemy weights and a positive total");
        }
        Ok(Self {
            weights: by_id,
            total_weight,
        })
    }

    /// Measure progress at a decision boundary or at the battle's conclusion.
    ///
    /// The battle snapshots retain defeated units. An absent planned instance
    /// contributes zero earned weight. An inactive scoring instance without a
    /// definite defeat returns `None` so the caller can preserve unknown progress.
    pub fn measure(&self, units: &[UnitResult]) -> Result<Option<DefeatProgress>, &'static str> {
        let mut seen = BTreeSet::new();
        let mut defeated_ids = Vec::new();
        let mut defeated_weight = 0u64;
        let mut unresolved = false;
        for unit in units.iter().filter(|unit| !unit.ally) {
            let Some(&weight) = self.weights.get(unit.id.as_str()) else {
                return Err("battle observation contains an enemy outside the planned roster");
            };
            if !seen.insert(unit.id.as_str()) {
                return Err("battle observation contains a repeated enemy instance ID");
            }
            if weight == 0 || unit.alive {
                continue;
            }
            if unit.hp != 0.0 || unit.revivals_left > 0 {
                unresolved = true;
                continue;
            }
            defeated_ids.push(unit.id.clone());
            defeated_weight += u64::from(weight);
        }
        if unresolved {
            return Ok(None);
        }
        defeated_ids.sort_unstable();
        let percent = (100 * u128::from(defeated_weight) / u128::from(self.total_weight)) as u8;
        Ok(Some(DefeatProgress {
            defeated_ids,
            defeated_weight,
            total_weight: self.total_weight,
            percent,
        }))
    }
    /// 普通击杀计分节点。中断、平局或尚未确定的击杀暂不提交运营结算。
    pub fn ordinary_result(
        &self,
        battle: &battle_core::model::BattleResult,
    ) -> Result<Option<(run_core::NodeResult, DefeatProgress)>, &'static str> {
        use battle_core::model::Outcome;
        use run_core::NodeResult;
        let result = match battle.outcome {
            Outcome::Victory => NodeResult::Win,
            Outcome::Defeat => NodeResult::Loss,
            Outcome::Draw | Outcome::Incomplete => return Ok(None),
        };
        Ok(self
            .measure(&battle.units)?
            .map(|progress| (result, progress)))
    }
}
