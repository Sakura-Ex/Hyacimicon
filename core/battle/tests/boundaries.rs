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

/// 装配只生成场景。引擎和模型无需访问注册表或内容安装入口。
#[test]
fn assembly_does_not_enter_the_runtime() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    check(&src.join("assembly.rs"), &["engine::", "crate::engine"]);
    for module in ["engine", "model", "mechanics"] {
        for path in [src.join(module), src.join(module).with_extension("rs")] {
            if path.exists() {
                check(&path, &["assembly::", "crate::assembly"]);
            }
        }
    }
}
