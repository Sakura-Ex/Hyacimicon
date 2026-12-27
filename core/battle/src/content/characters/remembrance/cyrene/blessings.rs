//! 4.8.0 TurnBasedGameData@1d1c113d0，AvatarServantSkillConfig 1141502、1141513–26，AvatarRankConfig 141503。
//! 1141526 的故事与追忆来源由德谬歌本体维护。
pub(crate) mod castorice;
mod cipher;
pub(crate) use cipher::refresh_cipher;

use super::{apply, has, when};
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

pub(super) const NORMAL: ModifierKey = ModifierKey::new("cyrene.normal");
pub(super) const ROMANCE: ModifierKey = ModifierKey::new("cyrene.romance");
const WEAVING_KEY: ModifierKey = ModifierKey::new("cyrene.weaving");
pub(crate) const WEAVING: &str = WEAVING_KEY.name();
/// 4.8 Avatar_Cyrene_00_Ability，首波入场到白厄收到 AmazingBuff 或昔涟阵亡。
pub(crate) const WAIT: ModifierKey = ModifierKey::new("cyrene.wait_for_blessing");
const RENEWAL: VariableKey = VariableKey::new(8, "phainon.cyrene_renewal");
const SKY: VariableKey = VariableKey::new(1, "cyrene.sky");
const SKY_RATIO: VariableKey = VariableKey::new(2, "cyrene.sky_ratio");
pub(crate) const WEAVE: &str = "cyrene.weave";
const TRIBBIE: ModifierKey = ModifierKey::new("cyrene.tribbie");

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn growth(input: &CharacterBuild) -> f64 {
    let level = input.levels.memosprite_skill + u8::from(input.eidolons >= 3);
    (4. + f64::from(level)) / 5.
}

