// 由 battle-ai-codegen 生成。4.8 通用自动战斗登记。
// base_1401 18277ea6d4b99c4fd4911453e02c49648a65a79ba895e03688d8ca56803ad310
// front_140102 18277ea6d4b99c4fd4911453e02c49648a65a79ba895e03688d8ca56803ad310
use crate::content::prelude::*;
pub(super) const PRIORITY: priority::AutoUltimate = priority::AutoUltimate::DamageBeforeHeal;
pub(super) fn basic(modifier: String) -> EnemyScore {
    EnemyScore {
        strength: [10.0, 10.0, 10.0],
        neighbors: [0.0, 0.0, 0.0],
        ranges: vec![
            [0.0, 5.0, 1.8, 18.0],
            [5.0, 10.0, 18.0, 36.0],
            [10.0, 20.0, 36.0, 63.0],
            [20.0, 30.0, 63.0, 90.0],
            [30.0, 41.5, 90.0, 135.0],
            [41.5, 99.0, 0.0, 0.0],
        ],
        modifier,
        unmarked_percent: None,
        compare_basic: None,
        prefer_lowest_hp: false,
    }
}
pub(super) fn skill(modifier: String) -> EnemyScore {
    EnemyScore {
        strength: [20.0, 400.0, 550.0],
        neighbors: [50.0, 350.0, 1500.0],
        ranges: vec![],
        modifier,
        unmarked_percent: None,
        compare_basic: None,
        prefer_lowest_hp: false,
    }
}
pub(super) fn enhanced(modifier: String) -> EnemyScore {
    EnemyScore {
        strength: [200.0, 4000.0, 5500.0],
        neighbors: [500.0, 500.0, 3000.0],
        ranges: vec![
            [0.0, 5.0, 2000.0, 2000.0],
            [5.0, 10.0, 2000.0, 4000.0],
            [10.0, 20.0, 4000.0, 7000.0],
            [20.0, 30.0, 7000.0, 10000.0],
            [30.0, 41.5, 10000.0, 16000.0],
            [41.5, 99.0, 20000.0, 20000.0],
            [99.0, 4294967296.0, 20000.0, 20000.0],
        ],
        modifier,
        unmarked_percent: None,
        compare_basic: None,
        prefer_lowest_hp: false,
    }
}
pub(super) fn install<'a>(
    scene: &'a mut CharacterSetup<'_>,
    basic: ActionKey,
    skill: ActionKey,
    enhanced: ActionKey,
) -> &'a mut AutoProfile {
    scene.auto_precheck(&[skill, enhanced], &[basic, skill, enhanced], true)
}
