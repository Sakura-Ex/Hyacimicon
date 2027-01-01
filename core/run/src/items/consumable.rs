//! 叠放道具按次数扣除，精密扳手等独立道具按签发编号查找。
use super::{GrantedCrystalReward, Items, ProjectorKind, projector::ProjectorPlacement};
use crate::{Position, RunState, Unit, UnitId, event::RunEvent};

/// 奖励与道具栏使用的道具种类。按次数叠放的道具通过 [`crate::items::Items`] 的相应计数查询。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum Consumable {
    /// 消耗一次，按槽位顺序卸下目标的普通装备。
    RemovalWrench,
    /// 阿哈专用拆装扳手。
    AhaRemovalWrench,
    /// 打开阿哈装备重铸候选的冶金炉。
    AhaFurnace,
    /// 阿哈装备专用特权卡。
    AhaPrivilegeCard,
    /// 可重复使用的精密扳手，自动卸装时优先使用。
    PrecisionWrench,
    /// 为指定角色抽取推荐装备，确认领取时扣除。
    LuckyToken,
    /// 复制一名三费及以下的角色。
    EmployeeProjector,
    /// 复制一名一费角色。
    InternProjector,
    /// 复制任意费用的合格角色。
    PerfectProjector,
    /// 复制三费及以下的开拓银轨成员。
    TrailblazeProjector,
    /// 350112，仅限一费开拓银轨成员。
    InternTrailblazeProjector,
    /// 复制任意费用的开拓银轨成员。
    PerfectTrailblazeProjector,
    /// 重铸部品栏中的一件装备或角色身上的装备。
    Furnace,
    /// 将符合条件的装备升级为特权版。
    PrivilegeCard,
    /// 350110，千星商会的可充能特权卡。
    ChamberCard,
    /// 为指定的专属奇美拉增加一星副本。
    ChimeraProjector,
    /// 使指定的专属奇美拉升一星。
    ChimeraSnack,
    /// 以原始物品编号保留的其他道具。
    Other(u32),
}

/// 由当前对局在领取道具时签发。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableId(u32);

#[cfg(feature = "diagnostics")]
impl ConsumableId {
    pub(crate) fn number(self) -> u32 {
        self.0
    }
}

/// 按领取顺序保存在道具栏中的独立道具。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ConsumableInstance {
    /// 本局签发的实例编号。消耗后同类新道具会获得新编号。
    pub id: ConsumableId,
    /// 决定可用目标与消耗方式的种类。
    pub kind: Consumable,
}

impl Items {
    /// 普通拆装扳手的剩余次数。道具栏在次数大于零时展示一叠。
    pub fn removal_wrench_uses(&self) -> u32 {
        self.removal_wrench_uses
    }

    /// 按领取顺序读取独立道具实例。普通扳手的叠数由 removal_wrench_uses 提供。
    pub fn consumables(&self) -> &[ConsumableInstance] {
        &self.consumables
    }

    pub(crate) fn has_precision_wrench(&self) -> bool {
        self.consumables()
            .iter()
            .any(|c| c.kind == Consumable::PrecisionWrench)
    }

    fn store_consumable(&mut self, item: Consumable) {
        let stack = match item {
            Consumable::RemovalWrench => Some(&mut self.removal_wrench_uses),
            Consumable::Furnace => Some(&mut self.furnace_uses),
            Consumable::LuckyToken => Some(&mut self.lucky_tokens),
            Consumable::EmployeeProjector => {
                Some(&mut self.projector_uses[ProjectorKind::Employee as usize])
            }
            Consumable::InternProjector => {
                Some(&mut self.projector_uses[ProjectorKind::Intern as usize])
            }
            Consumable::InternTrailblazeProjector => {
                Some(&mut self.projector_uses[ProjectorKind::InternTrailblaze as usize])
            }
            Consumable::TrailblazeProjector => {
                Some(&mut self.projector_uses[ProjectorKind::Trailblaze as usize])
            }
            Consumable::PerfectTrailblazeProjector => {
                Some(&mut self.projector_uses[ProjectorKind::PerfectTrailblaze as usize])
            }
            Consumable::PerfectProjector => {
                Some(&mut self.projector_uses[ProjectorKind::Perfect as usize])
            }
            _ => None,
        };
        if let Some(count) = stack {
            *count = count.saturating_add(1);
            return;
        }
        let next = self
            .last_consumable_id
            .checked_add(1)
            .expect("consumable IDs exhausted");
        self.last_consumable_id = next;
        self.consumables.push(ConsumableInstance {
            id: ConsumableId(next),
            kind: item,
        });
    }

