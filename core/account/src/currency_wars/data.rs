//! 货币战争 S2 账号转换所需的参考资料和模板。
use super::templates::{MappingTemplate, TrialTemplate};
use crate::{
    RelicMainStat,
    calculation::attributes::AttributeValues,
    reference::{
        CharacterData, CharacterMinorTraces, DataManifest, GamePath, LightConeData,
        ReferenceLoadError, TraceCatalog, read_json,
    },
};
use std::{collections::BTreeMap, path::Path};
/// 账号转换使用的基础数据、模板与规则。
#[derive(Debug)]
pub struct PlayableData {
    /// 游戏版本、赛季与快照标识。
    pub manifest: DataManifest,
    /// 角色自身基础数值。
    pub characters: Vec<CharacterData>,
    /// 光锥自身基础数值。
    pub light_cones: Vec<LightConeData>,
    /// 试用配置。
    pub trials: Vec<TrialTemplate>,
    /// 映射目标配置。
    pub mappings: Vec<MappingTemplate>,
    /// 各命途的默认映射光锥 ID。
    pub default_light_cones: BTreeMap<GamePath, String>,
    /// 各角色小行迹节点及其属性贡献。
    pub minor_traces: Vec<CharacterMinorTraces>,
    /// 共用的行迹节点与星魂技能加级资料。
    pub traces: TraceCatalog,
    /// 套装达到指定件数时的常驻属性。
    pub set_properties: BTreeMap<String, BTreeMap<u8, AttributeValues>>,
    /// 五星 +15 主词条数值。
    pub mainstats: BTreeMap<RelicMainStat, f64>,
}

impl PlayableData {
    /// Loads one versioned playable snapshot with an explicitly selected trace catalog.
    pub fn from_dir(dir: &Path, trace_catalog: &Path) -> Result<Self, ReferenceLoadError> {
        let manifest: DataManifest = read_json(&dir.join("manifest.json"))?;
        let traces = TraceCatalog::from_path(trace_catalog)?;
        traces
            .validate_snapshot(
                &manifest.game_version,
                manifest.trace_snapshot_id.as_deref(),
            )
            .map_err(|message| ReferenceLoadError {
                path: trace_catalog.to_owned(),
                cause: message.into(),
            })?;
        Ok(Self {
            manifest,
            characters: read_json(&dir.join("characters.json"))?,
            light_cones: read_json(&dir.join("light-cones.json"))?,
            trials: read_json(&dir.join("trial-templates.json"))?,
            mappings: read_json(&dir.join("mapping-templates.json"))?,
            default_light_cones: read_json(&dir.join("default-light-cones.json"))?,
            minor_traces: read_json(&dir.join("minor-traces.json"))?,
            traces,
            set_properties: read_json(&dir.join("set-properties.json"))?,
            mainstats: read_json(&dir.join("mainstats.json"))?,
        })
    }
}
