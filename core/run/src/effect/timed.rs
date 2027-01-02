//! 入场、完成节点、升级和备战计时分别推进，重试不消耗节点期限。
use super::*;
#[derive(Debug, Clone, Copy)]
pub(super) enum Expiration {
    Grant(Reward),
    Unlock(u8),
    Payment(u32),
    Bench { limit: usize, items: u8 },
}
#[derive(Debug, Default, Clone)]
pub(super) struct Timed {
    pending: Vec<(Variable, Expiration)>,
    original_bench: Option<usize>,
    pub levels: Vec<(u8, u32)>,
    pub gold_levels: Vec<(u8, u8)>,
    pub next_entry: Vec<Reward>,
}
impl Effects {
    pub(super) fn schedule(&mut self, nodes: u8, action: Expiration) {
        self.timed
            .pending
            .push((self.vars.declare(nodes.into()), action));
    }
    pub(crate) fn defer_payment(&mut self, nodes: u8, gold: u32) {
        self.schedule(nodes, Expiration::Payment(gold));
    }
    pub(crate) fn entry_gold(&self, boss: bool, final_supply: bool, completed: bool) -> u32 {
        let m = &self.bindings.modifiers;
        let base =
            (u32::from(boss) * m.boss_gold).saturating_add(u32::from(final_supply) * m.supply_gold);
        self.timed
            .pending
            .iter()
            .filter(|&&(slot, _)| completed && self.vars.read(slot) == 1)
            .fold(base, |sum, &(_, e)| {
                sum.saturating_add(match e {
                    Expiration::Unlock(gold) => gold.into(),
                    Expiration::Payment(gold) => gold,
                    _ => 0,
                })
            })
    }
    pub(crate) fn level_income(&self, previous: u8, level: u8) -> u32 {
        if level <= previous {
            return 0;
        }
        self.timed
            .gold_levels
            .iter()
            .filter(|&&(at, _)| level >= at)
            .map(|&(_, amount)| u32::from(amount))
            .fold(self.level_gold(level - previous), u32::saturating_add)
    }
    pub(crate) fn reset_preparation(&mut self) {
        if let Some((_, _, slot)) = self.bindings.triggers.timer {
            self.vars.set(slot, 0);
        }
    }
    fn income(&self) -> u32 {
        self.bindings
            .triggers
            .income
            .iter()
            .filter(|(_, slot)| slot.is_none_or(|id| self.vars.read(id) > 0))
            .map(|&(gold, _)| u32::from(gold))
            .fold(0u32, u32::saturating_add)
    }

    /// 购物和手动刷新是否受限。锁店效果分别到期。
    pub fn shop_actions_blocked(&self) -> bool {
        self.timed
            .pending
            .iter()
            .any(|(_, action)| matches!(action, Expiration::Unlock(_)))
    }

    /// 按登记顺序返回每次正式入场会招募的角色。停用投资或神迹后暂停对应招募。
    pub fn recurring_recruits(&self) -> &[CharacterId] {
        &self.bindings.triggers.recurring_recruits
    }
}
impl RunState {
    pub(super) fn limit_bench(&mut self, nodes: u8, seats: u8, items: u8) {
        let current = self.board.bench().len();
        self.effects.timed.original_bench.get_or_insert(current);
        let limit = usize::from(seats);
        self.effects
            .schedule(nodes, Expiration::Bench { limit, items });
        self.board.resize_bench(current.min(limit));
    }
    fn restore_bench(&mut self) {
        let timed = &mut self.effects.timed;
        if let Some(original) = timed.original_bench {
            let limit = timed
                .pending
                .iter()
                .filter_map(|&(_, e)| {
                    if let Expiration::Bench { limit, .. } = e {
                        Some(limit)
                    } else {
                        None
                    }
                })
                .min();
            if limit.is_none() {
                timed.original_bench = None;
            }
            self.board
                .resize_bench(limit.map_or(original, |n| original.min(n)));
        }
    }
    pub(crate) fn finish_investment_node(&mut self, kind: NodeKind, draw: Draw<'_>) {
        for i in 0..self.effects.bindings.triggers.complete.len() {
            let (target, reward) = self.effects.bindings.triggers.complete[i];
            if target == kind {
                self.grant_effect_reward(reward, draw);
            }
        }
        self.expire_node_effects(draw);
    }

    pub(crate) fn expire_node_effects(&mut self, draw: Draw<'_>) {
        let mut i = 0;
        while i < self.effects.timed.pending.len() {
            let (slot, e) = self.effects.timed.pending[i];
            if !self.effects.vars.tick(slot) {
                i += 1;
                continue;
            }
            self.effects.timed.pending.remove(i);
            match e {
                Expiration::Grant(r) => self.grant_effect_reward(r, draw),
                Expiration::Bench { items, .. } => {
                    self.restore_bench();
                    self.grant_basic_items(items.into(), &mut *draw);
                }
                // 由路线按到期前的计数发放入场金币。
                Expiration::Unlock(_) | Expiration::Payment(_) => {}
            }
        }
    }
    pub(crate) fn reward_perfect_battle(&mut self, draw: Draw<'_>) {
        if let Some(slot) = self.effects.bindings.triggers.guest_peppy
            && self.effects.vars.read(slot) > 0
        {
            self.equip_random_peppy(draw);
        }
    }