    /// 当前可用的好运令牌数量，确认推荐装备后扣除。
    pub fn lucky_tokens(&self) -> u32 {
        self.lucky_tokens
    }

    pub(super) fn consumable_index(&self, id: ConsumableId, kind: Consumable) -> Option<usize> {
        self.consumables
            .iter()
            .position(|item| item.id == id && item.kind == kind)
    }
}

impl RunState {
    /// 在花园中选中指定种类和星级的奇美拉，成功后消耗这件道具。
    pub fn use_garden_item(&mut self, item: ConsumableId, target: crate::traits::Chimera) -> bool {
        let Some(index) = self
            .items
            .consumables
            .iter()
            .position(|entry| entry.id == item)
        else {
            return false;
        };
        if !self
            .traits
            .apply_garden_item(self.items.consumables[index].kind, target)
        {
            return false;
        }
        self.items.consumables.remove(index);
        true
    }

    pub(crate) fn grant_consumable(&mut self, item: Consumable) {
        self.grant_resolved(crate::reward::ResolvedReward::Item(item));
    }

    pub(crate) fn receive_consumable(&mut self, item: Consumable) -> GrantedCrystalReward {
        if item == Consumable::RemovalWrench && self.items.has_precision_wrench() {
            self.economy.credit(1);
            return GrantedCrystalReward::Coins(1);
        }
        self.items.store_consumable(item);
        GrantedCrystalReward::Item(item)
    }

    /// 备战卸装时优先使用可重复使用的精密扳手。
    pub fn use_wrench(&mut self, unit: UnitId) -> bool {
        if !self.units.contains(unit) {
            return false;
        }
        if self.items.has_precision_wrench() {
            self.remove_worn_equipment(unit)
        } else {
            self.use_removal_wrench(unit)
        }
    }

    fn remove_worn_equipment(&mut self, unit: UnitId) -> bool {
        if self.items.return_to_bag(unit).is_empty() {
            return false;
        }
        self.dispatch(RunEvent::EquipmentChanged(unit));
        true
    }

    /// 从道具栏消耗一把拆装扳手，将目标角色的装备按槽位顺序追加到部品栏。
    pub fn use_removal_wrench(&mut self, unit: UnitId) -> bool {
        if self.items.removal_wrench_uses == 0 || !self.remove_worn_equipment(unit) {
            return false;
        }
        self.items.removal_wrench_uses = self.items.removal_wrench_uses.saturating_sub(1);
        true
    }

    /// 使用指定的精密扳手卸下全部装备，该实例立即可再次使用。
    pub fn use_precision_wrench(&mut self, wrench: ConsumableId, unit: UnitId) -> bool {
        self.items
            .consumable_index(wrench, Consumable::PrecisionWrench)
            .is_some()
            && self.remove_worn_equipment(unit)
    }

    pub(crate) fn lucky_token_options(
        &self,
        unit: UnitId,
        below: crate::effect::Draw<'_>,
    ) -> Option<[u32; 4]> {
        if self.items.lucky_tokens() == 0 || !self.units.contains(unit) || self.is_summoned(unit) {
            return None;
        }
        let role = crate::catalog::S2RoleId(self.catalog.s2_role(self.unit(unit).character)?);
        let back = self.board.back().contains(&Some(unit))
            || (!self.board.front().contains(&Some(unit))
                && crate::generated_run_catalog::bench_prefers_back(role));
        let list = crate::generated_run_catalog::recommended_equipment(role, back)?;
        Some(crate::sampling::distinct_indices(list.len(), below).map(|i| list[i]))
    }

