//! 升星、人口和按阵容结算的属性。
use super::catalog::Rule;
use crate::{
    RunState, UnitId,
    effect::BasisPoints,
    session::{BattlePromotion, MemberBonuses},
};
impl RunState {
    /// 备战只预览已生效的光环。开战时在随机投资选好目标后合并，避免光环改变抽取范围。
    pub(crate) fn add_spotlight_promotions(&self, selected: &mut Vec<BattlePromotion>) {
        for record in self
            .active_lights()
            .filter(|r| matches!(r.rule(), Rule::Promote | Rule::Leap))
        {
            for &id in self.field().iter().flatten() {
                let unit = self.unit(id);
                if !record.target.matches(id, self) {
                    continue;
                }
                let stars = match (record.rule(), self.character_cost(unit.character)) {
                    (Rule::Promote, 1) => unit.stars.saturating_add(1).min(4),
                    (Rule::Leap, 2) => 3,
                    _ => continue,
                };
                if stars > unit.stars {
                    BattlePromotion {
                        unit: id,
                        stars,
                        power: 0,
                    }
                    .merge(selected);
                }
            }
        }
    }

    pub(crate) fn spotlight_promotions(&self) -> Vec<BattlePromotion> {
        let mut selected = Vec::new();
        self.add_spotlight_promotions(&mut selected);
        selected
    }

    pub(crate) fn add_spotlight_team_bonuses(
        &self,
        bonuses: &mut crate::session::InvestmentBonuses,
        temporary: &[crate::Equipment],
    ) {
        for record in self
            .active_lights()
            .filter(|r| matches!(r.rule(), Rule::Armor | Rule::Doctor))
        {
            let Some(id) = self.field_holder(record.target) else {
                continue;
            };
            if record.rule() == Rule::Doctor {
                bonuses.hp = bonuses.hp.saturating_add(20);
            } else {
                let gear = self.battle_equipment_with(id, temporary);
                let count = self.worn_material_count(id, &gear, 350206);
                bonuses.damage_reduction.add_source(15 + 6 * count);
            }
        }
    }

