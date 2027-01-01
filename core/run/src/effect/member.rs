//! 投资、光环等来源提供的单个成员加成。复用战斗名单已展开的装备和临时星级。
use super::{MemberRule, Variable};
use crate::{CharacterId, RunState, UnitId, items::Equipment, route::session::MemberBonuses};

/// 百分之一百分点，1.5% 记为 150。
#[derive(Clone, Copy)]
pub(crate) struct BasisPoints(pub(crate) u16);

impl BasisPoints {
    pub(crate) fn power(self, stacks: u16) -> MemberBonuses {
        let value = u32::from(self.0) * u32::from(stacks);
        MemberBonuses {
            power: (value / 100).min(u32::from(u16::MAX)) as u16,
            power_basis_points: (value % 100) as u8,
            ..MemberBonuses::ZERO
        }
    }
}

/// 角色效果的匹配条件。按开战时的实际角色匹配，避免把加成留在原格。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberTarget {
    /// 本局的一名具体单位。
    Unit(UnitId),
    /// 本局角色目录中的角色。
    Character(crate::CharacterId),
    /// 本局当前费用，随角色升费变化。
    Cost(u8),
    /// 当前已激活羁绊中的成员，包括通过星徽或额外羁绊加入的角色。
    ActiveTrait(crate::traits::TraitId),
}

impl MemberTarget {
    // 角色定义匹配可上阵的同名原卡。召唤物只接受直接指定其实例的效果。
    pub(crate) fn matches(self, id: UnitId, run: &RunState) -> bool {
        match self {
            Self::Unit(unit) => unit == id,
            Self::ActiveTrait(group) => {
                !run.is_summoned(id)
                    && run.traits.status(group).active_threshold > 0
                    && run.belongs_to(run.unit(id).character, group)
            }
            Self::Cost(cost) => {
                !run.is_summoned(id) && run.character_cost(run.unit(id).character) == cost
            }
            Self::Character(ch) => !run.is_summoned(id) && ch == run.unit(id).character,
        }
    }
}

impl RunState {
    /// 预览该角色的静态加成，队伍部分由 investment_bonuses 提供。
    /// 遇强则强按签发难度计入战斗名单，实时强度由光环战斗规则计算。
    pub fn member_investment_bonuses(&self, id: UnitId) -> Option<MemberBonuses> {
        if !self.board.field().contains(&Some(id)) {
            return None;
        }
        let temporary = self.spotlight_promotions();
        Some(self.member_bonuses(
            id,
            self.combat_stars(&temporary, id),
            &self.battle_equipment(id),
            &temporary,
            &[],
        ))
    }
    pub(crate) fn member_bonuses(
        &self,
        id: UnitId,
        stars: u8,
        gear: &[Equipment],
        temporary: &[crate::route::session::BattlePromotion],
        temporary_gear: &[Equipment],
    ) -> MemberBonuses {
        let mut b = self.spotlight_bonuses(id, stars, gear, temporary, temporary_gear);
        let character = self.unit(id).character;
        let effects = &self.effects;
        for &rule in &effects.bindings.modifiers.members {
            match rule {
                MemberRule::FrontEidolons(n) => {
                    if self.board.front().contains(&Some(id)) && !self.is_summoned(id) {
                        b.eidolon_bonus = b.eidolon_bonus.saturating_add(n);
                    }
                }
                MemberRule::Targeted { target, bonuses } => {
                    if target.matches(id, self) {
                        b = b.saturating_add(bonuses);
                    }
                }
                MemberRule::Isolated { power, reduction } => {
                    if !self.has_active_group(character) {
                        b.power = b.power.saturating_add(power.into());
                        b.damage_reduction.add_source(reduction.into());
                    }
                }
                MemberRule::Triple { speed, power } => {
                    let n = self.triple_conditions(character, stars, gear);
                    b.speed = b.speed.saturating_add(n * u16::from(speed));
                    b.power = b.power.saturating_add(n * u16::from(power));
                }
                MemberRule::WornBonus { item, bonuses } => {
                    for piece in gear {
                        if piece.definition_id == item {
                            b = b.saturating_add(bonuses);
                        }
                    }
                }
            }
        }
        if let Some(&(_, slot)) = effects
            .diamond_stacks
            .iter()
            .find(|(owner, _)| *owner == id)
        {
            b.damage = b.damage.saturating_add(effects.vars.read(slot));
        }
        b
    }

