mod characters;
mod transform;

use crate::{
    RunState,
    items::{Consumable, EquipmentBoxKind},
    shop::PurchaseError,
};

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

// 成交前确定全部候选。招募和变换共用检查，抽取失败时仍保留货架、原角色和余额。
fn draw_candidates<const N: usize, T>(
    candidates: impl Iterator<Item = T> + Clone,
    below: impl FnMut(usize) -> usize,
) -> Result<[T; N], PurchaseError> {
    let count = candidates.clone().count();
    let indices =
        crate::sampling::try_distinct_prefix::<N>(count, N, below).map_err(|err| match err {
            crate::choice::PoolError::Insufficient { .. } => PurchaseError::InsufficientCandidates,
            error => PurchaseError::Draw(error),
        })?;
    Ok(indices.map(|i| {
        candidates
            .clone()
            .nth(i)
            .expect("抽取的是同一份候选中的有效下标")
    }))
}

/// 上架时确定的神迹。ID 对应图鉴中该形态的 stages 条目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Miracle {
    id: u16,
    price: u8,
}

impl Miracle {
    /// 返回该形态在神迹配置中的编号。
    pub fn id(self) -> u16 {
        self.id
    }

    /// 判断上架时抽到的是否为七费阿哈对应的进阶形态。
    pub fn ascended(self) -> bool {
        self.id >= 401
    }

    /// 返回该形态在配置中的金币价格。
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

