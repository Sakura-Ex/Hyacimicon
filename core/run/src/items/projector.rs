use crate::{CharacterId, Position, RunState, UnitId};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize, serde::Deserialize))]
pub enum ProjectorKind {
    Intern,
    Employee,
    Perfect,
    /// 仅复制三费及以下的开拓银轨角色。
    Trailblaze,
    /// 复制任意费用的开拓银轨角色。
    PerfectTrailblaze,
    /// 仅复制一费的开拓银轨角色。
    InternTrailblaze,
}

impl ProjectorKind {
    pub(crate) const ALL: [Self; 6] = [
        Self::Intern,
        Self::Employee,
        Self::Perfect,
        Self::Trailblaze,
        Self::PerfectTrailblaze,
        Self::InternTrailblaze,
    ];

    fn accepts(self, cost: u8) -> bool {
        match self {
            Self::Intern | Self::InternTrailblaze => cost == 1,
            Self::Employee | Self::Trailblaze => cost <= 3,
            Self::Perfect | Self::PerfectTrailblaze => true,
        }
    }

    pub(super) fn placement(
        self,
        run: &RunState,
        target: UnitId,
    ) -> Option<(CharacterId, ProjectorPlacement)> {
        if run.items.projector_uses(self) == 0
            || !run.units.contains(target)
            || run.is_summoned(target)
        {
            return None;
        }
        let character = run.unit(target).character;
        let definition = run.catalog.get(character);
        if !self.accepts(run.character_cost(character))
            || (matches!(
                self,
                Self::Trailblaze | Self::PerfectTrailblaze | Self::InternTrailblaze
            ) && !run.battle_trait_ids(character).contains(&100502))
        {
            return None;
        }
        if run.traits.moon_lord_body(character).is_some() {
            return Some((character, ProjectorPlacement::MoonLord));
        }
        let placement = if let Some(slot) = run.board.bench().iter().position(Option::is_none) {
            ProjectorPlacement::Bench(slot)
        } else {
            if definition.max_stars < 2 {
                return None;
            }
            let mut copies = run.positioned_copies(character, 1);
            ProjectorPlacement::Promote {
                survivor: copies.next()?,
                material: copies.next()?,
            }
        };
        Some((character, placement))
    }
}

pub(super) enum ProjectorPlacement {
    MoonLord,
    Bench(usize),
    Promote {
        survivor: (Position, UnitId),
        material: (Position, UnitId),
    },
}

impl super::Items {
    pub(crate) fn clear_employee_projectors(&mut self) {
        self.projector_uses[ProjectorKind::Employee as usize] = 0;
    }

    pub fn projector_uses(&self, kind: ProjectorKind) -> u32 {
        self.projector_uses[kind as usize]
    }

    pub(crate) fn projectors(&self) -> [(ProjectorKind, u32); ProjectorKind::ALL.len()] {
        ProjectorKind::ALL.map(|kind| (kind, self.projector_uses(kind)))
    }

    pub(super) fn spend_projector(&mut self, kind: ProjectorKind) {
        let count = &mut self.projector_uses[kind as usize];
        *count = count.saturating_sub(1);
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use crate::{
        items::{Consumable, CrystalQuality, CrystalReward, ProjectorKind},
        shop::CardPool,
    };

    fn setup(cost: u8, charges: usize, item: Consumable) -> (RunState, CharacterId) {
        let pool = CardPool::new(crate::tests::catalog([1; 5], 3));
        let character = pool.character_id(cost, 0);
        let mut run = RunState::with_card_pool(
            Layout {
                offers: 2,
                field: 1,
                bench: 1,
            },
            pool,
        );
        let crystal = run.add_crystal(
            CrystalQuality::Blue,
            vec![CrystalReward::Item(item); charges],
        );
        run.open_crystal(crystal).unwrap();
        (run, character)
    }

    #[test]
    fn projector_copies_low_cost_units_at_one_star() {
        assert!(ProjectorKind::Perfect.accepts(6));
        for (kind, item, max) in [
            (ProjectorKind::Intern, Consumable::InternProjector, 1),
            (ProjectorKind::Employee, Consumable::EmployeeProjector, 3),
            (ProjectorKind::Perfect, Consumable::PerfectProjector, 5),
        ] {
            for cost in 1..=5 {
                let (mut run, character) = setup(cost, 1, item);
                let id = run.insert_unit(Unit {
                    character,
                    stars: 2,
                });
                run.set_position(Position::Field(0), Some(id)).unwrap();
                let gear = run.add_equipment(42);
                assert!(run.equip_from_bag(gear, id));
                let before = run.card_pool().unwrap().remaining(character);
                let eligible = cost <= max;
                assert_eq!(run.can_use_projector(kind, id), eligible);
                assert_eq!(run.use_projector(kind, id), eligible);
                assert_eq!(run.items.projector_uses(kind), u32::from(!eligible));
                assert_eq!(
                    run.card_pool().unwrap().remaining(character),
                    before - u32::from(eligible)
                );
                assert_eq!(run.items.equipment().len(), 1);
                if eligible {
                    let copy = run.board.bench()[0].unwrap().unit().unwrap();
                    assert_eq!(
                        *run.unit(copy),
                        Unit {
                            character,
                            stars: 1
                        }
                    );
                    assert!(!run.can_use_projector(kind, id));
                    assert!(!run.use_projector(kind, id));
                } else {
                    assert_eq!(run.board.bench()[0], None);
                }
            }
        }
    }

    #[test]
    fn full_bench_requires_an_immediate_promotion() {
        let (mut run, character) = setup(3, 2, Consumable::EmployeeProjector);
        let field = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Field(0), Some(field)).unwrap();
        let other = run.insert_unit(Unit {
            character,
            stars: 2,
        });
        run.set_position(Position::Bench(0), Some(other)).unwrap();
        assert!(!run.can_use_projector(ProjectorKind::Employee, field));
        assert!(!run.use_projector(ProjectorKind::Employee, field));
        assert_eq!(run.items.projector_uses(ProjectorKind::Employee), 2);
        assert_eq!(run.card_pool().unwrap().remaining(character), 14);
        assert_eq!(run.unit_slots().len(), 2);
        run.sell_unit(other);
        assert!(!run.can_use_projector(ProjectorKind::Employee, other));
        assert!(!run.use_projector(ProjectorKind::Employee, other));
        let bench = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        assert!(run.can_use_projector(ProjectorKind::Employee, field));
        assert!(run.use_projector(ProjectorKind::Employee, field));
        assert_eq!(run.unit(field).stars, 2);
        assert_eq!(run.items.projector_uses(ProjectorKind::Employee), 1);
        assert_eq!(run.unit_slots().len(), 3);
        assert_eq!(run.board.bench()[0], None);
        assert!(run.board.overflow().is_empty());
        assert_eq!(run.card_pool().unwrap().remaining(character), 15);
    }

    #[test]
    fn perfect_projector_can_borrow_from_an_empty_pool() {
        let (mut run, character) = setup(5, 1, Consumable::PerfectProjector);
        let field = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Field(0), Some(field)).unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(character), 0);
        assert!(run.can_use_projector(ProjectorKind::Perfect, field));
        assert!(run.use_projector(ProjectorKind::Perfect, field));
        run.sell_unit(field);
        assert_eq!(run.card_pool().unwrap().remaining(character), 8);
    }
}