    /// 前后台分别无放回抽取，人数不足时全选。名单保留到本场结算。
    pub(crate) fn roll_row_power(
        &self,
        selected: &mut Vec<(UnitId, u8)>,
        below: crate::effect::Draw<'_>,
    ) {
        selected.clear();
        let Some((count, bonuses)) = self.effects.bindings.modifiers.row_power else {
            return;
        };
        for (row, power) in [self.board.front(), self.board.back()]
            .into_iter()
            .zip(bonuses)
        {
            let candidates = row
                .iter()
                .flatten()
                .copied()
                .filter(|&id| !self.is_summoned(id));
            if candidates.clone().count() <= usize::from(count) {
                selected.extend(candidates.map(|id| (id, power)));
                continue;
            }
            let start = selected.len();
            for _ in 0..count {
                let available = candidates
                    .clone()
                    .filter(|&id| !selected[start..].iter().any(|&(u, _)| u == id));
                if let Some(unit) = crate::sampling::pick(available, below) {
                    selected.push((unit, power));
                }
            }
        }
    }

    pub(super) fn accumulate_diamonds(&mut self) {
        let amount = self.effects.bindings.modifiers.diamond_damage;
        if amount == 0 {
            return;
        }
        for index in 0..self.items.equipment().len() {
            let piece = self.items.equipment()[index];
            if let crate::items::EquipmentLocation::Equipped { unit, .. } = piece.location
                && self.items.is_diamond(piece.definition_id)
            {
                self.effects.add_diamond_damage(unit, amount);
            }
        }
    }

    pub(super) fn different_equipment(&self, temporary: &[Equipment]) -> u16 {
        let mut definitions = Vec::new();
        for id in self.board.fielded_units() {
            for e in self.battle_equipment_with(id, temporary) {
                if !definitions.contains(&e.definition_id) {
                    definitions.push(e.definition_id);
                }
            }
        }
        definitions.len().min(u16::MAX as usize) as u16
    }

    pub(crate) fn field_holder(&self, target: MemberTarget) -> Option<UnitId> {
        self.board
            .fielded_units()
            .find(|&id| target.matches(id, self))
    }

    pub(crate) fn field_character(&self, target: MemberTarget) -> Option<CharacterId> {
        self.field_holder(target).map(|id| self.unit(id).character)
    }

    pub(crate) fn triple_conditions(
        &self,
        character: CharacterId,
        stars: u8,
        gear: &[Equipment],
    ) -> u16 {
        u16::from(stars == 3)
            + u16::from(self.character_cost(character) == 3)
            + u16::from(gear.len() == 3)
    }

    pub(crate) fn field_material_count(&self, material: u32, temporary: &[Equipment]) -> u16 {
        self.board
            .fielded_units()
            .map(|unit| {
                let gear = self.battle_equipment_with(unit, temporary);
                self.items.worn_material_count(unit, &gear, material)
            })
            .sum()
    }
}
impl super::Effects {
    fn add_diamond_damage(&mut self, id: UnitId, amount: u8) {
        let slot: Variable =
            if let Some(&(_, slot)) = self.diamond_stacks.iter().find(|(unit, _)| *unit == id) {
                slot
            } else {
                let slot = self.vars.declare(0);
                self.diamond_stacks.push((id, slot));
                slot
            };
        self.vars.add(slot, amount.into());
    }
}
