use super::{PositionError, RunState, Unit, UnitId};

const IMBIBITOR: u32 = 121302;
const PERMANSOR: u32 = 141402;

impl RunState {
    pub fn twin_dragons(&self) -> Option<(UnitId, UnitId)> {
        self.twin_dragons
    }

    pub(crate) fn is_summoned(&self, id: UnitId) -> bool {
        self.twin_dragons().is_some_and(|(_, back)| id == back)
    }

    pub(crate) fn is_imbibitor(&self, id: UnitId) -> bool {
        self.catalog.s2_role(self.unit(id).character) == Some(IMBIBITOR)
    }

    pub(crate) fn fielded_imbibitor(&self) -> Option<UnitId> {
        self.board.fielded_units().find(|&id| self.is_imbibitor(id))
    }

    pub(super) fn check_twin_entry(
        &self,
        slot: usize,
        incoming: UnitId,
    ) -> Result<(), PositionError> {
        if !self.is_imbibitor(incoming) {
            if self.catalog.s2_role(self.unit(incoming).character) == Some(PERMANSOR)
                && self
                    .fielded_imbibitor()
                    .is_some_and(|id| self.field()[slot] != Some(id))
            {
                return Err(PositionError::CharacterAlreadyFielded);
            }
            return Ok(());
        }
        let back = self
            .catalog
            .s2_character(PERMANSOR)
            .ok_or(PositionError::MissingTwinDragon)?;
        if self.board.fielded_units().any(|id| {
            self.field()[slot] != Some(id)
                && self.unit(id).character == back
                && !self.is_summoned(id)
        }) {
            return Err(PositionError::CharacterAlreadyFielded);
        }
        Ok(())
    }

    pub(crate) fn sync_twin_dragons(&mut self, outgoing: Option<UnitId>, incoming: Option<UnitId>) {
        let next = incoming.filter(|&id| self.is_imbibitor(id));
        if let Some((source, back)) = self.twin_dragons() {
            if outgoing != Some(source) {
                return;
            }
            if let Some(replacement) = next {
                self.twin_dragons = Some((replacement, back));
                self.unit_mut(back).stars = self.unit(replacement).stars;
                let slots = self.equipment_slot_count(back);
                self.items.return_slots_to_bag(back, slots);
                return;
            }
            let pos = self
                .board
                .position_of(back)
                .expect("summoned companion on board");
            self.board
                .place(pos, None)
                .expect("occupied companion slot");
            self.twin_dragons = None;
            // 离场释放的后台位足以容纳缩容时需要移动的成员。
            assert!(self.resize_team(self.shop_level(), self.extra_population));
            self.items.return_to_bag(back);
            self.update_field_traits(Some(back), None);
            self.remove_reserved_unit(back);
            return;
        }
        if let Some(source) = next.or_else(|| self.fielded_imbibitor()) {
            self.try_summon_companion(source);
        }
    }

    pub(crate) fn refresh_companion(&mut self) {
        if self.twin_dragons.is_none()
            && self.back().iter().any(Option::is_none)
            && self.fielded_imbibitor().is_some()
        {
            self.field_traits_changed(None, None);
        }
    }
    fn try_summon_companion(&mut self, source: UnitId) {
        let bonus = Self::slot_bonus(self.shop_level(), self.extra_population, true);
        let Some(slot) = self.board.open_back_slot(bonus) else {
            return;
        };
        let back = self.allocate_unit(Unit {
            character: self
                .catalog
                .s2_character(PERMANSOR)
                .expect("checked twin role"),
            stars: self.unit(source).stars,
        });
        self.twin_dragons = Some((source, back));

        self.board
            .place(slot, Some(back))
            .expect("vacant companion slot");
        self.update_field_traits(None, Some(back));
    }
}
