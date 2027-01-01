use crate::{CharacterId, RunState, UnitId, shop::AhaShopWeights, traits::TraitId};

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
        &self
            .moon_lord
            .as_ref()
            .expect("上架神迹前已登记幻乐之主")
            .rules
    }

    /// 升至七费前，阿哈只能以一星实例进入局面。
    pub(crate) fn single_star_aha(&self) -> Option<CharacterId> {
        self.moon_lord
            .as_ref()
            .filter(|lord| lord.progress.cost < 7)
            .map(|lord| lord.rules.aha)
    }

    pub(crate) fn active_moon_lord(&self) -> Option<(&MoonLordRules, u8)> {
        let lord = self.moon_lord.as_ref()?;
        lord.progress
            .active
            .then_some((&lord.rules, lord.progress.cost))
    }
}

impl super::Traits {
    pub fn moon_lord_progress(&self) -> Option<MoonLordProgress> {
        self.moon_lord.as_ref().map(|s| s.progress)
    }

    pub(crate) fn moon_lord_body(&self, ch: CharacterId) -> Option<UnitId> {
        let lord = self.moon_lord.as_ref()?;
        if lord.rules.aha == ch && lord.progress.cost < 7 {
            lord.body
        } else {
            None
        }
    }

    pub(crate) fn track_moon_lord(&mut self, ch: CharacterId, id: UnitId) {
        let Some(lord) = &mut self.moon_lord else {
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
        if let Some(lord) = &mut self.moon_lord
            && lord.body == Some(id)
        {
            lord.body = None;
        }
    }

    pub(crate) fn cost(
        &self,
        catalog: &crate::board::CharacterCatalog,
        character: CharacterId,
    ) -> crate::board::CharacterCost {
        let cost = self
            .moon_lord
            .as_ref()
            .filter(|lord| lord.rules.aha == character)
            .map_or_else(
                || catalog.get(character).base_cost,
                |lord| lord.progress.cost,
            );
        crate::board::CharacterCost::new(cost).expect("catalog and Moon Lord costs are valid")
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

    /// 兼容使用数值费用的配置和计数规则。
    pub fn character_cost(&self, character: CharacterId) -> u8 {
        self.actual_cost(character).number()
    }

    /// 按本局实际费用枚举，阿哈升费后移到相应档末尾。
    pub(crate) fn characters_at_cost(
        &self,
        cost: u8,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let aha = self.traits.moon_lord.as_ref().map(|lord| lord.rules.aha);
        let cost = crate::board::CharacterCost::new(cost);
        let range = cost
            .filter(|&c| c != crate::board::CharacterCost::SEVEN)
            .map_or(0..0, |c| self.catalog.tier_range(c.shop_tier().index()));
        range
            .map(|i| self.catalog.id_at(i))
            .chain(aha.filter(move |_| {
                matches!(
                    cost,
                    Some(crate::board::CharacterCost::FIVE | crate::board::CharacterCost::SEVEN)
                )
            }))
            .filter(move |&ch| Some(ch) != aha || Some(self.actual_cost(ch)) == cost)
    }

    /// 四、五费阿哈保留一星本体，不能作为高星奖励或高星货位的替换目标。
    pub(crate) fn recruitable(
        &self,
        cost: u8,
        stars: u8,
    ) -> impl Iterator<Item = CharacterId> + Clone + '_ {
        let single = self.traits.single_star_aha();
        self.characters_at_cost(cost).filter(move |&ch| {
            self.catalog.get(ch).max_stars >= stars && (stars == 1 || Some(ch) != single)
        })
    }

    pub(crate) fn moon_lord_memberships(&self, ch: CharacterId) -> (bool, bool) {
        if self.trait_contribution(ch) == super::Contribution::Savior {
            return (false, false);
        }
        let rules = self.traits.moon_lord_rules();
        let has = |id| self.has_non_emblem_trait(ch, id) || self.wears_trait(ch, id);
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
        for unit in self.board.fielded_units() {
            let unit = self.unit(unit);
            let ch = unit.character;
            progress.active |= ch == rules.aha;
            let (elation, moon_game) = self.moon_lord_memberships(ch);
            if elation {
                progress.elation_stars =
                    progress.elation_stars.saturating_add(u16::from(unit.stars));
            }
            if moon_game {
                progress.moon_stars = progress.moon_stars.saturating_add(u16::from(unit.stars));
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
        self.traits
            .moon_lord
            .as_mut()
            .expect("统计场上星级期间保留幻乐之主")
            .progress = progress;
    }

    /// 已有本体时，额外获取不占站位。只有商店货位已经从牌库预留了这张牌。
    pub(crate) fn absorb_moon_lord(&mut self) {
        let lord = self
            .traits
            .moon_lord
            .as_mut()
            .expect("额外卡牌并入已登记的阿哈本体");
        debug_assert!(lord.body.is_some() && lord.progress.cost < 7);
        if lord.progress.cost == 5 {
            self.economy.credit(5);
            return;
        }
        lord.progress.power = lord.progress.power.saturating_add(1);
        if lord.progress.power == FULL_POWER {
            lord.progress.cost = 5;
            if let Some(pool) = &mut self.pool {
                pool.promote_aha(lord.rules.aha);
            }
            self.sync_moon_lord();
        }
    }

    /// 按角色原卡和当前费用确定战斗形态。升费保留光环和计数所用的 [CharacterId]。
    pub fn character_form(&self, character: CharacterId) -> crate::board::CharacterForm {
        crate::board::CharacterForm::current(&self.catalog, character, self.actual_cost(character))
    }
    /// 幻乐之主升费沿用原卡牌，参战和薪火转化按当前形态结算。
    pub(crate) fn battle_role(&self, character: CharacterId) -> Option<u32> {
        self.character_form(character)
            .role
            .map(crate::board::S2RoleId::number)
    }

    /// 含幻乐之主升费的实际费用。涉及发牌概率时再取 [crate::board::CharacterCost::shop_tier]。
    pub fn actual_cost(&self, character: CharacterId) -> crate::board::CharacterCost {
        self.traits.cost(&self.catalog, character)
    }
}

#[cfg(test)]
mod tests;
