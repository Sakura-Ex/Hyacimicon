use serde::Deserialize;

// 保留原始输入指纹，解析场景前展开动作、触发器及其嵌套效果。
pub(crate) fn migrate_legacy_effects(value: &mut serde_json::Value) -> Result<(), String> {
    use crate::currency_wars::characters::destruction::xueyi;
    use serde_json::Value;

    match value {
        Value::Object(fields)
            if fields.get("type").and_then(Value::as_str) == Some("shackle_coffin") =>
        {
            #[derive(Deserialize)]
            #[serde(deny_unknown_fields)]
            struct Legacy {
                stars: u8,
            }
            fields.remove("type");
            let old: Legacy = serde_json::from_value(value.take()).map_err(|e| e.to_string())?;
            *value = serde_json::to_value(xueyi::shackle_coffin(old.stars)?)
                .map_err(|e| e.to_string())?;
        }
        Value::Object(fields) => {
            for child in fields.values_mut() {
                migrate_legacy_effects(child)?;
            }
        }
        Value::Array(items) => {
            for item in items {
                migrate_legacy_effects(item)?;
            }
        }
        _ => {}
    }
    Ok(())
}

/// 旧回放将角色规则和装队状态直接保存在 mechanics 中。
pub(crate) fn migrate_legacy_characters(
    mechanics: &mut serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    use serde_json::{Map, Value};
    let mut characters = Map::new();
    for key in [
        "aglaea",
        "aventurine_sp",
        "yao_guang",
        "silver_wolf_999",
        "soulglad_applied",
        "lineup_installed",
        "individual_installed",
    ] {
        if let Some(value) = mechanics.remove(key) {
            characters.insert(key.into(), value);
        }
    }
    if !characters.is_empty() {
        if mechanics.contains_key("characters") {
            return Err("conflicting character configurations".into());
        }
        mechanics.insert("characters".into(), Value::Object(characters));
    }
    Ok(())
}
