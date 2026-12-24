use crate::{CharacterId, RunState, TraitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TargetRule {
    DancePartners,
    Front,
    Mentor { student: CharacterId },
}

#[derive(Clone, Debug)]
pub(super) struct Selection {
    id: TraitId,
    characters: Vec<CharacterId>,
}

impl Selection {
    pub(super) fn remove(&mut self, character: CharacterId) {
        self.characters.retain(|&id| id != character);
    }
}

impl RunState {
    fn valid_targets(&self, id: TraitId, targets: &[CharacterId]) -> bool {
        let Some(rule) = self.catalog.target_rule(id) else {
            return false;
        };
        if self.trait_status(id).active_threshold == 0 {
            return false;
        }
        match (rule, targets) {
            (TargetRule::Front, [target]) => self
                .front()
                .iter()
                .flatten()
                .any(|&unit| self.unit(unit).character == *target),
            (TargetRule::Mentor { student }, [target]) => {
                *target != student
                    && self.character_is_fielded(student)
                    && self.character_is_fielded(*target)
            }
            (TargetRule::DancePartners, [a, b]) => {
                a != b && self.character_is_fielded(*a) && self.character_is_fielded(*b)
            }
            _ => false,
        }
    }

    pub fn select_trait_targets(&mut self, id: TraitId, targets: &[CharacterId]) -> bool {
        if !self.valid_targets(id, targets) {
            return false;
        }
        if let Some(selection) = self.traits.targets.iter_mut().find(|entry| entry.id == id) {
            selection.characters.clear();
            selection.characters.extend_from_slice(targets);
        } else {
            self.traits.targets.push(Selection {
                id,
                characters: targets.to_vec(),
            });
        }
        true
    }

    /// 保留仍在场的指定对象，包含暂时失效的目标。
    pub fn trait_targets(&self, id: TraitId) -> &[CharacterId] {
        self.traits
            .targets
            .iter()
            .find(|entry| entry.id == id)
            .map_or(&[], |entry| &entry.characters)
    }

    pub fn active_trait_targets(&self, id: TraitId) -> &[CharacterId] {
        let targets = self.trait_targets(id);
        if self.valid_targets(id, targets) {
            targets
        } else {
            &[]
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use Position::*;

    #[test]
    fn selection_tracks_the_character_until_the_last_field_exit() {
        let mut catalog = CharacterCatalog::new([
            vec![CharacterSpec { max_stars: 3 }; 3],
            vec![],
            vec![],
            vec![],
            vec![],
        ]);
        let [a, b, c] = [0, 1, 2].map(|i| catalog.character_id(1, i));
        let [front, pair, mentor] = [
            TargetRule::Front,
            TargetRule::DancePartners,
            TargetRule::Mentor { student: b },
        ]
        .map(|rule| {
            let id = catalog.define_trait(TraitKind::Style, [1]);
            catalog.set_target_rule(id, rule);
            id
        });
        catalog.set_innate_traits(b, [front, pair, mentor]);
        let mut run = RunState::empty(
            Layout {
                field: 5,
                bench: 2,
                offers: 1,
            },
            catalog.into(),
        );
        run.set_shop_progress(3, 0);
        for (pos, character, stars) in [
            (Field(0), a, 1),
            (Field(1), b, 1),
            (Field(2), c, 1),
            (Bench(0), a, 2),
        ] {
            let unit = run.insert_unit(Unit { character, stars });
            run.set_position(pos, Some(unit)).unwrap();
        }
        assert!(run.select_trait_targets(front, &[a]));
        assert!(!run.select_trait_targets(pair, &[a, a]));
        assert!(run.select_trait_targets(pair, &[a, c]));
        assert!(!run.select_trait_targets(mentor, &[b]));
        assert!(run.select_trait_targets(mentor, &[a]));
        for _ in 0..2 {
            run.swap_positions(Field(0), Bench(0)).unwrap();
            assert_eq!(run.active_trait_targets(front), [a]);
        }
        run.swap_positions(Field(0), Field(4)).unwrap();
        assert_eq!(run.trait_targets(front), [a]);
        assert!(run.active_trait_targets(front).is_empty());
        assert!(!run.select_trait_targets(front, &[a]));
        run.swap_positions(Field(4), Field(0)).unwrap();
        run.swap_positions(Field(1), Bench(1)).unwrap();
        assert!(run.active_trait_targets(front).is_empty());
        assert_eq!(run.trait_targets(mentor), [a]);
        run.swap_positions(Field(1), Bench(1)).unwrap();
        assert_eq!(run.active_trait_targets(front), [a]);
        assert_eq!(run.active_trait_targets(mentor), [a]);
        run.swap_positions(Field(0), Bench(1)).unwrap();
        run.swap_positions(Field(0), Bench(1)).unwrap();
        assert!(run.trait_targets(front).is_empty());
        assert_eq!(run.trait_targets(pair), [c]);
        assert!(run.active_trait_targets(pair).is_empty());
        assert!(run.select_trait_targets(front, &[a]));
        run.sell_unit(run.field()[0].unwrap());
        assert!(run.trait_targets(front).is_empty());
    }
}
