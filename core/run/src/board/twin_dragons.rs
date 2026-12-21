use super::{
    BenchOccupant, FRONT_SLOTS, MAX_FIELD_UNITS, Position, PositionError, RunState, Unit, UnitId,
};

const IMBIBITOR: u32 = 121302;
const PERMANSOR: u32 = 141402;

impl RunState {
    pub fn twin_dragons(&self) -> Option<(UnitId, UnitId)> {
        self.board.twin_dragons
    }

    pub(crate) fn is_summoned(&self, id: UnitId) -> bool {
        self.twin_dragons().is_some_and(|(_, back)| id == back)
    }

    pub(super) fn population(&self) -> usize {
        self.board.fielded_units().count() - usize::from(self.twin_dragons().is_some())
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
                self.board.twin_dragons = Some((replacement, back));
                self.unit_mut(back).stars = self.unit(replacement).stars;
                let slots = self.equipment_slot_count(back);
                self.items.return_slots_to_bag(back, slots);
                return;
            }
            let Some(Position::Field(pos)) = self.board.position_of(back) else {
                unreachable!("summoned back row")
            };
            self.board.field[pos] = None;
            if let Some(original_len) = self.board.before_twin_extension.take() {
                // 腾荒可能与其他后台成员换过位置。仅将临时格的成员放回腾荒空出的格子。
                let last = self.board.available_slots.max(FRONT_SLOTS);
                if pos != last {
                    self.board.field.swap(pos, last);
                }
                if original_len < self.board.field.len() {
                    let mut field = std::mem::take(&mut self.board.field).into_vec();
                    field.truncate(original_len);
                    self.board.field = field.into_boxed_slice();
                }
            }
            self.board.twin_dragons = None;
            self.items.return_to_bag(back);
            self.update_field_traits(Some(back), None);
            self.remove_reserved_unit(back);
            return;
        }
        // 满员时饮月可以单独上场，空出位置后按当前星级补召。
        let source = match incoming {
            Some(_) => next,
            None => self.fielded_imbibitor(),
        };
        if let Some(source) = source
            && self.board.fielded_units().count() < MAX_FIELD_UNITS
        {
            let slot = self
                .back()
                .iter()
                .position(Option::is_none)
                .unwrap_or_else(|| {
                    let slot = self.back().len();
                    self.board.before_twin_extension = Some(self.field().len());
                    self.ensure_field_storage(self.board.open_slots());
                    slot
                });
            let back = self.allocate_unit(Unit {
                character: self
                    .catalog
                    .s2_character(PERMANSOR)
                    .expect("checked twin role"),
                stars: self.unit(source).stars,
            });
            self.board.twin_dragons = Some((source, back));
            self.board.put(
                Position::Field(FRONT_SLOTS + slot),
                Some(BenchOccupant::Unit(back)),
            );
            self.update_field_traits(None, Some(back));
        }
    }
}