    /// 返回刷新后第五格新上架的阿哈商品。
    pub(super) fn apply(
        self,
        run: &mut RunState,
        mut below: impl FnMut(usize) -> usize,
    ) -> Result<Option<super::AhaProduct>, PurchaseError> {
        use Consumable::*;
        let ascended = self.ascended();
        match self.id {
            // 来，财来、阿哈请客、翻飞之币
            301 => run.economy.credit(1),
            401 => run.economy.credit(3),
            458 => run.economy.credit(6),
            325 | 425 => run
                .economy
                .credit(1 + u32::from(ascended) + 4 * below(2) as u32),
            // 战后香槟、垄断亮相
            326 | 426 => {
                let value = &mut run.battle_effects.champagne_gold;
                *value = value.saturating_add(if ascended { 6 } else { 5 });
            }
            338 | 438 => run.start_recurring_recruit(self, below)?,
            // 开幕雷击、开幕叠甲
            320 | 420 => {
                let value = &mut run.battle_effects.opening_enemy_loss;
                *value = value.saturating_add(if ascended { 18 } else { 12 });
            }
            321 | 421 => {
                let value = &mut run.battle_effects.opening_front_shield;
                *value = value.saturating_add(if ascended { 50 } else { 25 });
            }
            // 负重回报、舍命悬赏
            328 | 428 => run.battle_effects.add_burden(if ascended { 3 } else { 2 }),
            329 | 429 => run.battle_effects.add_bounty(if ascended { 8 } else { 6 }),
            // 风险回报、难度削减
            327 | 427 => run.battle_effects.add_risk(if ascended { 6 } else { 10 }),
            334 | 434 => {
                run.battle_effects.reduction = run
                    .battle_effects
                    .reduction
                    .saturating_add(if ascended { 6 } else { 3 })
            }
            // 下个窗口见、阿哈返现、对影成双
            305 | 405 => {
                run.shop.effects.lineup_refreshes =
                    run.shop.effects.lineup_refreshes.saturating_add(2)
            }
            459 => run.shop.effects.cashback_purchases = 2,
            462 => run.shop.effects.bonus_purchases = 1,
            // 免费视窗、幸运连环
            302 | 402 => run.economy.grant_free_refreshes(2),
            340 | 440 => run
                .economy
                .grant_free_refreshes(if ascended { 10 } else { 7 }),
            // 同类相吸、同费易容、本心侧写
            304 | 404 => {
                run.refresh_matching_pair(below)?;
                return Ok(run.shop.aha_offer);
            }
            310 | 410 => run.split_same_cost(below)?,
            345 | 445 => run.exchange_projectors()?,
            // 商店变绿！
            307 | 407 => {
                run.refresh_two_star_shop(below);
                return Ok(run.shop.aha_offer);
            }
            // 商店变蓝！、商店变紫、商店镀金！
            303 | 403 => {
                run.refresh_shop_at_cost(crate::board::CharacterCost::THREE, below);
                run.economy.credit(u32::from(ascended));
            }
            342 | 442 => run.refresh_shop_at_cost(crate::board::CharacterCost::FOUR, below),
            341 | 441 => run.refresh_shop_at_cost(crate::board::CharacterCost::FIVE, below),
            // 优秀新人、王牌新人、新人报到、明星汇演、谒者登场
            308 | 408 => run.grant_recruits::<1>(|run, ch| run.character_cost(ch) == 4, below)?,
            309 | 409 => run.grant_recruits::<1>(|run, ch| run.character_cost(ch) == 5, below)?,
            311 | 411 => run.grant_recruits::<2>(
                |run, ch| {
                    run.character_cost(ch) == 4
                        && run.pool.as_ref().is_some_and(|pool| !pool.owns(ch))
                },
                below,
            )?,
            337 | 437 => run.grant_all_fives()?,
            461 => run.grant_recruits::<1>(
                |run, ch| {
                    let (elation, moon_game) = run.moon_lord_memberships(ch);
                    elation || moon_game
                },
                below,
            )?,
            // 摇身一变！、摇身一变！！！、变身魔术、变身魔法
            330 | 430 => run.transform_one(3, below)?,
            331 | 431 => run.transform_one(4, below)?,
            343 | 443 => run.transform_bench(transform::Mode::Random, below)?,
            344 | 444 => run.transform_bench(transform::Mode::Upgrade, below)?,
            // 浅浅小憩、深度睡眠
            332 | 432 => {
                let heal = if ascended { 4 } else { 2 };
                run.health.current = run
                    .health
                    .current
                    .saturating_add(heal)
                    .min(run.health.maximum);
            }
            333 | 433 => {
                run.health.maximum = run.health.maximum.saturating_add(15);
                run.health.current = run.health.current.saturating_add(15);
            }
            // 装备补完
            314 | 414 => {
                if !run.items.complete_equipment(
                    self.ascended(),
                    run.effects.modifiers().dissolution,
                    below,
                ) {
                    return Err(PurchaseError::InsufficientCandidates);
                }
            }
            // 哈基维利
            347 | 447 => {
                let power = if ascended { 500 } else { 150 };
                if !run.join_trailblaze(run.traits.moon_lord_rules().aha, power) {
                    return Err(PurchaseError::InsufficientCandidates);
                }
            }
            // 教练热身？！、阿哈亮相
            335 | 435 => {
                let rules = run.traits.moon_lord_rules();
                run.add_extra_trait(rules.aha, rules.moon_game);
            }
            346 | 446 => run.grant_reward_character(run.traits.moon_lord_rules().aha),
            // 肖像速写、完美光影、敲敲打打、火与钢、欢愉武备
            306 | 406 => run.grant_consumable(EmployeeProjector),
            339 | 439 => run.grant_consumable(PerfectProjector),
            312 => run.grant_consumable(Furnace),
            318 | 418 => {
                run.grant_consumable(Furnace);
                run.grant_consumable(RemovalWrench);
            }
            317 | 417 => {
                run.grant_reward_box(EquipmentBoxKind::Basic);
                run.grant_reward_box(EquipmentBoxKind::AhaBasic);
            }
            // 阿哈，拆拆捡捡！、阿哈，敲敲打打！、阿哈，点点关注！
            350 | 450 => {
                run.grant_consumable(AhaRemovalWrench);
                if ascended {
                    run.grant_consumable(AhaFurnace);
                }
            }
            351 | 451 => {
                run.grant_consumable(AhaFurnace);
                if ascended {
                    run.grant_consumable(Furnace);
                }
            }
            352 | 452 => {
                run.grant_consumable(AhaPrivilegeCard);
                if ascended {
                    run.grant_reward_box(EquipmentBoxKind::AhaBasic);
                }
            }
            463 => run.convert_leftmost_five()?,
            464 => run.combine_mixed_costs()?,
            465 => run.combine_fives()?,
            466 => run.graduate_aha()?,
            _ => return Err(PurchaseError::UnsupportedMiracle),
        }
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
