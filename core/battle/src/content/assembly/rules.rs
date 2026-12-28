//! 单场的角色配置。阵容装配时写入，回放时按实例恢复。
use super::*;
use crate::content::characters::elation::{pearl::Pearl, sparxie::Sparxie};

/// 当前阵容的角色专属配置和安装记录。
#[derive(Clone, Debug, Default)]
#[cfg_attr(
    feature = "diagnostics",
    derive(serde::Deserialize, serde::Serialize),
    serde(default, deny_unknown_fields)
)]
pub struct CharacterRules {
    /// 按最终友方下标保存装配记录。手写队友及未参战成员留空。
    #[cfg_attr(feature = "diagnostics", serde(skip_serializing_if = "Vec::is_empty"))]
    pub(super) units: Vec<(UnitId, Option<UnitDefinition>)>,
    #[cfg(feature = "diagnostics")]
    #[serde(skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub(super) names: std::collections::BTreeMap<UnitId, UnitNames>,
    /// 主人实例对应的联动规则，按场景恢复独立状态。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")
    )]
    pub links: std::collections::BTreeMap<UnitId, LinkBuild>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub aventurine_sp: Option<(UnitId, AventurineSp)>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub yao_guang: Option<YaoGuang>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub silver_wolf_999: Option<(UnitId, SilverWolf999)>,
    /// 绯英实例和本场适用的能量、好活当赏与攻击规则。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub(crate) evanescia: Option<(
        UnitId,
        crate::content::characters::elation::evanescia::Evanescia,
    )>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub(crate) sparxie: Option<(UnitId, Sparxie)>,
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub(crate) pearl: Option<(UnitId, Pearl)>,
    /// 面板已按苏乐达畅饮升星。预览可继续安装本次配置，不能再次升星。
    #[cfg_attr(
        feature = "diagnostics",
        serde(default, skip_serializing_if = "std::ops::Not::not")
    )]
    pub(super) soulglad_applied: bool,
    /// 整队组装成功后锁定，包含未安装角色规则的固定队友。
    #[cfg_attr(feature = "diagnostics", serde(default))]
    pub(super) lineup_installed: bool,
}

#[cfg(feature = "diagnostics")]
impl CharacterRules {
    pub(crate) fn is_empty(&self) -> bool {
        self.names.is_empty()
            && self.units.is_empty()
            && self.links.is_empty()
            && self.aventurine_sp.is_none()
            && self.yao_guang.is_none()
            && self.silver_wolf_999.is_none()
            && self.evanescia.is_none()
            && self.sparxie.is_none()
            && self.pearl.is_none()
            && !self.soulglad_applied
            && !self.lineup_installed
    }
}

impl Bindings for CharacterRules {
    fn listeners(
        &self,
    ) -> impl Iterator<Item = (UnitId, performers::registration::Registration<'_>)> {
        self.performer_listeners()
    }

    fn links(&self, scene: &Scenario) -> Result<links::Links, String> {
        self.validate_units(scene)?;
        self.prepare_links(scene)
    }
}
