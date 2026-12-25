use crate::{AhaShopWeights, CharacterId, RunState, TraitId, UnitId};

const FULL_POWER: u8 = 5;

#[derive(Clone, Copy, Debug)]
pub struct MoonLordRules {
    pub aha: CharacterId,
    pub elation: TraitId,
    pub moon_game: TraitId,
    pub elation_required: u16,
    pub moon_required: u16,
    /// 阿哈上场时第五格出现神迹的百分比，0 表示关闭。
    pub miracle_chance: u8,
    pub enhanced_props: Option<AhaShopWeights>,
}

impl MoonLordRules {
    pub fn new(aha: CharacterId, elation: TraitId, moon_game: TraitId) -> Self {
        Self {
            aha,
            elation,
            moon_game,
            elation_required: 10,
            moon_required: 12,
            miracle_chance: 0,
            enhanced_props: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoonLordProgress {
    pub power: u8,
    pub cost: u8,
    pub elation_stars: u16,
    pub moon_stars: u16,
    pub active: bool,
}

#[derive(Clone, Debug)]
pub(super) struct MoonLord {
    rules: MoonLordRules,
    progress: MoonLordProgress,
    body: Option<UnitId>,
}

impl super::Traits {
    /// 已上架的神迹在阿哈撤下后仍可购买。
    pub(crate) fn moon_lord_rules(&self) -> &MoonLordRules {
        &self.moon_lord.as_ref().unwrap().rules
    }

    pub(crate) fn active_moon_lord(&self) -> Option<(&MoonLordRules, u8)> {
        let lord = self.moon_lord.as_ref()?;
        lord.progress
            .active
            .then_some((&lord.rules, lord.progress.cost))
    }
}

impl RunState {
    /// 开局绑定四费阿哈及两组羁绊，允许局面中已有一名一星阿哈。
    pub fn enable_moon_lord(&mut self, rules: MoonLordRules) -> bool {
        if self.traits.moon_lord.is_some()
            || !self.catalog.tier_range(3).contains(&rules.aha.index())
            || rules.elation == rules.moon_game
            || rules.elation.index() >= self.catalog.trait_count()
            || rules.moon_game.index() >= self.catalog.trait_count()
            || rules.miracle_chance > 100
            || rules.elation_required == 0
            || rules.moon_required == 0
        {
            return false;
        }
        let body = {
            let mut copies = self.units().filter(|(_, u)| u.character == rules.aha);
            let first = copies.next();
            if first.is_some_and(|(_, u)| u.stars != 1) || copies.next().is_some() {
                return false;
            }
            first.map(|(id, _)| id)
        };
        self.traits.moon_lord = Some(Box::new(MoonLord {
            rules,
            body,
            progress: MoonLordProgress {
                power: u8::from(body.is_some()),
                cost: 4,
                elation_stars: 0,
                moon_stars: 0,
                active: false,
            },
        }));
        self.sync_moon_lord();
        true
    }

    pub fn moon_lord_progress(&self) -> Option<MoonLordProgress> {
        self.traits.moon_lord.as_ref().map(|s| s.progress)
    }

    pub fn character_cost(&self, character: CharacterId) -> u8 {
        if let Some(lord) = &self.traits.moon_lord
            && lord.rules.aha == character
        {
            return lord.progress.cost;
        }
        self.catalog.get(character).base_cost
    }

    pub(crate) fn moon_lord_memberships(&self, ch: CharacterId) -> (bool, bool) {
        let rules = self.traits.moon_lord_rules();
        let native = &self.catalog.get(ch).innate_traits;
        let extra = self.extra_traits(ch);
        let has =
            |id| native.contains(&id) || extra.contains(&id) || self.imbibitor_contributes(ch, id);
        (has(rules.elation), has(rules.moon_game))
    }

    pub(super) fn sync_moon_lord(&mut self) {
        let Some(lord) = &self.traits.moon_lord else {
            return;
        };
        let rules = lord.rules;
        let mut progress = lord.progress;
        progress.active = false;
        progress.elation_stars = 0;
        progress.moon_stars = 0;
        for &unit in self.field().iter().flatten() {
            let unit = self.unit(unit);
            let ch = unit.character;
            progress.active |= ch == rules.aha;
            let (elation, moon_game) = self.moon_lord_memberships(ch);
            if elation {
                progress.elation_stars += u16::from(unit.stars);
            }
            if moon_game {
                progress.moon_stars += u16::from(unit.stars);
            }
        }
        self.shop.miracle_ready &= progress.active;
        if progress.power == FULL_POWER
            && progress.active
            && (progress.elation_stars >= rules.elation_required
                || progress.moon_stars >= rules.moon_required)
        {
            progress.cost = 7;
        }
        self.traits.moon_lord.as_mut().unwrap().progress = progress;
    }

    /// 按补给、常驻招募、契约的发放顺序预留重复获得阿哈的返金。
    /// 没有本体时第一张先入场，四费阶段先补满愿力，七费按普通招募处理。
    pub(crate) fn checked_entry_gold(
        &self,
        gold: u32,
        supply: Option<CharacterId>,
        boss: Option<CharacterId>,
    ) -> Option<u32> {
        let Some(lord) = &self.traits.moon_lord else {
            return Some(gold);
        };
        if lord.progress.cost == 7 {
            return Some(gold);
        }
        let mut body = lord.body.is_some();
        let mut power = lord.progress.power;
        let mut total = gold;
        for ch in supply
            .into_iter()
            .chain(self.recurring_recruits.iter().copied())
            .chain(boss)
        {
            if ch != lord.rules.aha {
                continue;
            }
            if !body {
                body = true;
                power = power.max(1);
            } else if power < FULL_POWER {
                power += 1;
            } else {
                total = total.checked_add(5)?;
            }
        }
        Some(total)
    }

    pub(crate) fn moon_lord_body(&self, ch: CharacterId) -> Option<UnitId> {
        let lord = self.traits.moon_lord.as_ref()?;
        if lord.rules.aha == ch && lord.progress.cost < 7 {
            lord.body
        } else {
            None
        }
    }

    pub(crate) fn track_moon_lord(&mut self, ch: CharacterId, id: UnitId) {
        let Some(lord) = &mut self.traits.moon_lord else {
            return;
        };
        if lord.rules.aha != ch || lord.progress.cost == 7 {
            return;
        }
        debug_assert!(lord.body.is_none());
        lord.body = Some(id);
        lord.progress.power = lord.progress.power.max(1);
    }

    pub(crate) fn forget_moon_lord(&mut self, id: UnitId) {
        if let Some(lord) = &mut self.traits.moon_lord
            && lord.body == Some(id)
        {
            lord.body = None;
        }
    }

    /// 已有本体时，额外获取不占站位。只有商店货位已经从牌库预留了这张牌。
    pub(crate) fn absorb_moon_lord(&mut self) {
        let lord = self.traits.moon_lord.as_mut().unwrap();
        debug_assert!(lord.body.is_some() && lord.progress.cost < 7);
        if lord.progress.cost == 5 {
            self.coins += 5;
            return;
        }
        lord.progress.power += 1;
        if lord.progress.power == FULL_POWER {
            lord.progress.cost = 5;
            if let Some(pool) = &mut self.pool {
                pool.promote_aha(lord.rules.aha);
            }
            self.sync_moon_lord();
        }
    }
}

#[cfg(test)]
mod tests;
