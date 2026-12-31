mod aha_transform;
mod characters;
mod transform;
use crate::{Consumable, EquipmentBoxKind, PurchaseError, RunState};

// 4.8 GridFightSpecialGoods，GroupID 2、3 的编号与价格。按 ID 递增，升格档跳过 412。
const NORMAL: [u8; 57] = [
    0, 2, 0, 1, 2, 3, 1, 4, 5, 5, 7, 0, 1, 3, 1, 3, 7, 1, 0, 1, 0, 2, 2, 5, 1, 1, 4, 0, 3, 0, 0, 0,
    5, 0, 12, 0, 45, 30, 10, 7, 3, 1, 0, 10, 0, 5, 16, 12, 15, 1, 1, 12, 16, 16, 7, 15, 18,
];
const ASCENDED: [u8; 65] = [
    0, 1, 0, 0, 1, 2, 0, 3, 4, 4, 7, 0, 3, 0, 2, 6, 0, 0, 0, 0, 1, 1, 4, 0, 1, 4, 0, 3, 0, 0, 0, 4,
    0, 6, 0, 45, 30, 8, 7, 2, 0, 0, 9, 0, 5, 15, 10, 15, 0, 0, 9, 12, 12, 6, 13, 16, 0, 1, 5, 3, 3,
    1, 0, 0, 30,
];

/// 上架时确定的神迹。ID 对应图鉴中该形态的 stages 条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miracle {
    id: u16,
    price: u8,
}

impl Miracle {
    pub fn id(self) -> u16 {
        self.id
    }

    pub fn ascended(self) -> bool {
        self.id >= 401
    }

    pub fn price(self) -> u32 {
        self.price.into()
    }

    pub(super) fn draw(ascended: bool, below: &mut impl FnMut(usize) -> usize) -> Self {
        if ascended {
            let index = below(ASCENDED.len());
            Self {
                id: 401 + index as u16 + u16::from(index >= 11),
                price: ASCENDED[index],
            }
        } else {
            let index = below(NORMAL.len());
            Self {
                id: 301 + index as u16,
                price: NORMAL[index],
            }
        }
    }
}

