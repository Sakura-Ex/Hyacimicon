//! 单场的角色配置。阵容装配时写入，回放时按实例恢复。
use super::*;

/// 当前阵容的角色专属配置和安装记录。
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct CharacterRules {
    /// 由 add_base_aglaea / add_aglaea 维护。未装配时不写入场景快照。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub aglaea: std::collections::BTreeMap<String, (AglaeaBuild, Option<u8>)>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub aventurine_sp: Option<(String, AventurineSp)>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub yao_guang: Option<YaoGuang>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub silver_wolf_999: Option<(String, SilverWolf999)>,
    /// 面板已按苏乐达畅饮升星。预览可继续安装本次配置，不能再次升星。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub(super) soulglad_applied: bool,
    /// 整队组装成功后锁定，包含未安装角色规则的固定队友。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(super) lineup_installed: bool,
    /// 手写场景可连续安装单角色，之后不能再整队组装。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(super) individual_installed: bool,
}

#[cfg(feature = "diagnostics")]
impl CharacterRules {
    pub(crate) fn is_empty(&self) -> bool {
        self.aglaea.is_empty()
            && self.aventurine_sp.is_none()
            && self.yao_guang.is_none()
            && self.silver_wolf_999.is_none()
            && !self.soulglad_applied
            && !self.lineup_installed
            && !self.individual_installed
    }
}
