use crate::{CharacterId, RunState, UnitId, traits::TraitId};

// GridFightTraitBasicInfo，4.8 S2。
pub(crate) const DANCE: u32 = 101002;
pub(crate) const RANGER: u32 = 300302;
const RANGER_OWNER: u32 = 150402;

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

impl super::Traits {
    /// 保留仍在场的指定对象，包含暂时失效的目标。
    pub fn targets(&self, id: TraitId) -> &[CharacterId] {
        self.targets
            .iter()
            .find(|entry| entry.id == id)
            .map_or(&[], |entry| &entry.characters)
    }
}

impl RunState {
    fn valid_targets(&self, id: TraitId, targets: &[CharacterId]) -> bool {
        let Some(rule) = self.catalog.target_rule(id) else {
            return false;
        };
        if self.traits.status(id).active_threshold == 0 {
            return false;
        }
        match (rule, targets) {
            (TargetRule::Front, [target]) => {
                self.board
                    .front()
                    .iter()
                    .flatten()
                    .any(|&unit| self.unit(unit).character == *target)
                    && (self.catalog.trait_definition(id).s2_id != Some(RANGER)
                        || self.catalog.s2_role(*target) != Some(RANGER_OWNER))
            }
            (TargetRule::Mentor { student }, [target]) => {
                *target != student
                    && self.character_is_fielded(student)
                    && self.character_is_fielded(*target)
            }
            (TargetRule::DancePartners, [a, b]) => {
                a != b
                    && self.character_is_fielded(*a)
                    && self.character_is_fielded(*b)
                    && (self.catalog.trait_definition(id).s2_id != Some(DANCE)
                        || (self.belongs_to(*a, id) && self.belongs_to(*b, id)))
            }
            _ => false,
        }
    }

    // 操作指定当前实例，持有期按角色保存。同名备战卡不能替场上实例接受指定。
    pub(crate) fn choose_trait_units<const N: usize>(
        &mut self,
        number: u32,
        units: [UnitId; N],
    ) -> bool {
        let Some(id) = self.catalog.s2_trait(number) else {
            return false;
        };
        if !units.iter().all(|u| self.board.field().contains(&Some(*u))) {
            return false;
        }
        let targets = units.map(|unit| self.unit(unit).character);
        self.select_trait_targets(id, &targets)
    }

    /// 按当前上场实例解析已指定且仍满足条件的对象。
    pub(crate) fn active_trait_units<const N: usize>(&self, number: u32) -> Option<[UnitId; N]> {
        let id = self.catalog.s2_trait(number)?;
        let targets: &[CharacterId; N] = self.active_trait_targets(id).try_into().ok()?;
        Some(targets.map(|target| {
            self.board
                .fielded_units()
                .find(|&unit| self.unit(unit).character == target)
                .expect("active targets are on the field")
        }))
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

    pub fn active_trait_targets(&self, id: TraitId) -> &[CharacterId] {
        let targets = self.traits.targets(id);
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
    use crate::{
        board::{CharacterCatalog, CharacterSpec},
        traits::{TargetRule, TraitKind},
    };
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
        assert_eq!(run.traits.targets(front), [a]);
        assert!(run.active_trait_targets(front).is_empty());
        assert!(!run.select_trait_targets(front, &[a]));
        run.swap_positions(Field(4), Field(0)).unwrap();
        run.swap_positions(Field(1), Bench(1)).unwrap();
        assert!(run.active_trait_targets(front).is_empty());
        assert_eq!(run.traits.targets(mentor), [a]);
        run.swap_positions(Field(1), Bench(1)).unwrap();
        assert_eq!(run.active_trait_targets(front), [a]);
        assert_eq!(run.active_trait_targets(mentor), [a]);
        run.swap_positions(Field(0), Bench(1)).unwrap();
        run.swap_positions(Field(0), Bench(1)).unwrap();
        assert!(run.traits.targets(front).is_empty());
        assert_eq!(run.traits.targets(pair), [c]);
        assert!(run.active_trait_targets(pair).is_empty());
        assert!(run.select_trait_targets(front, &[a]));
        run.sell_unit(run.board.field()[0].unwrap());
        assert!(run.traits.targets(front).is_empty());
    }
}
