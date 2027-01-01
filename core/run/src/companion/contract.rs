//! 不死狼。4.8 GridFightPrayQuest / GridFightPrayQuestFinishWay / GridFightBonfireEventOption。
use super::{RunState, State};
use crate::{UnitId, event::BattleOutcome, items::EquipmentKind, route::session::BattlePromotion};

/// 由不死狼发布的委托编号，与奇遇伙伴的效果编号分开。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct ContractId(pub(super) u32);
impl ContractId {
    /// 返回委托在 `GridFightPrayQuest` 中的编号。
    pub fn number(self) -> u32 {
        self.0
    }

    /// 试算奖金。接取前可从茶歇选项查看，完成时只发放一次。
    pub fn reward_coins(self) -> u32 {
        match self.0 / 100 {
            108001 => 8,
            108002 => 12,
            108003 => 16,
            108004 => 20,
            108005 => 24,
            _ => 0,
        }
    }
    /// 返回完成该委托需要达到的目标值，按任务对应的资源或事件次数计量。
    pub fn goal(self) -> u32 {
        match self.0 {
            10800102 => 50,
            10800103 => 6,
            10800104 | 10800204 => 5,
            10800105 | 10800507 => 10,
            10800201 | 10800203 => 8,
            10800205 => 12,
            10800301 | 10800407 => 9,
            10800304 => 70,
            10800403 => 80,
            10800502 => 2,
            10800503 => 100,
            10800404 | 10800504 => 30,
            10800408 | 10800508 => 3,
            10800409 | 10800509 => 4,
            _ => 1,
        }
    }
}

/// 委托进度。状态目标读取当前数值，事件目标从接取后累计。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct Contract {
    /// 接取时选中的委托编号。
    pub id: ContractId,
    /// 最近一次检查时的状态值或已累计的事件数。
    pub progress: u32,
    /// 当前委托的达标门槛。
    pub goal: u32,
    /// 委托是否已结算奖励。达标后再次检查保留完成标记。
    pub complete: bool,
}
impl State {
    pub(super) fn accept(&mut self, id: ContractId) {
        self.contract = Some(Contract {
            id,
            progress: 0,
            goal: id.goal(),
            complete: false,
        });
        self.contract_attempt = None;
    }
    fn pending(&self) -> Option<u32> {
        self.contract.filter(|c| !c.complete).map(|c| c.id.0)
    }
    pub(crate) fn refresh(&mut self) {
        if let Some(c) = &mut self.contract
            && !c.complete
            && matches!(c.id.0, 10800105 | 10800205 | 10800404 | 10800504)
        {
            c.progress = c.progress.saturating_add(1);
        }
    }

    /// 返回已接取委托的进度快照，尚未接取时返回 `None`。
    pub fn contract(&self) -> Option<Contract> {
        self.contract
    }
}

impl RunState {
    pub(crate) fn begin_contract(&mut self, draw: &mut impl FnMut(usize) -> usize) {
        if self.companion.contract.is_some() {
            return;
        }
        let id = self.companion.effect();
        let count = match (id, self.companion.plane) {
            (108001, 1) | (108002, 2) => 5,
            (108003, 3) => 4,
            _ => return,
        };
        self.companion
            .accept(ContractId(id * 100 + 1 + draw(count) as u32));
        self.check_contract(true);
    }

    // 只看合成事件。购买或补给直接拿到二星不触发。
    pub(crate) fn contract_promoted(&mut self, unit: UnitId) {
        let Some(contract) = &mut self.companion.contract else {
            return;
        };
        if !contract.complete && contract.id.0 == 10800101 {
            let card = self.units.get(unit);
            if card.stars == 2 && self.traits.cost(&self.catalog, card.character).number() == 2 {
                contract.progress = 1;
            }
        }
    }

    // 签发只记录本次名单。重开、暂离、重新签发都可以覆盖，最终回执才结算。
    pub(crate) fn contract_attempt(&mut self, encounter: Option<u8>, stars: &[BattlePromotion]) {
        let spotlight = match self.companion.pending() {
            Some(10800401 | 10800501) => {
                self.companion.contract_attempt =
                    Some(u32::from(encounter.is_some_and(|n| n >= 3)));
                return;
            }
            Some(10800402) => true,
            Some(10800502) => false,
            _ => return,
        };
        self.companion.contract_attempt = Some(
            self.board
                .fielded_units()
                .filter(|&id| {
                    !self.is_summoned(id)
                        && self.combat_stars(stars, id) >= 3
                        && (!spotlight || self.holder_spotlight(id).is_some())
                })
                .count() as u32,
        );
    }

