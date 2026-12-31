//! 已绑定的效果按事件存储。高频操作只遍历对应事件，变量通过局内槽位读写。
use super::*;
use crate::session::{BattleStats, ReportNeeds};
use crate::shop::DealTarget;
#[derive(Clone, Debug)]
pub(super) struct Rebate {
    pub cost: u8,
    pub every: u8,
    pub gold: u8,
    pub progress: Variable,
}
#[derive(Clone, Debug)]
pub(super) struct LossReward {
    pub every: u8,
    pub gold: u8,
    pub items: u8,
    pub remainder: Variable,
}
#[derive(Clone, Debug, Default)]
pub(super) struct Triggers {
    pub retain_participants: bool,
    pub node_entry: Vec<(NodeKind, Reward)>,
    pub participation: Vec<(MemberTarget, Participation)>,
    pub refresh_goals: Vec<refresh::Goal>,
    pub plane_credits: Vec<refresh::PlaneCredits>,
    pub recurring_recruits: Vec<CharacterId>,
    pub after_supply: Vec<CharacterId>,
    pub plane_items: Vec<(usize, Reward)>,
    pub streak_equipment: Vec<(u8, u32, Variable)>,
    pub new_hires: u32,
    pub three_star_gold: u32,
    pub promotion_pair: Vec<(u8, u8, Consumable, Variable)>,
    pub level_entry: Vec<(u8, u8, Variable)>,
    pub entry_xp: Vec<(EntryCondition, u8)>,
    pub enter: Vec<EntryAction>,
    pub complete: Vec<(NodeKind, Reward)>,
    pub next_boss: Vec<(BossReward, Variable)>,
    pub skips: Option<Variable>,
    // 星级和已触发费用位图，每档在第一次购买成功时置位。
    pub first_per_cost: Option<(u8, Variable)>,
    pub power: Vec<(u32, u8, Variable)>,
    pub stats: Vec<StatReward>,
    pub needs: ReportNeeds,
    pub protections: Vec<health::Protection>,
    pub quality_upgrade: Option<Variable>,
    pub progressive_traits: Option<(u8, &'static [Reward], Variable)>,
    pub trait_goal: Vec<(u8, Reward, Variable)>,
    pub kill_drop: Vec<u8>,
    pub loss: Vec<LossReward>,
    pub ownership: Vec<(u8, Consumable, u8, Variable)>,
    pub first: Vec<([u8; 5], Variable)>,
    pub promote: Vec<(u8, u8, Variable)>,
    pub purchase: Vec<Rebate>,
    pub refresh: Vec<(Variable, u8, bool, Option<crate::CharacterCost>)>,
    pub timer: Option<(u8, u8, Variable)>,
    pub income: Vec<(u8, Option<Variable>)>,
    /// 剩余入场数、重复周期（零为单次）、到期奖励。
    pub after_entries: Vec<(Variable, u8, Reward)>,
    pub all_supply: Vec<Variable>,
    pub following_entries: Vec<(Variable, Reward)>,
    pub guest_peppy: Option<Variable>,
}
#[derive(Default)]
pub(crate) struct StatsRewards {
    pub gold: u32,
    pub xp: u32,
    pub healing: u32,
}

impl RunState {
    /// 下一场结算需要哪些统计。战斗开始后以签发的 [crate::session::BattleStart::required_stats] 为准。
    pub fn required_battle_stats(&self) -> ReportNeeds {
        let triggers = &self.effects.bindings.triggers;
        ReportNeeds {
            peak_power: triggers
                .power
                .iter()
                .any(|&(_, _, claimed)| self.effects.vars.read(claimed) == 0),
            kills: !triggers.kill_drop.is_empty(),
            ticket_gold: self.has_skill_ticket(),
            train_strikes: self.train_fuel() > 0,
            ..triggers.needs
        }
    }
}

impl Triggers {
    pub(super) fn on_stats(&mut self, rule: StatReward) {
        match rule {
            StatReward::ZeroDamageXp { .. } => self.needs.zero_damage_members = true,
            StatReward::HealByAv { .. } | StatReward::GoldByAv { .. } => {
                self.needs.remaining_av = true
            }
            StatReward::NoKnockout(_) => self.needs.any_knockout = true,
        }
        self.stats.push(rule);
    }
}

impl Effects {
    pub(crate) fn upgrade_pending(&self) -> bool {
        self.bindings
            .triggers
            .quality_upgrade
            .is_some_and(|slot| self.vars.read(slot) > 0)
    }
    pub(crate) fn spend_upgrade(&mut self) {
        if let Some(slot) = self.bindings.triggers.quality_upgrade {
            self.vars.tick(slot);
        }
    }
    pub(crate) fn stats_rewards(&self, s: BattleStats) -> StatsRewards {
        let mut r = StatsRewards::default();
        for &(power, gold, claimed) in &self.bindings.triggers.power {
            if self.vars.read(claimed) == 0 && s.peak_power >= power {
                r.gold = r.gold.saturating_add(u32::from(gold));
            }
        }
        for &rule in &self.bindings.triggers.stats {
            match rule {
                StatReward::ZeroDamageXp { members, xp } => {
                    r.xp = r
                        .xp
                        .saturating_add(u32::from(s.zero_damage_members / members) * u32::from(xp))
                }
                StatReward::HealByAv { av, cap } => {
                    r.healing = r
                        .healing
                        .saturating_add((s.remaining_av / u32::from(av)).min(u32::from(cap)))
                }
                StatReward::GoldByAv { av, cap } => {
                    r.gold = r
                        .gold
                        .saturating_add((s.remaining_av / u32::from(av)).min(u32::from(cap)))
                }
                StatReward::NoKnockout(gold) => {
                    if !s.any_knockout {
                        r.gold = r.gold.saturating_add(u32::from(gold))
                    }
                }
            }
        }
        r
    }
    pub(crate) fn commit_stats(&mut self, stats: BattleStats) {
        for &(threshold, _, claimed) in &self.bindings.triggers.power {
            if stats.peak_power >= threshold {
                self.vars.set(claimed, 1);
            }
        }
    }
    pub(crate) fn consume_loss(&mut self, loss: u32) -> u32 {
        if loss == 0 {
            return 0;
        }
        let mut count = 0u32;
        for r in &self.bindings.triggers.loss {
            let (groups, next) = self.vars.groups(r.remainder, loss, r.every);
            self.vars.set(r.remainder, next);
            count = count.saturating_add(groups.saturating_mul(u32::from(r.items)));
        }
        count
    }
    pub(crate) fn loss_gold(&self, loss: u32) -> u32 {
        self.bindings
            .triggers
            .loss
            .iter()
            .map(|r| {
                self.vars
                    .groups(r.remainder, loss, r.every)
                    .0
                    .saturating_mul(u32::from(r.gold))
            })
            .fold(0u32, u32::saturating_add)
    }
    fn first_cost_promotion(&self, cost: u8) -> Option<(u8, Variable, u32)> {
        let (stars, slot) = self.bindings.triggers.first_per_cost?;
        if !(1..=5).contains(&cost) {
            return None;
        }
        let mask = 1u32 << (cost - 1);
        (self.vars.read(slot) & mask == 0).then_some((stars, slot, mask))
    }
    pub(crate) fn purchase_stars(&self, cost: u8) -> Option<u8> {
        let single = self
            .bindings
            .triggers
            .promote
            .iter()
            .find(|&&(target, _, slot)| cost == target && self.vars.read(slot) > 0)
            .map(|&(_, stars, _)| stars);
        single.max(self.first_cost_promotion(cost).map(|(stars, _, _)| stars))
    }

