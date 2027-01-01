use super::*;

#[test]
fn replay_preserves_fractional_growth_and_defaults_older_reports() {
    let mut counters: BattleCounters =
        serde_json::from_str(r#"{"feixiao_merit":31,"cipher_coins":7}"#).unwrap();
    assert_eq!(counters.growth, CharacterGrowth::default());
    let strength = 123.45678901234567;
    counters.growth.set_march_7th_hunt(strength).unwrap();
    for invalid in [-1., f64::NAN, f64::INFINITY] {
        assert!(counters.growth.set_march_7th_hunt(invalid).is_err());
    }
    let json = serde_json::to_string(&counters).unwrap();
    let replayed: BattleCounters = serde_json::from_str(&json).unwrap();
    assert_eq!(replayed, counters);
    assert_eq!(
        replayed.growth.march_7th_hunt().to_bits(),
        strength.to_bits()
    );
}
