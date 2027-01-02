//! 位面奖励、连胜、升星和等级条件在各自的事件时点执行。计数属于登记实例。
use super::*;
use crate::UnitId;

impl RunState {
    pub(crate) fn grant_node_items(&mut self, kind: NodeKind, draw: Draw<'_>) {
        for i in 0..self.effects.bindings.triggers.node_entry.len() {
            let (at, reward) = self.effects.bindings.triggers.node_entry[i];
            if kind == at {
                self.grant_effect_reward(reward, draw);
            }
        }
    }

    pub(crate) fn grant_plane_items(&mut self, plane: usize, draw: Draw<'_>) {
        for i in 0..self.effects.bindings.triggers.plane_items.len() {
            let (at, reward) = self.effects.bindings.triggers.plane_items[i];
            if plane == at {
                self.grant_effect_reward(reward, draw);
            }
        }
    }

    pub(crate) fn reward_streak(&mut self) {
        let wins = self.win_streak();
        for index in 0..self.effects.bindings.triggers.streak_equipment.len() {
            let (at, item, left) = self.effects.bindings.triggers.streak_equipment[index];
            if wins == u32::from(at) && self.effects.vars.tick(left) {
                self.grant_equipment(item);
            }
        }
    }

    // 合成逐星结算。连升经过三星也发奖，直接招到三星和战前临时提拔不经过这里。
    pub(crate) fn reward_merge(&mut self, unit: crate::UnitId) {
        if self.unit(unit).stars == 3 {
            self.economy
                .credit(self.effects.bindings.triggers.three_star_gold);
        }
    }

    // 连升结束后看最终实例，同名的两位都计数。未放入场上、备战席或溢出格的单位不参与。
    pub(crate) fn reward_promotion_pair(&mut self, survivor: crate::UnitId) {
        for index in 0..self.effects.bindings.triggers.promotion_pair.len() {
            let (cost, stars, reward, left) = self.effects.bindings.triggers.promotion_pair[index];
            if self.effects.vars.read(left) == 0 {
                continue;
            }
            let eligible = |unit: &crate::Unit| {
                unit.stars == stars && self.actual_cost(unit.character).number() == cost
            };
            if !eligible(self.unit(survivor)) {
                continue;
            }
            let another = self.units().any(|(id, unit)| {
                id != survivor && eligible(unit) && self.board.position_of(id).is_some()
            });
            if another && self.effects.vars.tick(left) {
                self.grant_consumable(reward);
            }
        }
    }

    // 在常规入场收益、招募和首领奖励之后检查等级，统一按本时点的等级判断资格。
    pub(crate) fn grant_level_entry_xp(&mut self) {
        let level = self.economy.level();
        for i in 0..self.effects.bindings.triggers.level_entry.len() {
            let (minimum, xp, left) = self.effects.bindings.triggers.level_entry[i];
            if level >= minimum && self.effects.vars.read(left) > 0 {
                self.effects.vars.tick(left);
                self.add_shop_xp(u32::from(xp));
            }
        }
    }

    pub(crate) fn finish_member_battle(
        &mut self,
        perfect: bool,
        lost: bool,
        below: &mut impl FnMut(usize) -> usize,
    ) {
        self.record_participation();
        self.finish_spotlight_battle(perfect, lost, below);
    }

    /// 新人报到每次战斗先等权抽一费或二费，再从该费用的角色中抽一名。
    pub(crate) fn recruit_after_battle(&mut self, draw: Draw<'_>) {
        for _ in 0..self.effects.bindings.triggers.new_hires {
            let cost = [2, 1][draw(2)];
            self.grant_effect_reward(Reward::RandomCharacters { cost, count: 1 }, draw);
        }
    }

    pub(crate) fn enter_member_node(&mut self) {
        std::mem::take(&mut self.effects.due).grant(self);
        self.enter_spotlight_node();
    }

    // 战果试算发生在记录参战之前，首次参战也要按结算后的锁定状态检查。
    pub(crate) fn can_sell_after_battle(&self, id: UnitId) -> bool {
        !self.effects.bindings.triggers.retain_participants && self.can_sell_unit(id)
    }

    fn record_participation(&mut self) {
        if self.effects.bindings.triggers.retain_participants {
            for i in 0..self.board.field().len() {
                if let Some(id) = self.board.field()[i]
                    && !self.is_summoned(id)
                    && !self.effects.is_retained(id)
                {
                    self.effects.retained.push(id);
                }
            }
        }
        for &(target, reward) in &self.effects.bindings.triggers.participation {
            if self.field_holder(target).is_none() {
                continue;
            }
            self.effects.due.add(reward);
        }
    }
}
