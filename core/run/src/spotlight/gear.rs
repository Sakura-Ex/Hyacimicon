//! 选择时校验、赠品、共生战衣与锁定改件。
use super::{SpotlightOption, catalog::Rule};
use crate::{
    RunState, UnitId,
    effect::EffectHandle,
    items::{Equipment, EquipmentLocation},
};
impl RunState {
    /// 校验可见候选的目标与当前金币。选择前可据此筛选场上角色，菜单和余额保持不变。
    pub fn validate_spotlight_pick(
        &self,
        option: SpotlightOption,
        unit: UnitId,
    ) -> Result<(), super::SpotlightError> {
        let slot = self
            .board
            .field()
            .iter()
            .position(|&position| position == Some(unit))
            .ok_or(super::SpotlightError::InvalidTarget)?;
        self.check_spotlight_target(option.rule(), slot, unit, self.economy.coins())
    }

    pub(crate) fn can_pick_spotlight(&self, option: SpotlightOption, balance: u32) -> bool {
        let rule = option.rule();
        self.board.field().iter().enumerate().any(|(slot, member)| {
            member.is_some_and(|unit| {
                self.check_spotlight_target(rule, slot, unit, balance)
                    .is_ok()
            })
        })
    }

    fn check_spotlight_target(
        &self,
        rule: Rule,
        slot: usize,
        unit: UnitId,
        balance: u32,
    ) -> Result<(), super::SpotlightError> {
        use super::SpotlightError::{InsufficientCoins, InvalidTarget};
        if self.is_summoned(unit) {
            return Err(InvalidTarget);
        }
        match rule {
            Rule::Legacy if self.field_upgrade_targets(unit, slot).next().is_none() => {
                Err(InvalidTarget)
            }
            Rule::Retreat if !self.can_retreat(unit) => Err(InvalidTarget),
            Rule::Scapegoat if !self.can_sell_after_battle(unit) => Err(InvalidTarget),
            Rule::FourD if self.character_cost(self.unit(unit).character) != 4 => {
                Err(InvalidTarget)
            }
            Rule::JointFollowUp if !self.can_follow_up(unit) => Err(InvalidTarget),
            Rule::Alchemy if balance < 20 => Err(InsufficientCoins),
            _ => Ok(()),
        }
    }

    pub(super) fn restore_spotlight_gear(&mut self, handle: EffectHandle) {
        let target = self
            .active_lights()
            .find(|r| {
                r.handle == handle
                    && matches!(
                        r.rule(),
                        Rule::Suit | Rule::Knife | Rule::Pistol | Rule::Ticket | Rule::Boots
                    )
            })
            .map(|r| r.target);
        if let Some(target) = target {
            let holder = self.field_holder(target);
            if let Some(id) = holder {
                if self.spotlight_implant(id).is_some() {
                    self.items.return_implant(id);
                } else {
                    self.sync_suit(id);
                }
            }
        }
    }

    pub(crate) fn suit_instances(&self, id: UnitId) -> Option<[u32; 3]> {
        self.active_lights().find_map(|r| {
            if r.rule() == Rule::Suit
                && r.target.matches(id, self)
                && self.board.field().contains(&Some(id))
            {
                r.suit
            } else {
                None
            }
        })
    }

    pub(super) fn apply_spotlight_pick(
        &mut self,
        selected: SpotlightOption,
        id: UnitId,
        below: crate::effect::Draw<'_>,
    ) {
        match selected.rule() {
            Rule::Alchemy => self.pay_checked(20),
            Rule::Retreat => self.begin_retreat(id),

            Rule::Invite => {
                let ch = self.unit(id).character;
                let emblems = self
                    .catalog
                    .get(ch)
                    .innate_traits
                    .iter()
                    .filter_map(|&t| self.catalog.trait_definition(t).emblem());
                if let Some(item) = crate::sampling::pick(emblems, below) {
                    self.grant_equipment(item);
                }
            }
            _ => {}
        }
    }

    pub(crate) fn has_nano_gear(&self, id: UnitId) -> bool {
        self.active_lights()
            .any(|r| r.rule() == Rule::Nano && r.target.matches(id, self))
    }

    pub(crate) fn has_skill_ticket(&self) -> bool {
        self.active_lights()
            .any(|r| r.rule() == Rule::Ticket && self.field_character(r.target).is_some())
    }

    /// 主角当前生效的独立改件位。随同名角色换位和光环替换重新计算。
    pub fn spotlight_implant(&self, id: UnitId) -> Option<super::SpotlightImplant> {
        if !self.board.field().contains(&Some(id)) {
            return None;
        }
        match self.holder_spotlight(id)?.payload(self, id)?.rule {
            super::BattleSpotlight::Boots { implant: item, .. }
            | super::BattleSpotlight::Collector(item)
            | super::BattleSpotlight::SkillLottery { implant: item, .. } => Some(item),
            _ => None,
        }
    }

    pub(crate) fn sync_suit(&mut self, id: UnitId) {
        if self.suit_instances(id).is_some() && !self.items.return_to_bag(id).is_empty() {
            self.sync_equipped_emblems(id);
        }
    }

    /// 备战和战斗名单共用当前上场角色所在排的前三件推荐装备。
    pub fn suit_equipment(&self, id: UnitId) -> Option<[Equipment; 3]> {
        if !self.units.contains(id) {
            return None;
        }
        let ids = self.suit_instances(id)?;
        let list = self.recommendations(id, self.board.back().contains(&Some(id)))?;
        Some(std::array::from_fn(|slot| Equipment {
            instance_id: ids[slot],
            definition_id: self.convert_equipment(list[slot]),
            location: EquipmentLocation::Equipped { unit: id, slot },
        }))
    }
}
