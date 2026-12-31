//! 已签发名单的逐怪回执。战斗驱动按出场编号回传，运营侧匹配本次尝试的掉落。
use super::{DropTrigger, EnemyLineup, Error, SpawnId};

/// 一只预定敌人在本次战斗中的结果。最低生命比例用 0 到 1 的小数，含开场生命。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum SpawnOutcome {
    /// 尚未入场。
    Pending,
    /// 存活，包括还会返回的单位。
    Active { min_hp_ratio: f64 },
    /// 逃跑或其他永久退场。
    Exited { min_hp_ratio: f64 },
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

impl crate::session::BattleInput {
    /// 根据本次尝试中已经观察到的出场结果，列出已经触发的固定掉落。含投资矿的结果见 [Self::crystal_snapshot]。
    /// 只显示编号、触发条件和品质。按结算进度发放的奖励留到战后核算。
    ///
    /// ```
    /// # use run_core::{session::BattleInput,simulation::{SpawnOutcome,Error}};
    /// # fn inspect(input:&BattleInput)->Result<(),Error>{
    /// let group=input.opponents.as_ref().unwrap();
    /// let pending:Vec<_>=group.members.iter().map(|m|(m.id,SpawnOutcome::Pending)).collect();
    /// let on_entry=input.dropped_crystals(&pending)?;
    /// assert_eq!(on_entry,input.dropped_crystals(&pending)?);
    /// # Ok(()) }
    /// ```
    pub fn dropped_crystals(
        &self,
        results: &[(SpawnId, SpawnOutcome)],
    ) -> Result<Vec<super::DropRule>, Error> {
        Ok(self.crystal_snapshot(results)?.fixed)
    }

    /// 同时查看敌人预定的掉落和本次尝试触发的投资矿。重复读取同一回执结果相同。
    /// 奖励内容保留到备战开启，未入场、仍存活和逃跑的敌人都不计入击败。
    ///
    /// ```
    /// # use run_core::{session::BattleInput,simulation::{SpawnOutcome,Error}};
    /// # fn inspect(input:&BattleInput)->Result<(),Error>{
    /// let group = input.opponents.as_ref().unwrap();
    /// let pending: Vec<_> = group.members.iter().map(|m| (m.id, SpawnOutcome::Pending)).collect();
    /// assert!(input.crystal_snapshot(&pending)?.investment.is_empty());
    /// # Ok(()) }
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

    pub(super) fn entered(&self, id: SpawnId) -> bool {
        self.0[usize::from(id.0)] != SpawnOutcome::Pending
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