    pub(crate) fn spotlight_bonuses(
        &self,
        id: UnitId,
        stars: u8,
        gear: &[crate::Equipment],
        temporary: &[BattlePromotion],
        temporary_gear: &[crate::Equipment],
    ) -> MemberBonuses {
        let mut total = MemberBonuses::ZERO;
        let ch = self.unit(id).character;
        for record in self.active_lights() {
            let key = record.rule();
            let own = record.target.matches(id, self);
            if !own
                && !matches!(
                    key,
                    Rule::Radiate
                        | Rule::Khan
                        | Rule::Refresh
                        | Rule::Advanced
                        | Rule::Scholar
                        | Rule::Elite
                        | Rule::Race
                        | Rule::Fast
                        | Rule::Torch
                        | Rule::BlueStar
                )
            {
                continue;
            }
            let Some(holder) = self.field_character(record.target) else {
                continue;
            };
            let mut b = MemberBonuses::ZERO;
            let units = || {
                self.field()
                    .iter()
                    .flatten()
                    .copied()
                    .filter(|&u| !self.is_summoned(u))
            };
            match key {
                Rule::Torch => {
                    if self.front().first() == Some(&Some(id))
                        || self.back().first() == Some(&Some(id))
                    {
                        let Some(source) = self.field_holder(record.target) else {
                            continue;
                        };
                        let cost = u32::from(self.character_cost(holder))
                            .saturating_mul(self.unit(source).copies());
                        b.power = cost.saturating_mul(10).min(u32::from(u16::MAX)) as u16;
                    }
                }
                Rule::StarOath => {
                    let both = self.spotlight_tier(Rule::StarOath) >= 2;
                    let front = self.front().contains(&Some(id));
                    let mut strength = 0u16;
                    for other in units().filter(|&other| {
                        other != id && (both || self.front().contains(&Some(other)) == front)
                    }) {
                        let stars = self.combat_stars(temporary, other).clamp(1, 4);
                        strength = strength.saturating_add(5u16 << (stars - 1));
                    }
                    b.damage = strength.into();
                    b.speed = strength;
                }
                Rule::BlueStar
                    if !self.is_summoned(id) && self.has_blue_star(record.handle, ch) =>
                {
                    let layers = if own {
                        1 + units()
                            .filter(|&u| self.has_blue_star(record.handle, self.unit(u).character))
                            .count() as u16
                    } else {
                        1
                    };
                    b.power = 15 * layers;
                    b.speed = 5 * layers;
                }
                Rule::FourD if self.character_cost(ch) == 4 => {
                    b.power = 15;
                    b.damage = 15;
                    b.speed = 15;
                    b.lucky_chance = 15;
                    b.lucky_damage = 15;
                }
                Rule::EvenFormation if self.character_cost(ch) == 2 => {
                    b.damage = 30;
                    let stars: u16 = units()
                        .filter(|&u| self.character_cost(self.unit(u).character) == 2)
                        .map(|u| u16::from(self.combat_stars(temporary, u)))
                        .sum();
                    b.power = 20 * stars;
                }
                Rule::Boots => b.speed = 25 + 5 * self.field_material_count(350201, temporary_gear),
                Rule::Dream => b.power = self.coins().min(u32::from(u16::MAX)) as u16,
                Rule::Swarm => {
                    let mut count = 0;
                    for u in units().filter(|&u| self.character_cost(self.unit(u).character) == 1) {
                        count += if self.combat_stars(temporary, u) >= 3 {
                            2
                        } else {
                            1
                        };
                    }
                    b.power = 45 * count;
                }
                Rule::Triple => {
                    let n = self.triple_conditions(ch, stars, gear);
                    let scale = if n == 3 { 6 } else { n };
                    b.damage = u32::from(scale) * 10;
                    b.lucky_damage = 8 * scale;
                }
                Rule::Crown => {
                    let rate = if self.character_cost(ch) == 5 { 60 } else { 30 };
                    b.lucky_chance = rate;
                    b.lucky_damage = rate;
                }
                Rule::Radiate => {
                    if let Some(count) = self.largest_shared_trait(holder, ch) {
                        b.lucky_chance = if count >= 5 { 30 } else { 20 };
                    }
                }
                Rule::Gather | Rule::SocialMaster => {
                    let count = units()
                        .filter(|&u| {
                            self.largest_shared_trait(holder, self.unit(u).character)
                                .is_some()
                        })
                        .count() as u16;
                    if key == Rule::SocialMaster {
                        b.damage = u32::from(count) * 7;
                    } else {
                        b.power = count * 15;
                    }
                }
                Rule::Khan => {
                    let groups = self.active_traits(false);
                    b.power = if own { 20 + 9 * groups } else { 3 * groups };
                }
                Rule::Resonance => {
                    b.power = 70;
                    let mut mask = 0u8;
                    for u in units() {
                        let cost = self.character_cost(self.unit(u).character);
                        if (1..=5).contains(&cost) {
                            mask |= 1 << (cost - 1);
                        }
                    }
                    if mask == 31 {
                        b.lucky_chance = 35;
                    }
                }
                Rule::Refresh => b = BasisPoints(100).power(record.refresh_stacks),
                Rule::Advanced => b = BasisPoints(150).power(record.refresh_stacks),
                Rule::Scholar | Rule::Elite => b.power = u16::from(self.shop_level()) * 6,
                Rule::Hoard => {
                    b.power = self.coins().min(60) as u16 * 2;
                    b.damage = 20;
                }
                Rule::Race => {
                    let n = (self.cumulative_health_loss / 10).min(u32::from(u16::MAX)) as u16;
                    if own {
                        b.speed = n.saturating_mul(8);
                    }
                    b.damage_reduction.add_source(n.saturating_mul(4));
                    b.damage = u32::from(n) * 4;
                }
                Rule::Fast => b.damage = 15,
                Rule::Flower => b.hp = 40 + 15 * self.worn_material_count(id, gear, 350205),
                Rule::Skates => b.speed = 30 + 10 * self.worn_material_count(id, gear, 350201),
                Rule::Knife | Rule::Pistol => {
                    let material = if key == Rule::Knife { 350202 } else { 350203 };
                    let power = 60 + 10 * self.field_material_count(material, temporary_gear);
                    if key == Rule::Knife {
                        b.front_power = power;
                    } else {
                        b.back_power = power;
                    }
                    b.original_damage_bonus = 15;
                }
                Rule::Alchemy if record.progress == 3 => b.power = 80,
                Rule::Streak => {
                    b.power = u16::from(record.progress) * 25;
                    b.speed = u16::from(record.progress) * 5;
                }
                _ => {}
            }
            total = total.saturating_add(b);
        }
        total
    }

    // 撤下后同名的上一枚光环可能恢复。暂停或已到期的巨人不加人口。
    pub(crate) fn population_after_reselection(
        &self,
        id: UnitId,
        retiring: Option<crate::EffectHandle>,
    ) -> usize {
        let Some(old) = retiring else {
            return self.spotlight_population(id);
        };
        let giant = self
            .owned_spotlights()
            .filter(|r| r.handle != old && r.target.matches(id, self))
            .last()
            .is_some_and(|r| r.rule() == Rule::Giant && self.active_if_uncovered(r.handle));
        1 + usize::from(giant)
    }

    pub(crate) fn has_giant_spotlight(&self, ch: crate::CharacterId) -> bool {
        self.active_lights()
            .any(|r| r.rule() == Rule::Giant && r.target == crate::MemberTarget::Character(ch))
    }

    pub(crate) fn spotlight_population(&self, id: UnitId) -> usize {
        1 + usize::from(
            self.active_lights()
                .any(|r| r.rule() == Rule::Giant && r.target.matches(id, self)),
        )
    }
}
