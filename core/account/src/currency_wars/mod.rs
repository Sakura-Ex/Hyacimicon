//! 完整转换生成的统一游玩配置、静态面板及共用规则。
//!
//! 面板和技能等级均为生效值，等级与进阶采用共用规则。试用与映射装备
//! 随对应角色保存；局内星级、站位和投资在战斗组装时加入。

pub mod data;
pub mod templates;
pub use crate::calculation::{
    BASE_CRIT_DAMAGE, BASE_CRIT_RATE, CharacterPanel, PanelStat, attributes,
};
pub use data::PlayableData;
pub mod conversion;

mod selection;
pub mod traces;

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::RelicInstance;
use templates::{RelicGroupTemplate, TrialRelics};

/// 实际游玩配置的序列化格式版本。
pub const PLAYABLE_ACCOUNT_SCHEMA_VERSION: u32 = 3;

/// 玩法中角色与光锥的统一等级。
pub const PLAYABLE_LEVEL: u8 = 80;
/// 玩法中角色与光锥的统一进阶。
pub const PLAYABLE_PROMOTION: u8 = 6;
/// 试用与默认映射光锥的统一叠影。
pub const TEMPLATE_LIGHT_CONE_SUPERIMPOSITION: u8 = 1;
/// 遗器整圈映射所要求的强化等级。
pub const RELIC_MAPPING_LEVEL: u8 = 15;
/// 角色配置来源，保留本体与试用的区别。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum CharacterOrigin {
    /// 本体配置，关联转换前的角色 ID。
    Owned {
        /// 原始角色 ID，显式别名映射后可能与目标 ID 不同。
        raw_character_id: String,
    },
    /// 未持有角色采用的模板。
    Trial,
}

/// 装备使用原始库存实例，或来自某个角色专用模板。
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum EquipmentOrigin {
    /// 原始账号的库存实例。
    Owned {
        /// 原始装备实例 ID。
        instance_id: String,
    },
    /// 随角色使用的试用装备。
    Trial,
    /// 规则替换后的装备。
    Mapped,
}

/// 使用统一等级与进阶的生效光锥。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayableLightCone {
    /// 光锥种类 ID。
    pub light_cone_id: String,
    /// 生效叠影。
    pub superimposition: u8,
    /// 库存实例或角色专用模板来源。
    pub origin: EquipmentOrigin,
}

/// 一圈保留原装，或整圈使用映射合计。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlayableRelicGroup {
    /// 使用确认持有且全部达到映射等级的实际实例。
    Owned {
        /// 此圈实际使用的实例 ID。
        instance_ids: Vec<String>,
    },
    /// 使用文档给出的整圈配置。
    Mapped {
        /// 整圈套装和主副词条合计。
        configuration: RelicGroupTemplate,
    },
}

/// 文档允许表达的两类遗器配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum PlayableRelics {
    /// 本体内外圈分别保留或映射。
    Partitioned {
        /// 外圈。
        outer: PlayableRelicGroup,
        /// 内圈。
        planar: PlayableRelicGroup,
    },
    /// 试用表提供的六件合计，直接作为完整配置保存。
    TrialAggregate {
        /// 两套装 ID 及六件主副词条合计。
        configuration: TrialRelics,
    },
}

/// 星魂加级后的技能等级与节点解锁状态。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayableTraces {
    /// 技能 ID 到包含星魂附加等级的最终技能等级。
    pub skill_levels: BTreeMap<String, u8>,
    /// 一次性行迹节点的解锁状态。
    pub node_unlocks: BTreeMap<String, bool>,
}

/// 已完成模板展开、映射和面板计算的一种角色配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayableCharacter {
    /// 玩法资料使用的角色 ID。
    pub character_id: String,
    /// 本体、试用或玩法专属来源。
    pub origin: CharacterOrigin,
    /// 生效星魂数。
    pub eidolons: u8,
    /// 常规角色固定使用的能力版本；玩法专属角色无常规版本时省略。
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ability_version: Option<u32>,
    /// 基础行迹与星魂加级后的技能。
    pub traces: PlayableTraces,
    /// 生效光锥。
    pub light_cone: PlayableLightCone,
    /// 保留原装或采用模板的遗器配置。
    pub relics: PlayableRelics,
    /// 已完成的静态面板。
    pub panel: CharacterPanel,
}

/// 供策略与战斗组装共用的完整实际游玩配置。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlayableAccount {
    /// 实际游玩配置格式版本，使用 `PLAYABLE_ACCOUNT_SCHEMA_VERSION`。
    pub schema_version: u32,
    /// 生效配置标识。
    pub config_id: String,
    /// 对应原始账号配置标识。
    pub raw_config_id: String,
    /// 游戏版本。
    pub game_version: String,
    /// 玩法赛季。
    pub season: String,
    /// 数据快照。
    pub data_snapshot: String,
    /// 转换规则版本。
    pub rules_version: String,
    /// 玩法角色范围内的生效配置。
    pub characters: Vec<PlayableCharacter>,
    /// 使用统一等级与进阶的持有光锥库存。
    pub owned_light_cones: Vec<PlayableLightCone>,
    /// 确认持有的原始遗器库存。
    pub owned_relics: Vec<RelicInstance>,
}

pub use currency_wars_rules::RunAccount;

/// 同一账号的生效角色和运营解锁。训练时可通过 Arc 共享，整局模拟仅复制 operations。
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CurrencyWarsAccount {
    /// 含试用与映射的静态配置。
    pub playable: PlayableAccount,
    /// 本局已确认的解锁与上一局记录。
    pub operations: RunAccount,
}

impl CurrencyWarsAccount {
    /// 为导入或生成的原始账号完成一次转换并绑定独立的玩法进度。
    pub fn from_raw(
        raw: &crate::RawAccount,
        data: &PlayableData,
        request: &conversion::ConversionRequest,
        operations: RunAccount,
    ) -> Result<Self, conversion::ConversionError> {
        let playable = conversion::convert_playable_account(raw, data, request)?;
        Ok(Self {
            playable,
            operations,
        })
    }
}
