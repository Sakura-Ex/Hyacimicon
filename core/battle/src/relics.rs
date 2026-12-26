//! 在阵容装配阶段将套装的动态效果登记到 [`Scenario`]，由战斗会话执行。
//! 账号面板已包含常驻属性。用 [`install_passerby`] 为穿戴过客的队员登记开战效果。

use std::collections::BTreeMap;

use crate::{
    expression::Expression,
    model::{priority::EnterBattle, BattleEvent, Effect, Scenario, Trigger},
};

/// 为一名参战者登记云无留迹的过客（101）的开战效果。
///
/// 阵容确定后，对每位穿戴者调用一次。`wearer` 是完整阵容里的下标。
/// `counts` 是账号转换后按套装编号统计的实际件数。仅上阵未参战的单位不提供战技点。
/// 四件套在首波开战时为己方恢复 1 个战技点，受当前上限约束。换波和复活不重复触发。
/// 二件套的治疗量已在穿戴者的静态面板中，此处不再叠加。
///
/// # 错误
///
/// 阵容下标越界时返回错误，场景保持原样。修正下标后可重试。
/// 实例编号由场景统一校验，见 [`Scenario::validate_declared_order`]。
#[cfg_attr(
    feature = "diagnostics",
    doc = r#"
# 示例

用仓库的单挑场景观察第一次选招前的战技点。此例用 `diagnostics` 读取场景。

```
use battle_core::{
    diagnostics::ScenarioFile,
    engine::{BattleSession, BattleStep},
    relics::install_passerby,
};
use std::collections::BTreeMap;

let data = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"));
let mut scene = ScenarioFile::from_slice(data)?.battle;
assert_eq!(scene.ally_skill_points.initial, 3);
install_passerby(&mut scene, 0, &BTreeMap::from([("101", 4)]))?;
let mut session = BattleSession::new(&scene, 42)?;
let BattleStep::Decision(first) = session.advance()? else { panic!("expected decision") };
assert_eq!(first.observation.ally_skill_points, 4);
# Ok::<(), String>(())
```
"#
)]
pub fn install_passerby(
    scenario: &mut Scenario,
    wearer: usize,
    counts: &BTreeMap<&str, u8>,
) -> Result<(), String> {
    let unit = scenario
        .allies
        .get(wearer)
        .ok_or_else(|| format!("unknown relic wearer at index {wearer}"))?;
    if counts.get("101") != Some(&4) || !scenario.is_participant(wearer) {
        return Ok(());
    }
    scenario.mechanics.register_trigger_at(
        EnterBattle::CharacterBuff as i32,
        Trigger::new(
            unit.id,
            BattleEvent::BattleStart,
            vec![Effect::SkillPoints {
                amount: Expression::Constant { value: 1.0 },
            }],
        ),
    );
    Ok(())
}
