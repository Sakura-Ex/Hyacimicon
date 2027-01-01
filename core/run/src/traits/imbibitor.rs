use super::update_count;
use crate::{CharacterId, RunState, UnitId, traits::TraitId};

#[derive(Clone, Copy, Debug)]
pub(super) struct Choice {
    character: CharacterId,
    options: [TraitId; 4],
    selected: Option<TraitId>,
    field_stars: u8,
}

impl Choice {
    fn contributes(self, id: TraitId) -> bool {
        match self.field_stars {
            0 => false,
            1 | 2 => self.selected == Some(id),
            _ => self.options.contains(&id),
        }
    }
}

impl super::Traits {
    pub(super) fn imbibitor_contributes(&self, character: CharacterId, id: TraitId) -> bool {
        self.imbibitor
            .is_some_and(|c| c.character == character && c.contributes(id))
    }
}

impl RunState {
    pub(crate) fn imbibitor_is_savior(&self) -> bool {
        self.fielded_imbibitor().is_some_and(|id| {
            self.trait_contribution(self.unit(id).character) == super::Contribution::Savior
        })
    }
    pub fn imbibitor_paths(&self) -> Result<Vec<currency_wars_rules::ImbibitorLunaePath>, String> {
        self.checked_imbibitor_paths().map_err(|e| e.to_string())
    }

    pub(crate) fn checked_imbibitor_paths(
        &self,
    ) -> Result<Vec<currency_wars_rules::ImbibitorLunaePath>, crate::route::session::BattleInputError>
    {
        use crate::route::session::BattleInputError;
        use currency_wars_rules::ImbibitorLunaePath::{Combo, Counter, Healing, Summon};
        if self.imbibitor_is_savior() {
            return Ok(Vec::new());
        }
        let Some(choice) = self.traits.imbibitor else {
            return if self.fielded_imbibitor().is_some() {
                Err(BattleInputError::UnregisteredImbibitor)
            } else {
                Ok(Vec::new())
            };
        };
        if matches!(choice.field_stars, 1 | 2) && choice.selected.is_none() {
            return Err(BattleInputError::MissingImbibitorChoice);
        }
        Ok(choice
            .options
            .into_iter()
            .zip([Summon, Combo, Healing, Counter])
            .filter_map(|(id, path)| choice.contributes(id).then_some(path))
            .collect())
    }

    /// 登记本局饮月及召唤、连击、治疗、反击四项羁绊。首次由玩家主动选择。
    pub fn enable_imbibitor(&mut self, character: CharacterId, options: [TraitId; 4]) -> bool {
        if character.index() >= self.catalog.tier_range(4).end
            || self
                .catalog
                .s2_role(character)
                .is_some_and(|role| role != 121302)
            || self.traits.imbibitor.is_some()
            || options.iter().enumerate().any(|(i, id)| {
                id.index() >= self.catalog.trait_count() || options[..i].contains(id)
            })
        {
            return false;
        }
        let choice = Choice {
            character,
            options,
            selected: None,
            field_stars: 0,
        };
        self.traits.imbibitor = Some(choice);
        if let Some(id) = self.fielded_copy(character) {
            self.update_imbibitor(None, Some(id));
            self.sync_trait_effects();
        }
        true
    }

    pub fn imbibitor_options(&self) -> &[TraitId] {
        if self
            .traits
            .imbibitor
            .is_some_and(|c| self.trait_contribution(c.character) == super::Contribution::Savior)
        {
            return &[];
        }
        match &self.traits.imbibitor {
            Some(choice) if matches!(choice.field_stars, 1 | 2) => &choice.options,
            _ => &[],
        }
    }

    pub fn imbibitor_traits(&self) -> &[TraitId] {
        if self
            .traits
            .imbibitor
            .is_some_and(|c| self.trait_contribution(c.character) == super::Contribution::Savior)
        {
            return &[];
        }
        match &self.traits.imbibitor {
            Some(choice) if choice.field_stars >= 3 => &choice.options,
            Some(choice) if choice.field_stars > 0 => choice.selected.as_slice(),
            _ => &[],
        }
    }

    pub fn choose_imbibitor_trait(&mut self, id: TraitId) -> bool {
        let Some(mut choice) = self.traits.imbibitor else {
            return false;
        };
        if !self.imbibitor_options().contains(&id) {
            return false;
        }
        choice.selected = Some(id);
        self.apply_imbibitor(choice);
        self.sync_trait_effects();
        true
    }

    pub(super) fn update_imbibitor(&mut self, outgoing: Option<UnitId>, incoming: Option<UnitId>) {
        let Some(mut choice) = self.traits.imbibitor else {
            return;
        };
        if let Some(unit) = incoming
            .map(|id| self.unit(id))
            .filter(|u| u.character == choice.character)
        {
            choice.field_stars = unit.stars;
        } else if outgoing.is_some_and(|id| self.unit(id).character == choice.character) {
            choice.field_stars = 0;
        } else {
            return;
        }
        self.apply_imbibitor(choice);
    }

