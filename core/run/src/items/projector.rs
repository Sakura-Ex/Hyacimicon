use crate::event::RunEvent;
use crate::{CharacterId, Position, RunState, Unit, UnitId};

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
}

enum ProjectorPlacement {
    MoonLord,
    Bench(usize),
    Promote {
        survivor: (Position, UnitId),
        material: (Position, UnitId),
    },
}

impl RunState {
    pub(crate) fn clear_employee_projectors(&mut self) {
        self.items.projector_uses[ProjectorKind::Employee as usize] = 0;
    }
    pub fn projector_uses(&self, kind: ProjectorKind) -> u32 {
        self.items.projector_uses[kind as usize]
    }

    pub fn employee_projector_uses(&self) -> u32 {
        self.projector_uses(ProjectorKind::Employee)
    }

    pub fn use_employee_projector(&mut self, target: UnitId) -> bool {
        self.use_projector(ProjectorKind::Employee, target)
    }

    fn projector_placement(
        &self,
        kind: ProjectorKind,
        target: UnitId,
    ) -> Option<(CharacterId, ProjectorPlacement)> {
        if self.projector_uses(kind) == 0 || !self.has_unit(target) || self.is_summoned(target) {
            return None;
        }
        let character = self.unit(target).character;
        let definition = self.catalog.get(character);
        if !kind.accepts(self.character_cost(character))
            || (matches!(
                kind,
                ProjectorKind::Trailblaze
                    | ProjectorKind::PerfectTrailblaze
                    | ProjectorKind::InternTrailblaze
            ) && !self.card_trait_ids(target).contains(&100502))
        {
            return None;
        }
        if self.moon_lord_body(character).is_some() {
            return Some((character, ProjectorPlacement::MoonLord));
        }
        let placement = if let Some(slot) = self.bench().iter().position(Option::is_none) {
            ProjectorPlacement::Bench(slot)
        } else {
            if definition.max_stars < 2 {
                return None;
            }
            let mut copies = self.positioned_copies(character, 1);
            ProjectorPlacement::Promote {
                survivor: copies.next()?,
                material: copies.next()?,
            }
        };
        Some((character, placement))
    }

    /// 查询当前局面中指定投影仪能否对目标使用。
    pub fn can_use_projector(&self, kind: ProjectorKind, target: UnitId) -> bool {
        self.projector_placement(kind, target).is_some()
    }

    /// 消耗一个对应投影仪。满席时副本直接作为第三张一星材料。
    pub fn use_projector(&mut self, kind: ProjectorKind, target: UnitId) -> bool {
        let Some((character, placement)) = self.projector_placement(kind, target) else {
            return false;
        };
        let promoted = match placement {
            ProjectorPlacement::MoonLord => {
                self.dispatch(RunEvent::CardAcquired {
                    character,
                    count: 1,
                });
                self.absorb_moon_lord();
                self.items.projector_uses[kind as usize] =
                    self.items.projector_uses[kind as usize].saturating_sub(1);
                return true;
            }
            ProjectorPlacement::Bench(slot) => {
                let copy = self.insert_reserved_unit(Unit {
                    character,
                    stars: 1,
                });
                let position = Position::Bench(slot);
                self.write_position(position, Some(copy));
                (position, copy)
            }
            ProjectorPlacement::Promote {
                survivor,
                material: (position, consumed),
            } => {
                self.dispatch(RunEvent::CardAcquired {
                    character,
                    count: 1,
                });
                self.consume_promotion_material(survivor.1, position, consumed);
                self.promote_unit(survivor);
                if let Some(pool) = &mut self.pool {
                    pool.acquire_reserved(character, 1);
                }
                survivor
            }
        };
        if let Some(pool) = &mut self.pool {
            pool.claim_reward_copies(character, 1);
        }
        self.items.projector_uses[kind as usize] =
            self.items.projector_uses[kind as usize].saturating_sub(1);
        self.finish_promotion(promoted, character);
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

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
    fn trailblaze_projectors_and_observed_cards_follow_the_badge_wearer() {
        use crate::simulation::observation::Board;
        let mut r = crate::simulation::s2_fixture();
        let trail = r.catalog().s2_trait(100502).unwrap();
        let character = r.catalog().s2_character(111202).unwrap();
        let [wearer, copy] = [1, 1].map(|stars| r.insert_unit(Unit { character, stars }));
        r.set_position(Position::Field(0), Some(copy)).unwrap();
        r.set_position(Position::Bench(0), Some(wearer)).unwrap();
        let badge = r.add_equipment(355100502);
        assert!(r.equip_from_bag(badge, wearer));

        for on_field in [false, true] {
            if on_field {
                r.swap_positions(Position::Field(0), Position::Bench(0))
                    .unwrap();
            }
            assert_eq!(r.trait_status(trail).members, usize::from(on_field));
            let board = Board::from(&r);
            for id in [wearer, copy] {
                let card = board.cards.iter().find(|card| card.id == id).unwrap();
                assert_eq!(card.battle_traits.contains(&100502), id == wearer);
            }
            for (kind, item) in [
                (
                    ProjectorKind::InternTrailblaze,
                    Consumable::InternTrailblazeProjector,
                ),
                (ProjectorKind::Trailblaze, Consumable::TrailblazeProjector),
                (
                    ProjectorKind::PerfectTrailblaze,
                    Consumable::PerfectTrailblazeProjector,
                ),
            ] {
                let mut game = r.clone();
                game.grant_consumable(item);
                assert!(!game.can_use_projector(kind, copy));
                assert!(!game.use_projector(kind, copy));
                assert_eq!(game.projector_uses(kind), 1);
                assert!(game.can_use_projector(kind, wearer));
                let mut shared = game.clone();
                shared.add_extra_trait(character, trail);
                assert!(shared.can_use_projector(kind, copy));
                assert!(shared.can_use_projector(kind, wearer));
                assert!(game.use_projector(kind, wearer));
                assert_eq!(game.projector_uses(kind), 0);
            }
        }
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
                assert_eq!(run.projector_uses(kind), u32::from(!eligible));
                assert_eq!(
                    run.card_pool().unwrap().remaining(character),
                    before - u32::from(eligible)
                );
                assert_eq!(run.equipment().len(), 1);
                if eligible {
                    let copy = run.bench()[0].unwrap().unit().unwrap();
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
                    assert_eq!(run.bench()[0], None);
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
        assert!(!run.use_employee_projector(field));
        assert_eq!(run.employee_projector_uses(), 2);
        assert_eq!(run.card_pool().unwrap().remaining(character), 14);
        assert_eq!(run.unit_slots().len(), 2);
        run.sell_unit(other);
        assert!(!run.can_use_projector(ProjectorKind::Employee, other));
        assert!(!run.use_employee_projector(other));
        let bench = run.insert_unit(Unit {
            character,
            stars: 1,
        });
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        assert!(run.can_use_projector(ProjectorKind::Employee, field));
        assert!(run.use_employee_projector(field));
        assert_eq!(run.unit(field).stars, 2);
        assert_eq!(run.employee_projector_uses(), 1);
        assert_eq!(run.unit_slots().len(), 3);
        assert_eq!(run.bench()[0], None);
        assert!(run.overflow().is_empty());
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
