use std::{collections::BTreeMap, path::PathBuf};

use account_core::{
    RAW_ACCOUNT_SCHEMA_VERSION, RawAccount,
    import::reliquary::import_reliquary_archive,
    playable::conversion::{ConversionRequest, convert_playable_account},
    reference::{PlayableData, TraceCatalog},
};

fn root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/reference")
}

#[test]
fn loads_an_external_snapshot_and_converts_an_empty_account() {
    let root = root();
    let data = PlayableData::from_dir(&root, &root.join("traces.json")).unwrap();
    assert_eq!(data.manifest.snapshot_id, "synthetic-account");
    assert_eq!(data.traces.snapshot_id, "synthetic-traces");
    let raw = RawAccount {
        schema_version: RAW_ACCOUNT_SCHEMA_VERSION,
        config_id: "synthetic".into(),
        game_version: Some("test".into()),
        data_snapshot: None,
        characters: vec![],
        light_cones: vec![],
        relics: vec![],
    };
    let result = convert_playable_account(
        &raw,
        &data,
        &ConversionRequest {
            config_id: "converted".into(),
            character_aliases: BTreeMap::new(),
        },
    )
    .unwrap();
    assert_eq!(result.characters.len(), 1);
    assert_eq!(result.characters[0].character_id, "synthetic-trial");
    assert_eq!(
        result.characters[0].light_cone.light_cone_id,
        "synthetic-cone"
    );
}

#[test]
fn counts_only_equipped_instances_and_effective_mapped_groups() {
    use account_core::{
        RelicInstance, RelicMainStat, RelicSlot,
        playable::{PlayableRelicGroup, PlayableRelics},
        reference::RelicGroupTemplate,
    };

    let inventory: Vec<_> = [
        (RelicSlot::Head, RelicMainStat::Hp, "101"),
        (RelicSlot::Hands, RelicMainStat::Atk, "101"),
        (RelicSlot::Body, RelicMainStat::CritRate, "101"),
        (RelicSlot::Feet, RelicMainStat::Spd, "102"),
        (RelicSlot::Feet, RelicMainStat::Spd, "101"),
        (RelicSlot::PlanarSphere, RelicMainStat::HpPercent, "308"),
        (RelicSlot::LinkRope, RelicMainStat::AtkPercent, "308"),
    ]
    .into_iter()
    .enumerate()
    .map(|(i, (slot, mainstat, set))| RelicInstance {
        instance_id: i.to_string(),
        set_id: set.into(),
        slot,
        rarity: 5,
        level: 15,
        mainstat,
        substats: BTreeMap::new(),
    })
    .collect();
    assert!(
        inventory
            .iter()
            .all(|relic| relic.mainstat.supports_slot(relic.slot))
    );
    let owned = |ids: &[&str]| PlayableRelicGroup::Owned {
        instance_ids: ids.iter().map(|id| (*id).into()).collect(),
    };
    let equipped = |outer: &[&str], planar| PlayableRelics::Partitioned {
        outer: owned(outer),
        planar,
    };
    let mixed = ["0", "1", "2", "3"];
    let mapped = PlayableRelicGroup::Mapped {
        configuration: RelicGroupTemplate {
            set_id: "308".into(),
            stats: BTreeMap::new(),
        },
    };
    let expected = BTreeMap::from([("101", 3), ("102", 1), ("308", 2)]);
    let selected = equipped(&mixed, mapped);
    assert_eq!(selected.set_counts(&inventory).unwrap(), expected);
    assert_eq!(
        selected.set_counts(&inventory[..3]).unwrap_err().0,
        "遗器 3 不存在"
    );
    assert_eq!(
        equipped(&mixed, owned(&["5"]))
            .set_counts(&inventory)
            .unwrap_err()
            .0,
        "原装遗器应有 2 件"
    );

    let complete = equipped(&mixed, owned(&["6", "5"]));
    assert_eq!(complete.set_counts(&inventory).unwrap(), expected);

    // 回读后的内圈误用外圈的头部，不能把三件过客凑成四件。
    let invalid = equipped(&mixed, owned(&["0", "6"]));
    let reloaded: PlayableRelics =
        serde_json::from_slice(&serde_json::to_vec(&invalid).unwrap()).unwrap();
    assert_eq!(
        reloaded.set_counts(&inventory).unwrap_err().0,
        "遗器 0 部位重复或不属于该圈"
    );
    for (ids, repeated) in [(["0", "1", "2", "0"], "0"), (["0", "1", "3", "4"], "4")] {
        assert_eq!(
            equipped(&ids, owned(&["5", "6"]))
                .set_counts(&inventory)
                .unwrap_err()
                .0,
            format!("遗器 {repeated} 部位重复或不属于该圈")
        );
    }
}

