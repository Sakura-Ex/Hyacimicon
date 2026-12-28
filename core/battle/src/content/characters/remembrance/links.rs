//! 在事件处理期间短暂借用本场忆灵联动，允许召唤、退场和伤害结算嵌套触发。
use super::registry::{aglaea::Weaver, Remembrance};
use crate::model::links::Battle;

/// 每次访问只借用本次操作所需的状态。嵌套战斗操作返回后重新取得当前绑定。
pub(super) trait Weaving {
    fn weavers(&self) -> Result<&[Weaver], String>;
    fn weavers_mut(&mut self) -> Result<&mut [Weaver], String>;
}

impl Weaving for dyn Battle + '_ {
    fn weavers(&self) -> Result<&[Weaver], String> {
        Ok(&self.links().state::<Remembrance>()?.weavers)
    }

    fn weavers_mut(&mut self) -> Result<&mut [Weaver], String> {
        Ok(&mut self.links_mut().state_mut::<Remembrance>()?.weavers)
    }
}
