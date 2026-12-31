//! 4.8 GridFightSubTraitBasicInfo 1003021..1003023。只在确认开局时选一次路线。
use crate::{EquipmentKind, RunState, WishProgress, session::BattleMember};

const MOON: u32 = 100302;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
#[repr(u32)]
pub enum MoonRoute {
    Wish = 1003021,
    Experience = 1003022,
    Calling = 1003023,
}

/// 本局可见的幻月规则。额外光环记录即使暂时失效仍可查询。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub struct MoonGame {
    pub route: MoonRoute,
    pub tier: usize,
    pub shop_level: u8,
    pub wish: Option<WishProgress>,
    /// 经验十人档的首次奖励已结算。
    pub ascended: bool,
    /// (光环定义号, 绑定的角色编号)。具体进度见 [RunState::moon_spotlight]。
    pub spotlight: Option<(u32, u32)>,
}

impl RunState {
    pub(crate) fn enable_moon_game(&mut self, route: MoonRoute) {
        self.traits.moon = Some(route);
        self.sync_moon_game();
    }

    /// 与开战名单和当前观察使用同一份路线和进度。
    pub fn moon_game(&self) -> Option<MoonGame> {
        Some(MoonGame {
            route: self.traits.moon?,
            tier: self.s2_tier(MOON),
            shop_level: self.shop_level(),
            wish: self.wish_progress(),
            ascended: self.traits.ascended,
            spotlight: self
                .moon_spotlight()
                .and_then(|record| match record.target {
                    crate::MemberTarget::Character(ch) => {
                        Some((record.selected.id, self.battle_role(ch)?))
                    }
                    _ => None,
                }),
        })
    }

    pub(crate) fn has_calling(&self) -> bool {
        if self.traits.moon != Some(MoonRoute::Calling) {
            return false;
        }
        let Some(id) = self.catalog.s2_trait(MOON) else {
            return false;
        };
        let status = self.trait_status(id);
        // 额外槽不能靠自己凑齐五人，也不应因自身暂停原羁绊而反复开关。
        // 仅试算开槽资格，战斗和档位查询仍用生效后的实际人数。
        if let Some((ch, previous, restores_suit)) = self.contribution_before_calling() {
            let current = self.trait_contribution(ch);
            if current == previous && !restores_suit {
                return status.active_threshold >= 5;
            }
            let members = self.members_after_apprentice_choice(id, |group| {
                let count = self.trait_status(group).members;
                let intrinsic = self.has_non_emblem_trait(ch, group);
                if !intrinsic && !self.wears_trait(ch, group) {
                    return count;
                }
                let others = count.saturating_sub(current.members(&self.catalog, group));
                // 共生战衣恢复时退回实装，只有星徽提供的羁绊随之消失。
                if restores_suit && !intrinsic {
                    others
                } else {
                    others + previous.members(&self.catalog, group)
                }
            });
            return self
                .catalog
                .trait_definition(id)
                .active_threshold(members, self.effects.trait_cap())
                >= 5;
        }
        status.active_threshold >= 5
    }

    pub(crate) fn sync_moon_game(&mut self) {
        match self.traits.moon {
            Some(MoonRoute::Calling) => {
                let enabled = self.has_calling();
                let changed = self.sync_moon_spotlight(enabled);
                // 恢复额外槽的共生战衣可能退回刚凑足五人的星徽。退装不会在暂停时撤销。
                if enabled && changed && !self.has_calling() {
                    self.sync_moon_spotlight(false);
                }
            }
            Some(MoonRoute::Experience) if !self.traits.ascended && self.s2_tier(MOON) >= 10 => {
                self.traits.ascended = true;
                self.ascend_shop();
            }
            _ => {}
        }
    }

    pub(crate) fn enter_moon_node(&mut self) {
        self.sync_moon_game();
        if self.traits.moon == Some(MoonRoute::Experience) {
            let xp = match self.s2_tier(MOON) {
                3 => 1,
                5 => 2,
                7 => 4,
                10 => 12,
                _ => return,
            };
            self.add_shop_xp(xp);
        }
    }

    // 取 GridFightConstCommon 的星级、费用、装备和光环系数。相同时按场格次序。
    fn calling_score(&self, m: &BattleMember) -> u64 {
        let cost = self.character_cost(self.unit(m.unit).character).min(5);
        let base = (1u64 << m.stars.min(4)) * (1 + u64::from(cost)) * 100000000;
        let score = if self.holder_spotlight(m.unit).is_some() {
            base * 14 / 10
        } else {
            base
        };
        m.equipment.iter().fold(score, |score, e| {
            let weight = match self.items.kind(e.definition_id) {
                Some(EquipmentKind::Privilege) => 180,
                Some(EquipmentKind::Advanced) => 140,
                Some(EquipmentKind::Basic) => 107,
                _ => 100,
            };
            score * weight / 100
        })
    }
}

impl MoonGame {
    /// 唱名十人档附加的战斗参数，按 1100302304 的后四个参数排列。
    pub fn astral_parameters(self) -> Option<[u16; 4]> {
        (self.route == MoonRoute::Calling && self.tier == 10).then_some([5, 2, 1, 1])
    }

    pub(crate) fn apply(self, run: &RunState, members: &mut [BattleMember]) {
        if self.tier < 3 {
            return;
        }
        let tier = match self.tier {
            3 => 0,
            5 => 1,
            7 => 2,
            9 | 10 => 3,
            _ => return,
        };
        if self.route == MoonRoute::Calling {
            let strongest = members
                .iter()
                .max_by_key(|m| (run.calling_score(m), std::cmp::Reverse(m.field)))
                .map(|m| m.unit);
            for m in members {
                let b = &mut m.trait_bonuses;
                if Some(m.unit) == strongest {
                    b.add_power_percent(30);
                }
                if self.tier >= 7 && run.holder_spotlight(m.unit).is_some() {
                    b.add_power_percent(100);
                    b.speed = b.speed.saturating_add(50);
                }
            }
            return;
        }
        let power = if self.route == MoonRoute::Wish {
            [20, 40, 100, 300][tier]
        } else {
            [10, 20, 60, 200][tier] + [2, 4, 8, 16][tier] * u16::from(self.shop_level)
        };
        for m in members.iter_mut().filter(|m| m.receives_trait(MOON)) {
            m.trait_bonuses.add_power_percent(power);
        }
    }
}
