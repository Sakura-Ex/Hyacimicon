//! 4.7 AvatarServantSkillConfig 1141502、1141513–26，AvatarRankConfig 141503。
//! 1141526 的故事与追忆来源由德谬歌本体维护。
use crate::{
    expression::Expression as Expr,
    mechanics::attributes::Attribute,
    model::*,
    modifiers::{Lifetime, ModifierDefinition, Property, PropertyChange, StackMode, TickUnit},
};
use Target::{ContextTarget, SelfUnit};

const NORMAL: &str = "cyrene.normal";
const ROMANCE: &str = "cyrene.romance";
const WEAVING: &str = "cyrene.weaving";
const TRIBBIE: &str = "cyrene.tribbie";
const EARTH: &str = "cyrene.earth";

fn n(value: f64) -> Expr {
    Expr::Constant { value }
}

fn growth(input: &CharacterBuild) -> f64 {
    let level = input.levels.memosprite_skill + u8::from(input.eidolons >= 3);
    (4. + f64::from(level)) / 5.
}

fn status(
    m: &mut Mechanics,
    id: &str,
    properties: Vec<(Property, f64)>,
    turns: Option<u32>,
) -> Result<(), String> {
    if m.modifier_definitions.contains_key(id) || m.status_rules.contains_key(id) {
        return Err(format!("duplicate Cyrene blessing {id}"));
    }
    m.modifier_definitions.insert(
        id.into(),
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
            burn_ratio: None,
        },
    );
    Ok(())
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
fn ally(i: usize, effects: Vec<Effect>) -> Effect {
    Effect::WithTargets {
        selection: TargetSelection {
            area: TargetArea::Ally(i),
            ..TargetSelection::new(TargetSide::Friendly)
        },
        effects,
    }
}
fn listen(
    m: &mut Mechanics,
    owner: &str,
    event: BattleEvent,
    subject: Option<&str>,
    effects: Vec<Effect>,
) {
    m.triggers.push(Trigger {
        owner: owner.into(),
        event,
        subject: subject.map(str::to_owned),
        action: None,
        effects,
        uses: 0,
        expires_on: None,
        duration: 0,
    });
}

// 角色身份由组装方提供。每个实例独立标记，避免按名字或技能猜测实际目标。
type Ids = std::collections::BTreeMap<String, u32>;
fn heirs<'a>(
    scene: &'a CharacterSetup<'_>,
    ids: &'a Ids,
) -> impl Iterator<Item = (usize, u32)> + 'a {
    scene.participants().filter_map(move |(i, unit)| {
        let id = *ids.get(&unit.id)?;
        matches!(id, 1402..=1410 | 1412..=1415 | 8007 | 8008).then_some((i, id))
    })
}
fn marker(i: usize) -> String {
    format!("cyrene.heir.{i}")
}

pub(super) fn install(
    scene: &mut CharacterSetup<'_>,
    _: usize,
    input: &CharacterBuild,
    ids: &Ids,
) -> Result<(), String> {
    let scale = growth(input);
    let roster: Vec<_> = heirs(scene, ids).collect();
    // 1141513、16–18、20、22–24 需接入对应角色的行动、资源和召唤逻辑。
    for &(i, id) in &roster {
        if !matches!(id, 1402 | 1403 | 1408 | 1409 | 1414 | 1415) {
            return Err(format!(
                "Cyrene blessing unavailable for {} (base character {id}): missing recipient mechanics",
                scene.allies[i].id
            ));
        }
        if id == 1408 && scene.mechanics.ally_row(i) == BattleRow::Front {
            scene.prepare_element(i, crate::elements::Element::Fire);
        }
    }
    let m = &mut *scene.mechanics;
    status(
        m,
        NORMAL,
        vec![(Property::DamageBonus, 0.2 * scale)],
        Some(2),
    )?;
    status(m, ROMANCE, vec![], None)?;
    status(
        m,
        WEAVING,
        vec![
            (Property::DamageBonus, 0.36 * scale),
            (Property::Bonus(Attribute::DefenseIgnore), 0.18 * scale),
        ],
        None,
    )?;
    status(
        m,
        TRIBBIE,
        vec![(Property::Bonus(Attribute::DefenseIgnore), 0.06 * scale)],
        None,
    )?;
    status(m, EARTH, vec![(Property::DamageBonus, 0.12 * scale)], None)?;
    for (i, id) in roster {
        let key = marker(i);
        let owner = &scene.allies[i].id;
        status(m, &key, vec![], None)?;
        listen(
            m,
            owner,
            BattleEvent::BattleStart,
            None,
            vec![apply(&key, SelfUnit)],
        );
        let expire = match id {
            1402 => vec![remove(ROMANCE), remove(WEAVING)],
            1403 => vec![remove(TRIBBIE)],
            1408 => vec![set("phainon.cyrene_renewal", 0., SelfUnit)],
            1409 => vec![set("cyrene.sky", 0., SelfUnit)],
            1414 => vec![
                set("cyrene.earth_active", 0., SelfUnit),
                set("cyrene.dragon", 0., SelfUnit),
                set("cyrene.dragon_shield", 0., SelfUnit),
                Effect::RemoveModifier {
                    id: EARTH.into(),
                    target: Target::AllAllies,
                    from_any_source: true,
                },
            ],
            _ => vec![],
        };
        if !expire.is_empty() {
            listen(m, owner, BattleEvent::Death, Some(&input.owner), expire);
        }
        if id == 1408 && m.ally_row(i) == BattleRow::Front {
            crate::characters::destruction::phainon::blessing(m, owner, scale)?;
        }
    }
    Ok(())
}