impl RunState {
    /// 返回刷新后第五格新上架的阿哈商品。
    pub(super) fn apply_miracle(
        &mut self,
        miracle: Miracle,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<Option<super::AhaProduct>, PurchaseError> {
        use Consumable::*;
        match miracle.id {
            // 来，财来、阿哈请客、翻飞之币
            301 => self.credit(1),
            401 => self.credit(3),
            458 => self.credit(6),
            325 | 425 => self.credit(1 + u32::from(miracle.ascended()) + 4 * below(2) as u32),
            // 战后香槟、垄断亮相
            326 => {
                self.battle_effects.champagne_gold =
                    self.battle_effects.champagne_gold.saturating_add(5)
            }
            426 => {
                self.battle_effects.champagne_gold =
                    self.battle_effects.champagne_gold.saturating_add(6)
            }
            338 | 438 => self.start_recurring_recruit(miracle, below)?,
            // 开幕雷击、开幕叠甲
            320 => {
                self.battle_effects.opening_enemy_loss =
                    self.battle_effects.opening_enemy_loss.saturating_add(12)
            }
            420 => {
                self.battle_effects.opening_enemy_loss =
                    self.battle_effects.opening_enemy_loss.saturating_add(18)
            }
            321 => {
                self.battle_effects.opening_front_shield =
                    self.battle_effects.opening_front_shield.saturating_add(25)
            }
            421 => {
                self.battle_effects.opening_front_shield =
                    self.battle_effects.opening_front_shield.saturating_add(50)
            }
            // 负重回报、舍命悬赏
            328 => self.battle_effects.add_burden(2),
            428 => self.battle_effects.add_burden(3),
            329 => self.battle_effects.add_bounty(6),
            429 => self.battle_effects.add_bounty(8),
            // 风险回报、难度削减
            327 => self.battle_effects.add_risk(10),
            427 => self.battle_effects.add_risk(6),
            334 => self.battle_effects.reduction = self.battle_effects.reduction.saturating_add(3),
            434 => self.battle_effects.reduction = self.battle_effects.reduction.saturating_add(6),
            // 下个窗口见、阿哈返现、对影成双
            305 | 405 => {
                self.shop.effects.lineup_refreshes =
                    self.shop.effects.lineup_refreshes.saturating_add(2)
            }
            459 => self.shop.effects.cashback_purchases = 2,
            462 => self.shop.effects.bonus_purchases = 1,
            // 免费视窗、幸运连环
            302 | 402 => self.grant_free_refreshes(2),
            340 => self.grant_free_refreshes(7),
            440 => self.grant_free_refreshes(10),
            // 同类相吸、同费易容、本心侧写
            304 | 404 => {
                self.refresh_matching_pair(below)?;
                return Ok(self.shop.aha_offer);
            }
            310 | 410 => self.split_same_cost(below)?,
            345 | 445 => self.exchange_projectors()?,
            // 商店变绿！
            307 | 407 => {
                self.refresh_two_star_shop(below);
                return Ok(self.shop.aha_offer);
            }
            // 商店变蓝！、商店变紫、商店镀金！
            303 | 403 => {
                self.refresh_shop_at_cost(crate::CharacterCost::THREE, below);
                self.credit(u32::from(miracle.ascended()));
            }
            342 | 442 => self.refresh_shop_at_cost(crate::CharacterCost::FOUR, below),
            341 | 441 => self.refresh_shop_at_cost(crate::CharacterCost::FIVE, below),
            // 优秀新人、王牌新人、新人报到、明星汇演、谒者登场
            308 | 408 => self.grant_recruits::<1>(|run, ch| run.character_cost(ch) == 4, below)?,
            309 | 409 => self.grant_recruits::<1>(|run, ch| run.character_cost(ch) == 5, below)?,
            311 | 411 => self.grant_recruits::<2>(
                |run, ch| run.character_cost(ch) == 4 && !run.pool.as_ref().unwrap().owns(ch),
                below,
            )?,
            337 | 437 => self.grant_all_fives()?,
            461 => self.grant_recruits::<1>(
                |run, ch| {
                    let (elation, moon_game) = run.moon_lord_memberships(ch);
                    elation || moon_game
                },
                below,
            )?,
            // 摇身一变！、摇身一变！！！、变身魔术、变身魔法
            330 | 430 => self.transform_one(3, below)?,
            331 | 431 => self.transform_one(4, below)?,
            343 | 443 => self.transform_bench(transform::Mode::Random, below)?,
            344 | 444 => self.transform_bench(transform::Mode::Upgrade, below)?,
            // 浅浅小憩、深度睡眠
            332 | 432 => {
                let heal = if miracle.ascended() { 4 } else { 2 };
                self.health.current = self
                    .health
                    .current
                    .saturating_add(heal)
                    .min(self.health.maximum);
            }
            333 | 433 => {
                self.health.maximum = self.health.maximum.saturating_add(15);
                self.health.current = self.health.current.saturating_add(15);
            }
            // 装备补完
            314 | 414 => {
                if !self.items.complete_equipment(
                    miracle.ascended(),
                    self.effects.dissolution(),
                    below,
                ) {
                    return Err(PurchaseError::InsufficientCandidates);
                }
            }
            // 哈基维利
            347 | 447 => {
                let power = if miracle.ascended() { 500 } else { 150 };
                if !self.join_trailblaze(self.traits.moon_lord_rules().aha, power) {
                    return Err(PurchaseError::InsufficientCandidates);
                }
            }
            // 教练热身？！、阿哈亮相
            335 | 435 => {
                let rules = self.traits.moon_lord_rules();
                self.add_extra_trait(rules.aha, rules.moon_game);
            }
            346 | 446 => self.grant_reward_character(self.traits.moon_lord_rules().aha),
            // 肖像速写、完美光影、敲敲打打、火与钢、欢愉武备
            306 | 406 => self.grant_consumable(EmployeeProjector),
            339 | 439 => self.grant_consumable(PerfectProjector),
            312 => self.grant_consumable(Furnace),
            318 | 418 => {
                self.grant_consumable(Furnace);
                self.grant_consumable(RemovalWrench);
            }
            317 | 417 => {
                self.grant_reward_box(EquipmentBoxKind::Basic);
                self.grant_reward_box(EquipmentBoxKind::AhaBasic);
            }
            // 阿哈，拆拆捡捡！、阿哈，敲敲打打！、阿哈，点点关注！
            350 | 450 => {
                self.grant_consumable(AhaRemovalWrench);
                if miracle.ascended() {
                    self.grant_consumable(AhaFurnace);
                }
            }
            351 | 451 => {
                self.grant_consumable(AhaFurnace);
                if miracle.ascended() {
                    self.grant_consumable(Furnace);
                }
            }
            352 | 452 => {
                self.grant_consumable(AhaPrivilegeCard);
                if miracle.ascended() {
                    self.grant_reward_box(EquipmentBoxKind::AhaBasic);
                }
            }
            463 => self.convert_leftmost_five()?,
            464 => self.combine_mixed_costs()?,
            465 => self.combine_fives()?,
            466 => self.graduate_aha()?,
            _ => return Err(PurchaseError::UnsupportedMiracle),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
