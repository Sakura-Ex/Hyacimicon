use crate::{
    RunState, UnitId,
    route::{RouteStage, session::MatchSession},
};

#[derive(Clone, Debug, Default)]
pub(super) struct Phainon {
    flame: u32,
    used: bool,
}

impl super::Traits {
    /// 本局羁绊保存的永久薪火。入战临时转化由战斗另行累加。
    pub fn phainon_flame(&self) -> u32 {
        self.phainon.flame
    }

    /// 本次备战是否已为白厄献祭过角色。
    pub fn phainon_sacrifice_used(&self) -> bool {
        self.phainon.used
    }

    pub(crate) fn enter_phainon_node(&mut self) {
        self.phainon.used = false;
    }
}

impl RunState {
    /// 查询实例的转化表值，供备战预览和战斗组装共用。
    pub fn phainon_flame_value(&self, id: UnitId) -> Option<u32> {
        if !self.units.contains(id) {
            return None;
        }
        let unit = self.unit(id);
        let role = self.battle_role(unit.character)?;
        currency_wars_rules::phainon_flame_value(role, unit.stars)
    }

    fn phainon_owner(&self) -> Option<UnitId> {
        if self.traits.phainon_sacrifice_used() {
            return None;
        }
        self.board.fielded_units().find(|&id| {
            self.battle_role(self.unit(id).character) == Some(currency_wars_rules::PHAINON_ROLE)
        })
    }

    fn sacrifice_value(&self, owner: UnitId, source: UnitId) -> Option<u32> {
        if source == owner || self.is_summoned(source) || self.retreat_remaining(source).is_some() {
            return None;
        }
        self.phainon_flame_value(source)
    }

    /// 按场上、备战席、溢出格顺序列出（白厄，材料，新增薪火）。
    pub fn phainon_sacrifices(&self) -> Vec<(UnitId, UnitId, u32)> {
        let Some(owner) = self.phainon_owner() else {
            return Vec::new();
        };
        self.board
            .fielded_units()
            .chain(
                self.board
                    .reserve_positions()
                    .filter_map(|p| self.board.unit_at(p)),
            )
            .filter_map(|source| Some((owner, source, self.sacrifice_value(owner, source)?)))
            .collect()
    }

    /// 每个备战阶段一次，回收装备和卡牌，返回本次新增薪火。
    pub fn sacrifice_to_phainon(&mut self, owner: UnitId, source: UnitId) -> Option<u32> {
        if self.phainon_owner()? != owner {
            return None;
        }
        self.board.position_of(source)?;
        let value = self.sacrifice_value(owner, source)?;
        self.withdraw_owned_unit(source, false);
        self.traits.phainon.flame = self.traits.phainon.flame.saturating_add(value);
        self.traits.phainon.used = true;
        Some(value)
    }
}

impl MatchSession {
    /// 在备战时列出白厄实例、可消耗实例和本次增加的薪火。当前无法献祭时返回空列表。
    pub fn phainon_sacrifices(&self) -> Vec<(UnitId, UnitId, u32)> {
        if self.route().stage() == RouteStage::NodeEntered {
            self.run().phainon_sacrifices()
        } else {
            Vec::new()
        }
    }

    /// 每次备战可消耗一名合格角色，为白厄累加永久薪火，返回新增量。阶段或实例无效、次数已用完时返回 `None` 并保留角色。
    pub fn sacrifice_to_phainon(&mut self, owner: UnitId, source: UnitId) -> Option<u32> {
        self.preparation().ok()?.sacrifice_to_phainon(owner, source)
    }
}
