use crate::model::*;

pub(crate) fn install(
    scene: &mut CharacterSetup<'_>,
    input: &CharacterBuild,
    _: &CharacterRegistration,
    _: &Team,
) -> Result<(), String> {
    install_build(scene, build(input), true)
}

pub(crate) fn build(input: &CharacterBuild) -> AglaeaBuild {
    AglaeaBuild {
        eidolons: input.eidolons,
        technique: input.technique,
        break_damage: input.break_damage,
        ..AglaeaBuild::from_levels(input.levels, input.traces)
    }
}

pub(crate) fn install_build(
    scene: &mut CharacterSetup<'_>,
    build: AglaeaBuild,
    prepared: bool,
) -> Result<(), String> {
    let id = prepare(scene, build, prepared)?;
    install_pair(scene, &id, build, None)
}

pub(crate) fn prepare(
    scene: &mut CharacterSetup<'_>,
    build: AglaeaBuild,
    prepared: bool,
) -> Result<String, String> {
    build.validate()?;
    let unit = scene.unit();
    let owner = scene.owner();
    let id = super::Aglaea::sprite_id(owner);
    if scene.line_row(scene.index()) != Some(BattleRow::Front)
        || unit.max_energy != 350.
        || scene.has_ultimate_resource()
        || scene.memosprite_conflict(&id)
        || !(unit.actions.is_empty() || waiting(&unit.actions))
    {
        return Err(format!("incompatible Aglaea configuration for {owner}"));
    }
    if !prepared {
        scene.prepare_element(crate::elements::Element::Thunder);
    }
    Ok(id)
}

const SPEED_RATIO: f64 = 0.35;

pub(crate) fn install_pair(
    scene: &mut CharacterSetup<'_>,
    id: &str,
    build: AglaeaBuild,
    stars: Option<u8>,
) -> Result<(), String> {
    let unit = scene.unit();
    let (actions, skill) = super::actions(build, id, unit.max_energy);
    let (hp_ratio, flat_hp) = build.sprite_hp();
    // 继承入场面板和白值。战斗内的加速由衣匠按自身白值结算。
    let mut stats = unit.stats.clone();
    stats.speed *= SPEED_RATIO;
    stats.taunt = 125.;
    stats.max_hp = flat_hp;
    stats.attack = 0.;
    stats.defense = 0.;
    stats.crit_rate = 0.;
    stats.crit_damage = 0.;
    stats.damage_bonus = 0.;
    stats.defense_ignore = 0.;
    stats.resistance_penetration = 0.;
    let mut rules: Vec<_> = [
        InheritedStat::Attack,
        InheritedStat::Defense,
        InheritedStat::CritRate,
        InheritedStat::CritDamage,
        InheritedStat::DamageBonus,
        InheritedStat::DefenseIgnore,
        InheritedStat::ResistancePenetration,
        InheritedStat::BreakEffect,
    ]
    .into_iter()
    .map(|stat| MemospriteInheritance {
        stat,
        mode: InheritanceMode::Dynamic,
        ratio: 1.,
    })
    .collect();
    rules.push(MemospriteInheritance {
        stat: InheritedStat::MaxHp,
        mode: InheritanceMode::Dynamic,
        ratio: hp_ratio,
    });
    let position = BattlePosition::Line {
        row: BattleRow::Front,
        slot: scene.next_memosprite_slot(),
    };
    let mut sprite =
        scene.register_memosprite("garmentmaker", stats, vec![skill], position, rules, vec![])?;
    sprite.inherit_base_speed(SPEED_RATIO);
    sprite.set_automatic();
    for (priority, effect) in opening(build, id) {
        scene.add_opening(priority, vec![effect]);
    }
    scene.register_link(LinkBuild::Weaver(build, stars))?;
    scene.set_actions(actions);
    Ok(())
}

/// 秘技初始化时先召唤衣匠，使其能接收开场护盾。补能和攻击分别在各自档位结算。
fn opening(build: AglaeaBuild, id: &str) -> impl Iterator<Item = (priority::EnterBattle, Effect)> {
    use priority::EnterBattle::{CharacterBuff, CharacterDamage, CreateMemosprite};
    [
        build
            .technique
            .then(|| (CreateMemosprite, Effect::SummonMemosprite { id: id.into() })),
        build.point_b3.then_some((
            CharacterBuff,
            Effect::Linked {
                event: LinkSignal::OpeningEnergy,
            },
        )),
        build.technique.then_some((
            CharacterDamage,
            Effect::Linked {
                event: LinkSignal::Technique,
            },
        )),
    ]
    .into_iter()
    .flatten()
}
