//! 4.7 AvatarServantSkillConfig 1141502、1141513–26，AvatarRankConfig 141503。
//! 1141526 的故事与追忆来源由德谬歌本体维护。
pub(crate) mod castorice;
mod cipher;
pub(crate) use cipher::refresh_cipher;

use crate::{
    content::characters::preservation::permansor_terrae::{
        BOND, DRAGON, DRAGON_SHIELD, EARTH, EARTH_ACTIVE, SHIELD_RATIO,
    },
    content::prelude::*,
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, SelfUnit};

const NORMAL: &str = "cyrene.normal";
const ROMANCE: &str = "cyrene.romance";
pub(crate) const WEAVING: &str = "cyrene.weaving";
pub(crate) const WEAVE: &str = "cyrene.weave";
const TRIBBIE: &str = "cyrene.tribbie";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn growth(input: &CharacterBuild) -> f64 {
    let level = input.levels.memosprite_skill + u8::from(input.eidolons >= 3);
    (4. + f64::from(level)) / 5.
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    properties: Vec<(Property, f64)>,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id,
            ModifierDefinition {
                stack_mode: StackMode::ReplaceGlobal,
                max_stacks: 1,
                lifetime: turns.map(|ticks| Lifetime {
                    event: BattleEvent::TurnEnd,
                    unit: TickUnit::Owner,
                    ticks,
                }),
                properties: properties
                    .into_iter()
                    .map(|(property, value)| PropertyChange {
                        property,
                        value: n(value),
                    })
                    .collect(),
            },
            None,
        )
        .map_err(|id| format!("duplicate Cyrene blessing {id}"))
}

fn apply(id: &str, target: Target) -> Effect {
    Effect::AddModifier {
        id: id.into(),
        target,
        stacks: n(1.),
    }
}
fn remove(id: &str) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: true,
    }
}
fn has(id: &str, target: Target) -> Condition {
    Condition::HasModifier {
        id: id.into(),
        target,
    }
}
fn when(condition: Condition, then_effects: Vec<Effect>) -> Effect {
    Effect::Conditional {
        condition,
        then_effects,
        else_effects: vec![],
    }
}
fn set(key: &str, value: f64, target: Target) -> Effect {
    Effect::SetDynamicValue {
        key: key.into(),
        value: n(value),
        target,
    }
}
fn ally(id: UnitId, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Ally(id),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}

pub(crate) fn is_heir(id: u32) -> bool {
    matches!(id, 1402..=1410 | 1412..=1415 | 8007 | 8008)
}

pub(crate) fn is_front_phainon(id: u32, row: Option<BattleRow>) -> bool {
    id == 1408 && row == Some(BattleRow::Front)
}

pub(crate) fn grants_weaving(action: &Action, owner_form: Option<&UltimateForm>) -> bool {
    action.kind == ActionKind::Skill
        && action.id == super::MEMO_SKILL
        && owner_form.is_some_and(|form| {
            form.modifier == super::RIPPLE && form.enhanced_basic == super::ENHANCED_BASIC
        })
}

// 角色身份由组装方提供。每个实例独立标记，避免按名字或技能猜测实际目标。
type Ids = std::collections::BTreeMap<UnitId, u32>;
fn heirs<'a>(
    scene: &'a CharacterSetup<'_>,
    ids: &'a Ids,
) -> impl Iterator<Item = (UnitId, u32)> + 'a {
    scene.participants().filter_map(move |(_, unit)| {
        let id = *ids.get(&unit.id)?;
        is_heir(id).then_some((unit.id, id))
    })
}

