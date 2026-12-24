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
    if let Some(Value::Object(rules)) = mechanics.get_mut("characters") {
        migrate_performers(rules)?;
    }
    Ok(())
}

impl crate::model::Mechanics {
    /// 旧场景由引擎在开场前调用组合技能。读取时只补缺少的监听，保留新版场景的显式次序。
    pub(crate) fn restore_companion_openings(&mut self) {
        use crate::{
            characters::remembrance::aglaea::{assembly::opening, Aglaea},
            model::{BattleEvent, Effect, Trigger},
        };
        let mut missing = Vec::new();
        for (owner, &(build, _)) in &self.characters.aglaea {
            for (at, effect) in opening(build, &Aglaea::sprite_id(owner)) {
                if !self.triggers_by_priority().any(|t| {
                    t.owner == *owner
                        && t.event == BattleEvent::BattleStart
                        && t.effects.iter().any(|e| match (e, &effect) {
                            (
                                Effect::SummonMemosprite { id },
                                Effect::SummonMemosprite { id: expected },
                            ) => id == expected,
                            _ => std::mem::discriminant(e) == std::mem::discriminant(&effect),
                        })
                }) {
                    missing.push((
                        at,
                        Trigger::new(owner, BattleEvent::BattleStart, vec![effect]),
                    ));
                }
            }
        }
        for (at, trigger) in missing {
            self.register_trigger_at(at as i32, trigger);
        }
    }

    /// 已组装的旧场景绕过角色安装。按主人补齐缺省的速度白值，保留独立配置。
    pub(crate) fn restore_memosprite_speeds(&mut self) {
        use crate::characters::remembrance::aglaea::{assembly::SPEED_RATIO, Aglaea};
        for sprite in &self.memosprites {
            if self.characters.aglaea.contains_key(&sprite.owner)
                && sprite.unit.id == Aglaea::sprite_id(&sprite.owner)
            {
                sprite.inherit_base_speed(&mut self.base_speed, SPEED_RATIO);
            }
        }
    }
}

/// 旧版用一个开关选择整套玩法。只在读取入口把它展开成角色各自的监听条件。
fn migrate_performers(
    rules: &mut serde_json::Map<String, serde_json::Value>,
) -> Result<(), String> {
    use crate::{characters::elation as base, currency_wars::characters::elation as variants};
    use serde_json::{Map, Value};

    fn flag(kit: &mut Map<String, Value>, key: &str) -> Result<bool, String> {
        kit.remove(key)
            .and_then(|v| v.as_bool())
            .ok_or_else(|| format!("invalid legacy performer flag {key:?}"))
    }
    fn replace(
        kit: &mut Map<String, Value>,
        key: &str,
        value: impl serde::Serialize,
    ) -> Result<(), String> {
        if kit.contains_key(key) {
            return Err(format!("conflicting performer rules for {key:?}"));
        }
        kit.insert(
            key.to_owned(),
            serde_json::to_value(value).map_err(|e| e.to_string())?,
        );
        Ok(())
    }
    for key in ["yao_guang", "aventurine_sp", "silver_wolf_999"] {
        let Some(entry) = rules.get_mut(key) else {
            continue;
        };
        let kit = match entry {
            Value::Array(values) => values.get_mut(1).and_then(Value::as_object_mut),
            v => v.as_object_mut(),
        };
        let Some(kit) = kit.filter(|o| o.contains_key("war")) else {
            continue;
        };
        let variant = flag(kit, "war")?;
        match key {
            "yao_guang" => {
                // 回点已写入场景的欢愉技效果序列。
                flag(kit, "recover_sp")?;
                let reactions = if variant {
                    variants::yao_guang::REACTIONS
                } else {
                    base::yao_guang::Reactions::default()
                };
                replace(kit, "reactions", reactions)?;
            }
            "aventurine_sp" => {
                let solo = flag(kit, "solo")?;
                let pair = flag(kit, "pair")?;
                let reactions = if variant {
                    variants::aventurine_sp::REACTIONS
                } else {
                    base::aventurine_sp::Reactions::base(solo, pair)
                };
                replace(kit, "reactions", reactions)?;
            }
            _ => replace(kit, "preserve_extra_turns", variant)?,
        }
    }
    Ok(())
}
