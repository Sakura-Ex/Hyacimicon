//! 通过公开组装接口检查编号、技能复用和两种形态的资源隔离。
use crate::{common::*, support::feixiao::*};
use battle_core::{content::*, engine::simulate, model::*};
use BattleRow::Front;

#[test]
fn registration_resolves_exact_ids_and_consistent_families() {
    let mut ids = std::collections::BTreeSet::new();
    for entry in CHARACTER_REGISTRY {
        assert!(ids.insert(entry.id), "duplicate form {}", entry.id);
        assert!(std::ptr::eq(
            character_registration(entry.id).unwrap(),
            entry
        ));
        assert!(character_forms(entry.base_id).any(|form| std::ptr::eq(form, entry)));
        assert_eq!(entry.form == CharacterForm::Base, entry.id == entry.base_id);
        if let Some(base) = character_registration(entry.base_id) {
            assert_eq!(base.form, CharacterForm::Base);
            assert_eq!(base.path, entry.path);
        }
    }
    for base in [6042, 1414] {
        assert!(character_registration(base).is_none());
        assert!(character_forms(base).any(|entry| entry.form == CharacterForm::Back));
    }
}

#[test]
fn base_feixiao_ignores_currency_wars_merit() {
    let mut s = install(raw(Front, 2), build(BASE, 6.), 120);
    s.max_actions = 1;
    assert!(s.mechanics.currency_wars.is_empty());
    let r = simulate(&s, 42).unwrap();
    close(charge(&r), 0.);
    assert!(!state(&r, FEIXIAO)
        .dynamic_values
        .contains_key(&"feixiao/merit".into()));
    close(state(&r, SECOND_ENEMY).hp, s.waves[0][1].initial_hp);
}

#[cfg(feature = "diagnostics")]
#[test]
fn both_feixiao_forms_share_unmodified_actions_exactly_once() {
    for rank in 0..=6 {
        let form = |id| {
            let mut b = build(id, 6.);
            b.eidolons = rank;
            install(raw(Front, 2), b, 120)
        };
        let base = form(BASE);
        let war = form(122002);
        // 刀、斧两种终结技子动作也使用 FollowUp 分类，按动作 ID 区分天赋追击。
        for (id, kind) in [
            ("feixiao/basic", ActionKind::Basic),
            ("feixiao/skill", ActionKind::Skill),
            ("feixiao/follow_up", ActionKind::FollowUp),
        ] {
            let one = |s: &Scenario| {
                let mut actions = s.allies[0].actions.iter().filter(|a| a.id == id);
                let action = actions.next().unwrap();
                assert_eq!(action.kind, kind);
                assert!(actions.next().is_none());
                serde_json::to_value(action).unwrap()
            };
            assert_eq!(one(&base), one(&war), "{rank}, {kind:?}");
        }
    }
}