    pub(crate) fn enter_investment_node(&mut self, draw: Draw<'_>) {
        if let Some(slot) = self.effects.bindings.triggers.guest_peppy
            && self.effects.vars.tick(slot)
        {
            self.dismiss_peppies();
        }
        for i in 0..self.effects.bindings.triggers.following_entries.len() {
            let (slot, reward) = self.effects.bindings.triggers.following_entries[i];
            if self.effects.vars.read(slot) > 0 {
                self.effects.vars.tick(slot);
                self.grant_effect_reward(reward, draw);
            }
        }
        for &(slot, ..) in &self.effects.bindings.modifiers.entry_growth {
            self.effects.vars.add(slot, 1);
        }
        self.accumulate_diamonds();
        for reward in std::mem::take(&mut self.effects.timed.next_entry) {
            self.grant_effect_reward(reward, draw);
        }
        self.economy.credit(self.effects.income());
        for &(_, slot) in &self.effects.bindings.triggers.income {
            if let Some(id) = slot {
                self.effects.vars.tick(id);
            }
        }
        for i in 0..self.effects.bindings.triggers.after_entries.len() {
            let (slot, period, reward) = self.effects.bindings.triggers.after_entries[i];
            if self.effects.vars.tick(slot) {
                self.effects.vars.set(slot, period.into());
                self.grant_effect_reward(reward, draw);
            }
        }
        let xp = self
            .effects
            .bindings
            .triggers
            .entry_xp
            .iter()
            .filter(|&&(test, _)| match test {
                EntryCondition::EmptyInventory => self.reserve_equipment_empty(),
                EntryCondition::AtMost(n) => self.bench_members() <= usize::from(n),
                EntryCondition::AtLeast(n) => self.bench_members() >= usize::from(n),
            })
            .map(|&(_, xp)| u32::from(xp))
            .fold(0u32, u32::saturating_add);
        self.add_shop_xp(xp);
        let spent = std::mem::take(&mut self.effects.spent);
        for i in 0..self.effects.bindings.triggers.enter.len() {
            match self.effects.bindings.triggers.enter[i] {
                EntryAction::UnspentInterest => {
                    if !spent {
                        let interest = self.effects.interest_cap();
                        self.effects.earned_interest(interest);
                        self.economy.credit(interest);
                    }
                }
                EntryAction::SurplusRolls {
                    threshold,
                    step,
                    cap,
                } => {
                    let n = self.economy.coins().saturating_sub(threshold.into()) / u32::from(step);
                    self.economy.grant_free_refreshes(n.min(cap.into()));
                }
                EntryAction::AlwaysXp(xp) => {
                    self.add_shop_xp(xp.into());
                }
                EntryAction::LeftBenchXp => {
                    if let Some(id) = self.board.bench().iter().flatten().find_map(|e| e.unit()) {
                        let cost = self.actual_cost(self.unit(id).character);
                        self.add_shop_xp(cost.number().into());
                    }
                }
                EntryAction::RerollLeft(n) => {
                    self.reroll_bench(0..self.board.bench().len().min(n.into()), &mut *draw)
                }
                EntryAction::RerollRight(n) => {
                    let end = self.board.bench().len();
                    self.reroll_bench(end.saturating_sub(n.into())..end, &mut *draw);
                }
                EntryAction::RerollBag => self.reroll_bag(&mut *draw),
                EntryAction::FreeRolls(n) => self.economy.grant_free_refreshes(n.into()),
                EntryAction::UnspentRolls(n) => {
                    if !spent {
                        self.economy.grant_free_refreshes(n.into())
                    }
                }
            }
        }
    }
    fn bench_members(&self) -> usize {
        self.board
            .bench()
            .iter()
            .flatten()
            .filter(|e| e.unit().is_some())
            .count()
    }

    pub(crate) fn grant_entry_recruits(&mut self) {
        for i in 0..self.effects.recurring_recruits().len() {
            self.grant_reward_character(self.effects.recurring_recruits()[i]);
        }
    }

    pub(crate) fn finish_supply(&mut self) {
        for &slot in &self.effects.bindings.triggers.all_supply {
            self.effects.vars.tick(slot);
        }
        for i in 0..self.effects.bindings.triggers.after_supply.len() {
            self.grant_reward_character(self.effects.bindings.triggers.after_supply[i]);
        }
    }

    pub(crate) fn level_changed(&mut self, old: u8, level: u8) {
        self.effects.level_rewards(old, level);
        let energy = self
            .effects
            .shop()
            .level_energy
            .saturating_mul(level.saturating_sub(old).into());
        if energy != 0 {
            self.traits.grant_garden_energy(energy);
        }
        let mut i = 0;
        while i < self.effects.timed.levels.len() {
            if level >= self.effects.timed.levels[i].0 {
                let (_, id) = self.effects.timed.levels.remove(i);
                self.grant_equipment(id)
            } else {
                i += 1
            }
        }

        self.effects.timed.gold_levels.retain(|&(at, _)| level < at);
    }
    pub(crate) fn grant_plane_reward(&mut self) {
        self.add_shop_xp(self.effects.plane_xp());
        self.economy
            .grant_free_refreshes(self.effects.bindings.modifiers.plane_rolls.into());
    }
    pub(crate) fn advance_refresh_timer(&mut self, ms: u32, draw: Draw<'_>) -> u8 {
        let Some((interval, count, slot)) = self.effects.bindings.triggers.timer else {
            return 0;
        };
        if self.pool.is_none() {
            return 0;
        }
        let period = u32::from(interval) * 1000;
        let elapsed = self.effects.vars.read(slot);
        let end = elapsed.saturating_add(ms).min(period * u32::from(count));
        self.effects.vars.set(slot, end);
        let rolls = end / period - elapsed / period;
        for _ in 0..rolls {
            self.set_shop_locked(false);
            self.auto_refresh_shop(&mut *draw);
        }
        rolls as u8
    }
}
