use super::*;
use crate::{Position, simulation::s2_fixture, traits::MoonRoute};

#[test]
fn third_slot_tracks_replacement_cover_and_dismissal() {
    let mut run = s2_fixture();
    let faction = run.catalog().s2_trait(100302).unwrap();
    for i in 0..7 {
        let character = run.catalog().character_id(1, i);
        run.add_extra_trait(character, faction);
        crate::tests::place_unit(&mut run, Position::Field(i), character, 1);
    }
    run.enable_spotlights(SpotlightRules::default());
    run.enable_moon_game(MoonRoute::Calling);
    let install = |run: &mut RunState, mode, slot, plane| {
        let character = run.catalog().character_id(1, slot);
        run.install_spotlight(
            mode,
            SpotlightOption::s2(100100).unwrap(),
            MemberTarget::Character(character),
            plane,
        )
        .unwrap();
        run.spotlights.history().last().unwrap().handle
    };
    let one = install(&mut run, SpotlightMode::Boss, 0, 1);
    let moon = install(&mut run, SpotlightMode::Moon, 1, 1);
    let two = install(&mut run, SpotlightMode::Boss, 2, 2);
    run.spotlight_shop_refresh();
    assert_eq!(
        run.spotlights
            .owned()
            .filter(|rec| rec.refresh_stacks == 1)
            .count(),
        3
    );
    assert_eq!(run.spotlights.vacancies(), 0);
    let new = install(&mut run, SpotlightMode::Reselect(moon), 0, 2);
    assert_eq!(run.spotlights.moon().unwrap().handle, new);
    assert!(!run.effects.active(one));
    run.sync_moon_spotlight(false);
    assert!(run.effects.active(one) && run.effects.active(two));
    assert_eq!(run.spotlights.owned().count(), 2);
    run.sync_moon_spotlight(true);
    assert!(!run.effects.active(one));
    assert!(run.effects.active(new));
    let later = install(&mut run, SpotlightMode::Reselect(two), 0, 2);
    for active in [false, true] {
        run.sync_moon_spotlight(active);
        assert!(run.effects.active(later));
        assert!(!run.effects.active(new));
    }
    run.dismiss_spotlights();
    assert_eq!(run.spotlights.vacancies(), 2);
    assert_eq!(run.spotlights.extra_changes(), 2);
    assert_eq!(run.spotlights.owned().count(), 0);
    assert!(run.spotlights.moon().is_none());
}