    pub(crate) fn finish_purchase_promotion(&mut self, cost: u8) -> bool {
        for &(target, _, slot) in &self.bindings.triggers.promote {
            if target == cost && self.vars.tick(slot) {
                break;
            }
        }
        let Some((_, slot, mask)) = self.first_cost_promotion(cost) else {
            return false;
        };
        self.vars.set(slot, self.vars.read(slot) | mask);
        true
    }
    pub(crate) fn purchase_rewards(&self, cost: u8, count: u32) -> (u32, u32) {
        let mut gold = 0u32;
        let mut xp = 0u32;
        for r in &self.bindings.triggers.purchase {
            if r.cost == cost {
                gold = gold.saturating_add(
                    self.vars
                        .groups(r.progress, count, r.every)
                        .0
                        .saturating_mul(u32::from(r.gold)),
                )
            }
        }
        if (1..=5).contains(&cost) {
            for &(values, slot) in &self.bindings.triggers.first {
                if self.vars.read(slot) & (1 << cost) == 0 {
                    xp = xp.saturating_add(u32::from(values[usize::from(cost - 1)]))
                }
            }
        }
        (gold, xp)
    }
    pub(crate) fn commit_purchase(&mut self, cost: u8, count: u32) {
        for r in &self.bindings.triggers.purchase {
            if r.cost == cost {
                self.vars
                    .set(r.progress, self.vars.groups(r.progress, count, r.every).1);
            }
        }
        if (1..=5).contains(&cost) {
            for &(_, slot) in &self.bindings.triggers.first {
                self.vars.set(slot, self.vars.read(slot) | (1 << cost));
            }
        }
    }
}

impl RunState {
    pub(crate) fn record_spending(&mut self, charge: u32) {
        self.effects.spent |= charge != 0;
    }
    pub(crate) fn equipment_crafted(&mut self, count: usize) {
        self.grant_free_refreshes(
            (count.min(u32::MAX as usize) as u32)
                .saturating_mul(self.effects.bindings.modifiers.craft_refresh),
        );
    }
    pub(crate) fn offers_dealt(&mut self, mut below: impl FnMut(usize) -> usize) {
        let chance = self.effects.shop().refund_chance;
        if chance != 0 && below(100) < usize::from(chance) {
            self.grant_free_refreshes(1);
        }
        let gold = self.effects.bindings.modifiers.duplicate_gold;
        if gold > 0
            && self
                .offers()
                .iter()
                .enumerate()
                .any(|(i, offer)| offer.is_some() && self.offers()[..i].contains(offer))
        {
            self.credit(gold);
        }
    }
    /// 每次实际刷新推进全部来源。限定货架优先时仍保留本次计数。
    pub(crate) fn advance_refresh_tier(&mut self) -> Option<DealTarget> {
        let rules = &self.effects.bindings.triggers.refresh;
        let mut tier = None;
        for &(slot, every, first, cost) in rules {
            let n = self.effects.vars.read(slot).saturating_add(1);
            self.effects.vars.set(slot, n);
            if tier.is_none() && ((first && n == 1) || n.is_multiple_of(every.into())) {
                tier = cost.map(DealTarget::ExactCost).or_else(|| {
                    self.bench()
                        .iter()
                        .flatten()
                        .find_map(|e| e.unit())
                        .map(|id| {
                            DealTarget::ShopTier(
                                self.actual_cost(self.unit(id).character).shop_tier(),
                            )
                        })
                });
            }
        }
        tier
    }
    /// 每次击败按绑定顺序分别判定，新增击败不会改变前面已经命中的记录。
    pub(crate) fn each_kill_drop(&self, kills: u16, draw: Draw<'_>, mut grant: impl FnMut(u16)) {
        let chances = &self.effects.bindings.triggers.kill_drop;
        if chances.is_empty() {
            return;
        }
        for ordinal in 1..=kills {
            for &chance in chances {
                if draw(100) < usize::from(chance) {
                    grant(ordinal);
                }
            }
        }
    }
    /// 未签发敌人名单的手工回放仍由调用方提供矿的品质与内容。
    pub(crate) fn roll_kill_drops(&mut self, kills: u16, draw: Draw<'_>) {
        let mut pending = self.crystals.pending_loot;
        self.each_kill_drop(kills, draw, |_| pending = pending.saturating_add(1));
        self.crystals.pending_loot = pending;
    }
    pub(crate) fn apply_loss_rewards(&mut self, loss: u32, draw: Draw<'_>) {
        let count = self.effects.consume_loss(loss);
        self.grant_basic_items(count, draw);
    }
    /// 人脉进阶当前的非独立羁绊数和下次领奖门槛。
    pub fn network_progress(&self) -> Option<(u16, u32)> {
        let (initial, _, claimed) = self.effects.bindings.triggers.progressive_traits?;
        Some((
            self.active_traits(false),
            self.effects
                .vars
                .read(claimed)
                .saturating_add(initial.into()),
        ))
    }
    pub(crate) fn record_battle_goals(&mut self, draw: Draw<'_>) {
        if let Some((_, rewards, claimed)) = self.effects.bindings.triggers.progressive_traits
            && let Some((active, goal)) = self.network_progress()
            && u32::from(active) >= goal
        {
            let index = self.effects.vars.read(claimed) as usize;
            if let Some(&reward) = rewards.get(index).or_else(|| rewards.last()) {
                self.effects.vars.add(claimed, 1);
                self.grant_effect_reward(reward, draw);
            }
        }
        for &(minimum, reward, claimed) in &self.effects.bindings.triggers.trait_goal {
            if self.effects.vars.read(claimed) == 0
                && self.active_traits(true) >= u16::from(minimum)
            {
                self.effects.vars.set(claimed, 1);
                self.effects.timed.next_entry.push(reward);
            }
        }
    }
    pub(crate) fn ownership_changed(&mut self, ch: CharacterId) {
        self.check_ownership(Some(ch));
    }
    pub(super) fn check_ownership(&mut self, changed: Option<CharacterId>) {
        for i in 0..self.effects.bindings.triggers.ownership.len() {
            let (copies, item, count, claimed) = self.effects.bindings.triggers.ownership[i];
            if self.effects.vars.read(claimed) != 0 {
                continue;
            }
            let reached = if let Some(ch) = changed {
                self.units()
                    .filter(|(id, u)| u.character == ch && !self.is_summoned(*id))
                    .map(|(_, u)| u.copies())
                    .fold(0u32, u32::saturating_add)
                    >= u32::from(copies)
            } else {
                let mut totals = vec![0u32; self.catalog.tier_range(4).end];
                self.units().any(|(id, u)| {
                    if self.is_summoned(id) {
                        return false;
                    }
                    let n = &mut totals[u.character.index()];
                    *n = n.saturating_add(u.copies());
                    *n >= u32::from(copies)
                })
            };
            if reached {
                self.effects.vars.set(claimed, 1);
                for _ in 0..count {
                    self.grant_consumable(item)
                }
            }
        }
    }
}

impl RunState {
    /// 免战牌剩余次数。普通战斗以外的节点保留次数。
    pub fn remaining_battle_skips(&self) -> u32 {
        let state = &self.effects;
        state
            .bindings
            .triggers
            .skips
            .map_or(0, |slot| state.vars.read(slot))
    }