    pub(crate) fn contract_battle(&mut self, outcome: BattleOutcome) {
        let Some(c) = &mut self.companion.contract else {
            return;
        };
        if c.complete {
            return;
        }
        let perfect = outcome == BattleOutcome::Perfect;
        match c.id.0 {
            10800401 | 10800501 | 10800402 | 10800502 => {
                c.progress = self.companion.contract_attempt.take().unwrap_or(0);
            }
            10800408 | 10800508 if !perfect => c.progress += 1,
            10800409 | 10800509 => c.progress = if perfect { c.progress + 1 } else { 0 },
            _ => return,
        }
        self.check_contract(false);
    }

    pub(crate) fn check_contract(&mut self, entry: bool) {
        let Some(mut c) = self.companion.contract else {
            return;
        };
        if c.complete {
            return;
        }
        c.progress = match c.id.0 {
            10800102 | 10800304 | 10800403 | 10800503 => self.economy.coins(),
            10800103 | 10800201 | 10800301 | 10800203 | 10800303 if !entry => return,
            10800103 | 10800201 | 10800301 | 10800407 | 10800507 => u32::from(self.economy.level()),
            10800104 => u32::from(self.active_traits(true)),
            10800202 => u32::from(self.has_gold_trait()),
            10800203 => self.worn_advanced(),
            10800204 => self.win_streak(),
            10800302 => u32::from(
                self.board
                    .fielded_units()
                    .any(|id| self.battle_role(self.unit(id).character) == Some(150402)),
            ),
            10800303 => u32::from(self.has_lucky_member()),
            10800405 | 10800505 => u32::from(self.health.current >= 90),
            10800406 | 10800506 => u32::from(self.health.current < 40),
            _ => c.progress,
        };
        c.complete = c.progress >= c.goal;
        self.companion.contract = Some(c);
        if c.complete {
            self.economy.credit(c.id.reward_coins());
        }
    }

    fn worn_advanced(&self) -> u32 {
        self.board
            .fielded_units()
            .map(|unit| {
                self.items
                    .equipment()
                    .iter()
                    .filter(|piece| {
                        piece.worn_by(unit)
                            && self.items.kind(piece.definition_id) == Some(EquipmentKind::Advanced)
                    })
                    .count() as u32
                    + self
                        .suit_equipment(unit)
                        .map_or(0, |pieces| pieces.len() as u32)
            })
            .sum()
    }

    fn has_gold_trait(&self) -> bool {
        // GridFightTraitLayer.Quality=Gold。千星商会的颜色取三星人数档。
        matches!(self.chamber_rank(), 4 | 5)
            || (0..self.catalog().trait_count()).any(|i| {
                let id = crate::traits::TraitId::from_index(i);
                let Some(number) = self.catalog().trait_definition(id).s2_id else {
                    return false;
                };
                matches!(
                    (number, self.traits.status(id).active_threshold),
                    (100102, 6)
                        | (100202 | 100302, 7)
                        | (100402, 5..=8)
                        | (100502, 6 | 8)
                        | (100702 | 101002, 4 | 5)
                        | (100802, 5)
                        | (100902, 4..=6)
                        | (101102 | 101202, 4)
                        | (200102 | 200202, 7)
                        | (200302 | 200402 | 200602, 6 | 8)
                        | (200502 | 200702 | 200802 | 200902 | 201002, 6)
                        | (400102 | 400202 | 400302, 2)
                        | (400402 | 400502, 1)
                )
            })
    }
    fn has_lucky_member(&self) -> bool {
        let Ok((members, garden)) = self.preparation_members() else {
            return false;
        };
        let team = self.investment_bonuses().lucky_chance;
        members.iter().any(|m| {
            let fixed = team.saturating_add(m.local_bonuses(garden.as_ref()).lucky_chance);
            let equipment = m
                .equipment
                .iter()
                .chain(m.implant.iter())
                .map(|e| static_luck(e.definition_id))
                .fold(0u16, u16::saturating_add);
            fixed.saturating_add(equipment) >= 50
        })
    }
}

// GridFightEquipment.GeneralPropertyList 的 ExtraLuckChance。垃圾袋的属性已在成员加成中。
fn static_luck(id: u32) -> u16 {
    match id {
        350204 | 35130999 => 5,
        35030104 | 35030405 | 35030407 | 35030408 | 35051010 | 35052003 | 35052009 | 47030408
        | 355200302 => 10,
        355100902 => 15,
        352607 | 353104 | 35030404 | 35030406 | 35040104 | 35040405 | 35040407 | 35040408
        | 47030406 | 47040408 => 20,
        352605 | 35030204 | 35030304 => 30,
        35040404 | 35040406 | 47040406 => 40,
        35040204 | 35040304 => 60,
        352507 | 352606 | 352705 | 352706 | 353601 => 99,
        _ => 0,
    }
}

#[cfg(test)]
mod tests;
