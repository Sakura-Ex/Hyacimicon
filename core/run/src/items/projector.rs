use crate::{RunState, UnitId};

impl RunState {
    pub fn employee_projector_uses(&self) -> u32 {
        self.items.employee_projector_uses
    }

    /// 消耗一个员工投影仪，获得目标一至三费角色的一星副本。
    pub fn use_employee_projector(&mut self, target: UnitId) -> bool {
        if self.items.employee_projector_uses == 0 || !self.has_unit(target) {
            return false;
        }
        let character = self.unit(target).character;
        if self.catalog.get(character).base_cost > 3 {
            return false;
        }
        self.items.employee_projector_uses -= 1;
        self.grant_reward_character(character);
        true
    }
}

#[cfg(test)]
mod tests {
    use crate::*;

    fn setup(cost: u8, charges: usize) -> (RunState, CharacterId) {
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
            vec![CrystalReward::Item(Consumable::EmployeeProjector); charges],
        );
        run.open_crystal(crystal).unwrap();
        (run, character)
    }

    #[test]
    fn projector_copies_low_cost_units_at_one_star() {
        for cost in 1..=5 {
            let (mut run, character) = setup(cost, 1);
            let id = run.insert_unit(Unit {
                character,
                stars: 2,
            });
            run.set_position(Position::Field(0), Some(id)).unwrap();
            let gear = run.add_equipment(42);
            assert!(run.equip_from_bag(gear, id));
            let before = run.card_pool().unwrap().remaining(character);
            let eligible = cost <= 3;
            assert_eq!(run.use_employee_projector(id), eligible);
            assert_eq!(run.employee_projector_uses(), u32::from(!eligible));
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
                assert!(!run.use_employee_projector(id));
            } else {
                assert_eq!(run.bench()[0], None);
            }
        }
    }

    #[test]
    fn exhausted_pool_allows_overflow_copies_to_merge_and_sales_repay_debt() {
        let (mut run, character) = setup(3, 3);
        let field = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Field(0), Some(field)).unwrap();
        let bench = run.insert_unit(Unit {
            character,
            stars: 3,
        });
        run.set_position(Position::Bench(0), Some(bench)).unwrap();
        assert_eq!(run.card_pool().unwrap().remaining(character), 0);
        for _ in 0..3 {
            assert!(run.use_employee_projector(field));
        }
        let copy = run.overflow()[0].unwrap().unit().unwrap();
        assert_eq!(run.unit(copy).stars, 2);
        assert_eq!(run.units().count(), 3);
        run.sell_unit(field);
        assert_eq!(run.card_pool().unwrap().remaining(character), 6);
        run.sell_unit(copy);
        run.sell_unit(bench);
        assert_eq!(run.card_pool().unwrap().remaining(character), 18);
    }
}
