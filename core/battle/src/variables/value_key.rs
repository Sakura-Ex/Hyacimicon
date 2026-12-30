use sha2::{Digest, Sha256};
use std::fmt;

/// 装配时生成的共享变量键。不同单位的同一字段可以分配到不同局部槽。
///
/// 用完整名称的 UTF-8 字节生成稳定的数字标识。计时器、跨单位读取和
/// 资源规则比较该标识，持有 [`super::VariableId`] 时可直接访问槽位。
/// 相等、排序和哈希均使用完整的 32 字节标识。开启 diagnostics 后，键额外携带原名以便导出回放。
///
/// 在构造效果时用名称生成键，随后可在结果中用同一个键读取数值。
///
/// ```
/// use battle_core::variables::ValueKey;
/// use std::collections::BTreeMap;
/// let overflow = ValueKey::from("overflow");
/// let values = BTreeMap::from([(overflow.clone(), 7.0)]);
/// assert_eq!(values[&ValueKey::from(String::from("overflow"))], 7.0);
/// assert_ne!(overflow, ValueKey::from("Overflow"));
/// ```
#[derive(Clone)]
pub struct ValueKey {
    id: [u8; 32],
    blank: bool,
    #[cfg(feature = "diagnostics")]
    name: std::sync::Arc<str>,
}
impl ValueKey {
    #[cfg(feature = "diagnostics")]
    pub(super) fn field_identity(&self) -> [u8; 12] {
        let mut field = [0; 12];
        field.copy_from_slice(&self.id[..12]);
        field
    }

    /// 空白名称保留给场景校验。
    pub fn is_empty(&self) -> bool {
        self.blank
    }
    /// 诊断输出中的原始名称。
    #[cfg(feature = "diagnostics")]
    pub fn as_str(&self) -> &str {
        &self.name
    }
}
impl Default for ValueKey {
    fn default() -> Self {
        Self::from("")
    }
}
impl ValueKey {
    /// 由主人的战斗实例号与计时条键组成观测中的轴身份。
    pub fn timer_axis_id(&self, owner: crate::model::UnitId) -> crate::model::EventId {
        crate::model::EventId::Timer {
            owner,
            key: self.clone(),
        }
    }
}
impl From<&str> for ValueKey {
    fn from(name: &str) -> Self {
        Self {
            id: Sha256::digest(name.as_bytes()).into(),
            blank: name.trim().is_empty(),
            #[cfg(feature = "diagnostics")]
            name: name.into(),
        }
    }
}
impl From<String> for ValueKey {
    fn from(name: String) -> Self {
        Self::from(name.as_str())
    }
}
impl From<crate::model::VariableKey> for ValueKey {
    fn from(key: crate::model::VariableKey) -> Self {
        Self::from(key.name())
    }
}
impl PartialEq for ValueKey {
    fn eq(&self, o: &Self) -> bool {
        self.id == o.id
    }
}
impl Eq for ValueKey {}
impl PartialOrd for ValueKey {
    fn partial_cmp(&self, o: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(o))
    }
}
impl Ord for ValueKey {
    fn cmp(&self, o: &Self) -> std::cmp::Ordering {
        self.id.cmp(&o.id)
    }
}
impl std::hash::Hash for ValueKey {
    fn hash<H: std::hash::Hasher>(&self, h: &mut H) {
        self.id.hash(h)
    }
}
impl fmt::Display for ValueKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        #[cfg(feature = "diagnostics")]
        return f.write_str(self.as_str());
        #[cfg(not(feature = "diagnostics"))]
        write!(f, "var-{:02x?}", &self.id[..8])
    }
}
impl fmt::Debug for ValueKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        #[cfg(feature = "diagnostics")]
        return fmt::Debug::fmt(self.as_str(), f);
        #[cfg(not(feature = "diagnostics"))]
        fmt::Display::fmt(self, f)
    }
}
#[cfg(feature = "diagnostics")]
impl serde::Serialize for ValueKey {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.serialize_str(self.as_str())
    }
}
#[cfg(feature = "diagnostics")]
impl<'de> serde::Deserialize<'de> for ValueKey {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        String::deserialize(d).map(Self::from)
    }
}
