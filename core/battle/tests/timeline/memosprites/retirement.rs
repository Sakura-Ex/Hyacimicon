use super::*;

fn dynamic_reduction() -> Scenario {
    let mut s = scene();
    s.mechanics.memosprite_inheritance.insert(
        "sprite".into(),
        vec![inheritance(
            InheritedStat::DamageReduction,
            InheritanceMode::Dynamic,
        )],
    );
    s
}

#[test]
fn dismissed_sprite_keeps_reduction_before_later_owner_buff() {
    let mut s = dynamic_reduction();
    s.allies[0].stats.damage_reduction = 0.2;
    s.mechanics.memosprites[0].unit.stats.damage_reduction = 0.7;
    let guard = stat_bonus(&mut s, "guard", Property::DamageReduction, 0.75);
    s.allies[0].actions[0].effects = vec![
        summon(),
        Effect::DismissMemosprite {
            id: "sprite".into(),
        },
        guard,
    ];
    let r = simulate(&s, 42).unwrap();
    close(state(&r, "owner").damage_reduction, 0.8);
    close(state(&r, "sprite").damage_reduction, 0.8);
}

#[test]
fn lethal_hit_freezes_only_the_retired_instance_after_revival_checks() {
    let mut s = dynamic_reduction();
    s.max_av = 225.;
    let guard = stat_bonus(&mut s, "guard", Property::DamageReduction, 0.2);
    s.allies[0].actions[0].effects = vec![guard, summon()];
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(120., Target::AllEnemies)])];
    // 125 行动值时死亡，200 时主人叠第二层并重召。
    let r = simulate(&s, 42).unwrap();
    assert!(!r.units[2].alive);
    close(r.units[2].damage_reduction, 0.1);
    close(r.units[3].damage_reduction, 0.18);

    s.mechanics.memosprites[0].unit.revival = Some(Revival {
        charges: 1,
        hp_fraction: 0.5,
        av_penalty: 0.,
    });
    let r = simulate(&s, 42).unwrap();
    assert_eq!(r.units.len(), 3);
    assert!(r.units[2].alive);
    close(r.units[2].damage_reduction, 0.18);
}

#[test]
fn invalid_base_reduction_without_modifiers_cannot_turn_hits_into_shields() {
    let mut s = scene();
    s.allies[0].stats.damage_reduction = 1.1;
    let e = &mut s.waves[0][0];
    e.stats.speed = 80.;
    e.actions = vec![action("aoe", vec![damage(40., Target::AllEnemies)])];
    let error = simulate(&s, 42).unwrap_err();
    assert!(error.contains("damage reduction"), "{error}");
}
