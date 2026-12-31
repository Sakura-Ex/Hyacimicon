use crate::{RunState, UnitId, route::RouteStage, session::MatchSession};

#[derive(Clone, Debug, Default)]
pub(super) struct Phainon {
    flame: u32,
    used: bool,
}

impl RunState {
    /// 本局羁绊保存的永久薪火。入战临时转化由战斗另行累加。
    pub fn phainon_flame(&self) -> u32 {
        self.traits.phainon.flame
    }

    pub fn phainon_sacrifice_used(&self) -> bool {
        self.traits.phainon.used
    }

    pub(crate) fn enter_phainon_node(&mut self) {
        self.traits.phainon.used = false;
    }

    /// 查询实例的转化表值，供备战预览和战斗组装共用。
    pub fn phainon_flame_value(&self, id: UnitId) -> Option<u32> {
        if !self.has_unit(id) {
            return None;
        }
        let unit = self.unit(id);
        let role = self.battle_role(unit.character)?;
        currency_wars_rules::phainon_flame_value(role, unit.stars)
    }

    fn phainon_owner(&self) -> Option<UnitId> {
        if self.phainon_sacrifice_used() {
            return None;
        }
        self.board.fielded_units().find(|&id| {
            self.battle_role(self.unit(id).character) == Some(currency_wars_rules::PHAINON_ROLE)
        })
    }

    fn sacrifice_value(&self, owner: UnitId, source: UnitId) -> Option<u32> {
        if source == owner || !self.can_sell_unit(source) {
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
    pub fn phainon_sacrifices(&self) -> Vec<(UnitId, UnitId, u32)> {
        if self.route().stage() == RouteStage::NodeEntered {
            self.run().phainon_sacrifices()
        } else {
            Vec::new()
        }
    }

    pub fn sacrifice_to_phainon(&mut self, owner: UnitId, source: UnitId) -> Option<u32> {
        self.preparation().ok()?.sacrifice_to_phainon(owner, source)
    }
}

#[test]
fn retained_member_is_not_a_sacrifice_but_an_unlocked_copy_is() {
    use crate::{
        InvestmentId, Position, Unit,
        effect::{Effect, Trigger},
        simulation::s2_fixture,
    };
    let mut run = s2_fixture();
    let owner = run.insert_unit(Unit {
        character: run.catalog().s2_character(140802).unwrap(),
        stars: 1,
    });
    let character = run.catalog().s2_character(100402).unwrap();
    let source = run.insert_unit(Unit {
        character,
        stars: 1,
    });
    run.set_position(Position::Field(0), Some(owner)).unwrap();
    run.set_position(Position::Field(1), Some(source)).unwrap();
    run.bind_effects(
        InvestmentId::from_id(253901).unwrap().into(),
        &[Effect::On(Trigger::RetainParticipants)],
    );
    run.finish_member_battle(true, false, &mut |_| 0);
    assert!(run.is_retained(source));
    let copy = run.grant_reward_unit(Unit {
        character,
        stars: 1,
    });
    let amount = run.phainon_flame_value(copy).unwrap();
    let stock = run.card_pool().unwrap().remaining(character);
    assert_eq!(run.phainon_sacrifices(), [(owner, copy, amount)]);
    assert_eq!(run.sacrifice_to_phainon(owner, source), None);
    assert_eq!(run.field()[1], Some(source));
    assert_eq!(run.card_pool().unwrap().remaining(character), stock);
    assert_eq!(run.phainon_flame(), 0);
    assert!(!run.phainon_sacrifice_used());
    assert_eq!(run.sacrifice_to_phainon(owner, copy), Some(amount));
    assert_eq!(run.phainon_flame(), amount);
    assert_eq!(run.card_pool().unwrap().remaining(character), stock + 1);
    assert!(run.is_retained(source));
}