/// 标记名按留场阵容位置区分，施加和检查都沿用同一位置。监听归属由组装层按实例绑定。
fn marker(index: usize) -> String {
    format!("cyrene.heir.{index}")
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let scale = growth(input);
    let roster = scene.cyrene_heirs(team)?;
    // 1141513、16、18、22–24 需接入对应角色的行动、资源和召唤逻辑。
    for heir in &roster {
        let id = heir.base_id();
        if !matches!(id, 1402 | 1403 | 1406..=1409 | 1414 | super::BASE_ID) {
            return Err(format!(
                "Cyrene blessing unavailable for {} (base character {id}): missing recipient mechanics",
                scene.allies()[heir.index()].id
            ));
        }
        scene.prepare_blessing_fire(heir);
    }
    let ciphers = roster.iter().filter(|heir| heir.base_id() == 1406);
    cipher::install(scene, scale, ciphers.map(|heir| heir.index()))?;
    if roster.iter().any(|heir| {
        heir.base_id() == 1407 && scene.line_row(heir.index()) == Some(BattleRow::Front)
    }) {
        castorice::install(scene)?;
    }
    status(
        scene,
        NORMAL,
        vec![(Property::DamageBonus, 0.2 * scale)],
        Some(2),
    )?;
    status(scene, ROMANCE, vec![], None)?;
    status(
        scene,
        WEAVING,
        vec![
            (Property::DamageBonus, 0.36 * scale),
            (Property::Bonus(Attribute::DefenseIgnore), 0.18 * scale),
        ],
        None,
    )?;
    status(
        scene,
        TRIBBIE,
        vec![(Property::Bonus(Attribute::DefenseIgnore), 0.06 * scale)],
        None,
    )?;
    status(
        scene,
        EARTH.name(),
        vec![(Property::DamageBonus, 0.12 * scale)],
        None,
    )?;
    for heir in roster {
        let key = marker(heir.index());
        status(scene, &key, vec![], None)?;
        let expire = match heir.base_id() {
            1402 => vec![remove(ROMANCE), remove(WEAVING)],
            1403 => vec![remove(TRIBBIE)],
            1408 => vec![set("phainon.cyrene_renewal", 0., SelfUnit)],
            1409 => vec![set("cyrene.sky", 0., SelfUnit)],
            1414 => vec![
                set(EARTH_ACTIVE.name(), 0., SelfUnit),
                set(DRAGON.name(), 0., SelfUnit),
                set(DRAGON_SHIELD.name(), 0., SelfUnit),
                Effect::RemoveModifier {
                    id: EARTH.into(),
                    target: Target::ParticipantRoster,
                    from_any_source: true,
                },
            ],
            _ => vec![],
        };
        scene.add_heir_blessing(heir, apply(&key, SelfUnit), expire, scale)?;
    }
    Ok(())
}

pub(crate) fn link_sprites(links: &mut TeamLinkSetup<'_>) -> Result<(), String> {
    if !links.has_modifier(NORMAL) {
        return Ok(());
    }
    crate::content::characters::destruction::phainon::link_blessing(links);
    links.link_memosprites(&[NORMAL, WEAVING], |mut link| {
        if !link.is_weaver() {
            return Ok(());
        }
        let restore = vec![when(
            has(ROMANCE, SelfUnit),
            vec![
                remove(ROMANCE),
                Effect::Energy {
                    amount: 70.,
                    target: SelfUnit,
                },
            ],
        )];
        link.on_owner(BattleEvent::AttackCompleted, restore.clone());
        link.on_sprite(BattleEvent::AttackCompleted, restore);
        link.on_sprite(BattleEvent::MemospriteExit, vec![remove(WEAVING)]);
        Ok(())
    })
}

pub(super) fn on_cast(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    ids: &Ids,
) -> Vec<Effect> {
    let scale = growth(input);
    let mut effects = vec![];
    for (heir, id) in heirs(scene, ids) {
        match id {
            1409 => effects.push(ally(
                heir,
                vec![
                    set("cyrene.sky", 2., ContextTarget),
                    set("cyrene.sky_ratio", 0.36 * scale, ContextTarget),
                ],
            )),
            1414 => {
                effects.push(ally(
                    heir,
                    vec![
                        set(EARTH_ACTIVE.name(), 1., ContextTarget),
                        set(DRAGON.name(), 3., ContextTarget),
                    ],
                ));
                for (j, unit) in scene.participants() {
                    if scene.ally_row(j) == BattleRow::Front {
                        effects.push(ally(
                            unit.id,
                            vec![
                                set(SHIELD_RATIO, 0.4 * scale, ContextTarget),
                                when(
                                    has(BOND.name(), ContextTarget),
                                    vec![apply(EARTH.name(), ContextTarget)],
                                ),
                            ],
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    effects
}

pub(super) fn grant(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    target: Target,
    ids: &Ids,
) -> Vec<Effect> {
    let scale = growth(input);
    let mut result = vec![apply(NORMAL, target)];
    for (heir, id) in heirs(scene, ids) {
        let i = heir.index();
        let effects = match id {
            1402 => vec![
                apply(ROMANCE, target),
                apply(WEAVING, target),
                set(WEAVE, 1., target),
            ],
            1403 => vec![apply(TRIBBIE, target)],
            1406 => cipher::grant(target),
            // 后台遐蝶计入黄金裔人数，德谬歌的单体祝福只选择前台。
            1407 if scene.line_row(i) == Some(BattleRow::Front) => castorice::grant(target, scale),
            _ if is_front_phainon(id, scene.line_row(i)) => vec![
                set("phainon.cyrene_renewal", 1., target),
                Effect::UltimateResource {
                    amount: n(6.),
                    target,
                },
            ],
            1409 => vec![Effect::Energy {
                amount: 12. * scale,
                target,
            }],
            1414 => vec![
                set(DRAGON_SHIELD.name(), 1., target),
                Effect::AdvanceAxes {
                    scope: AxisScope::Summons,
                    fraction: 1.,
                    target,
                },
            ],
            // 自身的故事由德谬歌维护，后台白厄没有前台的变身资源。
            _ => vec![],
        };
        result = vec![Effect::Conditional {
            condition: has(&marker(i), target),
            then_effects: effects,
            else_effects: result,
        }];
    }
    result
}
