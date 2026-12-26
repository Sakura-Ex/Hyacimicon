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
