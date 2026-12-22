use currency_wars_rules::{
    DamagePercent, PHAINON_ROLE, SvarogBuild, phainon_flame_value, requires_back_row,
    silver_wolf_console_star,
};

#[test]
fn console_choices_keep_unlock_boundaries_and_gaps() {
    for (start, end, star) in [
        (353301, 353304, 1),
        (353401, 353408, 2),
        (353501, 353508, 3),
    ] {
        for id in start..=end {
            assert_eq!(silver_wolf_console_star(id), Some(star));
        }
        assert_eq!(silver_wolf_console_star(start - 1), None);
        assert_eq!(silver_wolf_console_star(end + 1), None);
    }
    assert_eq!(silver_wolf_console_star(353601), Some(3));
    assert_eq!(silver_wolf_console_star(353602), None);
}

#[test]
fn flames_use_exact_high_star_values_and_reject_missing_entries() {
    assert_eq!(phainon_flame_value(PHAINON_ROLE, 0), None);
    assert_eq!(phainon_flame_value(PHAINON_ROLE, 3), Some(3355));
    assert_eq!(phainon_flame_value(PHAINON_ROLE, 4), Some(6330));
    assert_eq!(phainon_flame_value(PHAINON_ROLE, 5), None);
    assert_eq!(phainon_flame_value(140302, 3), Some(260));
    assert_eq!(phainon_flame_value(140302, 4), None);
    assert_eq!(phainon_flame_value(0, 1), None);
}

#[test]
fn only_mandatory_back_row_roles_restrict_placement() {
    assert!(requires_back_row(604202));
    assert!(requires_back_row(141402));
    assert!(!requires_back_row(PHAINON_ROLE));
    assert!(!requires_back_row(0));
}

#[test]
fn svarog_allows_repeated_readiness_and_checks_remaining_choices() {
    for enhancements in [
        vec![4001, 4001],
        vec![1003],
        vec![1001, 1003],
        vec![1001, 1002, 1003],
        vec![3001, 3005],
    ] {
        let build = SvarogBuild { enhancements };
        assert_eq!(build.validate(), Ok(()));
        assert!(build.has(build.enhancements[0]));
        assert!(!build.has(5002));
    }
    let duplicate = SvarogBuild {
        enhancements: vec![1001, 1001],
    };
    assert_eq!(
        duplicate.validate(),
        Err("duplicate Svarog enhancement 1001".into())
    );
    let unknown = SvarogBuild {
        enhancements: vec![4002],
    };
    assert_eq!(
        unknown.validate(),
        Err("unknown Svarog enhancement 4002".into())
    );
}

#[test]
fn flame_curves_preserve_each_tier() {
    for (role, values) in [
        (140202, [8, 26, 3355, 6330]),
        (100502, [6, 20, 1000, 5000]),
        (100402, [2, 6, 14, 36]),
    ] {
        for (star, value) in (1..=4).zip(values) {
            assert_eq!(phainon_flame_value(role, star), Some(value));
        }
    }
}

#[test]
fn damage_defaults_to_neutral_percentages() {
    assert_eq!(
        DamagePercent::default(),
        DamagePercent {
            dealt: 100,
            taken: 100
        }
    );
}

#[cfg(feature = "diagnostics")]
#[test]
fn diagnostics_accept_legacy_traits_and_check_damage_fields() -> Result<(), serde_json::Error> {
    use currency_wars_rules::LineupTrait;
    let mut progress: LineupTrait = serde_json::from_str(r#"{"members":3,"active_threshold":2}"#)?;
    assert_eq!(
        progress,
        LineupTrait {
            id: None,
            members: 3,
            active_threshold: 2
        }
    );
    progress.id = Some(42);
    assert_eq!(
        serde_json::from_value::<LineupTrait>(serde_json::to_value(progress)?)?,
        progress
    );
    let damage = DamagePercent {
        dealt: 130,
        taken: 80,
    };
    assert_eq!(
        serde_json::to_value(damage)?,
        serde_json::json!({"dealt":130, "taken":80})
    );
    assert_eq!(
        serde_json::from_str::<DamagePercent>(r#"{"dealt":130,"taken":80}"#)?,
        damage
    );
    let result = serde_json::from_str::<DamagePercent>(r#"{"dealt":130,"taken":80,"extra":1}"#);
    assert!(matches!(result, Err(error) if error.to_string().contains("unknown field `extra`")));
    Ok(())
}
