//! 遗器四件套与穿戴者、队友、目标的实际结算。
use super::*;

#[test]
fn knight_boosts_the_shield_created_by_the_wearer() {
    for (outer, defense_scale, shield) in [("synthetic-outer", 1., 100.), ("103", 1.15, 120.)] {
        let mut s = dressed(outer, "synthetic-inner", 120.);
        close(
            s.allies[0].stats.defense,
            s.mechanics.base_defense[&UnitId(0)] * defense_scale,
        );
        s.allies[0].actions[0].effects = vec![Effect::Shield {
            scale: Scale::Attack,
            ratio: 0.,
            flat: 100.,
            max_total: 500.,
            duration_turns: 2,
            target: Target::SelfUnit,
        }];
        close(state(&settle(&s), UnitId(0)).shield, shield);
    }
}

fn ready_ultimate(actor: &mut Unit) {
    let mut ult = action("ultimate", crate::common::idle().effects);
    ult.kind = ActionKind::Ultimate;
    ult.energy_cost = actor.max_energy;
    actor.initial_energy = actor.max_energy;
    actor.actions.push(ult);
}

#[test]
fn eagle_advances_only_the_wearer_after_their_ultimate() {
    for (wearer_casts, av) in [(true, 75.), (false, 100.)] {
        let mut s = dressed("110", "synthetic-inner", 100.);
        s.allies[0].actions[0].effects = vec![elemental_hit(Element::Wind, 0., 100.)];
        s.allies.push(unit(UnitId(1), 80.));
        crate::common::number_enemies(&mut s);
        neutral_target(&mut s);
        ready_ultimate(&mut s.allies[usize::from(!wearer_casts)]);
        s.max_actions = 2;
        let result = settle(&s);
        close(result.elapsed_av, av);
        close(state(&result, UnitId(2)).hp, 890.);
    }
}

#[test]
fn thief_adds_both_static_tiers_and_regenerates_on_break_only() {
    for (remaining, energy, damage) in [(10., 3.15, 264.), (20., 0., 0.)] {
        let mut s = fire_break("111", "308", 150.);
        s.mechanics.toughness.insert(UnitId(1), remaining);
        let result = settle(&s);
        close(state(&result, UnitId(0)).energy, energy);
        close(1000. - state(&result, UnitId(1)).hp, damage);
    }
}

#[test]
fn thief_gives_no_energy_for_a_teammates_break() {
    let mut s = dressed("111", "synthetic-inner", 100.);
    let mut ally = unit(UnitId(1), 160.);
    ally.actions[0].effects = vec![fire_hit(0.)];
    s.allies.push(ally);
    crate::common::number_enemies(&mut s);
    fire_target(&mut s);
    let result = settle(&s);
    close(state(&result, UnitId(0)).energy, 0.);
    close(state(&result, UnitId(2)).hp, 800.);
}
