use crate::common::{close, state, unit};
use battle_core::{engine::simulate, model::*};

// 同一队伍带有相同的动态变量，只有货币战争能消费连击率并插入额外回合。
#[test]
fn combo_rate_is_inert_outside_currency_wars() {
    for wars in [false, true] {
        let mut s = super::quantum_scene(vec![(unit(UnitId(0), 100.), BattleRow::Front)], 1);
        if !wars {
            s.mechanics.currency_wars.clear();
        }
        s.max_actions = 3;
        s.max_av = 101.;
        s.mechanics
            .dynamic_values
            .entry(UnitId(0))
            .or_default()
            .insert(CURRENCY_WARS_COMBO_RATE.into(), 1.);
        let r = simulate(&s, 42).unwrap();
        assert_eq!(r.actions, if wars { 2 } else { 1 });
        close(
            state(&r, UnitId(0)).dynamic_values[&CURRENCY_WARS_COMBO_RATE.into()],
            if wars { 0. } else { 1. },
        );
    }
}
