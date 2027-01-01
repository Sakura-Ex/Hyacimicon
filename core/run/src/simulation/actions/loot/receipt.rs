//! 已签发名单的逐怪回执。战斗驱动按出场编号回传，运营侧匹配本次尝试的掉落。
use super::{DropTrigger, EnemyLineup, Error, SpawnId};

/// 一只预定敌人在本次战斗中的结果。最低生命比例用 0 到 1 的小数，含开场生命。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpawnOutcome {
    /// 尚未入场。
    Pending,
    /// 存活，包括还会返回的单位。
    Active {
        /// 从入场至当前观察点的最低生命比例，使用 `0.0..=1.0` 的有限小数。
        min_hp_ratio: f64,
    },
    /// 逃跑或其他永久退场。
    Exited {
        /// 永久退场前曾达到的最低生命比例，使用 `0.0..=1.0` 的有限小数。
        min_hp_ratio: f64,
    },
    /// 完成全部阶段且永久阵亡。
    Defeated,
}

impl SpawnOutcome {
    fn minimum(self) -> Option<f64> {
        match self {
            Self::Pending => None,
            Self::Active { min_hp_ratio } | Self::Exited { min_hp_ratio } => Some(min_hp_ratio),
            Self::Defeated => Some(0.),
        }
    }
}

impl crate::route::session::BattleInput {
    /// 按本次尝试的逐怪记录列出已触发的固定掉落。
    ///
    /// 每个原始出场编号需提供一项 [`SpawnOutcome`]。结果含编号、触发条件和品质。
    /// 按进度发放的奖励留到结算时判定。需要一起查看投资矿时使用 [`Self::crystal_snapshot`]。
    ///
    /// # 错误
    ///
    /// 缺少敌人名单、出场记录不完整、编号重复或最低生命比例越界时返回 [`Error::InvalidDropReceipt`]。
    /// 更正记录后可以重新查询。
    ///
    /// ```
    /// # use run_core::route::session::ActionResult;
    /// # use run_core::simulation::{Operation, RunSession};
    /// use run_core::simulation::SpawnOutcome;
    /// # let mut game = RunSession::new(42);
    /// # game.submit(game.decision().0, Operation::Choose(0))?;
    /// # let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start)?
    /// #     else { unreachable!() };
    /// # let input = game.battle_input(start.id).unwrap();
    /// let group = input.opponents.as_ref().unwrap();
    /// let pending: Vec<_> = group.members.iter()
    ///     .map(|enemy| (enemy.id, SpawnOutcome::Pending))
    ///     .collect();
    /// let on_entry = input.dropped_crystals(&pending)?;
    /// assert_eq!(on_entry, input.dropped_crystals(&pending)?);
    /// # Ok::<(), run_core::simulation::Error>(())
    /// ```
    pub fn dropped_crystals(
        &self,
        results: &[(SpawnId, SpawnOutcome)],
    ) -> Result<Vec<super::DropRule>, Error> {
        Ok(self.crystal_snapshot(results)?.fixed)
    }

