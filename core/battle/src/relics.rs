//! 在阵容装配阶段将套装的动态效果登记到 [`Scenario`]，由战斗会话执行。
//! 账号面板已包含常驻属性。用 [`RelicLoadout::install`] 为每位参战者登记整份配装。

mod cavern;
mod planar;

use std::collections::BTreeMap;

use crate::{
    expression::Expression,
    mechanics::attributes::{Attribute, Read},
    model::{
        priority::EnterBattle, BattleEvent, Comparison, Condition, Effect, Scenario, Target,
        Trigger, UnitId,
    },
    modifiers::{ModifierDefinition, Property, PropertyChange, StackMode},
};

/// 穿戴者生效的套装和普通战斗面板没有直接字段的账号属性。
///
/// 先将账号的攻击力、防御力、速度、治疗量等最终面板写入参战单位。
/// 使用 [`Self::install`] 一次登记该单位的整份配装。回读场景时直接使用已有规则。
/// 只处理已接入的套装效果。未实现的动态规则由调用方按场景范围核对。
#[cfg_attr(
    feature = "diagnostics",
    doc = r#"
# 示例

用仓库的单挑场景观察第一次选招前的战技点。此例用 `diagnostics` 读取场景。

```
use battle_core::{
    diagnostics::ScenarioFile,
    engine::{BattleSession, BattleStep},
    relics::RelicLoadout,
};
use std::collections::BTreeMap;

let data = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"));
let mut scene = ScenarioFile::from_slice(data)?.battle;
assert_eq!(scene.ally_skill_points.initial, 3);
RelicLoadout {
    counts: &BTreeMap::from([("101", 4), ("308", 2)]),
    energy_regeneration_rate: 1.05,
    effect_hit_rate: 0.0,
}.install(&mut scene, 0)?;
let mut session = BattleSession::new(&scene, 42)?;
let BattleStep::Decision(first) = session.advance()? else { panic!("expected decision") };
assert_eq!(first.observation.ally_skill_points, 4);
# Ok::<(), String>(())
```
"#
)]
pub struct RelicLoadout<'a> {
    /// 按账号转换后的实际套装编号计件，含未激活的散件。
    pub counts: &'a BTreeMap<&'a str, u8>,
    /// 账号面板的完整回能倍率。无加成为 1.0，包含翁瓦克的 5% 时为 1.05。
    pub energy_regeneration_rate: f64,
    /// 账号面板的效果命中加成，0.5 表示 50%。战斗中的临时增减另由状态提供。
    pub effect_hit_rate: f64,
}

fn number(value: f64) -> Expression {
    Expression::Constant { value }
}

fn require_base(value: Option<&f64>, stat: &str, owner: UnitId) -> Result<f64, String> {
    value
        .copied()
        .filter(|v| v.is_finite() && *v >= 0.0)
        .ok_or_else(|| format!("missing or invalid base {stat} for relic wearer {owner}"))
}

fn opening(scene: &mut Scenario, owner: UnitId, priority: EnterBattle, effects: Vec<Effect>) {
    scene.mechanics.register_trigger_at(
        priority as i32,
        Trigger::new(owner, BattleEvent::BattleStart, effects),
    );
}

impl RelicLoadout<'_> {
    /// 在阵容确定后，按完整友方阵容下标登记套装，未参战的队员跳过。
    ///
    /// # 错误
    ///
    /// 下标越界、倍率无效、缺少所需白值或装配状态重名时保留原场景，修正输入后可重试。
    pub fn install(&self, scene: &mut Scenario, wearer: usize) -> Result<(), String> {
        let owner = scene
            .allies
            .get(wearer)
            .ok_or_else(|| format!("unknown relic wearer at index {wearer}"))?
            .id;
        if !scene.is_participant(wearer) {
            return Ok(());
        }
        if !self.energy_regeneration_rate.is_finite() || self.energy_regeneration_rate < 0.0 {
            return Err(format!("invalid energy regeneration rate for {owner}"));
        }

        if !self.effect_hit_rate.is_finite() {
            return Err(format!("invalid effect hit rate for {owner}"));
        }
        let mut properties = Vec::new();
        if self.effect_hit_rate != 0.0 {
            properties.push(PropertyChange {
                property: Property::EffectHit,
                value: number(self.effect_hit_rate),
            });
        }
        self.planar_properties(scene, owner, &mut properties)?;
        // 引擎的常规回能自带 1.0。固定回能不读这项属性。
        if self.energy_regeneration_rate != 1.0 {
            properties.push(PropertyChange {
                property: Property::Bonus(Attribute::EnergyRegenRate),
                value: number(self.energy_regeneration_rate - 1.0),
            });
        }
        // 净庭教宗的圣骑士四件套只加成持有者提供的护盾。
        if self.counts.get("103") == Some(&4) {
            properties.push(PropertyChange {
                property: Property::Bonus(Attribute::ShieldBonus),
                value: number(0.20),
            });
        }
        // 乐队和常驻属性可能同时登记。先检查后者的名称，避免失败后留下部分装备。
        let passive = (!properties.is_empty()).then(|| format!("relics/{owner}"));
        if let Some(id) = &passive {
            if scene.mechanics.modifier_id_in_use(id) {
                return Err(format!("duplicate relic modifier {id}"));
            }
        }
        self.install_band(scene, owner)?;
        if let Some(id) = passive {
            scene
                .mechanics
                .register_modifier(
                    &id,
                    ModifierDefinition {
                        stack_mode: StackMode::ReplaceBySource,
                        max_stacks: 1,
                        lifetime: None,
                        properties,
                    },
                    None,
                )
                .map_err(|name| format!("duplicate relic modifier {name}"))?;
            opening(
                scene,
                owner,
                EnterBattle::GlobalBuff,
                vec![Effect::AddModifier {
                    id,
                    stacks: number(1.0),
                    target: Target::SelfUnit,
                }],
            );
        }
        if self.counts.get("308") == Some(&2) {
            // 生命的翁瓦克只在首波开战读取一次当时的总速度。
            opening(
                scene,
                owner,
                EnterBattle::CharacterBuff,
                vec![Effect::Conditional {
                    condition: Condition::Compare {
                        left: Expression::Attribute {
                            stat: Attribute::Speed,
                            read: Read::Total,
                        },
                        comparison: Comparison::GreaterEqual,
                        right: number(120.0),
                    },
                    then_effects: vec![Effect::Advance {
                        fraction: 0.40,
                        target: Target::SelfUnit,
                    }],
                    else_effects: vec![],
                }],
            );
        }
        self.cavern_triggers(scene, owner);
        install_passerby(scene, wearer, self.counts)
    }
}

/// 只登记云无留迹的过客（101）的开战效果。整套装配已经调用本函数。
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
