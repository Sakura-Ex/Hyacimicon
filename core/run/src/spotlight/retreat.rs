//! 闭关锁定原实例。计时只在正式入场推进，换位、重开与临时升星不推进。
use super::catalog::Rule;
use crate::{CharacterId, MemberTarget, Position, RunState, UnitId};

impl RunState {
    /// 查询闭关剩余正式入场次数。只有入选的实例受保护，同名角色都暂停上场。
    pub fn retreat_remaining(&self, id: UnitId) -> Option<u8> {
        self.retreat_remaining_after(id, None)
    }

    fn retreat_remaining_after(
        &self,
        id: UnitId,
        retiring: Option<crate::EffectHandle>,
    ) -> Option<u8> {
        self.occupied_spotlights()
            .find(|r| Some(r.handle) != retiring && r.retreat == Some(id) && r.progress > 0)
            .map(|r| r.progress)
    }

    pub(crate) fn retreat_blocks(&self, character: CharacterId) -> bool {
        self.retreat_blocks_after(character, None)
    }

    pub(crate) fn retreat_blocks_after(
        &self,
        character: CharacterId,
        retiring: Option<crate::EffectHandle>,
    ) -> bool {
        self.occupied_spotlights().any(|r| {
            Some(r.handle) != retiring
                && r.retreat.is_some()
                && r.progress > 0
                && r.target == MemberTarget::Character(character)
        })
    }

    pub(crate) fn available_reserve(&self, pos: Position) -> Option<UnitId> {
        self.board
            .unit_at(pos)
            .filter(|&id| self.retreat_remaining(id).is_none())
    }

    fn retreat_bench_slot(&self, retiring: Option<crate::EffectHandle>) -> Option<Position> {
        let mut slots = 0..self.bench().len();
        slots
            .clone()
            .find(|&i| self.bench()[i].is_none())
            .or_else(|| {
                slots.find(|&i| {
                    self.board
                        .unit_at(Position::Bench(i))
                        .is_some_and(|id| self.retreat_remaining_after(id, retiring).is_none())
                })
            })
            .map(Position::Bench)
    }

    pub(super) fn can_retreat(&self, id: UnitId, retiring: Option<crate::EffectHandle>) -> bool {
        let unit = self.unit(id);
        !self.is_retained(id)
            && unit.stars < 3
            && self.catalog.get(unit.character).max_stars == 3
            && self.moon_lord_body(unit.character).is_none()
            && self.retreat_bench_slot(retiring).is_some()
    }

    pub(super) fn begin_retreat(&mut self, id: UnitId) {
        let slot = self.retreat_bench_slot(None).expect("选取前已校验备战席");
        // 四费 11，五费 14，七费阿哈 20。低费暂按每档差 3 外推。
        let ch = self.unit(id).character;
        let wait = self.actual_cost(ch).number() * 3 - 1;
        let pos = self.board.position_of(id).expect("光环目标在场");
        self.write_position(pos, None);
        if let Some(displaced) = self.board.unit_at(slot) {
            let overflow = self.board.reward_position();
            self.write_position(slot, None);
            self.write_position(overflow, Some(displaced));
        }
        self.write_position(slot, Some(id));
        let record = self
            .spotlights
            .as_mut()
            .unwrap()
            .history
            .last_mut()
            .unwrap();
        debug_assert_eq!(record.rule(), Rule::Retreat);
        record.retreat = Some(id);
        record.progress = wait;
        if let Some(pool) = &mut self.pool {
            pool.set_retreating(ch, true);
        }
    }

    // 只有倒计时结束或撤销光环才释放锁定，暂停监听不释放。
    pub(super) fn release_retreat(&mut self, handle: crate::EffectHandle) {
        let target = self
            .occupied_spotlights()
            .find(|r| r.handle == handle && r.retreat.is_some())
            .map(|r| r.target);
        if let Some(MemberTarget::Character(ch)) = target
            && let Some(pool) = &mut self.pool
        {
            pool.set_retreating(ch, false);
        }
    }

    pub(super) fn advance_retreat(&mut self, i: usize) {
        let r = &mut self.spotlights.as_mut().unwrap().history[i];
        let Some(id) = r.retreat else { return };
        r.progress -= 1;
        if r.progress != 0 {
            return;
        }
        let target = r.target;
        let handle = r.handle;
        // 撤销时仍保留原实例，统一释放该角色的商店锁定。
        self.release_retreat(handle);
        self.expire_effect(handle);
        self.spotlights.as_mut().unwrap().history[i].retreat = None;
        if !self.has_unit(id) {
            return;
        }
        let unit = *self.unit(id);
        if !target.matches(id, self) || unit.stars >= 3 {
            return;
        }
        self.unit_mut(id).stars = 3;
        let copies = self.unit(id).copies() - unit.copies();
        if let Some(pool) = &mut self.pool {
            pool.claim_reward_copies(unit.character, copies);
            pool.acquire_reserved(unit.character, copies);
        }
        self.ownership_changed(unit.character);
    }
}