    pub(crate) fn use_battle_skip(&mut self) {
        let state = &mut self.effects;
        if let Some(slot) = state.bindings.triggers.skips {
            state.vars.tick(slot);
        }
    }

    pub(crate) fn next_boss_gold(&self) -> u32 {
        let state = &self.effects;
        if !state
            .bindings
            .triggers
            .next_boss
            .iter()
            .any(|&(reward, slot)| {
                matches!(reward, BossReward::SaleValue) && state.vars.read(slot) > 0
            })
        {
            return 0;
        }
        // 搜打撤按售价估值，不出售角色。锁定实例仍有售价，召唤物为零。
        self.field_and_bench_units()
            .map(|id| self.sale_price(id))
            .fold(0u32, u32::saturating_add)
    }

    pub(crate) fn finish_boss_rewards(&mut self) {
        for i in 0..self.effects.bindings.triggers.next_boss.len() {
            let (reward, slot) = self.effects.bindings.triggers.next_boss[i];
            if self.effects.vars.tick(slot)
                && let BossReward::BasicSet(count) = reward
            {
                for definition in crate::generated_run_catalog::BASIC_EQUIPMENT {
                    for _ in 0..count {
                        self.grant_equipment(definition);
                    }
                }
            }
        }
    }
}

#[test]
fn kill_drop_rolls_belong_to_the_last_signed_attempt() {
    use crate::{
        NodeResult,
        route::RouteProgress,
        session::{BattleReport, MatchSession},
        simulation::SpawnOutcome,
    };
    let play = |reenter: Option<u64>, retry: bool, fill: usize| {
        let mut run = crate::simulation::s2_fixture();
        crate::tests::place_front(&mut run);
        // 固定一项命中，另一项按概率独立判定，检查每次追加击败时前缀不变。
        Arc::make_mut(&mut run.effects.bindings)
            .triggers
            .kill_drop
            .extend([100, 35]);
        let mut route = RouteProgress::default();
        route.opponents = Some(Arc::new(crate::opponents::Plan::draw(false, |_| 0)));
        let mut game = MatchSession::new(run, route).unwrap();
        let first = game.start_battle(|| 42).unwrap();
        assert!(first.required_stats.kills);
        let mut last = first.id;
        if retry {
            last = game.restart_battle().unwrap().id;
        }
        if let Some(seed) = reenter {
            game.leave_battle().unwrap();
            last = game.reenter_battle(|| seed).unwrap().id;
        }
        let input = game.battle_input(last).unwrap();
        let mut enemies: Vec<_> = input
            .opponents
            .as_ref()
            .unwrap()
            .members
            .iter()
            .map(|m| (m.id, SpawnOutcome::Pending))
            .collect();
        let mut seen = Vec::new();
        for i in 0..enemies.len() {
            enemies[i].1 = SpawnOutcome::Exited { min_hp_ratio: 0.25 };
            assert_eq!(input.crystal_snapshot(&enemies).unwrap().investment, seen);
            enemies[i].1 = SpawnOutcome::Defeated;
            let now = input.crystal_snapshot(&enemies).unwrap();
            assert_eq!(input.crystal_snapshot(&enemies).unwrap(), now);
            assert!(now.investment.starts_with(&seen));
            assert!(now.investment.len() > seen.len());
            assert!(
                now.investment[seen.len()..]
                    .iter()
                    .all(|d| usize::from(d.kill) == i + 1)
            );
            seen = now.investment;
        }
        let before = game.run().pending_crystals().len();
        assert_eq!(game.run().pending_loot(), 0);
        let report = |kills| BattleReport {
            stats: Some(BattleStats {
                kills,
                ..Default::default()
            }),
            ..Default::default()
        };
        let count = enemies.len() as u16;
        assert!(
            game.finish_battle_with_report(
                last,
                NodeResult::Win,
                100.,
                report(count + 1),
                &mut vec![],
                |_| 0
            )
            .is_err()
        );
        assert_eq!(game.run().pending_crystals().len(), before);
        let mut branch = game.clone();
        branch
            .finish_battle_with_report(last, NodeResult::Loss, 0., report(0), &mut vec![], |_| 0)
            .unwrap();
        assert_eq!(branch.run().pending_crystals().len(), before);
        game.finish_battle_with_report(
            last,
            NodeResult::Loss,
            75.,
            report(count),
            &mut vec![],
            |n| fill % n,
        )
        .unwrap();
        let actual: Vec<_> = game
            .run()
            .pending_crystals()
            .skip(before)
            .map(|(_, q)| q)
            .collect();
        assert_eq!(actual, seen.iter().map(|d| d.quality).collect::<Vec<_>>());
        assert_eq!(game.run().pending_loot(), 0);
        seen
    };
    let first = play(None, false, 0);
    assert_eq!(play(None, true, 99), first);
    assert_eq!(play(Some(42), false, 41), first);
    assert!((0..16).any(|seed| play(Some(seed), false, 0) != first));
}
