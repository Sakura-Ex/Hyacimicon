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
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode},
};

/// 仅在装配阶段读取的友方角色资料。顺序与 [`Scenario::allies`] 一致，不含召唤物。
///
/// 见 [`RelicLoadout::install_with_team`]。命途沿用调用方的类型，无需在引擎中另建一份枚举。
pub struct RelicTeammate<P> {
    /// 常规命途。没有命途的玩法角色填 `None`，不参与同命途匹配。
    pub path: Option<P>,
    /// 当前角色是否属于配置中的开拓同行角色组（`AstralExpress`）。
    pub astral_express: bool,
    /// 账号面板的效果抵抗加成，0.30 表示 30%。包含龙骨二件的常驻部分。
    pub effect_resistance: f64,
}

/// 穿戴者生效的套装和普通战斗面板没有直接字段的账号属性。
///
/// 先将账号的攻击力、防御力、速度、治疗量等最终面板写入参战单位。
/// 使用 [`Self::install`] 或 [`Self::install_with_team`] 一次登记该单位的整份配装。回读场景时直接使用已有规则。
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

fn when(condition: Condition, effect: Effect) -> Effect {
    Effect::Conditional {
        condition,
        then_effects: vec![effect],
        else_effects: vec![],
    }
}

fn on_owner(owner: UnitId, event: BattleEvent, effect: Effect) -> Trigger {
    Trigger {
        subject: Some(owner.into()),
        ..Trigger::new(owner, event, vec![effect])
    }
}

/// 登记穿戴者自身的属性增益。单层效果刷新，多层效果按同一施加者累计。
fn personal_buff(
    scene: &mut Scenario,
    id: String,
    property: Property,
    value: Expression,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
) -> Result<Effect, String> {
    add_buff(
        scene,
        id,
        vec![PropertyChange { property, value }],
        max_stacks,
        lifetime,
        Target::SelfUnit,
    )
}

/// 同一来源独立计层。接收者可以是穿戴者本人，也可以是效果选中的队友。
fn add_buff(
    scene: &mut Scenario,
    id: String,
    properties: Vec<PropertyChange>,
    max_stacks: u32,
    lifetime: Option<Lifetime>,
    target: Target,
) -> Result<Effect, String> {
    let definition = ModifierDefinition {
        stack_mode: if max_stacks == 1 {
            StackMode::ReplaceBySource
        } else {
            StackMode::AddBySource
        },
        max_stacks,
        lifetime,
        properties,
    };
    scene
        .mechanics
        .register_modifier(&id, definition, None)
        .map_err(|name| format!("duplicate relic modifier {name}"))?;
    Ok(Effect::AddModifier {
        id,
        stacks: number(1.0),
        target,
    })
}

/// 忆灵直接收到的效果不能再从主人的面板继承一次。
fn direct_properties(change: PropertyChange) -> Vec<PropertyChange> {
    vec![
        change,
        PropertyChange {
            property: Property::ExcludeFromInheritance,
            value: number(1.0),
        },
    ]
}

/// 穿戴者和自己的忆灵共用一份套装增益。实时转化始终读取穿戴者的面板。
fn share_with_memosprite(
    scene: &mut Scenario,
    owner: UnitId,
    id: String,
    change: PropertyChange,
) -> Result<(), String> {
    use crate::model::{MemospriteStatusLink, StatusLinkDirection, StatusLinkMode};

    let properties = direct_properties(change);
    let buff = add_buff(scene, id.clone(), properties, 1, None, Target::SelfUnit)?;
    let rules = &mut scene.mechanics;
    for sprite in rules.memosprites.iter().filter(|m| m.owner == owner) {
        rules.memosprite_status_links.push(MemospriteStatusLink {
            memosprite: sprite.unit.id,
            modifier: id.clone(),
            direction: StatusLinkDirection::OwnerToSprite,
            mode: StatusLinkMode::Shared,
        });
    }
    opening(scene, owner, EnterBattle::GlobalBuff, vec![buff]);
    Ok(())
}

/// 仅在首波角色增益阶段检查一次当前总属性。
fn opening_if(scene: &mut Scenario, owner: UnitId, stat: Attribute, minimum: f64, effect: Effect) {
    opening(
        scene,
        owner,
        EnterBattle::CharacterBuff,
        vec![when(
            Condition::Compare {
                left: Expression::Attribute {
                    stat,
                    read: Read::Total,
                },
                comparison: Comparison::GreaterEqual,
                right: number(minimum),
            },
            effect,
        )],
    );
}

fn opening(scene: &mut Scenario, owner: UnitId, priority: EnterBattle, effects: Vec<Effect>) {
    scene.mechanics.register_trigger_at(
        priority as i32,
        Trigger::new(owner, BattleEvent::BattleStart, effects),
    );
}

