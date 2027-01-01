//! 4.8 GridFightPetPalEff 111004、111005。实际脚本缺失，试算口径见 companions.md。
use super::{Companion, CompanionEffectId, State};
use crate::{effect::Draw, generated_run_catalog::BASIC_EQUIPMENT as BASIC};

impl Companion {
    pub(crate) fn hacks_investments(self) -> bool {
        self.effect == CompanionEffectId(111005)
    }
}

// 部品入账时没有独立随机源。开局预抽每次替换前跳过的件数及替换偏移，分叉复制剩余序列。
#[derive(Clone, Default)]
pub(super) struct Turbulence(std::collections::VecDeque<Change>);
#[derive(Clone)]
struct Change {
    skip: u8,
    offset: usize,
}

impl std::fmt::Debug for Turbulence {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Turbulence(..)")
    }
}

impl State {
    pub(crate) fn prepare_turbulence(&mut self, draw: Draw<'_>) {
        if self.effect() != 111004 {
            return;
        }
        // 暂读作每件 30%，最多触发 5 次。限制连续未中次数，避免确定性回放抽样器无限循环。
        self.turbulent_equipment.0 = (0..5)
            .map_while(|_| {
                let skip = (0..u8::MAX).find(|_| draw(100) < 30)?;
                Some(Change {
                    skip,
                    offset: 1 + draw(BASIC.len() - 1),
                })
            })
            .collect();
    }

    pub(crate) fn turbulent_item(&mut self, definition: u32) -> u32 {
        let changes = &mut self.turbulent_equipment.0;
        let Some(next) = changes.front_mut() else {
            return definition;
        };
        let Some(index) = BASIC.iter().position(|&id| id == definition) else {
            return definition;
        };
        if next.skip > 0 {
            next.skip -= 1;
            return definition;
        }
        let result = BASIC[(index + next.offset) % BASIC.len()];
        changes.pop_front();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        Position,
        companion::CompanionRoll,
        items::{CrystalQuality, CrystalReward, EquipmentBoxKind, GrantedCrystalReward},
        route::SupplyOption,
        simulation::s2_fixture,
    };

    fn wolf() -> State {
        let mut state = State::default();
        state.init(CompanionRoll::fixture(111004).select(false));
        state
    }

    #[test]
    fn each_basic_has_seven_possible_replacements_and_five_changes_per_run() {
        for item in BASIC {
            let mut possible = std::collections::BTreeSet::new();
            for offset in 0..7 {
                let mut state = wolf();
                state.prepare_turbulence(&mut |upper| match upper {
                    100 => 29,
                    7 => offset,
                    _ => panic!(),
                });
                let replacement = state.turbulent_item(item);
                assert_ne!(item, replacement);
                assert!(BASIC.contains(&replacement));
                assert!(possible.insert(replacement));
                for _ in 0..4 {
                    assert_eq!(state.turbulent_item(item), replacement);
                }
                assert_eq!(state.turbulent_item(item), item);
            }
        }
        let mut idle = State::default();
        idle.prepare_turbulence(&mut |_| panic!());
        assert_eq!(idle.turbulent_item(BASIC[0]), BASIC[0]);
        let mut misses = wolf();
        misses.prepare_turbulence(&mut |n| n - 1);
        assert_eq!(misses.turbulent_item(BASIC[0]), BASIC[0]);
    }

    #[test]
    fn supplies_crystals_and_boxes_consume_the_same_plan_only_when_received() {
        let mut run = s2_fixture();
        run.companion = wolf();
        let mut draws = [30, 29, 0, 29, 1, 29, 2, 29, 3, 29, 4].into_iter();
        run.companion
            .prepare_turbulence(&mut |_| draws.next().unwrap());
        let id = run.add_crystal(CrystalQuality::Blue, [CrystalReward::Equipment(BASIC[0])]);
        let reserved = run.add_equipment(BASIC[6]);
        assert_eq!(run.items.equipment()[0].instance_id, reserved);
        let offer = SupplyOption {
            character: run.catalog().character_id(1, 0),
            equipment: &[35030101, BASIC[0], BASIC[0]],
        };
        offer.grant(&mut run);
        assert_eq!(
            run.items
                .equipment()
                .iter()
                .map(|i| i.definition_id)
                .collect::<Vec<_>>(),
            [BASIC[6], 35030101, BASIC[0], BASIC[1]]
        );
        let mut fork = run.clone();
        for r in [&mut run, &mut fork] {
            assert_eq!(
                &*r.open_crystal(id).unwrap(),
                &[GrantedCrystalReward::Equipment(BASIC[2])]
            );
            assert!(r.open_crystal(id).is_none());
            r.grant_reward_box(EquipmentBoxKind::Basic);
            let pos = Position::Bench(1);
            let options = r.view_equipment_box(pos, |_| 0).unwrap();
            assert_eq!(options[0], BASIC[0]);
            assert_eq!(r.view_equipment_box(pos, |_| panic!()), Some(options));
            assert_eq!(r.open_equipment_box(pos, 4), None);
            let instance = r.open_equipment_box(pos, 0).unwrap();
            let item = r.items.equipment().last().unwrap();
            assert_eq!((item.instance_id, item.definition_id), (instance, BASIC[3]));
        }
        assert_eq!(run.items.equipment(), fork.items.equipment());
    }
}