    pub(crate) fn claim_lucky_token(&mut self, definition: u32) {
        self.items.lucky_tokens = self.items.lucky_tokens.saturating_sub(1);
        self.grant_equipment(definition);
    }
    /// 升级一件装备，使用普通卡或扣除一次商会卡充能。已穿戴的产物回到部品栏。
    pub fn use_privilege_card(&mut self, card: ConsumableId, equipment_id: u32) -> bool {
        let charged = self
            .items
            .consumable_index(card, Consumable::ChamberCard)
            .is_some();
        if charged && self.chamber().charges == 0 {
            return false;
        }
        let items = &mut self.items;
        if items.is_borrowed(equipment_id) {
            return false;
        }
        let Some(card_index) = items.consumable_index(
            card,
            if charged {
                Consumable::ChamberCard
            } else {
                Consumable::PrivilegeCard
            },
        ) else {
            return false;
        };
        let Some(index) = items
            .equipment
            .iter()
            .position(|item| item.instance_id == equipment_id)
        else {
            return false;
        };
        let equipment = &mut items.equipment[index];
        let upgrade = if equipment.definition_id == crate::generated_run_catalog::TRASH {
            Some(crate::generated_run_catalog::GOLD_TRASH)
        } else {
            items.catalog.privilege(equipment.definition_id)
        };
        let Some(upgrade) = upgrade else {
            return false;
        };
        equipment.definition_id = items
            .catalog
            .converted(upgrade, self.effects.modifiers().dissolution);
        if equipment.location != crate::items::EquipmentLocation::Bag {
            let mut upgraded = items.equipment.remove(index);
            upgraded.location = crate::items::EquipmentLocation::Bag;
            items.equipment.push(upgraded);
        }
        items.forget_shared_id(equipment_id);
        if charged {
            self.traits.consume_chamber_charge();
        } else {
            items.consumables.remove(card_index);
        }
        self.on_new_equipment(upgrade);
        true
    }

    /// 查询当前局面中指定投影仪能否对目标使用。
    pub fn can_use_projector(&self, kind: ProjectorKind, target: UnitId) -> bool {
        kind.placement(self, target).is_some()
    }

    /// 消耗一个对应投影仪。满席时副本直接作为第三张一星材料。
    pub fn use_projector(&mut self, kind: ProjectorKind, target: UnitId) -> bool {
        let Some((character, placement)) = kind.placement(self, target) else {
            return false;
        };
        let promoted = match placement {
            ProjectorPlacement::MoonLord => {
                self.dispatch(RunEvent::CardAcquired {
                    character,
                    count: 1,
                });
                self.absorb_moon_lord();
                self.items.spend_projector(kind);
                return true;
            }
            ProjectorPlacement::Bench(slot) => {
                let copy = self.insert_reserved_unit(Unit {
                    character,
                    stars: 1,
                });
                let position = Position::Bench(slot);
                self.write_position(position, Some(copy));
                (position, copy)
            }
            ProjectorPlacement::Promote {
                survivor,
                material: (position, consumed),
            } => {
                self.dispatch(RunEvent::CardAcquired {
                    character,
                    count: 1,
                });
                self.consume_promotion_material(survivor.1, position, consumed);
                self.promote_unit(survivor);
                if let Some(pool) = &mut self.pool {
                    pool.acquire_reserved(character, 1);
                }
                survivor
            }
        };
        if let Some(pool) = &mut self.pool {
            pool.claim_reward_copies(character, 1);
        }
        self.items.spend_projector(kind);
        self.finish_promotion(promoted, character);
        true
    }
}

#[cfg(test)]
mod tests;
