use crate::model::*;

pub(crate) fn install(
    scene: &mut Scenario,
    i: usize,
    input: &CharacterBuild,
    reg: &CharacterRegistration,
    _: &mut Team,
) -> Result<(), String> {
    let build = AglaeaBuild {
        eidolons: input.eidolons,
        technique: input.technique,
        break_damage: input.break_damage,
        ..AglaeaBuild::from_levels(input.levels, input.traces)
    };
    let stars = (reg.form != CharacterForm::Base).then_some(input.stars);
    install_build(scene, &input.owner, stars, build, Some(i))
}

pub(crate) fn install_build(
    scene: &mut Scenario,
    owner: &str,
    stars: Option<u8>,
    build: AglaeaBuild,
    prepared: Option<usize>,
) -> Result<(), String> {
    build.validate()?;
    let m = &mut scene.mechanics;
    let i = prepared
        .or_else(|| scene.allies.iter().position(|u| u.id == owner))
        .ok_or("missing Aglaea")?;
    let unit = &scene.allies[i];
    let e = build.eidolons;
    let id = format!("{owner}/garmentmaker");
    if owner.is_empty()
        || m.line_row(i) != Some(BattleRow::Front)
        || unit.max_energy != 350.
        || m.ultimate_resources.contains_key(owner)
        || m.aglaea.contains_key(owner)
        || m.memosprites
            .iter()
            .any(|s| s.owner == owner || s.unit.id == id)
        || m.traditional_summons.iter().any(|s| s.id == id)
        || m.opening_battle_event.as_ref().is_some_and(|s| s.id == id)
        || m.starskiff.as_ref().is_some_and(|s| s.id == id)
        || m.memosprite_inheritance.contains_key(&id)
        || m.element_profiles.contains_key(&id)
        || scene
            .allies
            .iter()
            .chain(scene.waves.iter().flatten())
            .any(|u| u.id == id)
        || !(unit.actions.is_empty() || waiting(&unit.actions))
    {
        return Err(format!("incompatible Aglaea configuration for {owner}"));
    }
    let panel = stars
        .map(|s| crate::currency_wars::characters::remembrance::aglaea::panel(s, e))
        .transpose()?;
    let (actions, skill) = super::actions(build, &id, unit.max_energy);
    let (hp_ratio, flat_hp) = build.sprite_hp();
    let mut stats = unit.stats.clone();
    stats.speed *= 0.35;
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
    let slot = m
        .ally_positions
        .iter()
        .chain(m.memosprites.iter().map(|s| &s.position))
        .filter_map(|p| match p {
            BattlePosition::Line { slot, .. } => Some(*slot),
            _ => None,
        })
        .max()
        .map_or(scene.allies.len().max(8), |n| {
            scene.allies.len().max(n.saturating_add(1))
        });
    if let Some(panel) = panel {
        if m.currency_wars.is_empty() {
            m.currency_wars = (0..scene.allies.len())
                .map(|index| CurrencyWarsPanel {
                    row: m.ally_row(index),
                    ..Default::default()
                })
                .collect();
        }
        let p = m.currency_wars.get_mut(i).ok_or("missing Aglaea panel")?;
        p.front.base = panel.front.base;
        p.row = BattleRow::Front;
        p.eidolons = e;
        p.base_correction = panel.base_correction;
        p.correction_per_eidolon = panel.correction_per_eidolon;
    }
    if prepared.is_none() {
        scene.prepare_element(i, crate::elements::Element::Thunder);
        if stars.is_some() && scene.allies[i].initial_energy == 0. {
            scene.allies[i].initial_energy = 330.;
        }
    }
    let m = &mut scene.mechanics;
    let sprite_profile = m.element_profiles[owner].clone();
    m.element_profiles.insert(id.clone(), sprite_profile);
    m.memosprite_inheritance.insert(id.clone(), rules);
    m.automatic_allies.insert(id.clone());
    m.memosprites.push(Memosprite {
        owner: owner.into(),
        unit: Unit {
            id,
            initial_hp: stats.max_hp,
            stats,
            initial_energy: 0.,
            max_energy: 0.,
            revival: None,
            actions: vec![skill],
        },
        position: BattlePosition::Line {
            row: BattleRow::Front,
            slot,
        },
        dismiss_on_owner_death: true,
        currency_wars: m.currency_wars.get(i).cloned(),
    });
    m.aglaea.insert(owner.into(), (build, stars));
    scene.allies[i].actions = actions;
    Ok(())
}