    fn apply_imbibitor(&mut self, next: Choice) {
        let previous = self.traits.imbibitor.replace(next).unwrap();
        let contribution = self.trait_contribution(next.character);
        let mut gained = false;
        for id in next.options {
            let add = next.contributes(id);
            if previous.contributes(id) == add {
                continue;
            }
            gained |= add;
            if self.catalog.get(next.character).innate_traits.contains(&id)
                || self.traits.extra_traits(next.character).contains(&id)
                || self.wears_trait(next.character, id)
            {
                continue;
            }
            update_count(
                &mut self.traits.counts,
                &mut self.traits.changes,
                self.effects.trait_cap(),
                &self.catalog,
                id,
                add,
                contribution.members(&self.catalog, id),
            );
        }
        if gained {
            self.return_conflicting_emblems(next.character);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use crate::{
        board::{CharacterCatalog, CharacterSpec},
        items::EquipmentLocation,
        traits::TraitKind,
    };
    use Position::*;

    #[test]
    fn manual_choice_then_promotion_and_same_character_swap() {
        let mut catalog = CharacterCatalog::new([
            vec![],
            vec![],
            vec![],
            vec![],
            vec![CharacterSpec { max_stars: 3 }; 2],
        ]);
        catalog.bind_s2_roles(&[121302, 141402]).unwrap();
        let character = catalog.character_id(5, 0);
        let trait_ids = [200602, 200402, 201002, 200802];
        let options =
            trait_ids.map(|id| catalog.define_s2_trait(id, TraitKind::Style, [1]).unwrap());
        let mut run = RunState::empty(
            Layout {
                field: 5,
                bench: 4,
                offers: 1,
            },
            catalog.into(),
        );
        assert!(run.enable_imbibitor(character, options));
        for (position, stars) in [(Field(0), 2), (Bench(0), 2), (Bench(1), 1), (Bench(2), 1)] {
            let id = run.insert_unit(Unit { character, stars });
            run.set_position(position, Some(id)).unwrap();
        }
        assert_eq!(run.imbibitor_options(), options);
        assert!(run.imbibitor_traits().is_empty());
        assert!(options.iter().all(|&id| run.traits.status(id).members == 0));
        let (source, companion) = run.twin_dragons().unwrap();
        let summon = run.add_equipment(355200602);
        assert!(run.equip_from_bag(summon, source));
        assert!(run.choose_imbibitor_trait(options[0]));
        assert_eq!(run.items.equipment()[0].location, EquipmentLocation::Bag);
        assert_eq!(run.battle_trait_ids(character), [200602]);
        run.add_extra_trait(character, options[0]);
        assert_eq!(run.battle_trait_ids(character), [200602]);
        assert_eq!(run.traits.status(options[0]).members, 1);
        assert!(run.choose_imbibitor_trait(options[1]));
        assert_eq!(run.battle_trait_ids(character), [200602, 200402]);
        assert_eq!(run.traits.status(options[0]).members, 1);
        run.remove_extra_trait(character, options[0]);
        assert_eq!(run.traits.status(options[0]).members, 0);
        assert_eq!(run.imbibitor_traits(), [options[1]]);
        assert_eq!(run.battle_trait_ids(character), [200402]);
        assert_eq!(run.unit(companion).stars, 2);
        let healing = run.add_equipment(355201002);
        assert!(run.equip_from_bag(healing, source));
        let item = run.add_equipment(42);
        assert!(run.equip_from_bag(item, companion));
        run.set_offer(0, Some(character));
        run.set_coins(5);
        let promoted = run.buy_shop_offer(0).unwrap();
        assert_eq!(run.unit(promoted).stars, 3);
        assert!(
            run.items
                .equipment()
                .iter()
                .any(|piece| piece.instance_id == healing
                    && piece.location == EquipmentLocation::Bag)
        );
        assert_eq!(run.twin_dragons(), Some((source, companion)));
        assert_eq!(run.unit(companion).stars, 3);
        assert_eq!(run.equipment_slot_count(companion), 3);
        assert_eq!(run.battle_equipment(promoted)[0].instance_id, item);
        assert_eq!(run.imbibitor_paths().unwrap().len(), 4);
        assert_eq!(run.imbibitor_traits(), options);
        assert_eq!(run.battle_trait_ids(character), trait_ids);
        assert!(
            run.battle_trait_ids(run.unit(companion).character)
                .is_empty()
        );
        assert!(run.imbibitor_options().is_empty());
        assert!(!run.choose_imbibitor_trait(options[2]));
        assert!(options.iter().all(|&id| run.traits.status(id).members == 1));
        let spare = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Bench(0), Some(spare)).unwrap();
        run.swap_positions(Field(0), Bench(0)).unwrap();
        assert_eq!(
            options.map(|id| run.traits.status(id).members),
            [0, 1, 0, 0]
        );
        assert_eq!(run.battle_trait_ids(character), [200402]);
        run.swap_positions(Field(0), Bench(0)).unwrap();
        run.sell_unit(promoted);
        assert!(run.battle_trait_ids(character).is_empty());
        assert!(run.twin_dragons().is_none());
        assert!(run.board.back()[0].is_none());
        assert!(
            run.items
                .equipment()
                .iter()
                .all(|piece| piece.location == EquipmentLocation::Bag)
        );
        assert!(options.iter().all(|&id| run.traits.status(id).members == 0));
    }
}
