use super::{formulas, support::*};
/// 光锥的装备编号、命途与中文显示名。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LightCone {
    /// 装备编号。
    pub id: LightConeId,
    /// 被动生效所需命途。
    pub path: BattlePath,
    /// 游戏显示名。
    pub name: &'static str,
}
// 编号、命途、查询和安装使用同一行。
macro_rules! register {
    ($($id:ident => $path:ident::$module:ident, $class:ident, $name:literal $(, $bonus:ident)?;)*) => {
        /// 按编号升序登记的前台光锥。
        pub const LIGHT_CONE_IDS: &[LightConeId] = &[$(LightConeId::$id),*];

        /// 为通过命途和站位校验的光锥创建全部监听，顺序与配置一致。
        ///
        /// 未登记的编号或 1 到 5 以外的叠影返回 `None`。安装时将整组传给 [bind_with_status]。
        pub fn cone_effects(id: LightConeId, rank: u8) -> Option<Vec<ConeEffect>> {
            rank_index(rank)?;
            match id {
                $(LightConeId::$id => formulas::$path::$module::effects(rank),)*
                _ => None,
            }
        }

        /// 返回只按攻击类别增伤的常驻属性。其他机制、未知编号和非法叠影返回 `None`。
        pub fn attack_type_bonus(id: LightConeId, rank: u8) -> Option<PropertyChange> {
            match id {
                $($(LightConeId::$id => formulas::$path::$module::$bonus(rank),)?)*
                _ => None,
            }
        }

        /// 按装备编号排列的前台光锥目录。
        pub const LIGHT_CONES: &[LightCone] = &[$(LightCone {id:LightConeId::$id,path:BattlePath::$class,name:$name},)*];
    };
}

/// 查询单条监听。多事件光锥、未知编号或叠影越界返回 `None`。完整装配使用 [cone_effects]。
pub fn cone_effect(id: LightConeId, rank: u8) -> Option<ConeEffect> {
    let mut all = cone_effects(id, rank)?;
    if all.len() == 1 {
        all.pop()
    } else {
        None
    }
}

formulas::light_cone_rows!(register);
