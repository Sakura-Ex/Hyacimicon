//! 导入与实际配置转换共用的节点、技能及星魂加级资料。

use std::{collections::BTreeMap, path::Path};

use serde::Deserialize;

/// 行迹节点及其控制的技能。
#[derive(Debug, Deserialize)]
pub struct TraceNode {
    /// 行迹节点 ID。
    pub node_id: String,
    /// 星魂加级前的等级上限。
    pub max_level: u8,
    /// 该节点同时升级的实际技能 ID。
    #[serde(default)]
    pub skill_ids: Vec<String>,
}

/// 一个角色能力版本的行迹绑定。
#[derive(Debug, Deserialize)]
pub struct TraceBinding {
    /// 常规角色 ID。
    pub character_id: String,
    /// 能力版本。
    pub ability_version: u32,
    /// 技能类别到节点的映射，一级上限技能固定为一级。
    pub skills: BTreeMap<String, TraceNode>,
    /// 一次性行迹标签到节点 ID 的映射。
    pub nodes: BTreeMap<String, String>,
    /// 星魂序号到技能 ID 与附加等级的映射。
    pub rank_bonuses: BTreeMap<u8, BTreeMap<String, u8>>,
}

impl TraceBinding {
    // 一次性行迹的存档按节点编号索引，两种标签共用一个编号会覆盖解锁状态。
    pub(crate) fn validate_unlock_nodes(&self) -> Result<(), String> {
        let mut seen = BTreeMap::new();
        for (label, node) in &self.nodes {
            if let Some(previous) = seen.insert(node, label) {
                return Err(format!(
                    "角色 {} 的能力版本 {} 中 {previous} 和 {label} 重复绑定行迹节点 {node}",
                    self.character_id, self.ability_version
                ));
            }
        }
        Ok(())
    }
}

/// 调用方提供的版本化行迹资料。
#[derive(Debug, Deserialize)]
pub struct TraceCatalog {
    /// 资料快照标识。
    pub snapshot_id: String,
    /// 角色与能力版本的绑定记录。
    pub characters: Vec<TraceBinding>,
}

impl TraceCatalog {
    /// 核对调用方选定的行迹文件与清单。首版 4.7 快照发布时尚无配套字段。
    pub fn validate_snapshot(&self, version: &str, declared: Option<&str>) -> Result<(), String> {
        let expected = match declared {
            Some(id) if !id.trim().is_empty() => id,
            None if version == "4.7" => "reliquary-traces-4.7-dfdfe3337bcf",
            _ => return Err(format!("版本 {version} 的清单缺少有效的 trace_snapshot_id")),
        };
        if expected != self.snapshot_id {
            return Err(format!(
                "版本 {version} 需要行迹快照 {expected}，实际为 {}",
                self.snapshot_id
            ));
        }
        let mut seen = std::collections::BTreeSet::new();
        for binding in &self.characters {
            if !seen.insert((&binding.character_id, binding.ability_version)) {
                return Err(format!(
                    "角色 {} 的能力版本 {} 重复",
                    binding.character_id, binding.ability_version
                ));
            }
        }
        Ok(())
    }

    /// 读取调用者指定的行迹资料。
    pub fn from_path(path: &Path) -> Result<Self, super::ReferenceLoadError> {
        super::read_json(path)
    }

    /// 查找某个角色能力版本。
    pub fn binding(&self, character_id: &str, version: u32) -> Option<&TraceBinding> {
        self.characters
            .iter()
            .find(|entry| entry.character_id == character_id && entry.ability_version == version)
    }

    /// 查找玩法采用的最高能力版本。
    pub fn latest(&self, character_id: &str) -> Option<&TraceBinding> {
        self.characters
            .iter()
            .filter(|entry| entry.character_id == character_id)
            .max_by_key(|entry| entry.ability_version)
    }
}
