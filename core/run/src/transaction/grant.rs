//! 先核对全部资源和随机候选，再提交即时变化并绑定持续效果。
use crate::{
    RunState,
    effect::{Draw, Effect, Replacement, Reward, RosterDraw, Trigger},
    environment::{InvestmentChoiceError, InvestmentQuality},
};
use InvestmentChoiceError::*;
enum RecruitSource {
    Random(Vec<crate::CharacterId>),
    Fixed(crate::CharacterId),
}

struct RecruitPlan {
    candidates: RecruitSource,
    stars: u8,
    count: u8,
    after_supply: Option<u8>,
}

impl RecruitPlan {
    fn random(
        run: &RunState,
        plans: Option<&mut Vec<Self>>,
        cost: u8,
        stars: u8,
        count: u8,
        after_supply: Option<u8>,
    ) -> Result<(), InvestmentChoiceError> {
        let mut candidates = run.recruitable(cost, stars).peekable();
        if candidates.peek().is_none() {
            return Err(NoRecruit(cost));
        }
        // 枚举可见候选只需确认存在合格角色。真正领取时才固定整批名单。
        if let Some(plans) = plans {
            plans.push(Self {
                candidates: RecruitSource::Random(candidates.collect()),
                stars,
                count,
                after_supply,
            });
        }
        Ok(())
    }

