//! 4.8 GridFightTraitEquipTemplate、TraitEffectLayerPa 和 TraitConstValueS2。
//! 本局各抽一套。借用件在稳定的备战局面按实例增减，和玩家自己的同名件分开。
use super::{EquipmentLocation, Items};
use crate::{RunState, UnitId, generated_run_catalog::s2_privilege, session::BattleMember};

#[cfg(test)]
mod tests;

const HUNTERS: u32 = 100802;
const HOTEL: u32 = 101202;
const MEATBALL: u32 = 353101;
const SWEET_POTATO: u32 = 353103;
const SOULGLAD: u32 = 353105;
const BITES: u8 = 3;

const SCRIPTS: [(usize, [u32; 3]); 20] = [
    (100, [35030203, 47030102, 47030108]),
    (100, [47030307, 35030606, 47030103]),
    (100, [35030204, 47030208, 47030406]),
    (300, [35030707, 35030203, 47030307]),
    (100, [47030102, 35030606, 35030407]),
    (100, [47030205, 47030307, 47030106]),
    (100, [47030408, 35030505, 35030808]),
    (200, [47030205, 47030408, 47030105]),
    (100, [47030101, 35030707, 35030206]),
    (100, [47030106, 35030808, 35030506]),
    (100, [35030206, 35030407, 47030101]),
    (100, [47030306, 47030102, 47030307]),
    (300, [47030102, 47030105, 47030306]),
    (300, [47030101, 47030102, 47030108]),
    (100, [35030505, 35030405, 47030306]),
    (200, [35030203, 35030407, 47030202]),
    (100, [47030303, 47030406, 47030307]),
    (100, [35030606, 35030206, 35030203]),
    (100, [47030103, 47030202, 35030505]),
    (100, [35030206, 47030303, 35030608]),
];

const MENUS: [(usize, [u32; 2]); 20] = [
    (100, [353101, 353106]),
    (100, [353102, 353106]),
    (100, [353103, 353106]),
    (50, [353104, 353106]),
    (100, [353101, 353105]),
    (100, [353102, 353105]),
    (100, [353103, 353105]),
    (50, [353104, 353105]),
    (50, [353101, 353102]),
    (50, [353101, 353103]),
    (100, [353101, 353104]),
    (50, [353102, 353101]),
    (50, [353102, 353103]),
    (100, [353102, 353104]),
    (50, [353103, 353101]),
    (50, [353103, 353102]),
    (100, [353103, 353104]),
    (25, [353104, 353101]),
    (25, [353104, 353102]),
    (25, [353104, 353103]),
];

// 库中 36 件进阶装备一半为攻击型，另一半为辅助型。特权版沿用基础分类。
const ATTACK: [u32; 18] = [
    47030101, 47030102, 47030105, 35030107, 47030108, 47030202, 35030204, 47030205, 47030207,
    47030208, 47030303, 35030304, 47030307, 35030405, 47030406, 47030408, 35030707, 35030808,
];

fn pick<const N: usize>(table: &[(usize, [u32; N])], draw: crate::effect::Draw<'_>) -> [u32; N] {
    let weights = table.iter().map(|&(w, _)| w);
    table[crate::sampling::weighted_position(weights.clone(), draw(weights.sum()))].1
}

/// 开局揭晓的剧本与菜单。`issued` 只关联当前档位提供的装备实例。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct TraitEquipment {
    /// 从前到后依次在二、三、五名猎手时生效。
    pub script: [u32; 3],
    /// 按顺序在二、三名饭店成员时获得。
    pub menu: [u32; 2],
    /// 前三项对应剧本，后两项对应菜单。
    pub issued: [Option<u32>; 5],
    pub hunter_tier: u8,
    pub hotel_tier: u8,
    pub hotel_stars: u16,
    /// 普通档位下烤红薯剩余次数。四人档不消耗此计数。
    pub bites_left: u8,
    /// 红烧狮子头实际已积累的生命上限，含当前四人档的翻倍。
    pub permanent_hp: u32,
}

impl TraitEquipment {
    /// 已生效剧本的全部进阶定义，同名的自有装备和特权版也能触发。
    pub fn active_scripts(&self) -> &[u32] {
        &self.script[..match self.hunter_tier {
            0..=1 => 0,
            2 => 1,
            3 | 4 => 2,
            _ => 3,
        }]
    }

    /// 战斗名单可据此判定银狼等规则用到的剧本件数。参数为装备定义编号。
    pub fn is_script(&self, definition: u32) -> bool {
        self.script_base(definition).is_some()
    }

    fn script_base(&self, definition: u32) -> Option<u32> {
        self.active_scripts()
            .iter()
            .copied()
            .find(|&base| base == definition || s2_privilege(base) == Some(definition))
    }

    pub(crate) fn apply_script_bonuses(&self, members: &mut [BattleMember]) {
        let (actor, team) = match self.hunter_tier {
            0..=1 => return,
            2..=4 => (20, 8),
            5 | 6 => (30, 12),
            _ => (60, 24),
        };
        let mut bonus = 0u32;
        for member in members.iter_mut() {
            let factor = if member.receives_trait(HUNTERS) { 2 } else { 1 };
            for base in member
                .equipment
                .iter()
                .filter_map(|piece| self.script_base(piece.definition_id))
            {
                if ATTACK.contains(&base) {
                    member.trait_bonuses.damage =
                        member.trait_bonuses.damage.saturating_add(actor * factor);
                } else {
                    bonus = bonus.saturating_add(team * factor);
                }
            }
        }
        for member in members {
            member.trait_bonuses.damage = member.trait_bonuses.damage.saturating_add(bonus);
        }
    }
}

