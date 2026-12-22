use account_generator::{
    AccountReference, AccountRequest, ChaCha8Rng, ReferenceOverrides, SeedableRng, generate_account,
};
use std::path::PathBuf;

#[test]
fn loads_external_catalog_and_generates_reproducibly() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference");
    let reference =
        AccountReference::from_dir(&root, None, &ReferenceOverrides::default()).unwrap();
    let request = AccountRequest::new("synthetic", 0);
    let first = generate_account(&request, &reference, &mut ChaCha8Rng::seed_from_u64(42)).unwrap();
    let second =
        generate_account(&request, &reference, &mut ChaCha8Rng::seed_from_u64(42)).unwrap();
    assert_eq!(first, second);
    assert_eq!(
        first.account.data_snapshot.as_deref(),
        Some("synthetic-generator")
    );
    assert!(first.account.characters.is_empty());
    let populated = AccountRequest::new("synthetic-populated", 1);
    let first =
        generate_account(&populated, &reference, &mut ChaCha8Rng::seed_from_u64(42)).unwrap();
    let second =
        generate_account(&populated, &reference, &mut ChaCha8Rng::seed_from_u64(42)).unwrap();
    assert_eq!(first, second);
    assert_eq!(first.account.characters[0].character_id, "999991");
    assert_eq!(first.account.light_cones[0].light_cone_id, "299991");
    assert!(
        AccountReference::from_dir(&root.join("missing"), None, &ReferenceOverrides::default())
            .is_err()
    );
}

#[test]
fn supplied_catalog_must_match_the_snapshot_and_character_tree() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference");
    let mut catalog: account_core::reference::TraceCatalog = serde_json::from_str(
        r#"{
        "snapshot_id":"other-traces","characters":[{"character_id":"999991","ability_version":2,
        "skills":{"basic":{"node_id":"999991001","max_level":1,"skill_ids":["999991101"]}},
        "nodes":{},"rank_bonuses":{}}]}"#,
    )
    .unwrap();
    let load = |catalog: &account_core::reference::TraceCatalog| {
        AccountReference::from_dir(&root, Some(catalog), &ReferenceOverrides::default())
    };
    assert!(
        load(&catalog)
            .unwrap_err()
            .to_string()
            .contains("other-traces")
    );
    catalog.snapshot_id = "synthetic-traces".into();
    load(&catalog).unwrap();
    let mut overrides = ReferenceOverrides::default();
    overrides.ability_versions.insert("999991".into(), 3);
    assert!(AccountReference::from_dir(&root, Some(&catalog), &overrides).is_err());
    AccountReference::from_dir(&root, None, &overrides).unwrap();
    catalog.characters[0]
        .skills
        .get_mut("basic")
        .unwrap()
        .max_level = 2;
    assert!(load(&catalog).unwrap_err().to_string().contains("999991"));
}

#[test]
fn skips_incomplete_versions_and_rejects_misclassified_nodes() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference");
    let mut catalog: account_core::reference::TraceCatalog = serde_json::from_str(
        r#"{
        "snapshot_id":"synthetic-traces","characters":[{"character_id":"999991","ability_version":2,
        "skills":{"basic":{"node_id":"999991001","max_level":1,"skill_ids":["999991101"]}},
        "nodes":{},"rank_bonuses":{}},{"character_id":"999991","ability_version":3,
        "skills":{},"nodes":{},"rank_bonuses":{}}]}"#,
    )
    .unwrap();
    let mut overrides = ReferenceOverrides::default();
    let reference = AccountReference::from_dir(&root, Some(&catalog), &overrides).unwrap();
    let generated = generate_account(
        &AccountRequest::new("versions", 1),
        &reference,
        &mut ChaCha8Rng::seed_from_u64(42),
    )
    .unwrap();
    assert_eq!(generated.account.characters[0].ability_version, Some(2));
    overrides.ability_versions.insert("999991".into(), 3);
    assert!(AccountReference::from_dir(&root, Some(&catalog), &overrides).is_err());
    catalog.characters[1]
        .nodes
        .insert("bonus".into(), "999991001".into());
    assert!(AccountReference::from_dir(&root, Some(&catalog), &overrides).is_err());
    catalog.characters[1].ability_version = 2;
    assert!(
        AccountReference::from_dir(&root, Some(&catalog), &ReferenceOverrides::default()).is_err()
    );
}