impl RelicLoadout<'_> {
    /// 在阵容确定后，按完整友方阵容下标登记套装，未参战的队员跳过。
    /// 先登记全队的忆灵模板和继承规则。直接加成和从主人处继承的加成只计一份。
    /// 龙骨、出云或坠星二件需要阵容资料，请改用 [`Self::install_with_team`]。
    ///
    /// # 错误
    ///
    /// 下标越界、倍率无效、缺少所需白值、队友资料或装配状态重名时保留原场景，修正输入后可重试。
    pub fn install(&self, scene: &mut Scenario, wearer: usize) -> Result<(), String> {
        self.install_with_team::<()>(scene, wearer, &[])
    }

    /// 和 [`Self::install`] 一样登记整份配装，另按完整阵容顺序读取套装需要的队友资料。
    ///
    /// 只写入穿戴者本人的效果抵抗，战斗中的增减另由状态提供。出云和坠星只匹配其他参战角色，换波和后续召唤不会重新选择队友。
    ///
    /// # 错误
    ///
    /// 传入阵容资料时，逐一提供完整阵容的条目，包括未参战者。条目数不符、抵抗不是有限值或
    /// [`Self::install`] 的其余检查失败时，原场景保持不变，修正后可重试。
    #[cfg_attr(
        feature = "diagnostics",
        doc = r#"
# 示例

单挑场景只有穿戴者本人，不能触发出云的同命途效果。

```
use battle_core::{diagnostics::ScenarioFile, relics::{RelicLoadout, RelicTeammate}};
use std::collections::BTreeMap;

let data = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/examples/duel.json"));
let mut scene = ScenarioFile::from_slice(data)?.battle;
let gear = RelicLoadout {
    counts: &BTreeMap::from([("314", 2)]),
    energy_regeneration_rate: 1.0,
    effect_hit_rate: 0.0,
};
assert!(gear.install(&mut scene, 0).is_err());
let team = [RelicTeammate { path: Some("Rogue"), astral_express: false, effect_resistance: 0.0 }];
let before = scene.mechanics.modifier_definitions.len();
gear.install_with_team(&mut scene, 0, &team)?;
assert_eq!(scene.mechanics.modifier_definitions.len(), before);
# Ok::<(), String>(())
```
"#
    )]
    pub fn install_with_team<P: Eq>(
        &self,
        scene: &mut Scenario,
        wearer: usize,
        team: &[RelicTeammate<P>],
    ) -> Result<(), String> {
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
        let needs_team = ["310", "314", "327"]
            .iter()
            .any(|&id| self.counts.get(id) == Some(&2));
        if (!team.is_empty() || needs_team) && team.len() != scene.allies.len() {
            return Err(format!(
                "relic team length {} does not match roster length {}",
                team.len(),
                scene.allies.len()
            ));
        }
        if let Some(member) = team.get(wearer) {
            let resistance = member.effect_resistance;
            if !resistance.is_finite() {
                return Err(format!("invalid effect resistance for {owner}"));
            }
            if resistance != 0.0 {
                properties.push(PropertyChange {
                    property: Property::EffectRes,
                    value: number(resistance),
                });
            }
        }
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
        // 铁卫二件的减伤由战斗能力提供，和其他减伤按各自承伤比例相乘。
        if matches!(self.counts.get("106"), Some(2..=4)) {
            properties.push(PropertyChange {
                property: Property::DamageReduction,
                value: number(0.08),
            });
        }
        // 净庭教宗的圣骑士四件套只加成持有者提供的护盾。
        if self.counts.get("103") == Some(&4) {
            properties.push(PropertyChange {
                property: Property::Bonus(Attribute::ShieldBonus),
                value: number(0.20),
            });
        }
        // 先核对常驻和内圈状态名称，保证外圈状态一旦登记就不会再被名称冲突打断。
        let passive = (!properties.is_empty()).then(|| format!("relics/{owner}"));
        if let Some(id) = &passive {
            if scene.mechanics.modifier_id_in_use(id) {
                return Err(format!("duplicate relic modifier {id}"));
            }
        }
        let planar = self.planar_buffs(scene, wearer, team)?;
        self.install_cavern_buff(scene, wearer)?;
        if let Some(id) = passive {
            let buff = add_buff(scene, id, properties, 1, None, Target::SelfUnit)?;
            opening(scene, owner, EnterBattle::GlobalBuff, vec![buff]);
        }
        self.planar_triggers(scene, owner, planar)?;
        self.cavern_triggers(scene, owner);
        install_passerby(scene, wearer, self.counts)
    }
}

/// 只登记云无留迹的过客（101）的开战效果。
///
/// 整套装配会调用本函数。完整示例见 [`RelicLoadout`]，两种入口择一使用。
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
pub fn install_passerby(
    scenario: &mut Scenario,
    wearer: usize,
    counts: &BTreeMap<&str, u8>,
) -> Result<(), String> {
    let owner = scenario
        .allies
        .get(wearer)
        .ok_or_else(|| format!("unknown relic wearer at index {wearer}"))?
        .id;
    if counts.get("101") != Some(&4) || !scenario.is_participant(wearer) {
        return Ok(());
    }
    opening(
        scenario,
        owner,
        EnterBattle::CharacterBuff,
        vec![Effect::SkillPoints {
            amount: number(1.0),
        }],
    );
    Ok(())
}