#[test]
fn missing_and_invalid_files_identify_the_failed_path() {
    let root = root();
    let missing = root.join("missing.json");
    assert_eq!(TraceCatalog::from_path(&missing).unwrap_err().path, missing);
    let invalid = root.join("characters.json");
    assert_eq!(TraceCatalog::from_path(&invalid).unwrap_err().path, invalid);
    let missing_root = root.join("missing");
    assert_eq!(
        PlayableData::from_dir(&missing_root, &root.join("traces.json"))
            .unwrap_err()
            .path,
        missing_root.join("manifest.json")
    );
}

#[test]
fn imports_using_the_supplied_catalog_and_rejects_unknown_bindings() {
    let catalog = TraceCatalog::from_path(&root().join("traces.json")).unwrap();
    let source = serde_json::json!({
        "source":"reliquary_archiver", "version":4, "build":"test",
        "characters":[{"id":"999991","level":1,"ascension":0,"eidolon":0,"ability_version":0,
          "skills":{"basic":2},"traces":{"bonus":true}}],
        "light_cones":[], "relics":[]
    });
    let imported = import_reliquary_archive(&source.to_string(), "test", &catalog).unwrap();
    assert_eq!(
        imported.account.characters[0].traces.skill_levels["999991001"],
        2
    );
    assert!(imported.account.characters[0].traces.node_unlocks["999991002"]);
    let mut unknown = source;
    unknown["characters"][0]["id"] = serde_json::json!("999992");
    assert!(import_reliquary_archive(&unknown.to_string(), "test", &catalog).is_err());
}

#[test]
fn rejects_a_valid_but_unrelated_trace_file() {
    let file = root().join("other-traces.json");
    let err = PlayableData::from_dir(&root(), &file).unwrap_err();
    assert_eq!(err.path, file);
    assert!(err.to_string().contains("synthetic-traces"));
    assert!(err.to_string().contains("other-traces"));
}

#[test]
fn legacy_catalog_pairing_is_limited_to_the_original_release() {
    let traces = TraceCatalog {
        snapshot_id: "reliquary-traces-4.7-dfdfe3337bcf".into(),
        characters: vec![],
    };
    traces.validate_snapshot("4.7", None).unwrap();
    assert!(traces.validate_snapshot("4.6", None).is_err());
    assert!(traces.validate_snapshot("4.7", Some("")).is_err());
    assert!(
        traces
            .validate_snapshot("4.7", Some("another-revision"))
            .is_err()
    );
}

#[test]
fn rejects_overflow_in_scaled_bonuses_and_panel_totals() {
    use account_core::playable::attributes::Attribute;
    let root = root();
    let mut data = PlayableData::from_dir(&root, &root.join("traces.json")).unwrap();
    let raw: RawAccount = serde_json::from_value(serde_json::json!({
        "schema_version": RAW_ACCOUNT_SCHEMA_VERSION, "config_id":"overflow",
        "characters":[], "light_cones":[], "relics":[]
    }))
    .unwrap();
    let request = ConversionRequest {
        config_id: "test".into(),
        character_aliases: BTreeMap::new(),
    };
    for (base, bonus) in [(20.0, 1e308), (1e308, 1.0)] {
        data.characters[0].base.attack = base;
        data.trials[0]
            .relics
            .stats
            .insert(Attribute::AttackPercent, bonus);
        let err = convert_playable_account(&raw, &data, &request).unwrap_err();
        assert!(err.0.contains("非有限"), "{}", err.0);
    }
}