pub(crate) fn link_sprites(scene: &mut CharacterSetup<'_>) {
    let m = &mut *scene.mechanics;
    if !m.modifier_definitions.contains_key(NORMAL) {
        return;
    }
    crate::characters::destruction::phainon::link_blessing(m);
    let sprites: Vec<_> = m
        .memosprites
        .iter()
        .map(|s| (s.owner.clone(), s.unit.id.clone()))
        .collect();
    for (owner, sprite) in sprites {
        for modifier in [NORMAL, WEAVING] {
            m.memosprite_status_links.push(MemospriteStatusLink {
                memosprite: sprite.clone(),
                modifier: modifier.into(),
                direction: StatusLinkDirection::OwnerToSprite,
                mode: StatusLinkMode::Shared,
            });
        }
        if sprite == format!("{owner}/garmentmaker") {
            for source in [&owner, &sprite] {
                listen(
                    m,
                    &owner,
                    BattleEvent::AttackCompleted,
                    Some(source),
                    vec![when(
                        has(ROMANCE, SelfUnit),
                        vec![
                            remove(ROMANCE),
                            Effect::Energy {
                                amount: 70.,
                                target: SelfUnit,
                            },
                        ],
                    )],
                );
            }
            listen(
                m,
                &owner,
                BattleEvent::MemospriteExit,
                Some(&sprite),
                vec![remove(WEAVING)],
            );
        }
    }
}

pub(super) fn on_cast(
    scene: &CharacterSetup<'_>,
    input: &CharacterBuild,
    ids: &Ids,
) -> Vec<Effect> {
    let scale = growth(input);
    let mut effects = vec![];
    for (i, id) in heirs(scene, ids) {
        match id {
            1409 => effects.push(ally(
                i,
                vec![
                    set("cyrene.sky", 2., ContextTarget),
                    set("cyrene.sky_ratio", 0.36 * scale, ContextTarget),
                ],
            )),
            1414 => {
                effects.push(ally(
                    i,
                    vec![
                        set("cyrene.earth_active", 1., ContextTarget),
                        set("cyrene.dragon", 3., ContextTarget),
                    ],
                ));
                for (j, _) in scene.participants() {
                    if scene.mechanics.ally_row(j) == BattleRow::Front {
                        effects.push(ally(
                            j,
                            vec![
                                set("cyrene.shield_ratio", 0.4 * scale, ContextTarget),
                                when(
                                    has("twin_dragons.comrade", ContextTarget),
                                    vec![apply(EARTH, ContextTarget)],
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
    for (i, id) in heirs(scene, ids) {
        let effects = match id {
            1402 => vec![
                apply(ROMANCE, target),
                apply(WEAVING, target),
                set("cyrene.weave", 1., target),
            ],
            1403 => vec![apply(TRIBBIE, target)],
            1408 if scene.mechanics.ally_row(i) == BattleRow::Front => vec![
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
                set("cyrene.dragon_shield", 1., target),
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