fn status(
    scene: &mut CharacterSetup<'_>,
    id: impl AsRef<str>,
    properties: Vec<(Property, f64)>,
    turns: Option<u32>,
) -> Result<(), String> {
    scene
        .register_modifier(
            id.as_ref(),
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

fn remove(id: ModifierKey) -> Effect {
    Effect::RemoveModifier {
        id: id.into(),
        target: SelfUnit,
        from_any_source: true,
    }
}
fn set(key: impl Into<crate::variables::ValueKey>, value: f64, target: Target) -> Effect {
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
        && action.id == super::MEMO_SKILL.name()
        && owner_form.is_some_and(|form| {
            form.modifier == super::RIPPLE.name()
                && form.enhanced_basic == super::ENHANCED_BASIC.name()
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

// 每个黄金裔实例有独立的标记，组装时生成并绑定到祝福动作。
fn marker(unit: UnitId) -> String {
    format!("cyrene.heir.{}", unit.index())
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    team: &Team,
) -> Result<(), String> {
    let scale = growth(input);
    let roster = scene.cyrene_heirs(team)?;
    // 1141513、16、18、22、23 需接入对应角色的行动、资源和召唤逻辑。
    for heir in &roster {
        let id = heir.base_id();
        if !matches!(id, 1402 | 1403 | 1406..=1409 | 1413 | 1414 | super::BASE_ID) {
            return Err(format!(
                "Cyrene blessing unavailable for {} (base character {id}): missing recipient mechanics",
                scene.allies()[heir.index()].id
            ));
        }
        scene.prepare_blessing_fire(heir);
    }
    let ciphers = roster.iter().filter(|heir| heir.base_id() == 1406);
    let ciphers: Vec<_> = ciphers
        .map(|heir| scene.allies()[heir.index()].id)
        .collect();
    cipher::install(scene, scale, &ciphers)?;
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
        WEAVING_KEY,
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
        EARTH,
        vec![(Property::DamageBonus, 0.12 * scale)],
        None,
    )?;
    if roster
        .iter()
        .any(|h| is_front_phainon(h.base_id(), scene.line_row(h.index())))
    {
        status(scene, WAIT, vec![], None)?;
    }
    for heir in roster {
        let key = marker(scene.allies()[heir.index()].id);
        status(scene, &key, vec![], None)?;
        let expire = match heir.base_id() {
            1402 => vec![remove(ROMANCE), remove(WEAVING_KEY)],
            1403 => vec![remove(TRIBBIE)],
            1408 if scene.line_row(heir.index()) == Some(BattleRow::Front) => {
                vec![remove(WAIT), set(RENEWAL, 0., SelfUnit)]
            }
            1408 => vec![set(RENEWAL, 0., SelfUnit)],
            1409 => vec![set(SKY, 0., SelfUnit)],
            1414 => vec![
                set(EARTH_ACTIVE, 0., SelfUnit),
                set(DRAGON, 0., SelfUnit),
                set(DRAGON_SHIELD, 0., SelfUnit),
                Effect::RemoveModifier {
                    id: EARTH.into(),
                    target: Target::ParticipantRoster,
                    from_any_source: true,
                },
            ],
            _ => vec![],
        };
        let mark = Effect::AddModifier {
            id: key,
            target: SelfUnit,
            stacks: n(1.),
        };
        scene.add_heir_blessing(heir, mark, expire, scale)?;
    }
    Ok(())
}

pub(crate) fn link_sprites(links: &mut TeamLinkSetup<'_>) -> Result<(), String> {
    if !links.has_modifier(NORMAL.name()) {
        return Ok(());
    }
    crate::content::characters::destruction::phainon::link_blessing(links);
    links.link_memosprites(&[NORMAL.name(), WEAVING], |mut link| {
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
        link.on_sprite(BattleEvent::MemospriteExit, vec![remove(WEAVING_KEY)]);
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
                    set(SKY, 2., ContextTarget),
                    set(SKY_RATIO, 0.36 * scale, ContextTarget),
                ],
            )),
            1414 => {
                effects.push(ally(
                    heir,
                    vec![
                        set(EARTH_ACTIVE, 1., ContextTarget),
                        set(DRAGON, 3., ContextTarget),
                    ],
                ));
                for (j, unit) in scene.participants() {
                    if scene.ally_row(j) == BattleRow::Front {
                        effects.push(ally(
                            unit.id,
                            vec![
                                set(SHIELD_RATIO, 0.4 * scale, ContextTarget),
                                when(has(BOND, ContextTarget), vec![apply(EARTH, ContextTarget)]),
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
        let mut effects = match id {
            1402 => vec![
                apply(ROMANCE, target),
                apply(WEAVING_KEY, target),
                set(WEAVE, 1., target),
            ],
            1403 => vec![apply(TRIBBIE, target)],
            1406 => cipher::grant(target),
            // 后台遐蝶计入黄金裔人数，德谬歌的单体祝福只选择前台。
            1407 if scene.line_row(i) == Some(BattleRow::Front) => castorice::grant(target, scale),
            _ if is_front_phainon(id, scene.line_row(i)) => vec![
                Effect::RemoveModifier {
                    id: WAIT.into(),
                    target,
                    from_any_source: true,
                },
                set(RENEWAL, 1., target),
                Effect::UltimateResource {
                    amount: n(6.),
                    target,
                },
            ],
            1409 => vec![Effect::Energy {
                amount: 12. * scale,
                target,
            }],
            1413 if scene.line_row(i) == Some(BattleRow::Front) => {
                super::super::evernight::blessing(target, scale)
            }
            1414 => vec![
                set(DRAGON_SHIELD, 1., target),
                Effect::AdvanceAxes {
                    scope: AxisScope::Summons,
                    fraction: 1.,
                    target,
                },
            ],
            // 自身的故事由德谬歌维护，后台白厄没有前台的变身资源。
            _ => vec![],
        };
        if matches!(id, 1403 | 1406..=1408 | 1412 | 1413 | 8007 | 8008) {
            effects.push(apply(super::demiurge::FOREVER, target));
        }
        result = vec![Effect::Conditional {
            condition: Condition::HasModifier {
                id: marker(heir),
                target,
            },
            then_effects: effects,
            else_effects: result,
        }];
    }
    result
}