    /// 同时查看已触发的固定掉落和投资矿。重复查询保留局面和奖励。
    ///
    /// 每个原始出场编号恰好出现一次，尚未入场的敌人填写 [`SpawnOutcome::Pending`]。
    /// 固定掉落按签发顺序列出。投资矿取决于本次尝试的永久击败数。
    ///
    /// # 错误
    ///
    /// 没有敌人名单、触发条件指向名单外的出场编号，或回执中的编号、数量和生命比例有误时，
    /// 返回 [`Error::InvalidDropReceipt`]。
    ///
    /// ```
    /// # use run_core::route::session::ActionResult;
    /// # use run_core::simulation::{Operation, RunSession};
    /// use run_core::simulation::{Error, SpawnOutcome};
    /// # let mut game = RunSession::new(42);
    /// # game.submit(game.decision().0, Operation::Choose(0))?;
    /// # let ActionResult::Battle(start) = game.submit(game.decision().0, Operation::Start)?
    /// #     else { unreachable!() };
    /// # let input = game.battle_input(start.id).unwrap();
    /// let group = input.opponents.as_ref().unwrap();
    /// let pending: Vec<_> = group.members.iter()
    ///     .map(|enemy| (enemy.id, SpawnOutcome::Pending))
    ///     .collect();
    /// assert!(input.crystal_snapshot(&pending)?.investment.is_empty());
    /// assert_eq!(input.crystal_snapshot(&pending[1..]), Err(Error::InvalidDropReceipt));
    /// # Ok::<(), Error>(())
    /// ```
    pub fn crystal_snapshot(
        &self,
        results: &[(SpawnId, SpawnOutcome)],
    ) -> Result<super::CrystalSnapshot, Error> {
        let group = self.opponents.as_ref().ok_or(Error::InvalidDropReceipt)?;
        let receipt = SpawnReceipt::new(group, results)?;
        let mut drops = Vec::new();
        for &rule in &self.drop_rules {
            let id = match rule.trigger {
                DropTrigger::ProgressAtLeast(_) => continue,
                DropTrigger::Replaced(id)
                | DropTrigger::Exit(id)
                | DropTrigger::Defeat(id)
                | DropTrigger::HpAtMost(id, _) => id,
            };
            if usize::from(id.0) >= group.members.len() {
                return Err(Error::InvalidDropReceipt);
            }
            if receipt.triggered(rule.trigger, 0.) {
                drops.push(rule);
            }
        }
        let count = receipt.kills();
        Ok(super::CrystalSnapshot {
            fixed: drops,
            investment: self
                .kill_drops
                .iter()
                .copied()
                .take_while(|drop| usize::from(drop.kill) <= count)
                .collect(),
        })
    }
}

pub(super) struct SpawnReceipt(Vec<SpawnOutcome>);

impl SpawnReceipt {
    /// 编号由当次名单从零连续签发。按编号还原顺序，禁止遗漏、重复和额外的召唤单位。
    pub(super) fn new(
        lineup: &EnemyLineup,
        results: &[(SpawnId, SpawnOutcome)],
    ) -> Result<Self, Error> {
        if results.len() != lineup.members.len() {
            return Err(Error::InvalidDropReceipt);
        }
        let mut seen = vec![false; results.len()];
        let mut outcomes = vec![SpawnOutcome::Pending; results.len()];
        for &(id, outcome) in results {
            let i = usize::from(id.0);
            if lineup.members.get(i).map(|spawn| spawn.id) != Some(id)
                || seen[i]
                || outcome
                    .minimum()
                    .is_some_and(|hp| !(0.0..=1.0).contains(&hp))
            {
                return Err(Error::InvalidDropReceipt);
            }
            seen[i] = true;
            outcomes[i] = outcome;
        }
        Ok(Self(outcomes))
    }

    pub(super) fn kills(&self) -> usize {
        self.0
            .iter()
            .filter(|v| **v == SpawnOutcome::Defeated)
            .count()
    }

    pub(super) fn triggered(&self, trigger: DropTrigger, progress: f64) -> bool {
        let at = |id: SpawnId| self.0[usize::from(id.0)];
        match trigger {
            // 计划在开战时已经核实替换，原单位的奖励独立于新单位的战果。
            DropTrigger::Replaced(_) => true,
            DropTrigger::Exit(id) => {
                matches!(at(id), SpawnOutcome::Exited { .. } | SpawnOutcome::Defeated)
            }
            DropTrigger::Defeat(id) => at(id) == SpawnOutcome::Defeated,
            DropTrigger::HpAtMost(id, threshold) => at(id)
                .minimum()
                .is_some_and(|hp| hp <= f64::from(threshold) / 100.),
            DropTrigger::ProgressAtLeast(minimum) => progress >= f64::from(minimum),
        }
    }
}