#[derive(Clone, Debug)]
pub(super) struct Templates {
    visible: TraitEquipment,
    meatball_hits: u32,
}

impl Items {
    pub(super) fn is_borrowed(&self, instance: u32) -> bool {
        self.templates
            .as_ref()
            .is_some_and(|data| data.visible.issued.contains(&Some(instance)))
    }
}

impl RunState {
    pub(crate) fn draw_templates(&mut self, draw: crate::effect::Draw<'_>) {
        let script = pick(&SCRIPTS, draw);
        let menu = pick(&MENUS, draw);
        self.items.templates = Some(Box::new(Templates {
            visible: TraitEquipment {
                script,
                menu,
                issued: [None; 5],
                hunter_tier: 0,
                hotel_tier: 0,
                hotel_stars: 0,
                bites_left: BITES,
                permanent_hp: 0,
            },
            meatball_hits: 0,
        }));
        self.sync_templates();
    }

    /// 返回本局已经公布的剧本、菜单和发放记录。未预抽模板的回放返回 None。
    pub fn trait_equipment(&self) -> Option<TraitEquipment> {
        let data = self.items.templates.as_ref()?;
        let mut view = data.visible;
        let hotel = self.catalog.s2_trait(HOTEL)?;
        view.hotel_stars = self
            .field()
            .iter()
            .flatten()
            .filter(|&&unit| {
                !self.is_summoned(unit) && self.belongs_to(self.unit(unit).character, hotel)
            })
            .map(|&unit| u16::from(self.unit(unit).stars))
            .sum();
        view.permanent_hp =
            data.meatball_hits
                .saturating_mul(if view.hotel_tier >= 4 { 10 } else { 5 });
        Some(view)
    }

    // 一次换位可能先清空再放回多个格子。只看操作结束时的档位，以免同档换人脱装。
    pub(crate) fn sync_templates(&mut self) {
        let Some(mut data) = self.items.templates.take() else {
            return;
        };
        let view = &mut data.visible;
        view.hunter_tier = self.s2_tier(HUNTERS) as u8;
        view.hotel_tier = self.s2_tier(HOTEL) as u8;
        for (slot, base) in view.script.into_iter().chain(view.menu).enumerate() {
            let enabled = if slot < 3 {
                slot < view.active_scripts().len()
            } else {
                usize::from(view.hotel_tier) >= slot - 1
            };
            let definition = if slot < 3 && view.hunter_tier >= 7 {
                s2_privilege(base).expect("S2 script upgrade")
            } else {
                base
            };
            let definition = self.convert_equipment(definition);
            let current = view.issued[slot]
                .and_then(|id| self.equipment().iter().position(|e| e.instance_id == id));
            match (enabled, current) {
                (true, None) => view.issued[slot] = Some(self.items.add_equipment(definition)),
                (true, Some(index)) => {
                    let mut item = self.items.equipment[index];
                    let changed = item.definition_id != definition;
                    item.definition_id = definition;
                    let compatible = match item.location {
                        EquipmentLocation::Equipped { unit, .. } if changed => {
                            self.can_wear(unit, item)
                        }
                        EquipmentLocation::Implant { unit } => {
                            self.can_install_implant(unit, definition)
                        }
                        _ => true,
                    };
                    if !compatible {
                        item.location = EquipmentLocation::Bag;
                    }
                    self.items.equipment[index] = item;
                }
                (false, Some(index)) => {
                    self.remove_equipment(index);
                    view.issued[slot] = None;
                }
                (false, None) => {}
            }
        }
        self.items.templates = Some(data);
    }

    fn dish_holder(&self, id: u32) -> Option<UnitId> {
        let view = &self.items.templates.as_ref()?.visible;
        let slot = view.menu.iter().position(|&d| d == id)?;
        let instance = view.issued[slot + 3]?;
        self.equipment()
            .iter()
            .find_map(|piece| match piece.location {
                EquipmentLocation::Implant { unit } if piece.instance_id == instance => Some(unit),
                _ => None,
            })
    }

    pub(crate) fn needs_meatball_hits(&self) -> bool {
        self.dish_holder(MEATBALL).is_some()
    }

    pub(crate) fn settle_meatball(&mut self, hits: u8) {
        if let Some(data) = self.items.templates.as_mut() {
            data.meatball_hits = data.meatball_hits.saturating_add(u32::from(hits));
        }
    }

    pub(crate) fn enter_hotel(&mut self, reward: bool, draw: crate::effect::Draw<'_>) {
        if self.items.templates.is_none() {
            return;
        }
        self.sync_templates();
        let eats = self.dish_holder(SWEET_POTATO).is_some();
        let view = &mut self.items.templates.as_mut().unwrap().visible;
        if reward {
            view.bites_left = BITES
        }
        if eats && (view.hotel_tier >= 4 || view.bites_left > 0) {
            let amount = if view.hotel_tier >= 4 {
                4
            } else {
                view.bites_left -= 1;
                2
            };
            self.health.current = self
                .health
                .current
                .saturating_add(amount)
                .min(self.health.maximum);
            self.add_shop_xp(amount);
        }
        if let Some(unit) = self.dish_holder(SOULGLAD) {
            let ch = self.unit(unit).character;
            if self.character_cost(ch) <= 2 && draw(2) == 0 {
                self.grant_reward_character(ch);
            }
        }
    }
}
