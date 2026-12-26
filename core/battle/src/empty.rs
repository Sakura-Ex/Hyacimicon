//! 无内置内容时使用的空规则集。场景显式携带内容配置时拒绝加载。
use crate::model::*;

/// 无内置角色的构建使用零大小的规则集。
#[derive(Clone, Debug, Default)]
#[cfg_attr(feature = "diagnostics", derive(serde::Serialize))]
pub struct InstalledRules {}

#[cfg(feature = "diagnostics")]
impl<'de> serde::Deserialize<'de> for InstalledRules {
    fn deserialize<D: serde::Deserializer<'de>>(_: D) -> Result<Self, D::Error> {
        Err(serde::de::Error::custom("characters requires roster"))
    }
}

#[cfg(feature = "diagnostics")]
impl InstalledRules {
    pub(crate) fn is_empty(&self) -> bool {
        true
    }
}
impl Bindings for InstalledRules {
    fn listeners(
        &self,
    ) -> impl Iterator<Item = (UnitId, performers::registration::Registration<'_>)> {
        std::iter::empty()
    }
    fn links(&self, _: &Scenario) -> Result<links::Links, String> {
        Ok(links::Links::default())
    }
}