    fn grant(self, run: &mut RunState, below: Draw<'_>, followups: &mut Vec<Effect>) {
        for _ in 0..self.count {
            let character = match &self.candidates {
                RecruitSource::Random(pool) => pool[below(pool.len())],
                RecruitSource::Fixed(id) => *id,
            };
            let unit = crate::Unit {
                character,
                stars: self.stars,
            };
            run.grant_reward_unit(unit);
            if let Some(extra) = self.after_supply {
                followups.push(Effect::On(Trigger::RecurringRecruit {
                    character,
                    after_supply: extra,
                }));
            }
        }
    }
}
#[derive(Default)]
struct GrantPlan {
    xp: u32,
    refreshes: u32,
    sell_all: u8,
    gold: u32,
    health: u8,
    health_loss: u8,
    exchange_health: bool,
    spend: u32,
    deposit: Option<(u8, u32)>,
    copy_npc: Option<crate::Npc>,
    choice: Option<ExtraChoice>,
}
pub(crate) enum ExtraChoice {
    Random(InvestmentQuality),
    Investment {
        nodes: u8,
        quality: InvestmentQuality,
        refreshes: u8,
        now: bool,
    },
    Endorsement,
}
fn check_pool(run: &RunState, kind: crate::EquipmentKind) -> Result<(), InvestmentChoiceError> {
    if run.items.aha_definitions(kind).is_empty() {
        return Err(if kind == crate::EquipmentKind::Basic {
            NoBasicEquipment
        } else {
            NoEquipment(kind)
        });
    }
    Ok(())
}
impl GrantPlan {
    fn prepare(
        run: &RunState,
        effects: &[Effect],
        mut recruits: Option<&mut Vec<RecruitPlan>>,
    ) -> Result<Self, InvestmentChoiceError> {
        let mut p = Self::default();
        for &effect in effects {
            match effect {
                Effect::DismissSpotlights => {
                    if run.owned_spotlights().next().is_none() {
                        return Err(MissingSpotlight);
                    }
                }
                Effect::ExchangeHealth => p.exchange_health = true,
                Effect::RandomInvestment(quality) => p.choice = Some(ExtraChoice::Random(quality)),
                Effect::Grant(Reward::TalentPack(packs))
                    if run.eligible_packs(packs).next().is_none() =>
                {
                    return Err(NoTalentPack);
                }
                // 聘用书必须能展示四名不同的当前费用角色，尤其是小目录和阿哈变费后。
                Effect::Grant(Reward::Boxes(crate::EquipmentBoxKind::Hiring(cost), count))
                    if count > 0 && run.characters_at_cost(cost).nth(3).is_none() =>
                {
                    return Err(NoRecruit(cost));
                }
                Effect::Grant(Reward::RandomCharacters { cost, .. })
                    if run.recruitable(cost, 1).next().is_none() =>
                {
                    return Err(NoRecruit(cost));
                }
                Effect::On(Trigger::NewHire) => {
                    for cost in 1..=2 {
                        if run.recruitable(cost, 1).next().is_none() {
                            return Err(NoRecruit(cost));
                        }
                    }
                }
                Effect::RecruitRoster { roles, .. } => {
                    for &role in roles {
                        if run.catalog().s2_character(role).is_none() {
                            return Err(MissingRole(role));
                        }
                    }
                }
                Effect::RecruitTier(cost) => {
                    let mut candidates = run.recruitable(cost, 1).peekable();
                    if candidates.peek().is_none() {
                        return Err(NoRecruit(cost));
                    }
                    if let Some(plans) = &mut recruits {
                        plans.extend(candidates.map(|id| RecruitPlan {
                            candidates: RecruitSource::Fixed(id),
                            stars: 1,
                            count: 1,
                            after_supply: None,
                        }));
                    }
                }
                Effect::GoldForMissingHealth => {
                    p.gold = p
                        .gold
                        .saturating_add(run.health.maximum.saturating_sub(run.health.current));
                }
                Effect::ChooseEndorsement => {
                    if run.items.endorsement_pool().len() < 3 {
                        return Err(NoEquipment(crate::EquipmentKind::Advanced));
                    }
                    p.choice = Some(ExtraChoice::Endorsement);
                }
                Effect::CopyPeppy => {
                    p.copy_npc = Some(
                        *run.npcs()
                            .iter()
                            .filter(|npc| npc.is_peppy())
                            .min_by_key(|npc| npc.field)
                            .ok_or(MissingPeppy)?,
                    );
                }
                Effect::RecruitRole { role, count } => {
                    let id = run
                        .catalog()
                        .s2_character(role.0)
                        .ok_or(MissingRole(role.0))?;
                    if let Some(plans) = &mut recruits {
                        plans.push(RecruitPlan {
                            candidates: RecruitSource::Fixed(id),
                            stars: 1,
                            count,
                            after_supply: None,
                        });
                    }
                }
                Effect::Gold(g) => p.gold = p.gold.saturating_add(u32::from(g)),
                Effect::Xp(x) => p.xp = p.xp.saturating_add(u32::from(x)),
                Effect::Refreshes(r) => p.refreshes = p.refreshes.saturating_add(u32::from(r)),
                Effect::Health(h) => p.health = p.health.saturating_add(h),
                Effect::LoseHealth(h) => p.health_loss = p.health_loss.saturating_add(h),
                Effect::Recruit { cost, stars, count } => {
                    RecruitPlan::random(run, recruits.as_deref_mut(), cost, stars, count, None)?
                }
                Effect::SellAll(n) => p.sell_all = n,
                Effect::RepeatRecruit {
                    cost,
                    stars,
                    after_supply,
                } => RecruitPlan::random(
                    run,
                    recruits.as_deref_mut(),
                    cost,
                    stars,
                    1,
                    Some(after_supply),
                )?,
                Effect::RecruitWithGold { cap, price, cost } => {
                    p.spend = run.coins().min(u32::from(cap));
                    let n = p.spend / u32::from(price);
                    if n > 0 {
                        RecruitPlan::random(run, recruits.as_deref_mut(), cost, 1, n as u8, None)?;
                    }
                }
                Effect::Deposit { nodes, bonus } => {
                    p.spend = run.coins();
                    p.deposit = Some((nodes, p.spend.saturating_add(u32::from(bonus))));
                }
                Effect::Choice {
                    nodes,
                    quality,
                    refreshes,
                    now,
                } => {
                    p.choice = Some(ExtraChoice::Investment {
                        nodes,
                        quality,
                        refreshes,
                        now,
                    })
                }
                Effect::On(Trigger::GuestPeppy(_)) => {
                    check_pool(run, crate::EquipmentKind::Advanced)?
                }
                Effect::Grant(Reward::OwnedEmblem) if run.owned_emblems().next().is_none() => {
                    return Err(NoEquipment(crate::EquipmentKind::StarEmblem));
                }
                Effect::Grant(Reward::Random(kind, n)) if n > 0 => check_pool(run, kind)?,
                Effect::On(Trigger::LevelGold { level, gold }) if run.shop_level() >= level => {
                    p.gold = p.gold.saturating_add(u32::from(gold))
                }
                Effect::On(Trigger::HealthLoss { .. })
                | Effect::Replace(Replacement::BenchLimit { .. }) => {
                    check_pool(run, crate::EquipmentKind::Basic)?
                }
                Effect::On(
                    Trigger::TraitGoal {
                        reward: Reward::Random(kind, _),
                        ..
                    }
                    | Trigger::PlaneItems(_, Reward::Random(kind, _))
                    | Trigger::AfterNodes(_, Reward::Random(kind, _))
                    | Trigger::AfterEntries(_, Reward::Random(kind, _))
                    | Trigger::EveryEntries(_, Reward::Random(kind, _))
                    | Trigger::FollowingEntries(_, Reward::Random(kind, _))
                    | Trigger::Complete(_, Reward::Random(kind, _)),
                ) => check_pool(run, kind)?,
                Effect::On(_)
                | Effect::Replace(_)
                | Effect::Modify(_)
                | Effect::Grant(_)
                | Effect::Streak(_)
                | Effect::PromoteField => {}
            }
        }
        Ok(p)
    }
}
impl RunState {
    pub(crate) fn field_and_bench_units(&self) -> impl Iterator<Item = crate::UnitId> + '_ {
        self.board
            .fielded_units()
            .chain(self.bench().iter().flatten().filter_map(|e| e.unit()))
    }

    pub(crate) fn sellable_units(&self) -> impl Iterator<Item = crate::UnitId> + '_ {
        self.field_and_bench_units()
            .filter(|&unit| self.can_sell_unit(unit))
    }

    pub(crate) fn validate_effects(&self, effects: &[Effect]) -> Result<(), InvestmentChoiceError> {
        GrantPlan::prepare(self, effects, None).map(|_| ())
    }

    pub(crate) fn apply_effects(
        &mut self,
        source: impl Into<crate::EffectSource>,
        effects: &[Effect],
        below: Draw<'_>,
    ) -> Result<Option<ExtraChoice>, InvestmentChoiceError> {
        let run = self;
        let mut recruits = Vec::new();
        let setup = GrantPlan::prepare(run, effects, Some(&mut recruits))?;
        let mut health = run.health_after_gain(setup.health);
        let previous = health.current;
        let balance = if setup.exchange_health {
            run.exchange_balance(&mut health)
        } else {
            run.coins()
        };
        health.lose_outside_battle(setup.health_loss.into());
        let loss = previous.saturating_sub(health.current);
        let sales = if setup.sell_all == 0 {
            Vec::new()
        } else {
            run.sellable_units().collect()
        };
        let gold = sales
            .iter()
            .fold(setup.gold, |total, &unit| {
                total.saturating_add(
                    run.sale_price(unit)
                        .saturating_mul(u32::from(setup.sell_all)),
                )
            })
            .saturating_add(run.effects.loss_gold(loss));
        let plan = super::Changes {
            spend: setup.spend,
            gold,
            xp: setup.xp,
            refreshes: setup.refreshes,
            ..Default::default()
        }
        .prepare_with_balance(run, balance);
        for id in sales {
            run.withdraw_sale(id);
        }
        plan.commit(run);
        let mut followups = Vec::new();
        for recruit in recruits {
            recruit.grant(run, below, &mut followups);
        }

        if let Some(npc) = setup.copy_npc {
            run.add_npc(npc.npc_id, npc.equipment);
        }

        let claim = run.record_health_loss(loss, health.current);
        run.credit(claim);
        run.health = health;
        run.apply_loss_rewards(loss, &mut *below);

        if let Some((nodes, gold)) = setup.deposit {
            run.effects.defer_payment(nodes, gold);
        }
        for &effect in effects {
            match effect {
                Effect::RecruitRoster { roles, draw } => {
                    // 同一份名单无放回招募。延迟发放的剩余成员也在选择时确定。
                    let mut remaining: Vec<_> = roles
                        .iter()
                        .filter_map(|&role| run.catalog().s2_character(role))
                        .collect();
                    let count = match draw {
                        RosterDraw::Half { .. } => remaining.len() / 2,
                        RosterDraw::Sample(count) => usize::from(count),
                    };
                    for _ in 0..count {
                        run.grant_reward_character(remaining.swap_remove(below(remaining.len())));
                    }
                    if let RosterDraw::Half { after } = draw {
                        followups.extend(remaining.into_iter().map(|id| {
                            Effect::On(Trigger::AfterEntries(after, Reward::Character(id)))
                        }));
                    }
                }
                Effect::Streak(n) => run.win_streak = n.into(),
                Effect::Grant(r) => run.grant_effect_reward(r, below),
                Effect::DismissSpotlights => run.dismiss_spotlights(),
                Effect::PromoteField => run.promote_field_costs(&mut *below),
                _ => {}
            }
        }
        // 需要先选定装备的来源在确认选择时一次登记。
        if !matches!(setup.choice, Some(ExtraChoice::Endorsement)) {
            run.bind_effects(source.into(), effects.iter().chain(&followups));
        }
        // 连续三选一可以停留在同一节点。下一次选择前先结清本次即时奖励。
        run.resolve_shop_rewards(below);
        Ok(setup.choice)
    }
}
