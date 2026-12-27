//! 所有战斗构建共用执行代码。组装入口只在 crate 根选择一次。
use std::{fs, path::Path};

fn check(path: &Path, forbidden: &[&str]) {
    if path.is_dir() {
        for entry in fs::read_dir(path).unwrap() {
            check(&entry.unwrap().path(), forbidden);
        }
    } else if path.extension().is_some_and(|ext| ext == "rs") {
        let source = fs::read_to_string(path).unwrap();
        let compact: String = source.split_whitespace().collect();
        for token in forbidden {
            assert!(
                !compact.contains(token),
                "{} contains {token}",
                path.display()
            );
        }
    }
}

#[test]
fn runtime_and_content_use_the_model_without_importing_each_other() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    for entry in fs::read_dir(src).unwrap() {
        let path = entry.unwrap().path();
        match path.file_stem().unwrap().to_str().unwrap() {
            "lib" | "main" => continue,
            "content" => check(&path, &["engine::", "crate::engine"]),
            _ => check(
                &path,
                &[
                    "feature=\"roster\"",
                    "content::",
                    "crate::content",
                    "CharacterRules",
                    "AhaBuild",
                    "AglaeaBuild",
                ],
            ),
        }
    }
}

#[test]
fn hand_written_light_cones_only_consume_battle_helpers() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/content/light_cones");
    for path in [
        "abundance",
        "destruction",
        "elation",
        "erudition",
        "harmony",
        "hunt",
        "nihility",
        "preservation",
        "remembrance",
    ] {
        let banned = [
            "generated_",
            "codegen",
            "formulas::",
            "::formulas",
            "include!(",
            "usesuper::*",
        ];
        check(&root.join(format!("{path}.rs")), &banned);
        for file in fs::read_dir(root.join(path)).unwrap() {
            let file = file.unwrap().path();
            if file.is_file() && !file.ends_with("generated_effects.rs") {
                check(&file, &banned);
            }
        }
    }
    check(
        &root.join("support.rs"),
        &["generated_", "codegen", "formulas::", "::formulas"],
    );
    check(
        &root.join("shared"),
        &["generated_", "codegen", "formulas::", "::formulas"],
    );
}
