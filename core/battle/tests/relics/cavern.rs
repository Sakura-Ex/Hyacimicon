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
