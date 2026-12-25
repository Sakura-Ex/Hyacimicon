//! 阵容组装、基础角色和货币战争专属规则。
mod assembly;
pub use assembly::*;
mod characters;
mod currency_wars;

/// 角色实现共用的场景类型、角色声明与组装权限。
mod prelude {
    pub(crate) use super::assembly::*;
    pub(crate) use crate::model::*;
}
